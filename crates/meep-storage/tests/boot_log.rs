//! The boot log (spec 002 T132; LOG-01 item 3, FR-046): before the store is unlocked only fixed
//! codes and times are written, in plain text and size-capped; after unlock they are in the
//! encrypted Diagnostic log and the boot log is empty. Synthetic values only.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Cause, CopyFolder, Error};
use meep_core::log::{self, DiagnosticCode, Level};
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::boot_log::{BOOT_CAP_BYTES, BOOT_FILE, BootLog};
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, SizeCap};
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::keys::DataKey;
use meep_storage::lock::{self, LockOutcome, StoreLock};
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots;
use meep_storage::startup::Recovery;
use meep_storage::store::Store;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use support::startup_kit::{
    KEYCHAIN_KEY, Keys, RECOVERY_KEY, made_store, names, open_store, start,
};

/// A folder name that must never reach a log, as a user name in a real path must not.
const CANARY: &str = "canary-user-name";

/// A made store in a folder with the canary in its path.
fn made(root: &Path, keys: &Keys) -> PathBuf {
    let dir = root.join(CANARY);
    std::fs::create_dir(&dir).unwrap();
    made_store(&dir, keys);
    dir
}

/// One line of a start that failed, as `startup` writes it (`refused_start_log.rs` has real starts).
fn fail(dir: &Path, code: &str) {
    let now = meep_core::clock::Clock::now(&support::clock());
    BootLog::in_folder(dir)
        .append(&lock_of(dir), now, DiagnosticCode::find(code).unwrap())
        .unwrap();
}

fn opened(dir: &Path, keys: &Keys) -> Records {
    open_store(start(dir, keys, Recovery::NotGiven).unwrap())
        .into_records(Arc::new(support::clock()))
        .unwrap()
}

fn boot_text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(BOOT_FILE)).unwrap_or_default()
}

/// Each logged entry as its code and whether it came from the boot log.
fn logged(records: &Records) -> Vec<(&'static str, bool)> {
    let reading = records.diagnostics().read().expect("the log reads");
    reading
        .entries
        .iter()
        .map(|logged| (logged.entry.event().code(), logged.from_boot_log))
        .collect()
}

fn lock_of(dir: &Path) -> StoreLock {
    match lock::acquire(dir) {
        LockOutcome::Acquired(lock) => lock,
        other => panic!("{other:?}"),
    }
}

/// The exact bytes: nothing but the time and the code, whatever the path is. No encrypted log yet.
#[test]
fn a_failure_before_unlock_leaves_one_line_of_a_time_and_a_code() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    fail(&dir, "E-STORE-OPEN-FAILED");
    let line = format!("{} E-STORE-OPEN-FAILED\n", support::CREATED_AT);
    assert_eq!(boot_text(&dir), line);
    fail(&dir, "E-STORE-OPEN-FAILED");
    assert_eq!(boot_text(&dir), line.repeat(2));
    assert!(!dir.join(DIAGNOSTIC_FILE).exists());
}

#[test]
fn after_unlock_the_lines_are_in_the_encrypted_log_and_the_boot_log_is_empty() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    fail(&dir, "E-STORE-OPEN-FAILED");
    fail(&dir, "E-STORE-OPEN-FAILED");
    let records = opened(&dir, &keys);
    // Two failures in one second are two entries.
    let moved = [("E-STORE-OPEN-FAILED", true); 2];
    assert_eq!(logged(&records), moved);
    let first = &records.diagnostics().read().unwrap().entries[0];
    assert_eq!(first.at, support::CREATED_AT);
    assert_eq!(first.entry.level(), Level::Error);
    assert_eq!(first.entry.cause(), Cause::None);
    assert!(!dir.join(BOOT_FILE).exists());

    drop(records);
    assert_eq!(logged(&opened(&dir, &keys)), moved, "moved once");
    fail(&dir, "E-STORE-OPEN-FAILED");
    assert_eq!(
        logged(&opened(&dir, &keys)).len(),
        3,
        "a later failure with the same time and code is one more"
    );
}

#[test]
fn the_oldest_lines_go_first_at_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let lock = lock_of(dir.path());
    // A full file, written at once: the cap is reached without a thousand flushes.
    let old = format!("{} E-STORE-OPEN-FAILED\n", support::CREATED_AT);
    let full = BOOT_CAP_BYTES / old.len();
    std::fs::write(dir.path().join(BOOT_FILE), old.repeat(full)).unwrap();
    let boot = BootLog::in_folder(dir.path());
    let now = meep_core::clock::Clock::now(&support::clock());
    for text in ["E-STORE-TOO-NEW", "E-WAL-COPY-FAILED"] {
        boot.append(&lock, now, DiagnosticCode::find(text).unwrap())
            .unwrap();
        assert!(boot_text(dir.path()).len() <= BOOT_CAP_BYTES);
    }
    let text = boot_text(dir.path());
    assert!(
        text.len() > BOOT_CAP_BYTES - 2 * old.len(),
        "only the oldest"
    );
    let newest = format!(
        "{0} E-STORE-TOO-NEW\n{0} E-WAL-COPY-FAILED\n",
        support::CREATED_AT
    );
    assert!(text.ends_with(&newest));
    assert_eq!(names(dir.path()), [BOOT_FILE, lock::LOCK_FILE]);
}

/// Anyone can write to a plain file. Only a line in the exact form is taken over; the rest is
/// dropped, and the log says that something is missing.
#[test]
fn text_that_is_no_boot_line_never_enters_the_log() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let at = support::CREATED_AT;
    std::fs::write(
        dir.join(BOOT_FILE),
        format!(
            "{at} E-STORE-TOO-NEW\n\
             {at} E-CANARY\n\
             {CANARY}\n\
             {at} E-STORE-TOO-NEW {CANARY}\n\
             2026-11-29T16:00:00.5Z E-STORE-TOO-NEW\n\
             2026-11-29T17:00:00+01:00 E-STORE-TOO-NEW\n\
             \u{0} E-STORE-TOO-NEW\n\
             2026-11-29T16:0"
        ),
    )
    .unwrap();
    let records = opened(&dir, &keys);
    assert_eq!(
        logged(&records),
        [("E-LOG-ENTRIES-LOST", false), ("E-STORE-TOO-NEW", true)]
    );
    assert_eq!(records.diagnostics().lost(), 7);
    assert!(!format!("{:?}", records.diagnostics().read()).contains("anary"));
    assert!(!dir.join(BOOT_FILE).exists());
}

/// The next failure rewrites the file without what does not read, and says once that something is
/// missing. The unlock still shows it.
#[test]
fn a_boot_log_that_was_cut_says_so_through_later_writes_and_the_unlock() {
    let line = |code: &str| format!("{} {code}\n", support::CREATED_AT);
    let (whole, gap) = (line("E-STORE-TOO-NEW"), line("E-LOG-ENTRIES-LOST"));
    let cuts = [
        (format!("{whole}2026-11"), whole.as_str()),
        // Cut inside `E-STORE-MISSING-WITH-COPY`, where it reads as another code.
        (
            format!("{whole}{} E-STORE-MISSING", support::CREATED_AT),
            whole.as_str(),
        ),
        // Cut to nothing: Meep removes an empty boot log and never leaves one.
        (String::new(), ""),
    ];
    for (cut, still_read) in cuts {
        let root = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let dir = made(root.path(), &keys);
        std::fs::write(dir.join(BOOT_FILE), &cut).unwrap();
        fail(&dir, "E-STORE-TOO-NEW");
        assert_eq!(boot_text(&dir), format!("{still_read}{gap}{whole}"));
        fail(&dir, "E-STORE-TOO-NEW");
        let expected = format!("{still_read}{gap}{whole}{whole}");
        assert_eq!(boot_text(&dir), expected, "said once");

        let after_the_time = support::CREATED_AT.len() + 1;
        let codes: Vec<&str> = expected.lines().map(|l| &l[after_the_time..]).collect();
        let records = opened(&dir, &keys);
        let logged = logged(&records);
        assert!(logged.iter().all(|(_, from_boot_log)| *from_boot_log));
        assert_eq!(logged.iter().map(|(c, _)| *c).collect::<Vec<_>>(), codes);
    }
}

/// The part of an oversized file that is not read is said to be missing, also when what is read ends
/// with a whole line, and also when a failure rewrites the file before the unlock.
#[test]
fn a_boot_log_too_long_to_read_says_that_something_is_missing() {
    let most = 4 * BOOT_CAP_BYTES;
    let line = |code: &str| format!("{} {code}\n", support::CREATED_AT);
    let (short, long) = (line("E-STORE-TOO-NEW"), line("E-STORE-OPEN-FAILED"));
    let longs = (0..short.len())
        .find(|n| (most - n * long.len()).is_multiple_of(short.len()))
        .unwrap();
    let shorts = (most - longs * long.len()) / short.len();
    let read = format!("{}{}", long.repeat(longs), short.repeat(shorts));
    assert_eq!(read.len(), most, "the last line read is whole");
    for (rest, gaps) in [("", 0), (line("E-WAL-COPY-FAILED").as_str(), 1)] {
        for rewritten in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let keys = Keys::new();
            let dir = made(root.path(), &keys);
            std::fs::write(dir.join(BOOT_FILE), format!("{read}{rest}")).unwrap();
            if rewritten {
                fail(&dir, "E-STORE-TOO-NEW");
            }
            let logged = logged(&opened(&dir, &keys));
            let said = logged.iter().filter(|(c, _)| *c == "E-LOG-ENTRIES-LOST");
            assert_eq!(said.count(), gaps, "{rest:?}, rewritten: {rewritten}");
        }
    }
}

/// FR-028, FR-029: the damage of a store that is open for viewing only is what the log is for. The
/// log is a file beside the store, and the store's own files do not change.
#[test]
fn a_view_only_store_keeps_a_log_and_its_own_files_do_not_change() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    fail(&dir, "E-STORE-OPEN-FAILED");
    support::keyed(&dir, &support::startup_kit::DATA_KEY)
        .execute_batch("DROP TRIGGER change_log_no_update; UPDATE change_log SET actor = 'owner';")
        .unwrap();
    let store_files = || {
        [support::STORE_FILE, slots::SLOTS_FILE].map(|name| std::fs::read(dir.join(name)).unwrap())
    };
    let before = store_files();
    let records = opened(&dir, &keys);
    assert_eq!(
        records.register_address(meep_core::address::Address::parse(NOTES).unwrap()),
        Ok(())
    );
    assert_eq!(
        records
            .save(NOTES, b"synthetic".to_vec(), Provenance::Entered, vec![])
            .err(),
        Some(Error::StoreReadOnly)
    );
    write_stale(&records);
    let kept = [("E-STORE-OPEN-FAILED", true), ("E-RECORD-STALE", false)];
    assert_eq!(logged(&records), kept);
    drop(records);
    assert!(!dir.join(BOOT_FILE).exists());
    assert_eq!(logged(&opened(&dir, &keys)), kept);
    assert!(store_files() == before);
}

fn write_stale(records: &Records) {
    log::write(
        |entry| records.diagnostics().append(entry),
        Level::Error,
        &Error::Stale,
        None,
        None,
        None,
        None,
    );
}

/// The start gives the log the key of its own, and not the store's: a log opened with exactly that
/// key holds what the start's log took.
#[test]
fn a_started_store_writes_its_log_under_the_logs_own_key() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let records = opened(&dir, &keys);
    write_stale(&records);
    drop(records);
    let key = DataKey::from_bytes(support::startup_kit::DATA_KEY)
        .diagnostic_key()
        .unwrap();
    let log = DiagnosticLog::open(&dir, key, SizeCap::default(), Arc::new(support::clock()));
    let entries = log.read().unwrap().entries;
    let codes: Vec<&str> = entries.iter().map(|l| l.entry.event().code()).collect();
    assert_eq!(codes, ["E-RECORD-STALE"]);
}

/// T133's note: what could not be read is told once, as a number, when the store closes.
#[test]
fn rows_left_out_are_logged_as_one_count_at_the_close() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let records = opened(&dir, &keys);
    support::keyed(&dir, &support::startup_kit::DATA_KEY)
        .execute_batch("DROP TABLE record_keys; DROP TABLE records;")
        .unwrap();
    for _ in 0..3 {
        assert!(records.list(None).is_empty());
    }
    assert_eq!(records.left_out(), 3);
    drop(records);
    let key = DataKey::from_bytes(support::startup_kit::DATA_KEY)
        .diagnostic_key()
        .unwrap();
    let log = DiagnosticLog::open(&dir, key, SizeCap::default(), Arc::new(support::clock()));
    let entries = log.read().unwrap().entries;
    let told: Vec<_> = entries
        .iter()
        .map(|l| (l.entry.event().code(), l.entry.count()))
        .collect();
    assert_eq!(told, [("E-RECORD-UNREADABLE", Some(3))]);
}

const CHILD_ENV: &str = "MEEP_TEST_DIAGNOSTIC_CHILD_ROOT";

/// A log that takes nothing: the codes still come out somewhere. Standard error belongs to a whole
/// process, so the start runs in one of its own.
#[test]
fn a_code_the_log_cannot_take_goes_to_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["a_start_whose_log_takes_nothing", "--exact", "--ignored"])
        .env(CHILD_ENV, root.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the child ran no test: {said}");
    let errors = String::from_utf8_lossy(&child.stderr);
    // One gap from each of the four logs.
    for (code, times) in [("W-WAL-REMINDER-SKIPPED", 1), ("E-LOG-ENTRIES-LOST", 4)] {
        assert_eq!(
            errors.lines().filter(|line| *line == code).count(),
            times,
            "{code}"
        );
    }
    assert!(!errors.contains(CANARY));
}

#[test]
#[ignore = "run by a_code_the_log_cannot_take_goes_to_standard_error"]
fn a_start_whose_log_takes_nothing() {
    let Some(root) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    let keys = Keys::new();
    let dir = made(Path::new(&root), &keys);
    unchecked_copy(&dir);
    std::fs::create_dir(dir.join(DIAGNOSTIC_FILE)).unwrap();
    let records = opened(&dir, &keys);
    assert_eq!(records.diagnostics().lost(), 1);

    let skipped = DiagnosticCode::WAL_REMINDER_SKIPPED;
    let not_kept = DiagnosticLog::not_kept();
    log::write_code(|entry| not_kept.append(entry), skipped);
    drop(not_kept);

    // A panic while the log is in use shuts it (ERR-01).
    let key = DataKey::from_bytes([0x5A; 32]).diagnostic_key().unwrap();
    let shut = DiagnosticLog::open(Path::new(&root), key, SizeCap::default(), Arc::new(NoClock));
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        log::write_code(|entry| shut.append(entry), skipped);
    }));
    assert!(panicked.is_err());
    log::write_code(|entry| shut.append(entry), skipped);
    assert_eq!(shut.lost(), 1);

    // Nor can it take the mark for a boot log that can't be read.
    let folder = Path::new(&root).join("both");
    for name in [BOOT_FILE, DIAGNOSTIC_FILE] {
        std::fs::create_dir_all(folder.join(name)).unwrap();
    }
    let key = DataKey::from_bytes([0x5A; 32]).diagnostic_key().unwrap();
    let clock = Arc::new(support::clock());
    let away = DiagnosticLog::open(&folder, key, SizeCap::default(), clock);
    away.take_boot_log(&BootLog::in_folder(&folder));
}

struct NoClock;

impl meep_core::clock::Clock for NoClock {
    fn now(&self) -> time::OffsetDateTime {
        panic!("no time")
    }

    fn offset_at(&self, _: time::OffsetDateTime) -> time::UtcOffset {
        time::UtcOffset::UTC
    }
}

/// A file where a kept copy's folder should be, so that the reminder about it is skipped.
fn unchecked_copy(dir: &Path) {
    let copies = dir.join(CopyFolder::Wal.name());
    std::fs::create_dir(&copies).unwrap();
    std::fs::write(copies.join(format!("pending-{}", "0".repeat(32))), b"").unwrap();
}

/// The owner's work goes on whatever becomes of the log.
#[test]
fn a_log_that_cannot_be_opened_never_fails_a_save() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    fail(&dir, "E-STORE-OPEN-FAILED");
    std::fs::create_dir(dir.join(DIAGNOSTIC_FILE)).unwrap();
    let records = opened(&dir, &keys);
    save(&records);
    assert_eq!(records.list(None).len(), 1);
    assert_eq!(records.diagnostics().read(), None);
    assert!(
        !boot_text(&dir).is_empty(),
        "what was not moved is still there"
    );
}

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

fn save(records: &Records) {
    let address = meep_core::address::Address::parse(NOTES).unwrap();
    records.register_address(address).unwrap();
    records
        .save(NOTES, b"synthetic".to_vec(), Provenance::Entered, vec![])
        .unwrap();
}

/// Something else under the boot log's name is not Meep's to remove, and stops nothing.
#[test]
fn a_boot_log_that_cannot_be_read_stops_no_start() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    std::fs::create_dir(dir.join(BOOT_FILE)).unwrap();
    let records = opened(&dir, &keys);
    save(&records);
    assert_eq!(records.diagnostics().lost(), 1);
    assert!(dir.join(BOOT_FILE).is_dir());
}

/// What a boot log that can't be read holds is missing from the Diagnostic log, so the log says so, once for
/// each opened store: before the next entry, or as the store closes. A later start that can read it says nothing.
#[test]
fn a_boot_log_that_cannot_be_read_is_marked_as_a_gap() {
    for with_entry in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let dir = made(root.path(), &keys);
        std::fs::create_dir(dir.join(BOOT_FILE)).unwrap();
        let records = opened(&dir, &keys);
        let mut left = vec![("E-LOG-ENTRIES-LOST", false)];
        if with_entry {
            write_stale(&records);
            left.push(("E-RECORD-STALE", false));
            assert_eq!(logged(&records), left, "before the entry");
        }
        drop(records);

        std::fs::remove_dir(dir.join(BOOT_FILE)).unwrap();
        for start in ["the next", "a healthy one"] {
            let records = opened(&dir, &keys);
            assert_eq!(logged(&records), left, "{start}, {with_entry}");
            assert_eq!(records.diagnostics().lost(), 0);
        }
    }
}

/// The least that can be kept: with nothing to log there is no log.
#[test]
fn a_start_with_nothing_to_log_makes_no_file() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let before = names(&dir);
    let records = opened(&dir, &keys);
    assert!(records.diagnostics().read().unwrap().entries.is_empty());
    assert!(!dir.join(DIAGNOSTIC_FILE).exists());
    drop(records);
    assert_eq!(names(&dir), before);
}

#[test]
fn a_start_with_nothing_new_to_log_leaves_the_log_as_it_is() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    fail(&dir, "E-STORE-OPEN-FAILED");
    drop(opened(&dir, &keys));
    let (before, log) = (
        names(&dir),
        std::fs::read(dir.join(DIAGNOSTIC_FILE)).unwrap(),
    );
    drop(opened(&dir, &keys));
    assert_eq!(names(&dir), before);
    assert!(std::fs::read(dir.join(DIAGNOSTIC_FILE)).unwrap() == log);
}

/// No change to the store's own format: a store written before the log existed (the pinned fixture)
/// opens, keeps its records, tables and version, and gets the log as a file beside it.
#[test]
fn a_store_from_before_the_log_opens_unchanged_with_a_log_beside_it() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sqlcipher-4.20/closed");
    std::fs::copy(
        fixture.join(support::STORE_FILE),
        dir.join(support::STORE_FILE),
    )
    .unwrap();
    // The fixture's synthetic key (its README).
    let data_key: [u8; 32] = core::array::from_fn(|i| 0xA0 + u8::try_from(i).unwrap());
    let schema = |dir: &Path| -> Vec<String> {
        let conn = support::keyed(dir, &data_key);
        let mut all = conn
            .prepare("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
            .unwrap();
        let rows = all.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    let before = schema(dir);
    let keys = Keys::new();
    let key = DataKey::from_bytes(data_key);
    let store = Store::open(dir, &key.db_key().unwrap()).unwrap();
    let header = store.header().unwrap();
    drop(store);
    slots::create(
        dir,
        &header.store_id,
        &key,
        &KeychainKey::from_bytes(KEYCHAIN_KEY),
        &RecoveryKey::from_bytes(RECOVERY_KEY),
        &support::clock(),
    )
    .unwrap();
    keys.set(&header.store_id, &KeychainKey::from_bytes(KEYCHAIN_KEY))
        .unwrap();
    fail(dir, "E-STORE-OPEN-FAILED");

    let records = opened(dir, &keys);
    assert_eq!(logged(&records), [("E-STORE-OPEN-FAILED", true)]);
    assert_eq!(records.list(None).len(), 3);
    drop(records);
    assert!(dir.join(DIAGNOSTIC_FILE).exists());
    assert_eq!(schema(dir), before);
    let store = Store::open(dir, &key.db_key().unwrap()).unwrap();
    assert_eq!(store.header().unwrap(), header);
}

/// A kept copy that could not be checked is no reason to stop a start, and is in the log.
#[test]
fn a_skipped_reminder_about_a_kept_copy_is_logged() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    unchecked_copy(&dir);
    let records = opened(&dir, &keys);
    assert_eq!(logged(&records), [("W-WAL-REMINDER-SKIPPED", false)]);
}

/// The cap is a setting the shell can give before it opens the records.
#[test]
fn the_cap_reaches_the_log() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let records = open_store(start(&dir, &keys, Recovery::NotGiven).unwrap())
        .with_diagnostic_cap(SizeCap::new(0))
        .into_records(Arc::new(support::clock()))
        .unwrap();
    for _ in 0..5000 {
        log::write_code(
            |entry| records.diagnostics().append(entry),
            DiagnosticCode::LOG_ENTRIES_LOST,
        );
    }
    let bytes = std::fs::metadata(dir.join(DIAGNOSTIC_FILE)).unwrap().len();
    assert!(bytes <= SizeCap::MIN_BYTES, "{bytes}");
}

/// The line of a panic (ERR-01 item 1) keeps its place in the Diagnostic log. Two in one second are two.
#[test]
fn a_panics_place_moves_into_the_log() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let places = ["crates/meep-web/src/start.rs:7", "<dep>"];
    let lines = places.map(|place| format!("{} E-PANIC {place}\n", support::CREATED_AT));
    std::fs::write(dir.join(BOOT_FILE), lines.concat()).unwrap();
    // A line that another failure adds before the unlock takes nothing away.
    fail(&dir, "E-STORE-OPEN-FAILED");
    assert!(boot_text(&dir).starts_with(&lines.concat()));

    let records = opened(&dir, &keys);
    let reading = records.diagnostics().read().unwrap();
    let logged: Vec<_> = reading
        .entries
        .iter()
        .map(|l| (l.entry.event().code(), l.entry.place().map(|p| p.as_str())))
        .collect();
    let mut moved = places.map(|place| ("E-PANIC", Some(place))).to_vec();
    moved.push(("E-STORE-OPEN-FAILED", None));
    assert_eq!(logged, moved);
}

/// The boot log is plain text that anyone can change. A place that Meep does not write, or one behind
/// another code, brings nothing into the Diagnostic log.
#[test]
fn a_line_with_another_text_for_a_place_does_not_read() {
    for rest in [
        "E-PANIC /home/bob/x.rs:1",
        "E-PANIC canary-user-name",
        "E-PANIC <dep> more",
        "E-PANIC ",
        "E-STORE-OPEN-FAILED crates/meep-web/src/start.rs:7",
    ] {
        let root = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let dir = made(root.path(), &keys);
        let line = format!("{} {rest}\n", support::CREATED_AT);
        std::fs::write(dir.join(BOOT_FILE), line).unwrap();
        assert_eq!(
            logged(&opened(&dir, &keys)),
            [("E-LOG-ENTRIES-LOST", false)],
            "{rest}"
        );
    }
}

/// The time reads, but UTC can't hold it. The line counts as damaged like any other, and a start or another
/// failure beside it goes on.
#[test]
fn a_line_with_an_impossible_time_stops_nothing() {
    for time in ["9999-12-31T23:59:59-01:00", "0000-01-01T00:00:00+01:00"] {
        for rest in ["x", "E-STORE-TOO-NEW"] {
            let root = tempfile::tempdir().unwrap();
            let keys = Keys::new();
            let dir = made(root.path(), &keys);
            let line = format!("{time} {rest}\n");
            std::fs::write(dir.join(BOOT_FILE), &line).unwrap();
            let records = opened(&dir, &keys);
            assert_eq!(logged(&records), [("E-LOG-ENTRIES-LOST", false)], "{line}");
            assert_eq!(records.diagnostics().lost(), 1, "{line}");
            drop(records);

            std::fs::write(dir.join(BOOT_FILE), &line).unwrap();
            fail(&dir, "E-STORE-OPEN-FAILED");
            let left = ["E-LOG-ENTRIES-LOST", "E-STORE-OPEN-FAILED"]
                .map(|code| format!("{} {code}\n", support::CREATED_AT));
            assert_eq!(boot_text(&dir), left.concat(), "{line}");
        }
    }
}
