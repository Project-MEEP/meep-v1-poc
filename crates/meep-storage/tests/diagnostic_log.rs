//! The Diagnostic log (spec 002 T132; LOG-01, PLAN-28, FR-027, FR-046, FR-047): encrypted under a
//! key of its own, trimmed oldest first at its cap, and replaced when this key cannot read it.
//! Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::alias::Alias;
use meep_core::clock::{Clock, FixedClock};
use meep_core::detail::PartRole;
use meep_core::errors::{Cause, Error};
use meep_core::log::{self, DiagnosticCode, FieldRef, Level, RuleId, ScriptClass, Shape};
use meep_storage::boot_log::{BOOT_FILE, BootLog};
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, SizeCap};
use meep_storage::keys::DataKey;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

const DATA_KEY: [u8; 32] = [0x5A; 32];

fn open_with(dir: &Path, data_key: [u8; 32], cap: SizeCap) -> DiagnosticLog {
    let key = DataKey::from_bytes(data_key).diagnostic_key().unwrap();
    DiagnosticLog::open(dir, key, cap, Arc::new(support::clock()))
}

fn open(dir: &Path) -> DiagnosticLog {
    open_with(dir, DATA_KEY, SizeCap::default())
}

/// As `open`, with a clock the test can move on.
fn open_at(dir: &Path, clock: &Arc<FixedClock>) -> DiagnosticLog {
    let key = DataKey::from_bytes(DATA_KEY).diagnostic_key().unwrap();
    DiagnosticLog::open(dir, key, SizeCap::default(), clock.clone())
}

fn pass(clock: &FixedClock, seconds: i64) {
    clock.set(clock.now() + time::Duration::seconds(seconds));
}

fn write(log: &DiagnosticLog, error: &Error) {
    log::write(
        |entry| log.append(entry),
        Level::Error,
        error,
        None,
        None,
        None,
        None,
    );
}

fn codes(log: &DiagnosticLog) -> Vec<&'static str> {
    let reading = log.read().expect("the log reads");
    assert_eq!(reading.left_out, 0);
    reading
        .entries
        .iter()
        .map(|logged| logged.entry.event().code())
        .collect()
}

/// Every byte of the log on disk, side files included.
fn raw(dir: &Path) -> Vec<u8> {
    ["", "-wal", "-shm"]
        .iter()
        .filter_map(|side| std::fs::read(dir.join(format!("{DIAGNOSTIC_FILE}{side}"))).ok())
        .flatten()
        .collect()
}

/// #176: the code of a backup that counts as made but could not be flushed can be kept and read.
#[test]
fn an_entry_is_read_back_after_a_restart_with_its_time_and_every_fact() {
    let dir = tempfile::tempdir().unwrap();
    let alias = Alias::new();
    let log = open(dir.path());
    log::write(
        |entry| log.append(entry),
        Level::Warn,
        &Error::StoreFailed {
            cause: Cause::Sqlite(13),
        },
        Some(FieldRef::NamePart {
            index: 1,
            role: PartRole::Family,
        }),
        Some(alias.clone()),
        Some(RuleId::NameVal03),
        Some(Shape {
            grapheme_count: 4,
            byte_count: 5,
            script: ScriptClass::Latin,
            nfc_changed: false,
        }),
    );
    let flush = DiagnosticCode::find("E-BACKUP-FLUSH-UNCONFIRMED").unwrap();
    log::write_code(|entry| log.append(entry), flush);
    drop(log);

    let reading = open(dir.path()).read().unwrap();
    let [first, second] = reading.entries.as_slice() else {
        panic!("two entries, not {}", reading.entries.len());
    };
    assert_eq!(first.at, support::CREATED_AT);
    assert!(!first.from_boot_log);
    assert_eq!(first.entry.level(), Level::Warn);
    assert_eq!(first.entry.event().code(), "E-STORE-WRITE-FAILED");
    assert_eq!(first.entry.cause(), Cause::Sqlite(13));
    assert_eq!(first.entry.record_alias(), Some(&alias));
    assert_eq!(first.entry.rule(), Some(RuleId::NameVal03));
    assert_eq!(first.entry.shape().unwrap().byte_count, 5);
    assert_eq!(second.entry.event().code(), "E-BACKUP-FLUSH-UNCONFIRMED");
}

/// FR-046, FR-047: neither the encrypted bytes, side files included, nor the decrypted rows show
/// what an error carries for its owner message; and the bytes show no code either.
#[test]
fn the_files_hold_no_plaintext_and_the_rows_no_record_id() {
    let dir = tempfile::tempdir().unwrap();
    let id = meep_core::ids::RecordId::new();
    let alias = Alias::new();
    let log = open(dir.path());
    log::write(
        |entry| log.append(entry),
        Level::Error,
        &Error::Unreadable { id },
        None,
        Some(alias.clone()),
        None,
        None,
    );
    let plain = [
        "E-RECORD-UNREADABLE".to_owned(),
        alias.as_str().to_owned(),
        id.to_string(),
        support::CREATED_AT.to_owned(),
        "diagnostic_log".to_owned(),
        "SQLite format 3".to_owned(),
    ];
    let check = |when: &str| {
        let bytes = raw(dir.path());
        assert!(bytes.len() >= 4096, "{when}: there is a log to scan");
        for text in &plain {
            assert!(
                !support::contains(&bytes, text.as_bytes()),
                "{when}: {text}"
            );
        }
    };
    check("open, with its side files");
    let rows = format!("{:?}", log.read().unwrap());
    assert!(rows.contains(alias.as_str()), "the scan can find text");
    assert!(!rows.contains(&id.to_string()));
    drop(log);
    check("closed");
}

/// The Diagnostic log's key is its own: the store's database key does not open it.
#[test]
fn the_stores_database_key_does_not_open_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    write(&log, &Error::Stale);
    drop(log);
    let store_file = dir.path().join(support::STORE_FILE);
    std::fs::rename(dir.path().join(DIAGNOSTIC_FILE), store_file).unwrap();
    let conn = support::keyed(dir.path(), &DATA_KEY);
    let read = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    });
    assert!(read.is_err());
}

/// A log under another data key (an earlier store's, before a restore) is replaced, and the new one
/// says that entries are missing.
#[test]
fn a_log_under_another_key_is_replaced_and_the_gap_is_marked() {
    let dir = tempfile::tempdir().unwrap();
    let old = open(dir.path());
    write(&old, &Error::Stale);
    drop(old);

    let new = open_with(dir.path(), [0x77; 32], SizeCap::default());
    assert_eq!(codes(&new), ["E-LOG-ENTRIES-LOST"]);
    write(&new, &Error::NotFound);
    assert_eq!(codes(&new), ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]);
    assert_eq!(new.lost(), 0, "no entry of this run was lost");
    write(&new, &Error::Stale);
    assert_eq!(codes(&new).len(), 3, "a gap is marked once");
}

/// A damaged log never stays in the way: wherever the damage is, entries are kept again.
#[test]
fn a_damaged_log_is_replaced() {
    for damaged_page in [0_usize, 1, 2, 3] {
        let dir = tempfile::tempdir().unwrap();
        let log = open(dir.path());
        write(&log, &Error::Stale);
        drop(log);
        let path = dir.path().join(DIAGNOSTIC_FILE);
        let mut bytes = std::fs::read(&path).unwrap();
        let Some(page) = bytes.chunks_mut(4096).nth(damaged_page) else {
            assert!(
                damaged_page > 1,
                "the log has a schema page and a table page"
            );
            continue;
        };
        page[100..200].fill(0xEE);
        std::fs::write(&path, bytes).unwrap();

        let log = open(dir.path());
        write(&log, &Error::NotFound);
        assert_eq!(log.lost(), 0, "page {damaged_page}");
        assert_eq!(
            codes(&log).last(),
            Some(&"E-RECORD-NOT-FOUND"),
            "page {damaged_page}"
        );
    }
}

/// A log cut to nothing after it was closed, and one that was removed while its write-ahead log
/// stayed, are damaged logs and not new ones: the gap is said, also after a restart.
#[test]
fn a_log_that_lost_everything_is_no_new_log() {
    let (file, wal) = (DIAGNOSTIC_FILE, "diagnostic.db-wal");
    for (left, others_too) in [(file, false), (wal, false), (wal, true)] {
        let dir = tempfile::tempdir().unwrap();
        let log = open(dir.path());
        write(&log, &Error::Stale);
        drop(log);
        std::fs::remove_file(dir.path().join(file)).unwrap();
        std::fs::write(dir.path().join(left), b"").unwrap();
        if others_too {
            std::fs::write(dir.path().join("diagnostic.db-shm"), b"").unwrap();
        }

        assert_eq!(codes(&open(dir.path())), ["E-LOG-ENTRIES-LOST"], "{left}");
        let log = open(dir.path());
        write(&log, &Error::NotFound);
        assert_eq!(
            codes(&log),
            ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"],
            "{left}"
        );
        assert_eq!(log.lost(), 0);
    }
}

/// A log that is new has lost nothing.
#[test]
fn a_new_log_claims_no_gap() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    assert!(codes(&log).is_empty());
    write(&log, &Error::Stale);
    drop(log);
    assert_eq!(codes(&open(dir.path())), ["E-RECORD-STALE"]);
}

/// Bytes the log takes on disk, side files included.
fn size(dir: &Path) -> u64 {
    let names = [DIAGNOSTIC_FILE, WAL_FILE, SHM_FILE, JOURNAL_FILE];
    let files = names.map(|name| std::fs::metadata(dir.join(name)));
    files.into_iter().flatten().map(|file| file.len()).sum()
}

/// PLAN-28: the oldest rows go first, and the files stay under the cap at every entry.
#[test]
fn the_oldest_entries_go_first_at_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let cap = SizeCap::new(0);
    let log = open_with(dir.path(), DATA_KEY, cap);
    let sqlite = |code| Error::StoreFailed {
        cause: Cause::Sqlite(code),
    };
    const WRITTEN: i32 = 6000;
    for code in 0..WRITTEN {
        write(&log, &sqlite(code));
        if code % 50 == 0 {
            let bytes = size(dir.path());
            assert!(bytes <= SizeCap::MIN_BYTES, "{bytes} bytes after {code}");
        }
    }
    assert_eq!(log.lost(), 0);
    let kept: Vec<i32> = log
        .read()
        .unwrap()
        .entries
        .iter()
        .map(|logged| match logged.entry.cause() {
            Cause::Sqlite(code) => code,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(kept.len() > 1000, "only {} are left", kept.len());
    assert!(kept.len() < 6000, "nothing was trimmed");
    let newest: Vec<i32> = (WRITTEN - i32::try_from(kept.len()).unwrap()..WRITTEN).collect();
    assert_eq!(
        kept, newest,
        "what is left is the newest, whole and in order"
    );
}

/// PLAN-28: while another connection reads, SQLite cannot use the write-ahead log again and says nothing about it.
/// The files stay under the cap all the same: entries are refused at once and count as lost, until the reader is
/// done. Then the log goes on, with the gap marked.
#[test]
fn a_reader_does_not_make_the_log_outgrow_its_cap() {
    const ENTRIES: u64 = 500;
    for entries_before in [1, 3000] {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(support::clock());
        let key = DataKey::from_bytes(DATA_KEY).diagnostic_key().unwrap();
        let log = DiagnosticLog::open(dir.path(), key, SizeCap::new(0), clock.clone());
        for _ in 0..entries_before {
            write(&log, &Error::Stale);
        }
        assert_eq!(log.lost(), 0, "{entries_before}");
        let reader = raw_connection(dir.path());
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM diagnostic_log;")
            .unwrap();

        let started = Instant::now();
        for _ in 0..ENTRIES {
            // Each entry is tried: the longest pause is over.
            pass(&clock, 60);
            write(&log, &Error::Stale);
            let bytes = size(dir.path());
            assert!(bytes <= SizeCap::MIN_BYTES, "{entries_before}: {bytes}");
        }
        let took = started.elapsed();
        // The driver's own wait is five seconds for each try.
        assert!(took.as_secs() < 10, "{took:?}");
        let lost = log.lost();
        assert!(0 < lost && lost < ENTRIES, "{entries_before}: {lost}");

        reader.execute_batch("COMMIT;").unwrap();
        pass(&clock, 60);
        write(&log, &Error::NotFound);
        assert_eq!(log.lost(), lost, "{entries_before}: kept again");
        let codes = codes(&log);
        let gap_and_after = ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"];
        assert!(codes.ends_with(&gap_and_after), "{entries_before}");
        let gaps = codes.iter().filter(|code| **code == gap_and_after[0]);
        assert_eq!(gaps.count(), 1, "{entries_before}");
    }
}

/// With nobody else at the log, its write-ahead log is always folded in, so a full log loses no entry: not at the
/// largest entries, and not after a full boot log has moved in, which leaves that file longer than entries may.
#[test]
fn a_full_log_loses_no_entry_to_its_write_ahead_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = open_with(dir.path(), DATA_KEY, SizeCap::new(0));
    let largest = |count: u32| {
        for _ in 0..count {
            log::write(
                |entry| log.append(entry),
                Level::Error,
                &Error::StoreFailed {
                    cause: Cause::Sqlite(i32::MAX),
                },
                Some(FieldRef::NamePart {
                    index: 1,
                    role: PartRole::Family,
                }),
                Some(Alias::new()),
                Some(RuleId::NameVal03),
                Some(Shape {
                    grapheme_count: 1_000_000,
                    byte_count: 4_000_000,
                    script: ScriptClass::Common,
                    nfc_changed: true,
                }),
            );
            let bytes = size(dir.path());
            assert!(bytes <= SizeCap::MIN_BYTES, "{bytes}");
        }
    };
    largest(2000);
    let boot = boot_line().repeat(meep_storage::boot_log::BOOT_CAP_BYTES / boot_line().len());
    std::fs::write(dir.path().join(BOOT_FILE), boot).unwrap();
    log.take_boot_log(&BootLog::in_folder(dir.path()));
    assert!(!dir.path().join(BOOT_FILE).exists(), "the boot log moved");
    assert!(size(dir.path()) <= SizeCap::MIN_BYTES, "at once");
    largest(200);
    assert_eq!(log.lost(), 0);
    assert!(!codes(&log).contains(&"E-LOG-ENTRIES-LOST"));
}

/// A full boot log that moves in while another connection reads leaves the log over its cap. The first entry after
/// the reader is done brings all its files back under it, not only the write-ahead log.
#[test]
fn a_boot_log_moved_in_beside_a_reader_leaves_the_cap_only_until_the_next_entry() {
    let dir = tempfile::tempdir().unwrap();
    let log = open_with(dir.path(), DATA_KEY, SizeCap::new(0));
    for _ in 0..3000 {
        write(&log, &Error::Stale);
    }
    let reader = raw_connection(dir.path());
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM diagnostic_log;")
        .unwrap();
    let boot = boot_line().repeat(meep_storage::boot_log::BOOT_CAP_BYTES / boot_line().len());
    std::fs::write(dir.path().join(BOOT_FILE), boot).unwrap();
    log.take_boot_log(&BootLog::in_folder(dir.path()));
    assert!(!dir.path().join(BOOT_FILE).exists(), "the boot log moved");
    assert!(size(dir.path()) > SizeCap::MIN_BYTES, "the reader holds it");

    reader.execute_batch("COMMIT;").unwrap();
    // The free pages left in the file showed only as the write-ahead log grew beside it again.
    for entry in 0..200 {
        write(&log, &Error::NotFound);
        let bytes = size(dir.path());
        assert!(bytes <= SizeCap::MIN_BYTES, "{bytes} after entry {entry}");
    }
    assert_eq!(log.lost(), 0);
}

/// The cap is a setting: lowering it shrinks the file at the next start.
#[test]
fn a_lowered_cap_shrinks_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for _ in 0..8000 {
        write(&log, &Error::Stale);
    }
    write(&log, &Error::NotFound);
    drop(log);
    assert!(
        size(dir.path()) > SizeCap::MIN_BYTES,
        "large enough to shrink"
    );
    let log = open_with(dir.path(), DATA_KEY, SizeCap::new(SizeCap::MIN_BYTES));
    assert!(size(dir.path()) <= SizeCap::MIN_BYTES);
    assert_eq!(codes(&log).last(), Some(&"E-RECORD-NOT-FOUND"));
}

/// LOG-02 item B: a newer Meep's log is neither read by guess nor thrown away.
#[test]
fn a_newer_layout_is_left_alone_and_entries_count_as_lost() {
    let dir = tempfile::tempdir().unwrap();
    let made = open(dir.path());
    write(&made, &Error::Stale);
    drop(made);
    let store_file = dir.path().join(support::STORE_FILE);
    let log_file = dir.path().join(DIAGNOSTIC_FILE);
    set_user_version(dir.path(), 3);
    let before = std::fs::read(&log_file).unwrap();
    let log = open(dir.path());
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 1);
    assert_eq!(log.read(), None);
    drop(log);
    assert!(std::fs::read(&log_file).unwrap() == before);
    assert!(!store_file.exists());
}

/// Layout 1 had no `place`. Such a log can't take an entry, so it is replaced like any other that Meep can't
/// use, the loss is said, and the boot log moves into the new one.
#[test]
fn a_log_of_the_layout_without_a_place_is_replaced_and_the_gap_is_marked() {
    let dir = tempfile::tempdir().unwrap();
    let made = open(dir.path());
    write(&made, &Error::Stale);
    drop(made);
    raw_connection(dir.path())
        .execute_batch("ALTER TABLE diagnostic_log DROP COLUMN place; PRAGMA user_version = 1;")
        .unwrap();
    let line = format!("{} E-PANIC <dep>\n", support::CREATED_AT);
    std::fs::write(dir.path().join(BOOT_FILE), line).unwrap();

    let log = open(dir.path());
    log.take_boot_log(&BootLog::in_folder(dir.path()));
    assert_eq!(codes(&log), ["E-LOG-ENTRIES-LOST", "E-PANIC"]);
    assert!(!dir.path().join(BOOT_FILE).exists());
    write(&log, &Error::NotFound);
    assert_eq!(codes(&log).last(), Some(&"E-RECORD-NOT-FOUND"));
    assert_eq!(log.lost(), 0, "no entry of this run was lost");
}

fn set_user_version(dir: &Path, version: i64) {
    raw_connection(dir)
        .execute_batch(&format!("PRAGMA user_version = {version};"))
        .unwrap();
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

/// A folder under the boot log's name stays, so every start marks the gap again. In a full log each mark takes the
/// place of one old entry of its size, and the log stays inside its limit.
#[test]
fn a_boot_log_that_is_never_readable_costs_one_row_for_each_start() {
    const STARTS: usize = 300;
    let dir = tempfile::tempdir().unwrap();
    let log = open_with(dir.path(), DATA_KEY, SizeCap::new(0));
    for _ in 0..6000 {
        write(&log, &Error::Stale);
    }
    let full = codes(&log).len();
    drop(log);
    let boot = dir.path().join(BOOT_FILE);
    std::fs::create_dir(&boot).unwrap();
    std::fs::write(boot.join("inside.txt"), b"synthetic").unwrap();
    for start in 0..STARTS {
        let log = open_with(dir.path(), DATA_KEY, SizeCap::new(0));
        log.take_boot_log(&BootLog::in_folder(dir.path()));
        drop(log);
        let bytes = size(dir.path());
        assert!(bytes <= SizeCap::MIN_BYTES, "{bytes} bytes after {start}");
    }
    let codes = codes(&open_with(dir.path(), DATA_KEY, SizeCap::new(0)));
    let (entries, marks) = codes.split_at(codes.len() - STARTS);
    assert!(marks.iter().all(|code| *code == "E-LOG-ENTRIES-LOST"));
    assert!(entries.iter().all(|code| *code == "E-RECORD-STALE"));
    let pushed_out = full - entries.len();
    // A mark is a few bytes longer than such an entry, and rows go until whole pages are free.
    assert!(pushed_out <= STARTS * 5 / 4, "{pushed_out}");
    assert!(boot.join("inside.txt").exists());
}

/// A record store that start-up did not give out has no log, and that is counted.
#[test]
fn a_log_that_is_not_kept_counts_what_it_drops() {
    let log = DiagnosticLog::not_kept();
    write(&log, &Error::Stale);
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 2);
    assert_eq!(log.read(), None);
}

/// A folder that is not there (a pulled drive) costs the entries, never a panic or an error.
#[test]
fn a_log_that_cannot_be_opened_is_tried_again() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("later");
    let clock = Arc::new(support::clock());
    let log = open_at(&dir, &clock);
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 1);
    std::fs::create_dir(&dir).unwrap();
    // Not for every entry: only when the pause is over.
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 2);
    assert!(!dir.join(DIAGNOSTIC_FILE).exists());
    pass(&clock, 1);
    write(&log, &Error::NotFound);
    assert_eq!(codes(&log), ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]);
    assert_eq!(log.lost(), 2);
}

/// LOG-01, FR-046: another program that holds the log costs the entries and never the owner's time.
/// The driver's own wait is five seconds for each try.
#[test]
fn a_locked_log_delays_neither_a_start_nor_an_entry() {
    const ENTRIES: u64 = 20;
    let dir = tempfile::tempdir().unwrap();
    let made = open(dir.path());
    write(&made, &Error::Stale);
    drop(made);
    std::fs::write(dir.path().join(BOOT_FILE), boot_line()).unwrap();
    let other = raw_connection(dir.path());
    other
        .execute_batch("PRAGMA locking_mode = EXCLUSIVE; CREATE TABLE held (x);")
        .unwrap();

    let clock = Arc::new(support::clock());
    let started = Instant::now();
    let log = open_at(dir.path(), &clock);
    log.take_boot_log(&BootLog::in_folder(dir.path()));
    for _ in 0..ENTRIES {
        // Each entry is tried: the longest pause is over.
        pass(&clock, 60);
        write(&log, &Error::Stale);
    }
    let took = started.elapsed();
    assert_eq!(log.lost(), ENTRIES, "the log was locked");
    assert!(took.as_secs() < 3, "{took:?}");
    assert!(dir.path().join(BOOT_FILE).exists(), "the boot log waits");

    drop(other);
    pass(&clock, 60);
    write(&log, &Error::NotFound);
    assert_eq!(
        codes(&log),
        ["E-RECORD-STALE", "E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]
    );
}

fn boot_line() -> String {
    format!("{} E-STORE-TOO-NEW\n", support::CREATED_AT)
}

/// Whichever page is damaged, one start finds it, says so, and moves the boot log whole; the next
/// start still has all of it, once.
#[test]
fn damage_on_any_page_is_said_and_the_boot_log_still_moves() {
    const PAGE: usize = 4096;
    let made = tempfile::tempdir().unwrap();
    let log = open(made.path());
    for _ in 0..400 {
        write(&log, &Error::Stale);
    }
    drop(log);
    let sound = std::fs::read(made.path().join(DIAGNOSTIC_FILE)).unwrap();
    let pages = sound.len() / PAGE;
    assert!(pages > 5, "a middle page is among them");
    for page in 0..pages {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = sound.clone();
        bytes[page * PAGE + 100..page * PAGE + 200].fill(0xEE);
        std::fs::write(dir.path().join(DIAGNOSTIC_FILE), bytes).unwrap();
        std::fs::write(dir.path().join(BOOT_FILE), boot_line().repeat(2)).unwrap();
        for start in 1..=2 {
            let log = open(dir.path());
            log.take_boot_log(&BootLog::in_folder(dir.path()));
            assert_eq!(
                codes(&log),
                ["E-LOG-ENTRIES-LOST", "E-STORE-TOO-NEW", "E-STORE-TOO-NEW"],
                "page {page}, start {start}"
            );
            assert_eq!(log.lost(), 0, "page {page}");
            assert!(!dir.path().join(BOOT_FILE).exists(), "page {page}");
        }
    }
}

/// contracts/logging.md: the mark is in the new log from its first moment, so closing Meep before
/// another entry does not hide the loss.
#[test]
fn the_mark_of_a_replaced_log_is_there_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let old = open(dir.path());
    write(&old, &Error::Stale);
    drop(old);
    drop(open_with(dir.path(), [0x77; 32], SizeCap::default()));
    for _ in 0..2 {
        let log = open_with(dir.path(), [0x77; 32], SizeCap::default());
        assert_eq!(codes(&log), ["E-LOG-ENTRIES-LOST"]);
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

const WAL_FILE: &str = "diagnostic.db-wal";
const SHM_FILE: &str = "diagnostic.db-shm";
const JOURNAL_FILE: &str = "diagnostic.db-journal";
/// A new log, before it takes the log's name.
const STAGED_FILE: &str = "diagnostic.db.new";

/// A log as a killed Meep leaves it, with entries still in its write-ahead log.
fn killed_with_entries(dir: &Path) {
    let running = tempfile::tempdir().unwrap();
    let log = open(running.path());
    write(&log, &Error::Stale);
    for name in [DIAGNOSTIC_FILE, WAL_FILE] {
        std::fs::copy(running.path().join(name), dir.join(name)).unwrap();
    }
    assert!(std::fs::metadata(dir.join(WAL_FILE)).unwrap().len() > 0);
}

/// The write-ahead log of a log that was taken away holds pages under this very key. Left beside
/// the new log it would write them over the mark, so it goes.
#[test]
fn a_write_ahead_log_left_alone_does_not_write_into_the_new_log() {
    let dir = tempfile::tempdir().unwrap();
    killed_with_entries(dir.path());
    std::fs::remove_file(dir.path().join(DIAGNOSTIC_FILE)).unwrap();
    let log = open(dir.path());
    write(&log, &Error::NotFound);
    assert_eq!(codes(&log), ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]);
    assert_eq!(log.lost(), 0);
}

/// A kill after the new log took the name and before the write-ahead log of another key's log went:
/// the next start says the loss again and goes on.
#[test]
fn a_kill_before_the_old_write_ahead_log_is_gone_still_says_the_loss() {
    let dir = tempfile::tempdir().unwrap();
    killed_with_entries(dir.path());
    let old_wal = std::fs::read(dir.path().join(WAL_FILE)).unwrap();
    drop(open_with(dir.path(), [0x77; 32], SizeCap::default()));
    std::fs::write(dir.path().join(WAL_FILE), old_wal).unwrap();

    let log = open_with(dir.path(), [0x77; 32], SizeCap::default());
    write(&log, &Error::NotFound);
    assert_eq!(codes(&log), ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]);
    assert_eq!(log.lost(), 0);
}

/// Opening a named pipe can wait for ever, so none is opened under any name of the log. One that stands where
/// the log or a file beside it belongs makes the log unreadable, and a new one takes its place.
#[cfg(unix)]
#[test]
fn a_pipe_under_a_name_of_the_log_is_never_opened() {
    if !support::in_own_process("a_pipe_under_a_name_of_the_log_is_never_opened") {
        return;
    }
    let (gap, stale, new) = ("E-LOG-ENTRIES-LOST", "E-RECORD-STALE", "E-RECORD-NOT-FOUND");
    for (name, with_log, expected) in [
        (DIAGNOSTIC_FILE, false, vec![gap, new]),
        (WAL_FILE, true, vec![gap, new]),
        (SHM_FILE, true, vec![gap, new]),
        (JOURNAL_FILE, true, vec![gap, new]),
        // Nothing is read from the staged name, so nothing is missing.
        (STAGED_FILE, false, vec![new]),
        (STAGED_FILE, true, vec![stale, new]),
    ] {
        for mode in ["600", "400"] {
            let dir = tempfile::tempdir().unwrap();
            if with_log {
                write(&open(dir.path()), &Error::Stale);
            }
            support::make_pipe(&dir.path().join(name), mode);
            let log = open(dir.path());
            write(&log, &Error::NotFound);
            assert_eq!(log.lost(), 0, "{name} {mode}");
            drop(log);
            assert_eq!(codes(&open(dir.path())), expected, "{name} {mode}");
        }
    }
}

/// A link in the log's place is not followed, whether it leads to a whole log or nowhere: a new log takes the
/// link's place, and what it leads to stays as it is.
#[cfg(unix)]
#[test]
fn a_link_in_the_logs_place_is_not_followed() {
    for leads_to_a_log in [true, false] {
        let (dir, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        if leads_to_a_log {
            write(&open(elsewhere.path()), &Error::Stale);
        }
        let target = elsewhere.path().join(DIAGNOSTIC_FILE);
        let before = std::fs::read(&target).ok();
        assert_eq!(before.is_some(), leads_to_a_log);
        std::os::unix::fs::symlink(&target, dir.path().join(DIAGNOSTIC_FILE)).unwrap();

        let log = open(dir.path());
        write(&log, &Error::NotFound);
        assert_eq!(codes(&log), ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]);
        assert_eq!(log.lost(), 0);
        assert!(std::fs::read(&target).ok() == before, "{leads_to_a_log}");
    }
}

/// The log's codes at the end, when `put` makes something that no file can replace under `name`, one entry is
/// written then, and one more after it is gone. With `with_log` there is a log with an entry before.
fn codes_after(name: &str, with_log: bool, put: impl Fn(&Path)) -> Vec<&'static str> {
    let dir = tempfile::tempdir().unwrap();
    if with_log {
        write(&open(dir.path()), &Error::Stale);
    }
    let there = dir.path().join(name);
    put(&there);
    let clock = Arc::new(support::clock());
    let log = open_at(dir.path(), &clock);
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 1, "{name}");
    std::fs::remove_dir(&there).unwrap();
    pass(&clock, 60);
    write(&log, &Error::NotFound);
    codes(&log)
}

const GAP_THEN_NEW: [&str; 2] = ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"];
const KEPT_THEN_GAP: [&str; 3] = ["E-RECORD-STALE", "E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"];

/// A folder under a name of the log cannot be replaced by a file. It costs the entries while it is there, and
/// the log beside it keeps what it has. SQLite cannot open a folder either, so this held before Meep looked at
/// the names itself; it proves that the look does not take a folder for a log to replace.
#[test]
fn a_folder_under_a_name_of_the_log_costs_only_the_entries_meanwhile() {
    let folder = |at: &Path| std::fs::create_dir(at).unwrap();
    for name in [DIAGNOSTIC_FILE, STAGED_FILE] {
        assert_eq!(codes_after(name, false, folder), GAP_THEN_NEW, "{name}");
    }
    for name in [WAL_FILE, SHM_FILE, JOURNAL_FILE] {
        assert_eq!(codes_after(name, true, folder), KEPT_THEN_GAP, "{name}");
    }
}

/// On Windows a link to a folder is removed as a folder is, not as a file. Taken for something to replace, it
/// would cost a sound log its entries at every try.
#[cfg(windows)]
#[test]
fn a_junction_under_a_name_of_the_log_costs_only_the_entries_meanwhile() {
    let elsewhere = tempfile::tempdir().unwrap();
    // A junction needs no elevated token.
    let junction = |at: &Path| {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([at, elsewhere.path()])
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J failed");
    };
    for name in [DIAGNOSTIC_FILE, STAGED_FILE] {
        assert_eq!(codes_after(name, false, junction), GAP_THEN_NEW, "{name}");
    }
    for name in [WAL_FILE, SHM_FILE, JOURNAL_FILE] {
        assert_eq!(codes_after(name, true, junction), KEPT_THEN_GAP, "{name}");
    }
}

/// With a pipe under one name and a folder under another, no new log can take over yet, so the log stays.
#[cfg(unix)]
#[test]
fn a_folder_beside_the_log_counts_before_a_pipe() {
    if !support::in_own_process("a_folder_beside_the_log_counts_before_a_pipe") {
        return;
    }
    for (pipe, folder) in [(WAL_FILE, SHM_FILE), (SHM_FILE, WAL_FILE)] {
        let found = codes_after(folder, true, |at| {
            support::make_pipe(&at.with_file_name(pipe), "600");
            std::fs::create_dir(at).unwrap();
            let log = open(at.parent().unwrap());
            write(&log, &Error::Stale);
            assert_eq!(log.lost(), 1, "{folder}");
            drop(log);
            std::fs::remove_file(at.with_file_name(pipe)).unwrap();
        });
        assert_eq!(found, KEPT_THEN_GAP, "{folder}");
    }
}

/// FR-003, as for the store: the log and its side files are the owner's only.
#[cfg(unix)]
#[test]
fn the_log_files_are_owner_only_on_unix() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    write(&log, &Error::Stale);
    for side in ["", "-wal", "-shm"] {
        let name = format!("{DIAGNOSTIC_FILE}{side}");
        let found = std::fs::metadata(dir.path().join(&name)).unwrap();
        assert_eq!(found.permissions().mode() & 0o777, 0o600, "{name}");
    }
}

/// A number is kept as a number (LOG-01, clarification of 2026-11-22).
#[test]
fn a_count_is_read_back_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    log::write_count(|entry| log.append(entry), DiagnosticCode::ROWS_LEFT_OUT, 7);
    drop(log);
    let reading = open(dir.path()).read().unwrap();
    assert_eq!(reading.entries.len(), 1);
    assert_eq!(reading.entries[0].entry.count(), Some(7));
}
