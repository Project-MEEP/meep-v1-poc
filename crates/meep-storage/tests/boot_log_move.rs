//! The boot log's move into the Diagnostic log, stopped at each of its steps (spec 002 T132; LOG-01
//! item 3, FR-046). A stop is a copy of the folder taken while the log is still open, as a killed
//! program leaves it. In a file of its own: an armed failpoint is process-wide. Synthetic only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::clock::{Clock, FixedClock};
use meep_core::failpoint::{Action, armed};
use meep_core::log::{DiagnosticCode, LogQuery};
use meep_storage::boot_log::{BOOT_CAP_BYTES, BOOT_FILE, BootLog};
use meep_storage::diagnostic::{DiagnosticLog, NoPage, SizeCap};
use meep_storage::keys::DataKey;
use meep_storage::lock::{self, LockOutcome};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use time::Duration;

/// The tests here share the names they arm, so they run one at a time.
fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    // A test that failed while it held this has nothing half-done in it.
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn clock_after(seconds: i64) -> FixedClock {
    FixedClock::new(support::clock().now() + Duration::seconds(seconds))
}

fn fail_at(dir: &Path, second: i64, code: &str) {
    let LockOutcome::Acquired(lock) = lock::acquire(dir) else {
        panic!("the folder is free");
    };
    let code = DiagnosticCode::find(code).unwrap();
    BootLog::in_folder(dir)
        .append(&lock, clock_after(second).now(), code)
        .unwrap();
}

fn unlock(dir: &Path) -> DiagnosticLog {
    unlock_at(dir, Arc::new(support::clock()))
}

fn unlock_at(dir: &Path, clock: Arc<FixedClock>) -> DiagnosticLog {
    let key = DataKey::from_bytes([0x5A; 32]).diagnostic_key().unwrap();
    let log = DiagnosticLog::open(dir, key, SizeCap::default(), clock);
    log.take_boot_log(&BootLog::in_folder(dir));
    log
}

/// Every entry as `<time> <code>`, all of them from the boot log.
fn moved(log: &DiagnosticLog) -> Vec<String> {
    let reading = log.read().unwrap();
    assert_eq!(reading.left_out, 0);
    assert!(reading.entries.iter().all(|logged| logged.from_boot_log));
    reading
        .entries
        .iter()
        .map(|logged| format!("{} {}", logged.at, logged.entry.event().code()))
        .collect()
}

fn lines(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(BOOT_FILE)).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// Unlock `dir` with a stop at `step`, and give the folder as the stop left it.
fn stopped_at(step: &str, kind: ErrorKind, dir: &Path) -> tempfile::TempDir {
    let left = tempfile::tempdir().unwrap();
    let stop = armed(step, Action::Error(kind));
    let still_open = unlock(dir);
    for item in std::fs::read_dir(dir).unwrap() {
        let item = item.unwrap();
        // The shared memory is rebuilt from the write-ahead log after a crash.
        if !item.file_name().to_string_lossy().ends_with("-shm") {
            std::fs::copy(item.path(), left.path().join(item.file_name())).unwrap();
        }
    }
    drop(still_open);
    drop(stop);
    left
}

/// The steps in order, and whether the boot log is still there after a stop at each.
const STEPS: [(&str, bool); 3] = [
    ("diagnostic.append", true),
    ("boot.moved", true),
    ("boot.cleared", false),
];

/// Two failures in one second, one later: three entries, each once, whatever step was the last. And
/// what fails between the stop and the next unlock is added once, a repeat of an old line included.
#[test]
fn a_move_stopped_at_any_step_neither_loses_nor_doubles_an_entry() {
    let _alone = alone();
    for (step, still_there) in STEPS {
        let dir = tempfile::tempdir().unwrap();
        for (second, code) in [
            (0, "E-STORE-OPEN-FAILED"),
            (0, "E-STORE-OPEN-FAILED"),
            (5, "E-STORE-TOO-NEW"),
        ] {
            fail_at(dir.path(), second, code);
        }
        let mut expected = lines(dir.path());
        let left = stopped_at(step, ErrorKind::StorageFull, dir.path());
        assert_eq!(!lines(left.path()).is_empty(), still_there, "{step}");

        fail_at(left.path(), 9, "E-STORE-TOO-NEW");
        expected.push(lines(left.path()).pop().unwrap());
        if still_there {
            fail_at(left.path(), 5, "E-STORE-TOO-NEW");
            expected.push(lines(left.path()).pop().unwrap());
        }
        for unlocks in 1..=2 {
            let log = unlock(left.path());
            assert_eq!(moved(&log), expected, "{step}, unlock {unlocks}");
            assert_eq!(log.lost(), 0, "{step}");
            assert!(lines(left.path()).is_empty(), "{step}");
        }
    }
}

/// The cap drops the oldest lines between the stop and the next unlock: those that were already
/// moved stay moved once, and the new ones are added.
#[test]
fn a_boot_log_trimmed_after_the_stop_is_still_recognised() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let line = |second: i64, code: &str| {
        let at = meep_core::clock::to_rfc3339(clock_after(second).now()).unwrap();
        format!("{at} {code}\n")
    };
    let mut text = String::new();
    let mut second = 0;
    while text.len() + 64 <= BOOT_CAP_BYTES {
        text.push_str(&line(second, "E-STORE-OPEN-FAILED"));
        second += 1;
    }
    std::fs::write(dir.path().join(BOOT_FILE), text).unwrap();
    let mut expected = lines(dir.path());
    let left = stopped_at("boot.moved", ErrorKind::Other, dir.path());
    let first = lines(left.path())[0].clone();
    for more in 0..3 {
        fail_at(left.path(), second + more, "E-STORE-TOO-NEW");
        expected.push(line(second + more, "E-STORE-TOO-NEW").trim().to_owned());
    }
    assert_ne!(lines(left.path())[0], first, "the cap dropped the oldest");
    assert_eq!(moved(&unlock(left.path())), expected);
}

/// A move that waits for the next start has lost nothing, so the log claims no gap.
#[test]
fn a_move_that_could_not_be_written_is_no_gap() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    fail_at(dir.path(), 0, "E-STORE-TOO-NEW");
    let full = armed("diagnostic.append", Action::Error(ErrorKind::StorageFull));
    let clock = Arc::new(support::clock());
    let log = unlock_at(dir.path(), clock.clone());
    drop(full);
    clock.set(clock_after(1).now());
    let code = DiagnosticCode::find("W-BACKUP-FLUSH-UNCONFIRMED").unwrap();
    meep_core::log::write_code(|entry| log.append(entry), code);
    let codes: Vec<&str> = log
        .read()
        .unwrap()
        .entries
        .iter()
        .map(|logged| logged.entry.event().code())
        .collect();
    assert_eq!(codes, ["W-BACKUP-FLUSH-UNCONFIRMED"]);
    assert_eq!(log.lost(), 0);
}

/// The disk is full as the boot log moves in: its lines still wait, so the page does not call the log empty
/// (010 Story 6, scenario 7). Once a write works again the page shows what is there.
#[test]
fn a_page_of_a_log_whose_lines_still_wait_is_not_empty() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    fail_at(dir.path(), 0, "E-STORE-TOO-NEW");
    let full = armed("diagnostic.append", Action::Error(ErrorKind::StorageFull));
    let clock = Arc::new(support::clock());
    let log = unlock_at(dir.path(), clock.clone());
    drop(full);
    assert_eq!(lines(dir.path()).len(), 1, "the line still waits");
    let any = LogQuery::default();
    assert_eq!(log.page(&any).unwrap_err(), NoPage::NotNow);
    clock.set(clock_after(1).now());
    let code = DiagnosticCode::find("W-BACKUP-FLUSH-UNCONFIRMED").unwrap();
    meep_core::log::write_code(|entry| log.append(entry), code);
    assert!(log.page(&any).is_ok());
}

/// The boot log is replaced whole: a stop before the new file has the name leaves the old one.
#[test]
fn a_boot_line_that_cannot_be_written_leaves_the_earlier_ones() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    fail_at(dir.path(), 0, "E-STORE-TOO-NEW");
    let before = lines(dir.path());
    let LockOutcome::Acquired(lock) = lock::acquire(dir.path()) else {
        panic!("the folder is free");
    };
    let full = armed("boot.staged", Action::Error(ErrorKind::StorageFull));
    let failed = BootLog::in_folder(dir.path()).append(
        &lock,
        clock_after(1).now(),
        DiagnosticCode::find("E-STORE-TOO-NEW").unwrap(),
    );
    drop((full, lock));
    assert_eq!(failed.unwrap_err().kind(), ErrorKind::StorageFull);
    assert_eq!(lines(dir.path()), before);
    fail_at(dir.path(), 2, "E-STORE-TOO-NEW");
    assert_eq!(lines(dir.path()).len(), 2);
}
