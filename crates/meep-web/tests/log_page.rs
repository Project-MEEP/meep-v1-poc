//! The page of the technical log over a real store, log and server (spec 010 T049; FR-040, FR-045, FR-046,
//! FR-050, FOUND-11). What the page says for each state of a log is tested beside its code, in `ui/log.rs`.
//! Synthetic values only.
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_core::log::{self, DiagnosticCode, LogQuery};
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::records::Records;
use meep_storage::startup::{self, Recovery, Started};
use meep_web::session::FORM_TOKEN_FIELD;
use meep_web::ui;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use support::{
    Ask, Meep, Reply, assert_refused, launch_pages, with_cookies, with_lines, with_target,
};

const FAILED: &str = "E-BACKUP-FAILED";
const STALE: &str = "E-RECORD-STALE";

/// Keys of a store that is made once and never opened again.
struct NoKeys;

impl KeyStore for NoKeys {
    fn get(&self, _: &StoreId) -> Result<Option<KeychainKey>, Error> {
        Ok(None)
    }
    fn set(&self, _: &StoreId, _: &KeychainKey) -> Result<(), Error> {
        Ok(())
    }
    fn delete(&self, _: &StoreId) -> Result<(), Error> {
        Ok(())
    }
}

/// A new store whose clock stands at 14:05 UTC in a zone six hours behind it.
fn records(folder: &Path) -> (Arc<Records>, Arc<FixedClock>) {
    let now = parse_rfc3339("2027-01-01T14:05:00Z").unwrap();
    let clock = Arc::new(FixedClock::with_zone(now, |_| {
        parse_rfc3339("2027-01-01T00:00:00-06:00").unwrap().offset()
    }));
    let started = startup::start(
        &folder.join("store"),
        &NoKeys,
        Recovery::NotGiven,
        clock.as_ref(),
    );
    let Ok(Started::Created { mut setup }) = started else {
        panic!("a new store");
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    let records = open.into_records(clock.clone()).unwrap();
    (Arc::new(records), clock)
}

/// A Meep that serves the page, with what the test needs to write to its log.
struct Served {
    _folder: tempfile::TempDir,
    records: Arc<Records>,
    meep: Meep,
}

impl Served {
    async fn new() -> Served {
        let folder = tempfile::tempdir().unwrap();
        let (records, clock) = records(folder.path());
        let pages = ui::log::pages(Arc::clone(&records), clock);
        let meep = launch_pages(&mut HashSet::new(), pages).await;
        Served {
            _folder: folder,
            records,
            meep,
        }
    }

    fn add(&self, code: &str, times: usize) {
        let code = DiagnosticCode::find(code).expect("a registered code");
        for _ in 0..times {
            log::write_code(|entry| self.records.diagnostics().append(entry), code);
        }
    }

    fn total(&self) -> u64 {
        let all = self.records.diagnostics().page(&LogQuery::default());
        all.expect("the log reads").total
    }

    fn ask(&self, page: &str) -> Ask {
        with_target(self.meep.ask("GET"), self.meep.target(page))
    }

    async fn get(&self, page: &str) -> Reply {
        self.meep.send(&self.ask(page)).await
    }

    async fn page(&self, page: &str) -> String {
        let reply = self.get(page).await;
        assert_eq!(reply.status, 200, "{page}");
        reply.body_text()
    }
}

/// The numbers in the first column, as shown.
fn numbers(page: &str) -> Vec<u64> {
    page.split("<th scope=\"row\">")
        .skip(1)
        .map(|rest| rest.split('<').next().unwrap().parse().unwrap())
        .collect()
}

/// The address behind the link with this text, as a browser reads it, without its jump mark.
fn link(page: &str, text: &str) -> Option<String> {
    let before = page.split(&format!(">{text}</a>")).next()?;
    if before.len() == page.len() {
        return None;
    }
    let (_, address) = before.rsplit_once("href=\"")?;
    let address = address.trim_end_matches('"').replace("&#38;", "&");
    Some(address.trim_end_matches("#entries").to_string())
}

#[tokio::test]
async fn the_page_shows_an_entry_in_local_time_with_its_severity_in_words() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    let reply = served.get("log").await;
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    let page = reply.body_text();
    assert_eq!(numbers(&page), [1]);
    for cell in [
        "<td>1 January 2027, 08:05</td>",
        "<td><span aria-hidden=\"true\">▲</span> Error</td>",
        "<td>E-BACKUP-FAILED</td>",
        "<td>backup</td>",
    ] {
        assert!(page.contains(cell), "{cell}: {page}");
    }
}

/// FR-045: 50 entries, and "Older entries" goes on from the last one shown. (Break: pages by position.)
#[tokio::test]
async fn an_entry_that_arrives_between_two_pages_is_not_shown_twice_and_hides_none() {
    let served = Served::new().await;
    served.add(STALE, 70);
    let first = served.page("log").await;
    assert_eq!(numbers(&first), (21..=70).rev().collect::<Vec<u64>>());
    assert_eq!(link(&first, "Newest entries"), None);
    served.add(FAILED, 1);
    let older = link(&first, "Older entries").expect("a link to older entries");
    assert_eq!(older, "log?before=21");
    let second = served.page(&older).await;
    assert_eq!(numbers(&second), (1..=20).rev().collect::<Vec<u64>>());
    assert_eq!(link(&second, "Older entries"), None);
    let newest = link(&second, "Newest entries").expect("a way back");
    assert_eq!(numbers(&served.page(&newest).await)[0], 71);
}

/// The links carry the filter that is on, and the form shows it.
#[tokio::test]
async fn a_filter_goes_along_to_older_entries_and_stands_in_the_form() {
    let served = Served::new().await;
    for _ in 0..60 {
        served.add(STALE, 1);
        served.add(FAILED, 1);
    }
    let asked = "log?severity=error&code=backup&time=day";
    let page = served.page(asked).await;
    assert_eq!(
        numbers(&page),
        (21..=120).rev().step_by(2).collect::<Vec<u64>>()
    );
    for option in ["error", "backup", "day"] {
        let chosen = format!("<option value=\"{option}\" selected>");
        assert!(page.contains(&chosen), "{chosen}");
    }
    assert_eq!(page.matches(" selected").count(), 3);
    let older = link(&page, "Older entries").unwrap();
    assert_eq!(older, format!("{asked}&before=22"));
    assert_eq!(numbers(&served.page(&older).await).len(), 10);
    assert_eq!(link(&page, "Show all entries").as_deref(), Some("log"));
}

/// An old address can begin before the oldest entry that is left. It shows the oldest entries, and leads back.
#[tokio::test]
async fn a_page_past_the_oldest_entry_shows_the_oldest_entries() {
    let served = Served::new().await;
    served.add(STALE, 70);
    let page = served.page("log?before=1").await;
    assert_eq!(numbers(&page), (1..=50).rev().collect::<Vec<u64>>());
    assert_eq!(link(&page, "Older entries"), None);
    assert_eq!(link(&page, "Newest entries").as_deref(), Some("log"));
}

/// Markup, a name and an alias in an address come back in no form. (Break: the query shown in the sentence.)
#[tokio::test]
async fn an_unknown_filter_shows_all_entries_says_so_and_is_not_repeated() {
    let served = Served::new().await;
    served.add(FAILED, 2);
    for query in [
        "code=%3Cscript%3Ealert(1)%3C/script%3E",
        "code=%22%3E%3Cb%3Ezzqx%3C/b%3E",
        "name=zzqx",
        "record=K7XB-9PMD",
    ] {
        let page = served.page(&format!("log?{query}")).await;
        assert_eq!(numbers(&page), [2, 1], "{query}");
        assert!(page.contains("Meep does not know this filter, so it shows all entries."));
        for never in ["script>alert", "60;script", "alert(", "zzqx", "K7XB", "<b>"] {
            assert!(!page.contains(never), "{query} gave {never}");
        }
        // The page's own script alone.
        assert_eq!(page.matches("<script").count(), 1, "{query}");
    }
    assert_eq!(served.total(), 2, "a filter is not logged");
}

/// Reading is no event (FR-050), and no filter value is logged (FR-046).
#[tokio::test]
async fn a_filtered_request_adds_no_entry() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    for query in ["log", "log?severity=warning", "log?code=backup&before=1"] {
        served.page(query).await;
        assert_eq!(served.total(), 1, "{query}");
    }
}

/// The form asks with GET, and holds neither the form token, which would get into the address and the
/// browser's history (FOUND-11), nor a field for typed text. (Break: a hidden field with the token.)
#[tokio::test]
async fn the_form_is_a_get_form_without_the_form_token_and_without_a_typed_field() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    let page = served.page("log").await;
    let (before, filter) = page.split_once("<form method=\"get\"").unwrap();
    let (filter, after) = filter.split_once("</form>").unwrap();
    // The one other form is "Close Meep", a POST, which needs the token.
    assert_eq!(before.matches("<form method=\"post\"").count(), 1);
    assert_eq!(before.matches("<form").count(), 1);
    assert!(!after.contains("<form") && !after.contains("<input"));
    let token = served.meep.browser.form_token.as_str();
    assert_eq!(page.matches(token).count(), 1);
    for never in [
        "<input",
        "<textarea",
        "contenteditable",
        "<script",
        FORM_TOKEN_FIELD,
        token,
    ] {
        assert!(!filter.contains(never), "{never}");
    }
}

/// The page stands behind the guard, like every page.
#[tokio::test]
async fn no_page_without_the_cookie_or_for_another_site() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    for page in ["log", "log?severity=error", "log.css"] {
        let ask = served.ask(page);
        assert_eq!(served.meep.send(&ask).await.status, 200, "{page}");
        let no_cookie = with_cookies(ask.clone(), Vec::new());
        assert_refused(&served.meep, &no_cookie, "no cookie").await;
        let other_site = with_lines(ask, &["Sec-Fetch-Site: cross-site"]);
        assert_refused(&served.meep, &other_site, "another site").await;
    }
}

/// The content policy lets no style stand in the page itself, so the style sheet must arrive as one.
#[tokio::test]
async fn the_style_sheet_is_served_as_one() {
    let served = Served::new().await;
    let page = served.page("log").await;
    assert!(page.contains("<link rel=\"stylesheet\" href=\"log.css\">"));
    assert!(!page.contains("style="));
    let reply = served.get("log.css").await;
    assert_eq!(
        reply.header("content-type"),
        Some("text/css; charset=utf-8")
    );
}
