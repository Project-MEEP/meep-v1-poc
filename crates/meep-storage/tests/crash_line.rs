//! What a panic leaves behind (spec 002 T133, FR-050; ERR-01 item 1, LOG-01 items 3 and 9;
//! contracts/logging.md, "A panic"): one line with the time, the code and the place in Meep's own code,
//! and nothing of the message on any output. The hook belongs to a whole process, so every crash is in a
//! process of its own. Synthetic values only.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(feature = "failpoints")]
#[path = "support/damage_kit.rs"]
mod damage_kit;
#[cfg(feature = "failpoints")]
#[path = "support/damaged.rs"]
mod damaged;
#[cfg(feature = "failpoints")]
#[path = "support/prepare_kit.rs"]
mod kit;
#[path = "support/restore_kit.rs"]
mod restore_kit;
mod support;

use meep_core::clock::parse_rfc3339;
use meep_core::log::{self, DiagnosticCode};
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::crash_line;
use meep_storage::diagnostic::{DiagnosticLog, SizeCap};
use meep_storage::keychain::KeyStore;
use meep_storage::keys::DataKey;
use meep_storage::lock::{self, LockOutcome, StoreLock};
use meep_storage::restore::record::{self, Phase};
use meep_storage::startup::{self, CREATING_FILE, FolderOutcome, Recovery, Started};
use std::fmt;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use support::startup_kit::{Keys, files, made_store, names, open_store, start};

/// In every panic's message, and the name of the store folder, as a user name in a real path is.
const CANARY: &str = "canary-owner-content";

const FOLDER_ENV: &str = "MEEP_TEST_CRASH_FOLDER";
const CRASH_ENV: &str = "MEEP_TEST_CRASH";

/// The line of the panic in `boom`.
const BOOM_AT: u32 = line!() + 2;
fn boom() -> ! {
    panic!("{CANARY}")
}

/// Caught, so that the test program can go on; the hook runs before that, as it does before a release
/// build ends.
fn crash() {
    assert!(catch_unwind(|| boom()).is_err());
}

fn lock_of(dir: &Path) -> StoreLock {
    match lock::acquire(dir) {
        LockOutcome::Acquired(lock) => lock,
        other => panic!("{other:?}"),
    }
}

/// The program that crashes in the ways the tests below ask for.
#[test]
#[ignore = "run by the tests below, in a process of its own"]
fn a_program_that_crashes() {
    let (Some(dir), Ok(how)) = (std::env::var_os(FOLDER_ENV), std::env::var(CRASH_ENV)) else {
        return;
    };
    let dir = Path::new(&dir);
    crash_line::install();
    match how.as_str() {
        "with no lock" => {
            crash();
            drop(lock_of(dir));
            crash();
        }
        "with the lock" => {
            let _lock = lock_of(dir);
            crash();
        }
        "with the hook set twice" => {
            crash_line::install();
            let _lock = lock_of(dir);
            crash();
        }
        "in three threads" => {
            let _lock = lock_of(dir);
            let threads = [(); 3].map(|()| std::thread::spawn(crash));
            assert!(threads.into_iter().all(|thread| thread.join().is_ok()));
        }
        "in the standard library" => {
            let _lock = lock_of(dir);
            assert!(catch_unwind(|| Unprintable.to_string()).is_err());
        }
        "with an open store" => {
            let keys = Keys::new();
            made_store(dir, &keys);
            let records = open_store(start(dir, &keys, Recovery::NotGiven).unwrap())
                .into_records(Arc::new(support::clock()))
                .unwrap();
            crash();
            drop(records);
        }
        "before, while and after the store is open" => {
            let keys = Keys::new();
            keys.set_computer_id(&restore_kit::THIS).unwrap();
            made_store(dir, &keys);
            let FolderOutcome::Locked(folder) = startup::try_lock(dir).unwrap() else {
                panic!("not locked");
            };
            crash();
            let clock = support::clock();
            let started = startup::start_holding(folder, &keys, Recovery::NotGiven, &clock);
            let records = open_store(started.unwrap())
                .into_records(Arc::new(clock))
                .unwrap();
            crash();
            let _lock = records.close().unwrap();
            crash();
        }
        "before and after a first run is confirmed" => {
            let Started::Created { mut setup } =
                start(dir, &Keys::new(), Recovery::NotGiven).unwrap()
            else {
                panic!("no first run");
            };
            crash();
            let printed = setup.show_once().unwrap().printed();
            let _open = setup.confirm_first_run(&printed).unwrap();
            crash();
        }
        #[cfg(feature = "failpoints")]
        "while a restore is prepared, and after it is cancelled" => {
            let kit = kit::Kit::new();
            let prepared = prepared(&kit);
            assert!(!kit.restore_names().is_empty());
            crash();
            assert_eq!(boot_lines(&kit.dir), [""; 0]);
            let _open = prepared.cancel().reopened.unwrap().unwrap();
            crash();
            assert_eq!(boot_lines(&kit.dir), [boom_line()]);
        }
        #[cfg(feature = "failpoints")]
        "with an open store whose restore has a step left" => {
            use meep_core::failpoint::{Action, armed};
            let kit = kit::Kit::new();
            let prepared = prepared(&kit);
            let shown = prepared.recovery_key().printed();
            let confirmed = prepared.confirm_recovery_key(&shown).unwrap();
            let full = Action::Error(std::io::ErrorKind::StorageFull);
            let step = armed("restore.safety.moved", full);
            let restored = meep_storage::restore::restore_commit(prepared, confirmed);
            drop(step);
            let open = restored.ok().unwrap().open.unwrap();
            assert!(open.restore_finish_pending());
            crash();
            assert_eq!(boot_lines(&kit.dir), [""; 0]);
        }
        "with two stores' locks, the second one released" => {
            let second_root = tempfile::tempdir().unwrap();
            let first = lock_of(dir);
            let second = lock_of(second_root.path());
            crash();
            assert_eq!(boot_lines(dir), [""; 0]);
            assert_eq!(boot_lines(second_root.path()), [boom_line()]);
            drop(second);
            crash();
            assert_eq!(boot_lines(dir), [""; 0]);
            assert_eq!(boot_lines(second_root.path()), [boom_line()]);
            // The second folder is held again, and the first lock goes while it is: that must not clear it.
            let again = lock_of(second_root.path());
            drop(first);
            crash();
            assert_eq!(boot_lines(dir), [""; 0]);
            assert_eq!(boot_lines(second_root.path()), [boom_line(), boom_line()]);
            drop(again);
        }
        #[cfg(feature = "failpoints")]
        "with a damaged store that is only viewed, beside unfinished work" => {
            use meep_storage::damaged::{Unlock, View, view_fixture};
            let f = damaged::Fixture::new(damaged::Case::History);
            let startup::FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap()
            else {
                panic!("not locked");
            };
            let View::Damaged(session) =
                view_fixture(folder, Unlock::Keychain(&f.kit.keys), |_| vec![]).unwrap()
            else {
                panic!("expected a damaged session");
            };
            // Beside nothing unfinished the view's lock takes the line, so it is held.
            crash();
            assert_eq!(boot_lines(&f.kit.dir), [boom_line()]);
            // The view is over its restore check: what stands beside it now is unfinished work.
            std::fs::create_dir(f.kit.dir.join("restore.old")).unwrap();
            crash();
            assert_eq!(boot_lines(&f.kit.dir), [boom_line()]);
            drop(session);
        }
        #[cfg(feature = "failpoints")]
        "with a store viewed on a drive that fails" => {
            use meep_core::failpoint::{Action, armed};
            let f = damaged::Fixture::new(damaged::Case::History);
            let fails = armed("damaged.hash", Action::Error(std::io::ErrorKind::Other));
            let clock = f.kit.clock.as_ref();
            let started = startup::start(&f.kit.dir, &f.kit.keys, Recovery::NotGiven, clock);
            drop(fails);
            let open = open_store(started.unwrap());
            assert_eq!(open.offered(), startup::Offered::ViewOnly);
            crash();
            assert_eq!(boot_lines(&f.kit.dir), [""; 0]);
            drop(open);
        }
        "while the log is in use" => {
            let _lock = lock_of(dir);
            let key = DataKey::from_bytes([0x5A; 32]).diagnostic_key().unwrap();
            let log = DiagnosticLog::open(dir, key, SizeCap::default(), Arc::new(BrokenClock));
            let append = || log.append(log::write_code(|e| e, DiagnosticCode::LOG_ENTRIES_LOST));
            assert!(catch_unwind(std::panic::AssertUnwindSafe(append)).is_err());
        }
        other => panic!("no such crash: {other}"),
    }
}

/// The restore of a backup of `kit`'s own store, ready for its commit: the store is closed, its lock held.
#[cfg(feature = "failpoints")]
fn prepared(kit: &kit::Kit) -> meep_storage::restore::Prepared<'_> {
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let bytes = kit::backup(&records);
    let pin = kit::pin(&records, &bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn meep_core::fragment::BackupFragment; 2] = [&notes, &tasks];
    let mut source = std::io::Cursor::new(bytes);
    let mut import = meep_backup::restore_import::StreamingImport::new(&mut source, &fragments);
    meep_storage::restore::restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &kit::Plenty,
    )
    .unwrap()
}

/// The log asks for the time while it holds its own lock.
struct BrokenClock;

impl meep_core::clock::Clock for BrokenClock {
    fn now(&self) -> time::OffsetDateTime {
        boom()
    }

    fn offset_at(&self, _: time::OffsetDateTime) -> time::UtcOffset {
        time::UtcOffset::UTC
    }
}

/// `to_string` panics in the standard library's own file.
struct Unprintable;

impl fmt::Display for Unprintable {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Err(fmt::Error)
    }
}

/// A store folder with the canary in its path.
fn folder(root: &tempfile::TempDir) -> PathBuf {
    let dir = root.path().join(CANARY);
    std::fs::create_dir(&dir).unwrap();
    dir
}

/// Crash as `how` says in a program of its own, and give what it wrote to standard error. Nothing it wrote
/// anywhere, its own test report included, holds the message or a path of this computer. The default hook
/// would print both here: nothing captures it, and it is asked for a backtrace.
fn crashed(dir: &Path, how: &str) -> String {
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["a_program_that_crashes", "--exact", "--ignored"])
        .arg("--nocapture")
        .env(FOLDER_ENV, dir)
        .env(CRASH_ENV, how)
        .env("RUST_BACKTRACE", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let output = support::ended_in_time(child);
    let said = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{how}: {said}{errors}"
    );
    let sources = env!("CARGO_MANIFEST_DIR");
    for private in [CANARY, sources, "library/", "library\\"] {
        let private = private.as_bytes();
        assert!(!support::contains(&output.stdout, private), "{how}: {said}");
        assert!(
            !support::contains(&output.stderr, private),
            "{how}: {errors}"
        );
        for (_, content) in files(dir) {
            assert!(!support::contains(&content, private), "{how}");
        }
    }
    errors.replace("\r\n", "\n")
}

/// What a crash line says after its time, for the panic in `boom`.
fn boom_line() -> String {
    format!("E-PANIC crates/meep-storage/tests/crash_line.rs:{BOOM_AT}")
}

/// The lines of the boot log without their times, each of which is one.
fn boot_lines(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(BOOT_FILE)).unwrap_or_default();
    text.lines()
        .map(|line| {
            let (at, rest) = line.split_once(' ').unwrap();
            assert!(at.len() == 20 && parse_rfc3339(at).is_ok(), "{at}");
            rest.to_owned()
        })
        .collect()
}

/// Before a store is opened, but with its lock: the exact line, once, and nothing on standard error.
#[test]
fn a_panic_leaves_one_line_of_a_time_a_code_and_a_place() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    assert_eq!(crashed(&dir, "with the lock"), "");
    assert_eq!(boot_lines(&dir), [boom_line()]);
    assert_eq!(names(&dir), [BOOT_FILE, lock::LOCK_FILE]);
}

#[test]
fn a_hook_set_twice_writes_one_line() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    assert_eq!(crashed(&dir, "with the hook set twice"), "");
    assert_eq!(boot_lines(&dir), [boom_line()]);
}

/// Without the lock the folder may be another program's, so nothing is written there: neither before the
/// lock is taken nor after it is released.
#[test]
fn a_panic_without_the_stores_lock_goes_to_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    let said = crashed(&dir, "with no lock");
    assert_eq!(said, format!("{}\n", boom_line()).repeat(2));
    assert_eq!(names(&dir), [lock::LOCK_FILE]);
}

/// The boot log is read again for every line, and anyone can write in it. A time there that UTC can't hold is
/// a line that does not read, never a second panic, which would end the program.
#[test]
fn a_panic_beside_a_line_with_an_impossible_time_leaves_its_line() {
    for time in ["9999-12-31T23:59:59-01:00", "0000-01-01T00:00:00+01:00"] {
        let root = tempfile::tempdir().unwrap();
        let dir = folder(&root);
        std::fs::write(dir.join(BOOT_FILE), format!("{time} x\n")).unwrap();
        assert_eq!(crashed(&dir, "with the lock"), "", "{time}");
        let left = ["E-LOG-ENTRIES-LOST".to_owned(), boom_line()];
        assert_eq!(boot_lines(&dir), left, "{time}");
    }
}

/// The Diagnostic log takes it over at the next start (`boot_log.rs`).
#[test]
fn a_panic_with_an_open_store_goes_to_the_boot_log() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    assert_eq!(crashed(&dir, "with an open store"), "");
    assert_eq!(boot_lines(&dir), [boom_line()]);
}

/// What a finished restore leaves can stay for good, and holds no line back while the store is open (owner,
/// 2026-12-31). The same folder holds it back before the store opens and after it closes: it is the open store
/// that counts, not what the folder shows.
#[test]
fn a_panic_with_an_open_store_leaves_its_line_beside_a_finished_restore() {
    let done = restore_kit::record(3, Phase::Done, restore_kit::OTHER);
    let leftovers = [
        ("restore.old", None),
        ("restore.staging", None),
        ("store.restore.3", Some(record::encode(&done).unwrap())),
    ];
    for (name, content) in leftovers {
        let root = tempfile::tempdir().unwrap();
        let dir = folder(&root);
        match content {
            Some(content) => std::fs::write(dir.join(name), content).unwrap(),
            None => std::fs::create_dir(dir.join(name)).unwrap(),
        }
        let said = crashed(&dir, "before, while and after the store is open");
        assert!(dir.join(name).exists(), "{name}");
        assert_eq!(said, format!("{}\n", boom_line()).repeat(2), "{name}");
        assert_eq!(boot_lines(&dir), [boom_line()], "{name}");
    }
}

/// The new store is open, but its marker is evidence until the owner has typed the key back.
#[test]
fn a_panic_during_a_first_run_leaves_no_line_until_it_is_confirmed() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    let said = crashed(&dir, "before and after a first run is confirmed");
    assert_eq!(said, format!("{}\n", boom_line()));
    assert_eq!(boot_lines(&dir), [boom_line()]);
}

/// The lock that the open store had is held by the restore, whose record is not done. Undone, it holds
/// nothing back.
#[cfg(feature = "failpoints")]
#[test]
fn a_panic_during_a_restore_leaves_no_line() {
    let root = tempfile::tempdir().unwrap();
    let how = "while a restore is prepared, and after it is cancelled";
    assert_eq!(crashed(&folder(&root), how), format!("{}\n", boom_line()));
}

/// The new store is open, for reading only, but only the next start finishes the restore.
#[cfg(feature = "failpoints")]
#[test]
fn a_panic_beside_a_restore_with_a_step_left_leaves_no_line() {
    let root = tempfile::tempdir().unwrap();
    let how = "with an open store whose restore has a step left";
    assert_eq!(crashed(&folder(&root), how), format!("{}\n", boom_line()));
}

/// The panicking thread holds the lock of the Diagnostic log, and goes on holding it.
#[test]
fn a_panic_while_the_log_is_in_use_neither_hangs_nor_aborts() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    let said = crashed(&dir, "while the log is in use");
    // The log's own last words: its lock is poisoned, so it could not keep that entry.
    assert_eq!(said, "E-LOG-ENTRIES-LOST\n");
    assert_eq!(boot_lines(&dir), [boom_line()]);
}

#[test]
fn threads_that_panic_together_leave_a_line_each() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    assert_eq!(crashed(&dir, "in three threads"), "");
    assert_eq!(boot_lines(&dir), [boom_line(), boom_line(), boom_line()]);
}

/// The standard library's file has a path of the computer, or of the one that built it.
#[test]
fn a_panic_outside_meeps_own_code_has_no_file() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    assert_eq!(crashed(&dir, "in the standard library"), "");
    assert_eq!(boot_lines(&dir), ["E-PANIC <dep>"]);
}

/// An unfinished first run or restore is evidence for the next start (contracts/ports.md, start-up).
#[test]
fn a_panic_writes_nothing_beside_unfinished_work() {
    for trace in [CREATING_FILE, "store.restore.3"] {
        let root = tempfile::tempdir().unwrap();
        let dir = folder(&root);
        std::fs::write(dir.join(trace), b"").unwrap();
        let said = crashed(&dir, "with the lock");
        assert_eq!(said, format!("{}\n", boom_line()), "{trace}");
        let mut left = [trace, lock::LOCK_FILE];
        left.sort_unstable();
        assert_eq!(names(&dir), left);
    }
}

#[test]
fn a_panic_whose_line_cannot_be_written_goes_to_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    std::fs::create_dir(dir.join(BOOT_FILE)).unwrap();
    let said = crashed(&dir, "with the lock");
    assert_eq!(said, format!("{}\n", boom_line()));
    assert!(dir.join(BOOT_FILE).is_dir());
}

/// The first store's panic after the second store's lock is gone. The program never holds two locks at once; if
/// it does, only the last one's folder is known, and when that lock goes, none is.
#[test]
fn a_second_stores_lock_takes_the_first_ones_panic_line_and_then_leaves_it_to_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let dir = folder(&root);
    let said = crashed(&dir, "with two stores' locks, the second one released");
    assert_eq!(said, format!("{}\n", boom_line()));
    assert_eq!(names(&dir), [lock::LOCK_FILE]);
}

/// DMG-02 (owner, 2027-01-01): nothing is written beside a store that is viewed on a drive that fails.
#[cfg(feature = "failpoints")]
#[test]
fn a_panic_with_a_store_viewed_on_a_drive_that_fails_goes_to_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let how = "with a store viewed on a drive that fails";
    assert_eq!(crashed(&folder(&root), how), format!("{}\n", boom_line()));
}

/// A damaged store that is only viewed (`damaged::Session`) holds the lock but does not count as open, so
/// what stands beside it counts as it does before a start (logging.md, "A panic beside unfinished work").
#[cfg(feature = "failpoints")]
#[test]
fn a_panic_with_a_damaged_store_only_viewed_beside_unfinished_work_leaves_no_line() {
    let root = tempfile::tempdir().unwrap();
    let how = "with a damaged store that is only viewed, beside unfinished work";
    assert_eq!(crashed(&folder(&root), how), format!("{}\n", boom_line()));
}
