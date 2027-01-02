//! The print view of the technical log over a real store, log and server (spec 010 T058; FR-047, FR-048, FR-050,
//! SC-010). What is printed of it is tested beside its code, in `ui/log/print.rs`; that it holds no value, and that
//! there is none where no log is kept, with the files in `log_files.rs`; that it stands behind the guard, in
//! `log_page.rs`. Synthetic values only.
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::messages::MessageId;
use meep_storage::diagnostic::DIAGNOSTIC_FILE;
use meep_web::headers::SECURITY_HEADERS;
use support::log_pages::{FAILED, STALE, Served};
use support::store_pages::says;

/// The clock of the test stands at 14:05 UTC.
const TITLE: &str = "<title>Meep technical log 2027-01-01 140500Z</title>";

/// The print view at `address`, without the marks that isolate a value from the text around it (SEC-05 item 5).
async fn view(served: &Served, address: &str) -> String {
    let page = served.page(address).await;
    assert!(page.contains(TITLE), "{address}: no print view");
    page.replace(['\u{2068}', '\u{2069}'], "")
}

/// The numbers in the first column.
fn numbers(page: &str) -> Vec<u64> {
    page.split("<th scope=\"row\">")
        .skip(1)
        .map(|rest| rest.split('<').next().unwrap().parse().unwrap())
        .collect()
}

/// (Breaks: the entries of one page; the view begins where the page of its address does.)
#[tokio::test]
async fn the_print_view_holds_the_entries_of_the_filter_that_is_on() {
    let served = Served::new().await;
    served.add(STALE, 2);
    served.add(FAILED, 60);
    served.add(STALE, 1);
    let page = view(&served, "log-print?severity=error&code=backup&before=9").await;
    assert_eq!(numbers(&page), (3..=62).rev().collect::<Vec<u64>>());
    assert!(page.contains("Filter: Error, Everything in backup. Entries that match: 60 of 63."));
    assert_eq!(numbers(&view(&served, "log-print").await).len(), 63);
}

/// SC-010, on both sides of the limit. (Breaks: the oldest 2,000; 2,000 of 2,001 without a word about it.)
#[tokio::test]
async fn the_print_view_has_the_2000_newest_and_says_how_many_it_leaves_out() {
    let served = Served::new().await;
    served.add(FAILED, 2000);
    let whole = view(&served, "log-print").await;
    assert!(numbers(&whole) == (1..=2000).rev().collect::<Vec<u64>>());
    assert!(!whole.contains("Left out"));
    served.add(FAILED, 1);
    let limited = view(&served, "log-print").await;
    assert!(numbers(&limited) == (2..=2001).rev().collect::<Vec<u64>>());
    let (above, _) = limited.split_once("<table").unwrap();
    assert!(above.contains("This view shows the newest 2000 of 2001 entries. Left out: 1. "));
}

/// It is an ordinary page that the browser may not keep.
#[tokio::test]
async fn the_print_view_has_the_four_headers_and_its_script_is_served_as_one() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    for (address, media_type) in [
        ("log-print", "text/html; charset=utf-8"),
        ("print_button.js", "text/javascript; charset=utf-8"),
        ("log_print.css", "text/css; charset=utf-8"),
    ] {
        let reply = served.get(address).await;
        assert_eq!(reply.status, 200, "{address}");
        assert_eq!(reply.header("content-type"), Some(media_type));
        assert_eq!(reply.header("content-disposition"), None);
        for (header, value) in SECURITY_HEADERS {
            assert_eq!(reply.header(header.as_str()), Some(value), "{header}");
        }
    }
    let page = served.page("log-print").await;
    for sheet in ["log.css", "log_print.css"] {
        let link = format!("<link rel=\"stylesheet\" href=\"{sheet}\">");
        assert!(page.contains(&link), "{sheet}");
    }
    let script = served.page("print_button.js").await;
    assert!(script == include_str!("../src/print_button.js"));
}

/// The page with its sentence comes instead (data-model.md, "States"). (Break: a sheet without entries, which looks
/// like a log without entries.)
#[tokio::test]
async fn no_print_view_where_nothing_can_be_printed_or_the_filter_is_unknown() {
    async fn assert_page(served: &Served, address: &str, why: MessageId) {
        let page = served.page(address).await;
        assert!(says(&page, why), "{address}: {why:?}");
        assert!(page.contains("<title>Technical log</title>"), "{address}");
    }
    let served = Served::new().await;
    assert_page(&served, "log-print", MessageId::LogEmpty).await;
    served.add(FAILED, 1);
    let no_match = "log-print?severity=info";
    assert_page(&served, no_match, MessageId::LogNoneMatch).await;
    for query in ["code=zzqx", "name=zzqx", "code=backup&code=record"] {
        let address = format!("log-print?{query}");
        assert_page(&served, &address, MessageId::LogFilterUnknown).await;
        assert!(!served.page(&address).await.contains("zzqx"), "{query}");
    }

    let unreadable = Served::new().await;
    // A folder has the log's name, so the log can be neither read nor made.
    let log = unreadable.folder.path().join("store").join(DIAGNOSTIC_FILE);
    std::fs::create_dir(log).expect("no log yet");
    assert_page(&unreadable, "log-print", MessageId::LogUnreadable).await;
}

/// FR-050: looking at it is no event.
#[tokio::test]
async fn the_print_view_writes_no_history_entry_and_changes_no_byte_of_the_store() {
    let served = Served::new().await;
    served.add(FAILED, 3);
    let folder = served.folder.path().join("store");
    let state = || {
        let head = served.records.history_head().unwrap();
        let store = std::fs::read(folder.join("store.db")).unwrap();
        // A write waits here until it is folded into the store.
        let waiting = std::fs::read(folder.join("store.db-wal")).ok();
        (store, waiting, head, served.total())
    };
    let before = state();
    view(&served, "log-print").await;
    assert!(state() == before);
}

/// What keeps the address off the paper, repeats the header row and splits no row. That a browser does as it is told
/// is for the browser test (T054); this one finds a rule that was lost.
#[test]
fn the_style_sheet_has_the_rules_for_paper() {
    let squeezed = |sheet: &str| -> String { sheet.split_whitespace().collect() };
    let both = squeezed(include_str!("../static/log.css"));
    let (_, paper) = both.split_once("@page{").expect("the sheet");
    for rule in [
        "@top-center{content:\"\";}",
        "@bottom-center{content:counter(page);}",
    ] {
        assert!(paper.contains(rule), "{rule}");
    }
    let (_, print) = paper.split_once("@mediaprint{").expect("print rules");
    for rule in [
        "thead{display:table-header-group;}",
        "tr{break-inside:avoid;}",
    ] {
        assert!(print.contains(rule), "{rule}");
    }
    let view = squeezed(include_str!("../static/log_print.css"));
    for (rule, part) in [
        ("@page{size:landscape;}", "size:"),
        ("header,nav,.screen-only{display:none;}", "display:none"),
    ] {
        assert!(view.contains(rule), "{rule}");
        assert!(!both.contains(part), "the page with the table: {part}");
    }
}
