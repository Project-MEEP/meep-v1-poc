//! The CSV and the Markdown file of the technical log over a real store, log and server (spec 010 T052; FR-047,
//! FR-049, FR-050, SC-009, SC-010). What a line looks like is tested in `meep-core`, `log_export.rs`; that the page
//! and its files stand behind the guard, in `log_page.rs`. Synthetic values only.
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::alias::Alias;
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::Error;
use meep_core::log;
use meep_core::messages::MessageId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::diagnostic::DIAGNOSTIC_FILE;
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use meep_web::headers::SECURITY_HEADERS;
use std::io::Write;
use std::net::TcpStream;
use std::sync::Arc;
use support::Reply;
use support::log_pages::{FAILED, STALE, Served};
use support::store_pages::says;

const BOTH: [&str; 2] = ["log.csv", "log.md"];

/// The numbers of the entries in a file, in their order there.
fn numbers(file: &str) -> Vec<u64> {
    file.lines()
        .filter_map(|line| line.trim_start_matches("| ").split([',', ' ']).next())
        .filter_map(|first| first.parse().ok())
        .collect()
}

/// A page that says `why`, and no file.
fn assert_page(reply: &Reply, why: MessageId) {
    assert_eq!(reply.status, 200, "{why:?}");
    assert_eq!(
        reply.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(reply.header("content-disposition"), None);
    assert!(says(&reply.body_text(), why), "{why:?}");
}

/// SC-010. 50 entries stand on a page, and the print view will hold 2,000. (Breaks: the entries of one page; the
/// file begins where the page of its address does.)
#[tokio::test]
async fn each_file_holds_every_entry_of_the_filter_that_is_on_from_all_pages() {
    let served = Served::new().await;
    served.add(STALE, 2);
    served.add(FAILED, 2001);
    served.add(STALE, 1);
    for file in BOTH {
        let asked = format!("{file}?severity=error&code=backup&before=9");
        let filtered = served.page(&asked).await;
        let expected: Vec<u64> = (3..=2003).rev().collect();
        assert!(numbers(&filtered) == expected, "{file}");
        let all = served.page(file).await;
        assert_eq!(numbers(&all).len(), 2004, "{file}");
    }
}

/// The clock of the test stands at 14:05 UTC, 08:05 for the owner.
#[tokio::test]
async fn a_file_has_its_type_its_name_and_the_four_headers() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    for (file, media_type, name) in [
        (
            "log.csv?code=backup",
            "text/csv; charset=utf-8; header=present",
            "meep-log-20270101T140500Z.csv",
        ),
        (
            "log.md?code=backup",
            "text/markdown; charset=utf-8",
            "meep-log-20270101T140500Z.md",
        ),
    ] {
        let reply = served.get(file).await;
        assert_eq!(reply.status, 200, "{file}");
        assert_eq!(reply.header("content-type"), Some(media_type));
        let disposition = format!("attachment; filename=\"{name}\"");
        assert_eq!(
            reply.header("content-disposition"),
            Some(disposition.as_str())
        );
        for (header, value) in SECURITY_HEADERS {
            assert_eq!(reply.header(header.as_str()), Some(value), "{header}");
        }
        // With its length, a browser tells a file that was cut off from a whole one.
        let length = reply.body.len().to_string();
        assert_eq!(reply.header("content-length"), Some(length.as_str()));
    }
}

/// The first lines of the two files, as the owner gets them. Times are UTC.
#[tokio::test]
async fn the_files_begin_as_published() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    assert_eq!(
        served.page("log.csv").await,
        "number,time_utc,severity,code,area,record_alias,cause,detail_key,field,rule,\
         grapheme_count,byte_count,script,nfc_changed,count,place,from_boot_log\r\n\
         1,2027-01-01T14:05:00Z,error,E-BACKUP-FAILED,backup,,,,,,,,,,,,false\r\n"
    );
    let markdown = served.page("log.md?time=day").await;
    // The marks that isolate a value from the text around it (SEC-05 item 5).
    let markdown = markdown.replace(['\u{2068}', '\u{2069}'], "");
    let begins = "# Technical log\n\nMade on 2027-01-01 14:05:00 (UTC). Filter: Last 24 hours. \
                  Entries that match: 1 of 1.\n";
    assert!(markdown.starts_with(begins), "{markdown}");
    let row = "\n| 1 | 2027-01-01T14:05:00Z | error | E-BACKUP-FAILED | backup | | |\n";
    assert!(markdown.ends_with(row), "{markdown}");
}

/// Story 6, scenario 7. (Break: an empty file, which looks like a log without entries.)
#[tokio::test]
async fn a_file_asked_for_while_the_log_cannot_be_read_is_the_page_and_no_file() {
    let served = Served::new().await;
    // A folder has the log's name, so the log can be neither read nor made.
    let log = served.folder.path().join("store").join(DIAGNOSTIC_FILE);
    std::fs::create_dir(log).expect("no log yet");
    for file in BOTH {
        let reply = served.get(file).await;
        assert_page(&reply, MessageId::LogUnreadable);
        assert!(!reply.body_text().contains("log.csv"), "{file}");
    }
}

/// Story 6, scenario 8: a store without a log, as for damaged data that is shown for viewing only.
#[tokio::test]
async fn a_view_that_keeps_no_log_offers_no_file_and_gives_none_by_address() {
    let folder = tempfile::tempdir().unwrap();
    let now = parse_rfc3339("2027-01-01T14:05:00Z").unwrap();
    let clock = Arc::new(FixedClock::new(now));
    let key = DataKey::from_bytes([0x5A; 32]);
    let store = Store::create(folder.path(), &key.db_key().unwrap(), clock.as_ref()).unwrap();
    let wrap = key.record_wrap_subkey().unwrap();
    let records = Records::new(store, wrap, clock.clone(), Access::ReadWrite).unwrap();
    let served = Served::over(folder, Arc::new(records), clock).await;
    for address in ["log", "log.csv", "log.md", "log-print"] {
        let reply = served.get(address).await;
        assert_page(&reply, MessageId::LogNotKept);
        let page = reply.body_text();
        assert!(!page.contains("log.csv") && !page.contains("log.md"));
        assert!(!page.contains("log-print"), "{address}");
    }
}

/// The owner would take all entries for the ones they asked for. (Break: a file without the filter.)
#[tokio::test]
async fn an_unknown_filter_gives_no_file() {
    let served = Served::new().await;
    served.add(FAILED, 1);
    for file in BOTH {
        for query in ["code=zzqx", "name=zzqx", "code=backup&code=record"] {
            let reply = served.get(&format!("{file}?{query}")).await;
            assert_page(&reply, MessageId::LogFilterUnknown);
            assert!(!reply.body_text().contains("zzqx"), "{file}, {query}");
        }
    }
}

/// SC-009. A record holds the value, and a refused save had it too. The log names a record by its alias. That the
/// log names the alias of this very record comes with U8d, and this test with it. (Control: the same search finds
/// the value in the record.)
#[tokio::test]
async fn a_planted_value_is_in_no_file() {
    const VALUE: &str = "Zanzibarrow";
    const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
    fn holds_it(bytes: &[u8]) -> bool {
        let wide: Vec<u8> = VALUE.encode_utf16().flat_map(u16::to_le_bytes).collect();
        [VALUE.as_bytes(), &wide]
            .iter()
            .any(|needle| bytes.windows(needle.len()).any(|part| part == *needle))
    }
    let served = Served::new().await;
    let records = &served.records;
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    let save = |address| records.save(address, VALUE.into(), Provenance::Entered, Vec::new());
    let saved = save(NOTES).unwrap();
    assert!(holds_it(&records.read(saved.id).unwrap().content));
    save("Alpha.Meep.Personal.Notes.Unregistered").unwrap_err();
    let alias = Alias::new();
    log::write(
        |entry| records.diagnostics().append(entry),
        &Error::Stale,
        None,
        Some(alias.clone()),
        None,
        None,
    );
    for file in BOTH {
        let reply = served.get(file).await;
        assert!(!holds_it(&reply.body), "{file}");
        let text = reply.body_text();
        assert!(text.contains(alias.as_str()), "{file}: {text}");
        assert_eq!(numbers(&text), [2, 1], "{file}: {text}");
    }
    // The print view leaves Meep as they do (T058).
    let view = served.get("log-print").await;
    assert!(!holds_it(&view.body));
    assert!(view.body_text().contains(&format!("<td>{alias}</td>")));
}

/// FR-050: taking a file along is no event.
#[tokio::test]
async fn a_file_writes_no_history_entry_and_changes_no_byte_of_the_store() {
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
    for file in BOTH {
        served.page(file).await;
        assert!(state() == before, "{file}");
    }
}

/// A browser that goes away in the middle gives the one place for a file back. (Break: the place is kept, and the
/// next file never comes.)
#[tokio::test]
async fn a_client_that_goes_away_leaves_room_for_the_next_file() {
    let served = Served::new().await;
    served.add(FAILED, 500);
    for _ in 0..3 {
        let mut gone = TcpStream::connect(served.meep.address).unwrap();
        gone.write_all(&served.ask("log.csv").raw()).unwrap();
    }
    assert_eq!(numbers(&served.page("log.csv").await).len(), 500);
}
