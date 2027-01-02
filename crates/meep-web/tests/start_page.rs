//! The start page and "Close Meep" (spec 002 T161; 010:FR-039, FR-040, FOUND-11): what a launch shows first for each
//! state of a real store in a temporary folder, and that only the button ends Meep. Raw HTTP over a real socket.
//!
//! Not here: a store that is damaged or can only be read. Both need the failpoints of the storage crate's own tests.
//!
//! Every key here is made by the test and opens nothing else. No failing test prints one.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(not(target_os = "macos"))]

mod support;

use meep_core::messages::MessageId;
use meep_storage::holder::{Stage, StoreHolder};
use meep_storage::startup::CREATING_FILE;
use meep_web::program::pages;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use support::store_pages::{between, key_on, says, start_in};
use support::{Meep, Reply, assert_refused, launch_pages, with_body, with_cookies, with_target};

/// A Meep with all its pages, over the store of a temporary folder.
struct Started {
    holder: Arc<StoreHolder>,
    meep: Meep,
    _folder: tempfile::TempDir,
}

impl Started {
    /// A start in a new folder, after `prepare` has put something into it.
    async fn after(prepare: impl FnOnce(&Path)) -> Started {
        let folder = tempfile::tempdir().unwrap();
        prepare(folder.path());
        let holder = start_in(folder.path(), &Arc::default());
        let meep = launch_pages(&mut HashSet::new(), pages(&holder)).await;
        Started {
            holder,
            meep,
            _folder: folder,
        }
    }

    async fn first() -> Started {
        Started::after(|_| {}).await
    }

    /// A first start whose setup is finished.
    async fn open() -> Started {
        let started = Started::first().await;
        let key = started.holder.show_key(|key| key.printed()).unwrap();
        assert!(started.holder.confirm(&key).is_ok());
        assert_eq!(started.holder.stage(), Stage::Open);
        started
    }

    /// The start found a setup that Meep cannot prove unfinished.
    async fn refused() -> Started {
        let foreign = |folder: &Path| std::fs::write(folder.join(CREATING_FILE), b"unexpected");
        let started = Started::after(|folder| foreign(folder).unwrap()).await;
        assert!(matches!(started.holder.stage(), Stage::Refused(_)));
        started
    }

    async fn ask(&self, method: &str, page: &str) -> Reply {
        let ask = with_target(self.meep.ask(method), self.meep.target(page));
        self.meep.send(&ask).await
    }
}

/// T161 (breaks: a browser that has just signed in gets a redirect or nothing; the start page shows the key or uses
/// it up).
#[tokio::test]
async fn a_first_start_shows_the_setup_and_not_the_key() {
    let started = Started::first().await;
    for key_shown in [false, true] {
        for method in ["HEAD", "GET"] {
            let reply = started.ask(method, "").await;
            assert_eq!(reply.status, 200);
            let page = reply.body_text();
            assert!(key_on(&page).is_none());
            if method == "GET" {
                let expected = [MessageId::FirstRunShowKey, MessageId::FirstRunFinish];
                assert!(says(&page, expected[usize::from(key_shown)]));
                assert!(!says(&page, MessageId::MeepOpen));
            }
        }
        assert_eq!(started.holder.stage(), Stage::Setup { key_shown });
        started.ask("POST", "setup-key").await;
    }
}

/// T161 (breaks: a finished setup still shows itself; the page has no title or no heading).
#[tokio::test]
async fn an_open_store_says_that_meep_is_open() {
    let started = Started::open().await;
    let reply = started.ask("GET", "").await;
    assert_eq!(reply.status, 200);
    let page = reply.body_text();
    for (before, after) in [("<title>", "</title>"), ("<h1>", "</h1>")] {
        assert_eq!(between(&page, before, after), Some("Meep is open."));
    }
    assert!(!says(&page, MessageId::FirstRunTitle));
}

/// FR-035, FIRST-01 (breaks: a refused start says nothing, or that Meep is open; a button that deletes comes before
/// the owner has confirmed its words).
#[tokio::test]
async fn a_refused_store_says_why_and_offers_only_the_end() {
    let started = Started::refused().await;
    let page = started.ask("GET", "").await.body_text();
    assert!(says(&page, MessageId::StoreFirstRunUnproven));
    assert!(!says(&page, MessageId::MeepOpen));
    assert_eq!(between(&page, "<title>", "</title>"), Some("Meep"));
    assert_eq!(page.matches("<button").count(), 1);
    assert_eq!(page.matches("<form").count(), 1);
    assert!(says(&page, MessageId::CloseMeep));
}

/// 010:FR-039, FR-040 (breaks: a page without the button; a button that is on as sent; a page without the words
/// for a browser without JavaScript or for a failed check, or with them twice).
#[tokio::test]
async fn the_button_is_on_every_start_page_and_off_as_sent() {
    for started in [
        Started::first().await,
        Started::open().await,
        Started::refused().await,
    ] {
        let page = started.ask("GET", "").await.body_text();
        let start = "<form method=\"post\" action=\"close\" autocomplete=\"off\">";
        let form = between(&page, start, "</form>").expect("the form");
        let fields = "<fieldset disabled data-off-until-checked>";
        let inside = between(form, fields, "</fieldset>").expect("its fields");
        assert!(says(inside, MessageId::CloseMeep));
        assert!(inside.contains(&started.meep.browser.form_token));
        for id in [MessageId::FormNeedsJavascript, MessageId::PageCheckFailed] {
            let text = support::store_pages::words(id);
            assert_eq!(page.matches(&text).count(), 1, "{}", id.as_str());
        }
    }
}

/// FOUND-11, FR-021 (breaks: a link, another page or a request without this session closes Meep).
#[tokio::test]
async fn nothing_but_the_button_closes_meep() {
    let started = Started::open().await;
    let meep = &started.meep;
    let post = with_target(meep.ask("POST"), meep.target("close"));
    let no_token = with_body(post.clone(), "x=1".into());
    assert_refused(meep, &no_token, "no form token").await;
    assert_refused(meep, &with_cookies(post, Vec::new()), "no cookie").await;
    for method in ["GET", "HEAD"] {
        let reply = started.ask(method, "close").await;
        assert_eq!(reply.status, 303, "{method}");
        assert_eq!(reply.header("location"), Some("./"), "{method}");
    }
    assert!(!started.holder.close_asked());
    assert_eq!(started.holder.stage(), Stage::Open);
}

/// T161, 010:FR-039 (breaks: the button does nothing; the last page asks a Meep that has gone for a script, or has a
/// form for it; a browser keeps the page; a second tab still says that Meep is open).
#[tokio::test]
async fn the_button_closes_meep_and_the_last_page_says_so() {
    for started in [
        Started::first().await,
        Started::open().await,
        Started::refused().await,
    ] {
        let reply = started.ask("POST", "close").await;
        assert!(started.holder.close_asked());
        assert_eq!(started.holder.stage(), Stage::Closed);
        let second_tab = started.ask("GET", "").await;
        for reply in [reply, second_tab] {
            assert_eq!(reply.status, 200);
            assert_eq!(reply.header("cache-control"), Some("no-store"));
            let page = reply.body_text();
            for (before, after) in [("<title>", "</title>"), ("<h1>", "</h1>")] {
                let text = between(&page, before, after);
                assert_eq!(text, Some("Meep is closed. You can close this tab."));
            }
            for asks_meep in ["<script", "<form", "<a ", "<link", "form_token"] {
                assert!(!page.contains(asks_meep), "{asks_meep}");
            }
        }
    }
}
