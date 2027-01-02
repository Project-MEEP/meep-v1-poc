//! What the file's behaviour does not show from outside: the settings of the connection, the length
//! of the pause, and damage met by a step other than the check at the start. Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::keys::DataKey;
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::OpenStep;

fn at(text: &str) -> OffsetDateTime {
    parse_rfc3339(text).unwrap()
}

fn log_file(dir: &Path) -> LogFile {
    LogFile {
        dir: dir.to_path_buf(),
        key: DataKey::from_bytes([0x5A; 32]).diagnostic_key().unwrap(),
        cap: SizeCap::default(),
        clock: Arc::new(FixedClock::new(at("2026-11-29T16:00:00Z"))),
        conn: None,
        gap: false,
        pause: None,
        renewals: 0,
    }
}

fn row() -> NewRow {
    NewRow {
        at: "2026-11-29T16:00:00Z".to_owned(),
        entry: log::write_code(
            |entry| entry.to_stored(),
            DiagnosticCode::WAL_REMINDER_SKIPPED,
        ),
    }
}

fn codes(reading: &Reading) -> Vec<&'static str> {
    let entries = reading.entries.iter();
    entries.map(|l| l.entry.event().code()).collect()
}

/// A dropped row's bytes are overwritten, no lock is waited for, and only the boot log's lines, whose
/// file is removed next, wait for the disk (sqlite.org/pragma.html: 1 is NORMAL, 2 is FULL).
#[test]
fn the_connection_has_the_settings_the_log_relies_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = log_file(dir.path());
    let mut settings_after = |from| {
        file.write(&[row()], from, false).ok().unwrap();
        let conn = file.connection().ok().unwrap();
        let number = |r: &Row<'_>| r.get::<_, i64>(0);
        [
            sql::query_row(conn, "PRAGMA secure_delete", [], number).unwrap(),
            sql::query_row(conn, "PRAGMA busy_timeout", [], number).unwrap(),
            sql::query_row(conn, "PRAGMA synchronous", [], number).unwrap(),
        ]
    };
    assert_eq!(settings_after(Boot::No), [1, 0, 1]);
    assert_eq!(settings_after(Boot::Moving), [1, 0, 2]);
    assert_eq!(settings_after(Boot::No), [1, 0, 1]);
}

#[test]
fn the_pause_doubles_up_to_a_minute_and_a_clock_set_back_ends_it() {
    let start = at("2026-11-29T16:00:00Z");
    let mut pause = Pause::after(None, start);
    let mut lengths = vec![pause.length.whole_seconds()];
    for _ in 0..7 {
        pause = Pause::after(Some(pause), start);
        lengths.push(pause.length.whole_seconds());
    }
    assert_eq!(lengths, [1, 2, 4, 8, 16, 32, 60, 60]);
    assert!(!pause.is_over(start));
    assert!(!pause.is_over(start + Duration::seconds(59)));
    assert!(pause.is_over(start + Duration::seconds(60)));
    assert!(pause.is_over(start - Duration::seconds(1)));
}

/// A log with one damaged page of rows, neither the oldest nor the newest, opened by nobody yet. A
/// read of every row meets it; an entry, which goes to the last page, does not.
fn damaged(dir: &Path) -> LogFile {
    const PAGE: usize = 5 * 4096;
    let mut file = log_file(dir);
    let rows: Vec<NewRow> = (0..400).map(|_| row()).collect();
    file.write(&rows, Boot::No, false).ok().unwrap();
    drop(file);
    let path = dir.join(DIAGNOSTIC_FILE);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[PAGE + 100..PAGE + 200].fill(0xEE);
    std::fs::write(path, bytes).unwrap();
    log_file(dir)
}

/// Seen, not only read in its source: SQLCipher hands SQLite an empty page for one that does not
/// decrypt, and SQLite calls that corrupt (11), not a generic error (1) or no database (26).
#[test]
fn a_damaged_page_is_reported_as_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = damaged(dir.path());
    let conn = file.connection().ok().unwrap();
    let failed = sql::query_rows(conn, SELECT, WHOLE_LOG, stored_row).unwrap_err();
    let cause = crate::log_store::store_failed(&failed).cause();
    assert_eq!(cause, Cause::Sqlite(11));
}

/// Only a code that means damage costs the owner the log. SQLite puts more detail in the higher
/// bits of a code (sqlite.org/rescode.html): 267 is one kind of 11.
#[test]
fn only_the_codes_of_damage_make_a_log_unreadable() {
    let at = |code| Cause::SqliteAt {
        code,
        step: OpenStep::FirstRead,
    };
    for code in [11, 267, 26] {
        assert!(unusable_cause(Cause::Sqlite(code)) == Unusable::Unreadable);
        assert!(unusable_cause(at(code)) == Unusable::Unreadable);
    }
    // A generic error, busy, no memory, read-only, disk error, full, cannot open.
    for code in [1, 5, 7, 8, 10, 13, 14] {
        assert!(
            unusable_cause(Cause::Sqlite(code)) == Unusable::Now,
            "{code}"
        );
        assert!(unusable_cause(at(code)) == Unusable::Now, "{code}");
    }
    assert!(unusable_cause(Cause::None) == Unusable::Now);
}

/// Damage that comes after the check at the start is met by whatever reads the page.
#[test]
fn a_read_that_meets_damage_replaces_the_log_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = damaged(dir.path());
    let reading = file.repaired(LogFile::read).ok().unwrap();
    assert_eq!(codes(&reading), ["E-LOG-ENTRIES-LOST"]);
}

/// The next part of a page, as `DiagnosticLog::page` asks for it.
fn read_on<K: Keep>(file: &mut LogFile, scan: &mut Scan<K>) -> bool {
    file.repaired(|file| file.read_on(scan)).ok().unwrap()
}

fn first_page(file: &LogFile) -> Scan<PageRows> {
    file.begin(Filter::default(), PageRows::before(None))
}

type EveryNumber = EveryRow<Vec<u64>, fn(&mut Vec<u64>, &LogRow)>;

/// A pass for the numbers of every entry, as `DiagnosticLog::list` begins one.
fn every_number(file: &LogFile) -> Scan<EveryNumber> {
    let add: fn(&mut Vec<u64>, &LogRow) = |numbers, row| numbers.push(row.number);
    file.begin(Filter::default(), EveryRow::with(add))
}

fn add_rows(file: &mut LogFile, count: i64) {
    let rows: Vec<NewRow> = (0..count).map(|_| row()).collect();
    file.write(&rows, Boot::No, false).ok().unwrap();
}

/// Others use the log between two parts. An entry they add is not on the page, and no row counts twice or not at
/// all. (Breaks: the last row of a part is read again; the next part is skipped over by one.)
#[test]
fn an_entry_written_between_two_parts_of_a_page_changes_nothing_on_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = log_file(dir.path());
    add_rows(&mut file, PART_ROWS + 2);
    let mut scan = first_page(&file);
    assert!(read_on(&mut file, &mut scan), "two rows are left");
    assert_eq!(scan.counts.total, 500);
    add_rows(&mut file, 1);
    assert!(!read_on(&mut file, &mut scan));
    let page = scan.into_page();
    assert_eq!((page.matching, page.total, page.left_out), (502, 502, 0));
    let numbers: Vec<u64> = page.rows.iter().map(|row| row.number).collect();
    assert_eq!(numbers, (453..=502).rev().collect::<Vec<u64>>());
}

/// The numbers of a new log begin again at 1, so what was read of the old one is given up. (Break: the page goes on
/// in the new log, and counts both.)
#[test]
fn a_log_replaced_between_two_parts_of_a_page_is_read_from_its_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = log_file(dir.path());
    add_rows(&mut file, PART_ROWS + 2);
    let mut scan = first_page(&file);
    assert!(read_on(&mut file, &mut scan));
    file.renew().ok().unwrap();
    assert!(!read_on(&mut file, &mut scan));
    let page = scan.into_page();
    assert_eq!((page.matching, page.total), (1, 1));
    assert_eq!(page.rows[0].code, DiagnosticCode::LOG_ENTRIES_LOST);
}

/// The same for the log page: it shows the new log, whose one entry says that entries are missing. What was
/// counted before the damage was met is gone, and a second look adds nothing (spec 010 FR-050).
#[test]
fn a_page_that_meets_damage_is_of_the_new_log() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = damaged(dir.path());
    for _ in 0..2 {
        let mut scan = first_page(&file);
        while read_on(&mut file, &mut scan) {}
        let page = scan.into_page();
        assert_eq!((page.matching, page.total, page.left_out), (1, 1, 0));
        assert_eq!(page.rows[0].code, DiagnosticCode::LOG_ENTRIES_LOST);
    }
}

/// The list of a file goes over the same parts. An entry that arrives meanwhile is not in it, and one that the log
/// drops before its part is read is neither in it nor counted.
#[test]
fn a_list_holds_what_it_counts_when_entries_come_and_go_between_two_parts() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = log_file(dir.path());
    add_rows(&mut file, PART_ROWS + 20);
    let mut scan = every_number(&file);
    assert!(read_on(&mut file, &mut scan), "20 rows are left");
    add_rows(&mut file, 1);
    sql::execute(file.connection().ok().unwrap(), DROP_OLDEST, []).unwrap();
    assert!(!read_on(&mut file, &mut scan));
    let list = scan.into_list();
    assert_eq!(list.rows, (17..=520).rev().collect::<Vec<u64>>());
    assert_eq!((list.matching, list.total, list.left_out), (504, 504, 0));
}

/// (Break: what was written down of the old log stays in front of the new one's entry.)
#[test]
fn a_list_that_meets_damage_or_a_new_log_is_of_the_new_log_alone() {
    let hurt = tempfile::tempdir().unwrap();
    let mut file = damaged(hurt.path());
    let mut scan = every_number(&file);
    while read_on(&mut file, &mut scan) {}
    let list = scan.into_list();
    assert_eq!((list.rows, list.matching, list.total), (vec![1], 1, 1));

    let replaced = tempfile::tempdir().unwrap();
    let mut file = log_file(replaced.path());
    add_rows(&mut file, PART_ROWS + 2);
    let mut scan = every_number(&file);
    assert!(read_on(&mut file, &mut scan));
    file.renew().ok().unwrap();
    assert!(!read_on(&mut file, &mut scan));
    let list = scan.into_list();
    assert_eq!((list.rows, list.matching, list.total), (vec![1], 1, 1));
}

/// A log that cannot be read any more half-way is a failure, not a last part. (Break: what was read until then
/// taken for the whole list.)
#[test]
fn a_log_that_goes_away_between_two_parts_gives_no_list() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = log_file(dir.path());
    add_rows(&mut file, PART_ROWS + 2);
    let mut scan = every_number(&file);
    assert!(read_on(&mut file, &mut scan));
    file.conn = None;
    // A folder has the log's name: it cannot be read, and nothing replaces it.
    std::fs::remove_file(dir.path().join(DIAGNOSTIC_FILE)).unwrap();
    std::fs::create_dir(dir.path().join(DIAGNOSTIC_FILE)).unwrap();
    let next = file.repaired(|file| file.read_on(&mut scan));
    assert!(next == Err(Unusable::Now));
}

/// A log that is deleted half-way is a failure too: no file stands in its place. (Break: the missing log read as an
/// empty one, and the first part taken for the whole list.)
#[test]
fn a_log_that_is_deleted_between_two_parts_gives_no_list() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = log_file(dir.path());
    add_rows(&mut file, PART_ROWS + 2);
    let mut scan = every_number(&file);
    assert!(read_on(&mut file, &mut scan));
    file.conn = None;
    std::fs::remove_file(dir.path().join(DIAGNOSTIC_FILE)).unwrap();
    let next = file.repaired(|file| file.read_on(&mut scan));
    assert!(next == Err(Unusable::Now));
}

#[test]
fn the_check_meets_damage_that_an_entry_would_not() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = damaged(dir.path());
    assert!(file.write(&[row()], Boot::No, false) == Ok(()));
    drop(file);
    let mut file = log_file(dir.path());
    assert!(file.check() == Err(Unusable::Unreadable));
    file.conn = None;
    assert!(file.attempt(LogFile::check) == Ok(()));
    let reading = file.read().ok().unwrap();
    assert_eq!(codes(&reading), ["E-LOG-ENTRIES-LOST"]);
}

/// Every name in `dir` with its length.
fn listing(dir: &Path) -> Vec<(String, u64)> {
    let mut names: Vec<(String, u64)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, entry.metadata().unwrap().len())
        })
        .collect();
    names.sort();
    names
}

/// A restore moves the one file into the safety copy, so "whole" must mean: this key's log, sound, with
/// nothing of it in a file beside it. Looking changes nothing.
#[test]
fn a_log_is_whole_only_when_its_one_file_is_all_of_it() {
    let key = |byte| DataKey::from_bytes([byte; 32]).diagnostic_key().unwrap();
    let is_whole = |dir: &Path, byte| super::is_whole(dir, || Some(key(byte)));
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join(DIAGNOSTIC_FILE);
    assert!(!is_whole(dir.path(), 0x5A), "no log");
    let mut file = log_file(dir.path());
    file.write(&[row()], Boot::No, false).ok().unwrap();
    assert!(!is_whole(dir.path(), 0x5A), "open, with its side files");
    drop(file);
    let before = listing(dir.path());
    assert!(is_whole(dir.path(), 0x5A));
    assert!(!is_whole(dir.path(), 0x77), "another store's");
    assert_eq!(listing(dir.path()), before);

    for side in SIDE_FILES {
        let beside = dir.path().join([DIAGNOSTIC_FILE, side].concat());
        std::fs::write(&beside, b"").unwrap();
        assert!(!is_whole(dir.path(), 0x5A), "{side}");
        std::fs::remove_file(beside).unwrap();
    }

    // The tail past the last page is no damage to SQLite, so only the limit speaks here.
    let file = std::fs::OpenOptions::new().write(true).open(&log).unwrap();
    let length = file.metadata().unwrap().len();
    file.set_len(MOST_WHOLE).unwrap();
    assert!(is_whole(dir.path(), 0x5A), "at the limit");
    file.set_len(MOST_WHOLE + 1).unwrap();
    assert!(!is_whole(dir.path(), 0x5A), "past the limit");
    file.set_len(length).unwrap();
    drop(file);

    // A newer Meep's log is whole, though this one does not read it (LOG-02 item B).
    let conn = store::connect_keyed(&log, &key(0x5A)).unwrap();
    sql::execute_batch(&conn, "PRAGMA user_version = 3;").unwrap();
    drop(conn);
    assert!(is_whole(dir.path(), 0x5A), "a newer layout");
    let conn = store::connect_keyed(&log, &key(0x5A)).unwrap();
    sql::execute_batch(&conn, "PRAGMA user_version = 1;").unwrap();
    drop(conn);
    assert!(!is_whole(dir.path(), 0x5A), "the next start replaces it");

    std::fs::write(&log, b"").unwrap();
    assert!(!is_whole(dir.path(), 0x5A), "cut to nothing");
    let hurt = tempfile::tempdir().unwrap();
    drop(damaged(hurt.path()));
    assert!(!is_whole(hurt.path(), 0x5A), "a damaged page");
}
