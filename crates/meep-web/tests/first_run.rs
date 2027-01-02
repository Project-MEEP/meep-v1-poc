//! The setup page (spec 002 T161; FR-002, FR-030, FOUND-11, 010:FR-040): the new recovery key in one answer only,
//! and the setup that ends when the owner types it back. Raw HTTP over a real socket to a real setup in a
//! temporary folder; the keychain is the in-memory one. What the scripts do is tested in Node
//! (`page_check.test.mjs`, `shown_once.test.mjs`).
//!
//! Every key here is made by the test and opens nothing else. No failing test prints one.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(not(target_os = "macos"))]

mod support;

use axum::http::header;
use data_encoding::BASE64;
use meep_core::clock::SystemClock;
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::holder::{Stage, StoreHolder};
use meep_storage::keychain::{InMemoryKeyStore, KeyStore, KeychainKey};
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{self, CREATING_FILE, FolderOutcome};
use meep_web::first_run::pages;
use meep_web::i18n::render;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::{Meep, Reply, assert_refused, launch_pages, with_body, with_cookies, with_target};

const WAITING: Stage = Stage::Setup { key_shown: false };
const SHOWN: Stage = Stage::Setup { key_shown: true };

/// The in-memory keychain, shared by the threads of a server.
#[derive(Default)]
struct Keys(Mutex<InMemoryKeyStore>);

impl KeyStore for Keys {
    fn get(&self, id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        self.0.lock().unwrap().get(id)
    }
    fn set(&self, id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
        self.0.lock().unwrap().set(id, key)
    }
    fn delete(&self, id: &StoreId) -> Result<(), Error> {
        self.0.lock().unwrap().delete(id)
    }
}

fn start_in(folder: &Path, keys: &Arc<Keys>) -> Arc<StoreHolder> {
    let Ok(FolderOutcome::Locked(locked)) = startup::try_lock(folder) else {
        panic!("the lock is free");
    };
    let keys: Arc<Keys> = Arc::clone(keys);
    Arc::new(StoreHolder::start(locked, keys, Arc::new(SystemClock)))
}

/// A Meep that serves the setup pages over the store of `folder`.
struct Setup {
    holder: Arc<StoreHolder>,
    meep: Meep,
    _folder: Option<tempfile::TempDir>,
}

impl Setup {
    async fn of(holder: Arc<StoreHolder>) -> Setup {
        let meep = launch_pages(&mut HashSet::new(), pages(Arc::clone(&holder))).await;
        Setup {
            holder,
            meep,
            _folder: None,
        }
    }

    /// A first start in an empty folder.
    async fn new() -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let holder = start_in(folder.path(), &Arc::default());
        Setup {
            _folder: Some(folder),
            ..Setup::of(holder).await
        }
    }

    async fn ask(&self, method: &str, page: &str) -> Reply {
        let ask = with_target(self.meep.ask(method), self.meep.target(page));
        self.meep.send(&ask).await
    }

    /// The button "Show my recovery key".
    async fn press_show(&self) -> Reply {
        self.ask("POST", "setup-key").await
    }

    /// The button "Finish setup", with `typed` in the field, every byte of it written as a browser may.
    async fn finish(&self, typed: &str) -> Reply {
        let typed: String = typed.bytes().map(|byte| format!("%{byte:02X}")).collect();
        let body = format!("{}&recovery_key={typed}", self.meep.token_field());
        let ask = with_target(self.meep.ask("POST"), self.meep.target("setup"));
        self.meep.send(&with_body(ask, body)).await
    }
}

/// What stands between the first `before` and the next `after` of the page.
fn between<'a>(page: &'a str, before: &str, after: &str) -> Option<&'a str> {
    Some(page.split_once(before)?.1.split_once(after)?.0)
}

/// The recovery key that a page shows.
fn key_on(page: &str) -> Option<String> {
    between(page, "<code dir=\"ltr\">", "</code>").map(str::to_owned)
}

/// The text of a message without values, as a page shows it: the engine writes some marks as numbers.
fn words(id: MessageId) -> String {
    let args = Vec::new();
    let text = render(&OwnerMessage { id, args }).unwrap();
    text.replace('\'', "&#39;")
}

fn says(page: &str, id: MessageId) -> bool {
    page.contains(&words(id))
}

/// A page that shows no key, and nothing that looks like a group of one.
fn assert_no_key(reply: &Reply, key: Option<&str>, what: &str) {
    let page = reply.body_text();
    assert!(key_on(&page).is_none(), "{what}");
    for group in key.unwrap_or_default().split_whitespace() {
        assert!(!page.contains(group), "{what}");
    }
}

fn assert_goes_to_the_start_page(reply: &Reply, what: &str) {
    assert_eq!(reply.status, 303, "{what}");
    assert_eq!(reply.header("location"), Some("./"), "{what}");
    assert!(reply.body.is_empty(), "{what}");
}

/// FR-002, card 1 (breaks: the key stands in the first page; a GET, a HEAD or a browser that loads ahead uses it
/// up; a reload, a second click or a second tab shows it again).
#[tokio::test]
async fn the_key_is_in_the_answer_to_the_button_and_in_no_other() {
    let setup = Setup::new().await;
    for (method, page) in [
        ("GET", "setup"),
        ("HEAD", "setup"),
        ("GET", "setup-key"),
        ("GET", "setup"),
    ] {
        let reply = setup.ask(method, page).await;
        assert_eq!(reply.status, 200);
        assert_no_key(&reply, None, method);
        if method == "GET" {
            assert!(says(&reply.body_text(), MessageId::FirstRunShowKey));
        }
    }
    assert_eq!(setup.holder.stage(), WAITING);

    let reply = setup.press_show().await;
    let page = reply.body_text();
    assert_eq!(reply.status, 200);
    let key = key_on(&page).expect("the key");
    let read = RecoveryKey::parse(&key).expect("a whole key");
    assert!(page.contains(&read.key_id().to_string()), "its ID");
    for id in [
        MessageId::StoreCreatedRecoveryKey,
        MessageId::RecoveryKeyPrint,
        MessageId::FirstRunConfirm,
        MessageId::FirstRunFinish,
    ] {
        assert!(says(&page, id), "{}", id.as_str());
    }
    assert_eq!(page.matches(&key).count(), 1, "once in the page");
    assert_eq!(setup.holder.stage(), SHOWN);

    for (method, page) in [
        ("POST", "setup-key"),
        ("GET", "setup-key"),
        ("GET", "setup"),
        ("HEAD", "setup"),
    ] {
        let reply = setup.ask(method, page).await;
        let what = format!("{method} {page} afterwards");
        assert_eq!(reply.status, 200, "{what}");
        assert_no_key(&reply, Some(&key), &what);
        if method != "HEAD" {
            let page = reply.body_text();
            assert!(says(&page, MessageId::FirstRunKeyShownBefore), "{what}");
            assert!(says(&page, MessageId::FirstRunFinish), "{what}");
            assert!(!says(&page, MessageId::FirstRunShowKey), "{what}");
        }
    }
}

/// Section "Security" of T161's plan (breaks: an answer that a browser may keep; the key in a header, which an
/// address or a log could take over, or in the title, which the browser's history keeps).
#[tokio::test]
async fn the_key_stands_in_no_header_and_no_title() {
    let setup = Setup::new().await;
    let reply = setup.press_show().await;
    let page = reply.body_text();
    let key = key_on(&page).expect("the key");
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let title = between(&page, "<title>", "</title>").expect("a title");
    assert_eq!(title, "Set up Meep");
    for group in key.split(' ') {
        assert!(!reply.headers.iter().any(|(_, value)| value.contains(group)));
    }
}

/// FOUND-11, FR-021 (breaks: the button works without the cookie or the form token; a refused request uses the key
/// up).
#[tokio::test]
async fn a_request_that_is_no_form_of_meeps_uses_nothing_up() {
    let setup = Setup::new().await;
    let meep = &setup.meep;
    for page in ["setup", "setup-key"] {
        let post = with_target(meep.ask("POST"), meep.target(page));
        let no_token = with_body(post.clone(), "recovery_key=1".into());
        assert_refused(meep, &no_token, "no form token").await;
        assert_refused(meep, &with_cookies(post, Vec::new()), "no cookie").await;
    }
    assert_eq!(setup.holder.stage(), WAITING);
}

/// FR-002 (breaks: the typed key is not compared; a second click is an error).
#[tokio::test]
async fn the_typed_key_finishes_the_setup() {
    let setup = Setup::new().await;
    let key = key_on(&setup.press_show().await.body_text()).expect("the key");
    // As a browser sends a pasted key from a field of several lines.
    let pasted = key.replacen(' ', "\r\n", 1);
    for what in ["the first click", "the second"] {
        assert_goes_to_the_start_page(&setup.finish(&pasted).await, what);
        assert_eq!(setup.holder.stage(), Stage::Open, "{what}");
    }
    for (method, page) in [
        ("GET", "setup"),
        ("GET", "setup-key"),
        ("POST", "setup-key"),
    ] {
        let reply = setup.ask(method, page).await;
        assert_goes_to_the_start_page(&reply, "a finished setup");
    }
}

/// FR-030, FR-056, 010:FR-029 (breaks: a mismatch ends the setup, clears the field, names no group, or is not tied
/// to the field).
#[tokio::test]
async fn a_wrong_group_is_named_and_what_was_typed_stays() {
    let setup = Setup::new().await;
    let key = key_on(&setup.press_show().await.body_text()).expect("the key");
    let mut groups: Vec<&str> = key.split(' ').collect();
    groups[1] = "abcdefg";
    let typed = groups.join(" ");
    let reply = setup.finish(&typed).await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let page = reply.body_text();
    assert!(key_on(&page).is_none());
    let message = OwnerMessage {
        id: MessageId::RecoveryKeyMismatchGroup,
        args: vec![("group", "2".into())],
    };
    let message = render(&message).unwrap();
    assert_eq!(page.matches(&message).count(), 2, "on top and at the field");
    assert!(page.contains("href=\"#typed-key\"") && page.contains("id=\"typed-key\""));
    assert!(page.contains("aria-invalid=\"true\""));
    assert!(page.contains("aria-describedby=\"typed-key-hint typed-key-error\""));
    assert!(says(&page, MessageId::FirstRunKeyShownBefore));
    let field = between(&page, "<textarea", "</textarea>").unwrap();
    assert!(
        field.ends_with(&format!(">\n{typed}")),
        "the field as typed"
    );
    assert_eq!(setup.holder.stage(), SHOWN);
    assert_goes_to_the_start_page(&setup.finish(&key).await, "the right key");
}

/// SEC-05 item 2 (break: what was typed is put into the page as it is).
#[tokio::test]
async fn typed_markup_stays_text() {
    let setup = Setup::new().await;
    setup.press_show().await;
    let calm = setup.finish("x").await.body_text();
    let page = setup
        .finish("</textarea><script>alert(\"x\")</script><img src='y'>")
        .await
        .body_text();
    for mark in ['<', '>', '"', '\''] {
        assert_eq!(page.matches(mark).count(), calm.matches(mark).count());
    }
}

/// FR-002 (break: a setup finishes although nobody has seen its key).
#[tokio::test]
async fn nothing_finishes_before_the_key_was_shown() {
    let setup = Setup::new().await;
    assert_goes_to_the_start_page(&setup.finish("1").await, "no key yet");
    assert_eq!(setup.holder.stage(), WAITING);
}

/// #175 (breaks: the owner is not told that an earlier key opens nothing, or only after the new key).
#[tokio::test]
async fn a_setup_that_starts_again_says_so_before_the_new_key() {
    let (folder, keys) = (tempfile::tempdir().unwrap(), Arc::default());
    let first = Setup::of(start_in(folder.path(), &keys)).await;
    assert!(!says(
        &first.ask("GET", "setup").await.body_text(),
        MessageId::FirstRunRestarted
    ));
    let old = key_on(&first.press_show().await.body_text()).expect("the first key");
    drop(first.holder.close());

    let again = Setup::of(start_in(folder.path(), &keys)).await;
    let page = again.ask("GET", "setup").await;
    assert!(says(&page.body_text(), MessageId::FirstRunRestarted));
    assert!(says(&page.body_text(), MessageId::FirstRunShowKey));
    assert_no_key(&page, Some(&old), "the old key");
    let new = key_on(&again.press_show().await.body_text()).expect("the new key");
    assert!(new != old);
    assert_eq!(again.finish(&old).await.status, 200, "the old key is wrong");
    assert_goes_to_the_start_page(&again.finish(&new).await, "the new key");
}

/// The page shows a setup only. What else a start led to is for the start page (break: a page without its stage).
#[tokio::test]
async fn without_a_setup_there_is_nothing_here() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join(CREATING_FILE), b"unexpected").unwrap();
    let refused = Setup::of(start_in(folder.path(), &Arc::default())).await;
    assert!(matches!(refused.holder.stage(), Stage::Refused(_)));
    let closing = Setup::new().await;
    closing.holder.ask_to_close();
    for setup in [refused, closing] {
        for (method, page) in [("GET", "setup"), ("POST", "setup"), ("POST", "setup-key")] {
            let reply = setup.ask(method, page).await;
            assert_goes_to_the_start_page(&reply, method);
        }
    }
}

/// 010:FR-040, FOUND-11 and the plan's "no autofill" (breaks: a form that is on in the page as sent; a GET form;
/// the token outside the form; no words without JavaScript; a field that a browser fills in, remembers, corrects or
/// sends away to check or translate it).
#[tokio::test]
async fn every_form_is_off_as_sent_and_a_browser_keeps_nothing_typed() {
    let setup = Setup::new().await;
    let before = setup.ask("GET", "setup").await.body_text();
    let with_key = setup.press_show().await.body_text();
    let opened_again = setup.ask("GET", "setup").await.body_text();
    let mismatch = setup.finish("1").await.body_text();
    for (page, action) in [
        (&before, "setup-key"),
        (&with_key, "setup"),
        (&opened_again, "setup"),
        (&mismatch, "setup"),
    ] {
        assert_eq!(page.matches("<form").count(), 1);
        let start = format!("<form method=\"post\" action=\"{action}\" autocomplete=\"off\">");
        let form = between(page, &start, "</form>").expect("the form");
        let fields = "<fieldset disabled data-off-until-checked>";
        let inside = between(form, fields, "</fieldset>").expect("its fields");
        assert!(!form.replace(inside, "").contains("<input"));
        let token = format!(
            "name=\"form_token\" value=\"{}\"",
            setup.meep.browser.form_token
        );
        assert!(inside.contains(&token) && page.matches(&token).count() == 1);
        let script = between(page, "<script src=\"page_check.js\" ", "></script>").expect("it");
        let key = format!("data-page-key=\"{}\"", setup.meep.browser.page_key);
        assert!(script.ends_with(&format!(" defer {key}")));
        let without = between(page, "<noscript>", "</noscript>").expect("the words");
        assert!(says(without, MessageId::FormNeedsJavascript));
        let failed = between(page, " hidden data-page-check-failed>", "</p>").expect("its place");
        assert_eq!(failed, words(MessageId::PageCheckFailed));
    }
    for page in [with_key, opened_again, mismatch] {
        let field = between(&page, "<textarea", ">").expect("the field");
        for setting in [
            "autocomplete=\"off\"",
            "autocorrect=\"off\"",
            "autocapitalize=\"off\"",
            "spellcheck=\"false\"",
            "translate=\"no\"",
            "data-forget-typed",
        ] {
            assert!(field.contains(setting), "{setting}");
        }
        let script = between(&page, "<script src=\"shown_once.js\" ", "></script>").expect("it");
        assert!(script.ends_with(" defer"));
    }
}

/// 010:FR-040, FR-002 (breaks: a tag names no hash, or the hash of another text than the file that Meep gives): a
/// browser asks for a script after the page. Another program that answers in that moment must not get its own script
/// into a page with the key.
#[tokio::test]
async fn a_page_takes_only_the_scripts_that_meep_gives() {
    let setup = Setup::new().await;
    let before = setup.ask("GET", "setup").await.body_text();
    let with_key = setup.press_show().await.body_text();
    let afterwards = setup.ask("GET", "setup").await.body_text();
    for (page, expected) in [(before, 1), (with_key, 2), (afterwards, 2)] {
        let tags: Vec<&str> = page.split("<script").skip(1).collect();
        assert_eq!(tags.len(), expected);
        for tag in tags {
            let tag = between(tag, "", ">").unwrap();
            let name = between(tag, " src=\"", "\"").expect("a file");
            let named = between(tag, " integrity=\"sha256-", "\"").expect("a hash");
            let file = setup.ask("GET", name).await;
            assert_eq!(file.status, 200, "{name}");
            let hash = Sha256::digest(&file.body);
            assert!(
                BASE64.decode(named.as_bytes()).unwrap() == hash[..],
                "{name}"
            );
        }
    }
}

/// The plan's "page memory may still show the key" (breaks: the script does not come, or the key and the words for
/// afterwards are not marked for it).
#[tokio::test]
async fn the_page_with_the_key_can_forget_it() {
    let setup = Setup::new().await;
    let script = setup.ask("GET", "shown_once.js").await;
    assert_eq!(script.status, 200);
    let kind = script.header(header::CONTENT_TYPE.as_str());
    assert_eq!(kind, Some("text/javascript; charset=utf-8"));
    assert!(script.body_text() == include_str!("../src/shown_once.js"));
    let page = setup.press_show().await.body_text();
    let once = between(&page, "<div data-shown-once>", "</div>").expect("the part");
    assert!(key_on(once).is_some() && says(once, MessageId::StoreCreatedRecoveryKey));
    let after = between(&page, "<p hidden data-after-shown-once>", "</p>").expect("the words");
    assert_eq!(after, words(MessageId::FirstRunKeyShownBefore));
    assert!(between(&page, "<code", ">").unwrap().contains("ltr"));
    assert!(page.contains("<p translate=\"no\"><code"));
}

/// T161: a page waits for the store on a thread of its own (break: the handler itself asks the holder, and a slow
/// step holds up every other page). The server and this test share one thread here.
#[tokio::test]
async fn a_slow_step_does_not_hold_up_other_pages() {
    let setup = Setup::new().await;
    let (begun, has_begun) = channel();
    let (go_on, wait) = channel::<()>();
    let holder = Arc::clone(&setup.holder);
    let slow = std::thread::spawn(move || {
        holder.show_key(|_| {
            begun.send(()).unwrap();
            let _ = wait.recv_timeout(Duration::from_secs(20));
        });
    });
    has_begun.recv().unwrap();
    let waiting = setup.ask("GET", "setup");
    let other = async {
        // After the other request has reached the holder.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let reply = setup.ask("GET", "page_check.js").await;
        go_on.send(()).unwrap();
        reply.status
    };
    let (waited, answered) = tokio::join!(waiting, other);
    assert_eq!(answered, 200);
    assert!(says(&waited.body_text(), MessageId::FirstRunKeyShownBefore));
    slow.join().unwrap();
}
