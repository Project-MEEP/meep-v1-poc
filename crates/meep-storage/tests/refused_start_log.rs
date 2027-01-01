//! What a refused start writes to the boot log, and when it writes nothing (spec 002 T133; LOG-01
//! item 3, FR-046; contracts/ports.md, start-up). Synthetic values only.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Cause, Error};
use meep_core::log::Level;
use meep_storage::boot_log::{BOOT_CAP_BYTES, BOOT_FILE};
use meep_storage::diagnostic::DIAGNOSTIC_FILE;
use meep_storage::lock::{self, LockOutcome};
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots;
use meep_storage::startup::{CREATING_FILE, Recovery, Refusal, Started};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use support::startup_kit::{Keys, files, made_store, names, open_store, start};

/// A folder name that must never reach a log, as a user name in a real path must not.
const CANARY: &str = "canary-user-name";

/// A made store in a folder with the canary in its path.
fn made(root: &Path, keys: &Keys) -> PathBuf {
    let dir = root.join(CANARY);
    std::fs::create_dir(&dir).unwrap();
    made_store(&dir, keys);
    dir
}

/// A made store without its slot file, which no start opens.
fn made_without_slots(root: &Path, keys: &Keys) -> PathBuf {
    let dir = made(root, keys);
    std::fs::remove_file(dir.join(slots::SLOTS_FILE)).unwrap();
    dir
}

/// Take the slot file away, so that a start fails with `E-STORE-OPEN-FAILED`, and put it back.
fn failed_start(dir: &Path, keys: &Keys) {
    let (slots, away) = (dir.join(slots::SLOTS_FILE), dir.join("away"));
    std::fs::rename(&slots, &away).unwrap();
    let refused = start(dir, keys, Recovery::NotGiven).err();
    std::fs::rename(&away, &slots).unwrap();
    assert_eq!(
        refused,
        Some(Refusal::Failed(Error::StoreOpenFailed {
            cause: Cause::None
        }))
    );
}

/// The refusal of a start that must fail, with a registered code and not by asking for a key.
fn failure(dir: &Path, keys: &Keys) -> Error {
    match start(dir, keys, Recovery::NotGiven).err() {
        Some(Refusal::Failed(error)) => error,
        other => panic!("{other:?}"),
    }
}

fn opened(dir: &Path, keys: &Keys) -> Records {
    open_store(start(dir, keys, Recovery::NotGiven).unwrap())
        .into_records(Arc::new(support::clock()))
        .unwrap()
}

fn boot_text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(BOOT_FILE)).unwrap_or_default()
}

fn line(code: &str) -> String {
    format!("{} {code}\n", support::CREATED_AT)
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

/// The exact bytes: nothing but the time and the code, whatever the path or the cause was. No other
/// file changes, and no encrypted log is made for a store that never opened.
#[test]
fn a_failed_start_leaves_one_line_of_a_time_and_a_code() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made_without_slots(root.path(), &keys);
    let mut expected = files(&dir);
    failure(&dir, &keys);
    let one = line("E-STORE-OPEN-FAILED");
    assert_eq!(boot_text(&dir), one);
    failure(&dir, &keys);
    expected.push((dir.join(BOOT_FILE), one.repeat(2).into_bytes()));
    expected.sort();
    assert!(files(&dir) == expected, "{:?}", names(&dir));
}

/// The code is the refusal's own, and what was wrong stays out of the line.
#[test]
fn the_line_names_the_refusal_and_nothing_of_its_cause() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    std::fs::write(dir.join(slots::SLOTS_FILE), CANARY).unwrap();
    assert!(matches!(
        failure(&dir, &keys),
        Error::StoreOpenFailed { .. }
    ));
    std::fs::remove_file(dir.join(support::STORE_FILE)).unwrap();
    assert_eq!(failure(&dir, &keys), Error::StoreMissing);
    assert_eq!(
        boot_text(&dir),
        [line("E-STORE-OPEN-FAILED"), line("E-STORE-MISSING")].concat()
    );
}

#[test]
fn after_unlock_the_lines_are_in_the_encrypted_log_and_the_boot_log_is_empty() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    failed_start(&dir, &keys);
    failed_start(&dir, &keys);
    assert!(!dir.join(DIAGNOSTIC_FILE).exists());
    let records = opened(&dir, &keys);
    // Two failures in one second are two entries.
    let moved = [("E-STORE-OPEN-FAILED", true); 2];
    assert_eq!(logged(&records), moved);
    let first = &records.diagnostics().read().unwrap().entries[0];
    assert_eq!(first.at, support::CREATED_AT);
    assert_eq!(first.entry.level(), Level::Error);
    assert_eq!(first.entry.cause(), Cause::None);
    assert!(!dir.join(BOOT_FILE).exists());
}

/// A start that finds another Meep running is no failure of this one, and its folder is that
/// program's: it writes nothing, not even the boot log. (Owner, 2026-12-30: every other refused
/// start leaves a line, contracts/logging.md; before that decision this test held for the
/// refusals that ask for a key too, and it was changed on purpose.)
#[test]
fn a_start_that_finds_meep_open_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let before = names(&dir);
    // Windows lets nobody read the lock file while it is held, so only the names are compared then.
    let LockOutcome::Acquired(running) = lock::acquire(&dir) else {
        panic!("the folder is free");
    };
    let second = start(&dir, &keys, Recovery::NotGiven).err();
    assert_eq!(second, Some(Refusal::AlreadyOpen));
    assert_eq!(names(&dir), before);
    drop(running);
}

/// The refusals that ask for a key or cannot reach the keychain, each with the code it leaves: a
/// wrong key has the code of a key that does not open the store, the others have codes of their own.
fn key_refusals(wrong: &RecoveryKey) -> [(Refusal, &'static str, bool, Recovery<'_>); 4] {
    [
        (
            Refusal::NeedsRecoveryKey,
            "E-STORE-NEEDS-RECOVERY-KEY",
            false,
            Recovery::NotGiven,
        ),
        (
            Refusal::LostBothKeys,
            "E-STORE-LOST-BOTH-KEYS",
            false,
            Recovery::Lost,
        ),
        (
            Refusal::WrongKey,
            "E-STORE-KEY-REJECTED",
            false,
            Recovery::Key(wrong),
        ),
        (
            Refusal::KeychainUnreachable,
            "E-STORE-KEYCHAIN-UNREACHABLE",
            true,
            Recovery::NotGiven,
        ),
    ]
}

/// One line for each, a time and a code, with no path, user name or key text, and no other file of
/// the store changes. The boot log is the only file that is new.
#[test]
fn each_refusal_about_a_key_leaves_one_line_of_a_time_and_a_code() {
    let wrong = RecoveryKey::from_bytes([0x99; 32]);
    for (expected, code, unreachable, recovery) in key_refusals(&wrong) {
        let root = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let dir = made(root.path(), &keys);
        let none = Keys::new();
        none.refuse_get.set(unreachable);
        let mut after = files(&dir);
        assert_eq!(start(&dir, &none, recovery).err(), Some(expected.clone()));
        assert_eq!(boot_text(&dir), line(code), "{expected:?}");
        after.push((dir.join(BOOT_FILE), line(code).into_bytes()));
        after.sort();
        assert!(files(&dir) == after, "{expected:?}: {:?}", names(&dir));
    }
}

/// The same refusal again is a second line, and the log stays within its size limit: the oldest
/// lines go, the new one stays.
#[test]
fn repeated_refusals_keep_the_boot_log_within_its_limit() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    let full =
        line("E-STORE-OPEN-FAILED").repeat(BOOT_CAP_BYTES / line("E-STORE-OPEN-FAILED").len());
    std::fs::write(dir.join(BOOT_FILE), &full).unwrap();
    let none = Keys::new();
    let refused = start(&dir, &none, Recovery::NotGiven).err();
    assert_eq!(refused, Some(Refusal::NeedsRecoveryKey));
    let text = boot_text(&dir);
    assert!(text.len() <= BOOT_CAP_BYTES, "{} bytes", text.len());
    assert!(text.ends_with(&line("E-STORE-NEEDS-RECOVERY-KEY")));
    assert!(text.lines().count() <= full.lines().count());
    assert!(!text.contains("E-LOG-ENTRIES-LOST"), "every old line read");
}

/// A boot log that cannot be written, here a folder with its name, changes nothing about the
/// refusal the owner gets, and nothing else in the store folder.
#[test]
fn a_boot_log_that_cannot_be_written_changes_no_key_refusal() {
    let wrong = RecoveryKey::from_bytes([0x99; 32]);
    for (expected, _, unreachable, recovery) in key_refusals(&wrong) {
        let root = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let dir = made(root.path(), &keys);
        std::fs::create_dir(dir.join(BOOT_FILE)).unwrap();
        let before = files(&dir);
        let none = Keys::new();
        none.refuse_get.set(unreachable);
        assert_eq!(start(&dir, &none, recovery).err(), Some(expected.clone()));
        assert!(dir.join(BOOT_FILE).is_dir(), "{expected:?}");
        assert!(files(&dir) == before, "{expected:?}: {:?}", names(&dir));
    }
}

/// A restore's record that does not read is unfinished work, so a refusal beside it writes no
/// line, whatever the refusal is.
#[test]
fn a_key_refusal_writes_nothing_beside_a_record_that_does_not_read() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    std::fs::write(dir.join("store.restore.x"), b"").unwrap();
    let before = files(&dir);
    let none = Keys::new();
    none.refuse_get.set(true);
    let refused = start(&dir, &none, Recovery::NotGiven).err();
    assert!(refused.is_some_and(|refusal| refusal != Refusal::AlreadyOpen));
    assert!(!dir.join(BOOT_FILE).exists());
    assert!(files(&dir) == before, "{:?}", names(&dir));
}

/// An unfinished first run is evidence for the next start, so nothing is added beside it.
#[test]
fn a_refusal_writes_nothing_while_a_first_run_is_unfinished() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made_without_slots(root.path(), &keys);
    std::fs::write(dir.join(CREATING_FILE), b"").unwrap();
    let before = files(&dir);
    assert_eq!(failure(&dir, &keys), Error::StoreFirstRunUnproven);
    assert!(files(&dir) == before, "{:?}", names(&dir));
}

/// Each trace of a restore alone, whether or not it reads. The same start without the trace writes
/// its line, so it is the trace that holds the line back.
#[test]
fn a_refusal_writes_nothing_while_a_restore_is_unfinished_or_that_cannot_be_told() {
    // A folder, a record that does not read, one being written, and a name that is no record's.
    let traces = [
        "restore.old/",
        "restore.staging/",
        "store.restore.3",
        "store.restore.3.tmp",
        "store.restore.x",
    ];
    for trace in traces {
        let root = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let dir = made_without_slots(root.path(), &keys);
        let folder = trace.strip_suffix('/');
        let path = dir.join(folder.unwrap_or(trace));
        if folder.is_some() {
            std::fs::create_dir(&path).unwrap();
        } else {
            std::fs::write(&path, b"").unwrap();
        }
        let before = (names(&dir), files(&dir));
        failure(&dir, &keys);
        assert!((names(&dir), files(&dir)) == before, "{trace}");

        if folder.is_some() {
            std::fs::remove_dir(&path).unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }
        let error = failure(&dir, &keys);
        assert_eq!(boot_text(&dir), line(error.diagnostic_code()), "{trace}");
    }
}

/// A first run that failed and took back all it made is not unfinished: the line says why there is
/// no store yet, stands in the way of nothing, and moves into the new store's log.
#[test]
fn a_first_run_that_was_undone_leaves_a_line_and_the_next_one_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    keys.refuse_set.set(true);
    let error = failure(dir.path(), &keys);
    assert_eq!(names(dir.path()), [BOOT_FILE, lock::LOCK_FILE]);
    assert_eq!(boot_text(dir.path()), line(error.diagnostic_code()));

    keys.refuse_set.set(false);
    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
    assert!(matches!(started, Started::Created { .. }));
    let records = open_store(started)
        .into_records(Arc::new(support::clock()))
        .unwrap();
    assert_eq!(logged(&records), [(error.diagnostic_code(), true)]);
}

/// A boot log that cannot be written changes nothing about the refusal the owner gets.
#[test]
fn a_boot_log_that_cannot_be_written_changes_no_refusal() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let dir = made(root.path(), &keys);
    std::fs::create_dir(dir.join(BOOT_FILE)).unwrap();
    failed_start(&dir, &keys);
    assert!(
        dir.join(BOOT_FILE).is_dir(),
        "nothing of another's is removed"
    );
}

const CHILD_ENV: &str = "MEEP_TEST_REFUSED_START_CHILD_ROOT";

/// Where no line may be written, the code still comes out, alone. Standard error belongs to a whole
/// process, so the start runs in one of its own.
#[test]
fn a_code_with_no_line_goes_to_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["a_start_refused_beside_a_first_run", "--exact", "--ignored"])
        .env(CHILD_ENV, root.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the child ran no test: {said}");
    let errors = String::from_utf8_lossy(&child.stderr);
    assert_eq!(errors.trim_end(), "E-STORE-FIRST-RUN-UNPROVEN");
}

#[test]
#[ignore = "run by a_code_with_no_line_goes_to_standard_error"]
fn a_start_refused_beside_a_first_run() {
    let Some(root) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    let keys = Keys::new();
    let dir = made_without_slots(Path::new(&root), &keys);
    std::fs::write(dir.join(CREATING_FILE), b"").unwrap();
    assert_eq!(failure(&dir, &keys), Error::StoreFirstRunUnproven);
}
