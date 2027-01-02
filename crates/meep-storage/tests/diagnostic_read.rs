//! The Diagnostic log as its page asks for it: newest first, 50 entries at a time, counted over the whole log
//! (spec 010 T047; FR-045, FR-046, FR-050). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
use meep_core::log::{self, DiagnosticCode, LogQuery};
use meep_storage::diagnostic::{
    DIAGNOSTIC_FILE, DiagnosticLog, LogPage, NoPage, PAGE_ENTRIES, SizeCap,
};
use meep_storage::keys::DataKey;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

const DATA_KEY: [u8; 32] = [0x5A; 32];
const FAILED: &str = "E-BACKUP-FAILED";
const STALE: &str = "E-RECORD-STALE";

fn open_with(dir: &Path, cap: SizeCap, clock: Arc<FixedClock>) -> DiagnosticLog {
    let key = DataKey::from_bytes(DATA_KEY).diagnostic_key().unwrap();
    DiagnosticLog::open(dir, key, cap, clock)
}

fn open(dir: &Path) -> DiagnosticLog {
    open_with(dir, SizeCap::default(), Arc::new(support::clock()))
}

fn add(log: &DiagnosticLog, code: &str) {
    let code = DiagnosticCode::find(code).expect("a registered code");
    log::write_code(|entry| log.append(entry), code);
}

/// The page that an address with this query shows.
fn page(log: &DiagnosticLog, query: &str) -> LogPage {
    let query = LogQuery::read(query).expect("a known filter");
    log.page(&query).expect("the log reads")
}

fn numbers(page: &LogPage) -> Vec<u64> {
    page.rows.iter().map(|row| row.number).collect()
}

fn counts(page: &LogPage) -> (u64, u64, u64) {
    (page.matching, page.total, page.left_out)
}

/// Another program's connection to the log, with the right key.
fn raw_connection(dir: &Path) -> rusqlite::Connection {
    use hkdf::Hkdf;
    let mut key: [u8; 32] = rand::random();
    Hkdf::<sha2::Sha256>::new(None, &DATA_KEY)
        .expand(b"meep/diagnostic-log/v1", &mut key)
        .unwrap();
    let conn = rusqlite::Connection::open(dir.join(DIAGNOSTIC_FILE)).unwrap();
    let hex = data_encoding::HEXLOWER.encode(&key);
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{hex}'\"; PRAGMA cipher_compatibility = 4;"
    ))
    .unwrap();
    conn
}

/// Times do not decide, because a clock can be set back. (Break: ordered by time.)
#[test]
fn newest_entry_comes_first_by_number_when_the_clock_went_back() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(support::clock());
    let log = open_with(dir.path(), SizeCap::default(), clock.clone());
    add(&log, FAILED);
    let earlier = parse_rfc3339("2026-01-01T00:00:00Z").unwrap();
    assert!(earlier < clock.now());
    clock.set(earlier);
    add(&log, STALE);

    let page = page(&log, "");
    assert_eq!(numbers(&page), [2, 1]);
    assert_eq!(page.rows[0].code.as_str(), STALE);
    assert_eq!(page.rows[0].at, earlier);
    assert_eq!(counts(&page), (2, 2, 0));
    assert!(!page.has_older);
}

/// 120 entries in pages of 50. Each page goes on from the last entry shown, so an entry that arrives
/// meanwhile is neither shown twice nor hides another (FR-045). (Break: pages by position.)
#[test]
fn an_entry_that_arrives_between_two_pages_is_not_shown_twice_and_hides_none() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for _ in 0..120 {
        add(&log, STALE);
    }
    let first = page(&log, "");
    assert_eq!(first.rows.len(), PAGE_ENTRIES);
    assert!(first.has_older);
    add(&log, FAILED);
    let second = page(&log, "before=71");
    add(&log, FAILED);
    let third = page(&log, "before=21");
    let shown: Vec<u64> = [&first, &second, &third]
        .into_iter()
        .flat_map(numbers)
        .collect();
    assert_eq!(shown, (1..=120).rev().collect::<Vec<u64>>());
    assert!(second.has_older && !third.has_older);
    // The counts are of the whole log, not of what is left from here on.
    assert_eq!(counts(&third), (122, 122, 0));
}

/// Exactly one page full leaves nothing older. (Break: `has_older` from the page's length.)
#[test]
fn a_page_that_is_just_full_offers_no_older_entries() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for _ in 0..PAGE_ENTRIES {
        add(&log, STALE);
    }
    let full = page(&log, "");
    assert_eq!(full.rows.len(), PAGE_ENTRIES);
    assert!(!full.has_older);
}

/// An old address can begin before the oldest entry that is left. The oldest page there is stands in its place, with
/// the filter of the address. (Break: a page with a count and no entry.)
#[test]
fn a_page_past_the_oldest_entry_is_the_oldest_page_that_there_is() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for number in 1..=120 {
        add(&log, if number <= 110 { STALE } else { FAILED });
    }
    let oldest = page(&log, "before=1");
    assert_eq!(numbers(&oldest), (1..=50).rev().collect::<Vec<u64>>());
    assert_eq!(counts(&oldest), (120, 120, 0));
    assert!(!oldest.has_older);
    let filtered = page(&log, "code=backup&before=111");
    assert_eq!(numbers(&filtered), (111..=120).rev().collect::<Vec<u64>>());
    // One entry that is old enough is a page.
    assert_eq!(numbers(&page(&log, "before=2")), [1]);
    assert_eq!(numbers(&page(&log, "severity=info&before=1")), [0u64; 0]);
}

/// A file has every entry of the filter, from all pages, and the counts of a page (spec 010 FR-047, SC-010). (Break:
/// the entries of one page.)
#[test]
fn a_list_holds_every_entry_of_the_filter_and_counts_as_a_page_does() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for number in 1..=180 {
        add(&log, if number % 3 == 0 { FAILED } else { STALE });
    }
    for (query, every) in [("", 1_u64), ("code=backup", 3)] {
        let filter = LogQuery::read(query).unwrap().filter;
        let list = log.list(&filter, |rows: &mut Vec<u64>, row| rows.push(row.number));
        let list = list.expect("the log reads");
        let expected: Vec<u64> = (1..=180).rev().filter(|n| n % every == 0).collect();
        assert_eq!(list.rows, expected, "{query}");
        let page = page(&log, query);
        assert_eq!((list.matching, list.total, list.left_out), counts(&page));
    }
    let none = LogQuery::read("severity=info").unwrap().filter;
    let list = log.list(&none, |rows: &mut Vec<u64>, row| rows.push(row.number));
    let list = list.expect("the log reads");
    assert_eq!((list.rows.len(), list.matching, list.total), (0, 0, 180));
}

/// The counts and the pages follow the filter. What the log holds is told whatever the filter is, because
/// the filter's own list is made of it.
#[test]
fn a_filter_counts_and_lists_its_entries_from_the_whole_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for number in 1..=180 {
        add(&log, if number % 3 == 0 { FAILED } else { STALE });
    }
    let first = page(&log, "code=backup");
    assert_eq!(counts(&first), (60, 180, 0));
    assert_eq!(first.rows.len(), PAGE_ENTRIES);
    assert_eq!(first.rows[49].number, 33);
    assert!(first.has_older);
    let rest = page(&log, "code=backup&before=33");
    assert_eq!(numbers(&rest), [30, 27, 24, 21, 18, 15, 12, 9, 6, 3]);
    assert!(!rest.has_older);
    let none = page(&log, "severity=info");
    assert_eq!(counts(&none), (0, 180, 0));
    for page in [first, rest, none] {
        let codes: Vec<&str> = page.codes.iter().map(|code| code.as_str()).collect();
        assert_eq!(codes, [FAILED, STALE]);
    }
}

#[test]
fn an_entry_keeps_its_number_when_the_oldest_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let log = open_with(dir.path(), SizeCap::new(0), Arc::new(support::clock()));
    const WRITTEN: u64 = 6000;
    for _ in 0..WRITTEN {
        add(&log, STALE);
    }
    let newest = page(&log, "");
    assert!(newest.total < WRITTEN, "nothing was dropped");
    assert_eq!(newest.rows[0].number, WRITTEN);
    let oldest = WRITTEN - newest.total + 1;
    let last = page(&log, &format!("before={}", oldest + 1));
    assert_eq!(numbers(&last), [oldest]);
}

/// A newer Meep's entry, and ones that were changed outside Meep: counted, and they hide no other. None
/// counts among the entries. (Break: a time that does not read shown as now, or the whole read failed.)
#[test]
fn a_row_that_does_not_read_is_counted_as_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for _ in 0..7 {
        add(&log, STALE);
    }
    drop(log);
    let raw = raw_connection(dir.path());
    for change in [
        "UPDATE diagnostic_log SET at = 'yesterday' WHERE seq = 2",
        "UPDATE diagnostic_log SET code = 'E-FROM-LATER' WHERE seq = 3",
        "UPDATE diagnostic_log SET cause = CAST(x'FFFE' AS TEXT) WHERE seq = 4",
        "UPDATE diagnostic_log SET seq = -5 WHERE seq = 5",
    ] {
        assert_eq!(raw.execute(change, []).unwrap(), 1, "{change}");
    }
    drop(raw);
    let page = page(&open(dir.path()), "");
    assert_eq!(numbers(&page), [7, 6, 1]);
    assert_eq!(counts(&page), (3, 3, 4));
}

/// Why there is no list of the whole log.
fn no_list(log: &DiagnosticLog) -> NoPage {
    let everything = LogQuery::default().filter;
    log.list(&everything, |rows: &mut u64, _| *rows += 1)
        .unwrap_err()
}

/// (Break: each of the three answered as the next one.)
#[test]
fn a_log_not_kept_one_of_a_newer_meep_and_one_that_cannot_be_read_now_are_three_answers() {
    let any = LogQuery::default();
    let not_kept = DiagnosticLog::not_kept();
    assert_eq!(not_kept.page(&any).unwrap_err(), NoPage::NotKept);
    assert_eq!(no_list(&not_kept), NoPage::NotKept);

    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    add(&log, STALE);
    drop(log);
    raw_connection(dir.path())
        .execute_batch("PRAGMA user_version = 3;")
        .unwrap();
    let file = dir.path().join(DIAGNOSTIC_FILE);
    let before = std::fs::read(&file).unwrap();
    let newer = open(dir.path());
    assert_eq!(newer.page(&any).unwrap_err(), NoPage::MadeByNewerMeep);
    assert_eq!(no_list(&newer), NoPage::MadeByNewerMeep);
    drop(newer);
    assert!(
        std::fs::read(&file).unwrap() == before,
        "a newer Meep's log stays"
    );

    // A folder has the log's name: it is no log, and nothing replaces it.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(DIAGNOSTIC_FILE)).unwrap();
    let log = open(dir.path());
    assert_eq!(log.page(&any).unwrap_err(), NoPage::NotNow);
    assert_eq!(no_list(&log), NoPage::NotNow);
}

/// Story 6, scenario 7: a log that could take no entry is no empty log. (Break: the gap is not looked at.)
#[test]
fn a_log_whose_first_entry_could_not_be_written_is_not_called_empty() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(support::clock());
    let log = open_with(dir.path(), SizeCap::default(), clock.clone());
    // A new log is finished under this name first. A folder there cannot be replaced, so no log is made.
    let in_the_way = dir.path().join("diagnostic.db.new");
    std::fs::create_dir(&in_the_way).unwrap();
    add(&log, STALE);
    assert!(!dir.path().join(DIAGNOSTIC_FILE).exists());
    let any = LogQuery::default();
    assert_eq!(log.page(&any).unwrap_err(), NoPage::NotNow);

    std::fs::remove_dir(&in_the_way).unwrap();
    clock.set(clock.now() + time::Duration::seconds(2));
    add(&log, STALE);
    let page = page(&log, "");
    let codes: Vec<&str> = page.rows.iter().map(|row| row.code.as_str()).collect();
    assert_eq!(codes, [STALE, "E-LOG-ENTRIES-LOST"]);
}

/// Reading is no event: nothing is added, and where there is no log, none is made.
#[test]
fn reading_a_sound_log_adds_no_entry() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    assert_eq!(counts(&page(&log, "")), (0, 0, 0));
    assert!(!dir.path().join(DIAGNOSTIC_FILE).exists());
    add(&log, STALE);
    for query in ["", "severity=error&code=backup", "before=1"] {
        assert_eq!(page(&log, query).total, 1, "{query}");
    }
    drop(log);
    assert_eq!(numbers(&page(&open(dir.path()), "")), [1]);
}

/// How long one entry takes.
fn time_to_add(log: &DiagnosticLog) -> Duration {
    let started = Instant::now();
    add(log, STALE);
    started.elapsed()
}

/// A measurement, no check: how many entries a full log holds (58,000 short ones by the estimate), how long a page
/// of it takes, and how long an entry takes that is written meanwhile. The result goes into spec 010,
/// data-model.md, "A row".
#[test]
#[ignore = "a measurement (spec 010 T047): run with --release, --ignored and --nocapture"]
fn measure_a_page_of_a_full_log_and_an_entry_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    let mut total = 0;
    // The log is full when 1,000 more entries do not make it longer.
    loop {
        for _ in 0..1000 {
            add(&log, STALE);
        }
        let now = page(&log, "").total;
        if now < total + 1000 {
            break;
        }
        total = now;
    }
    let query = "severity=error&code=record&time=week&before=1";
    let started = Instant::now();
    let full = page(&log, query);
    println!("{} entries, {:?} for a page", full.total, started.elapsed());

    let alone = (0..200).map(|_| time_to_add(&log)).max().unwrap();
    println!("slowest of 200 entries with no page: {alone:?}");
    let (beside, page_time) = std::thread::scope(|threads| {
        let reader = threads.spawn(|| {
            let started = Instant::now();
            page(&log, query);
            started.elapsed()
        });
        let mut times = Vec::new();
        while !reader.is_finished() {
            times.push(time_to_add(&log));
        }
        (times, reader.join().unwrap())
    });
    let slowest = beside.iter().max();
    println!(
        "slowest of {} entries beside a page: {slowest:?}; that page took {page_time:?}",
        beside.len()
    );
}
