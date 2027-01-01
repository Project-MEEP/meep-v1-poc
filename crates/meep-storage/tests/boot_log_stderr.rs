//! A log that takes nothing (spec 002 T132; LOG-01): the codes still come out on standard error. The
//! test starts a child process and stands alone for that reason, as `wal_open_crash.rs` does: on
//! macOS and Linux a child shares every open lock file of this program between fork and exec, so
//! another test's store may look open (`AlreadyOpen`) for that moment. That is the likely cause
//! (a hypothesis) of one failure of `a_boot_log_that_cannot_be_read_is_marked_as_a_gap` in
//! `boot_log.rs` on macOS, which did not come back when the same code ran again.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::CopyFolder;
use meep_core::log::{self, DiagnosticCode};
use meep_storage::boot_log::{BOOT_FILE, BootLog};
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, SizeCap};
use meep_storage::keys::DataKey;
use meep_storage::records::Records;
use meep_storage::startup::Recovery;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use support::startup_kit::{Keys, made_store, open_store, start};

/// A folder name that must never reach a log, as a user name in a real path must not.
const CANARY: &str = "canary-user-name";

/// A made store in a folder with the canary in its path.
fn made(root: &Path, keys: &Keys) -> PathBuf {
    let dir = root.join(CANARY);
    std::fs::create_dir(&dir).unwrap();
    made_store(&dir, keys);
    dir
}

fn opened(dir: &Path, keys: &Keys) -> Records {
    open_store(start(dir, keys, Recovery::NotGiven).unwrap())
        .into_records(Arc::new(support::clock()))
        .unwrap()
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
