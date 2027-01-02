//! A full disk under the Diagnostic log (spec 002 T132; LOG-01, FR-046). In a file of its own: the
//! armed failpoint is process-wide. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::clock::Clock;
use meep_core::errors::Error;
use meep_core::failpoint::{Action, armed};
use meep_core::log::{self, LogQuery};
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, NoPage, SizeCap};
use meep_storage::keys::DataKey;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The tests here share the names they arm, so they run one at a time.
fn alone() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    // A test that failed while it held this has nothing half-done in it.
    ALONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open_with(dir: &Path, data_key: [u8; 32]) -> DiagnosticLog {
    let key = DataKey::from_bytes(data_key).diagnostic_key().unwrap();
    DiagnosticLog::open(dir, key, SizeCap::default(), Arc::new(support::clock()))
}

fn stale(log: &DiagnosticLog) {
    log::write(
        |entry| log.append(entry),
        &Error::Stale,
        None,
        None,
        None,
        None,
    );
}

fn codes(log: &DiagnosticLog) -> Vec<&'static str> {
    let entries = log.read().unwrap().entries;
    entries
        .iter()
        .map(|logged| logged.entry.event().code())
        .collect()
}

/// A gap with no later entry behind it is not forgotten when Meep closes.
#[test]
fn entries_lost_at_the_end_are_admitted_to_after_a_restart() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let log = open_with(dir.path(), [0x5A; 32]);
    stale(&log);
    let full = armed("diagnostic.append", Action::Error(ErrorKind::StorageFull));
    stale(&log);
    drop(full);
    drop(log);
    let again = open_with(dir.path(), [0x5A; 32]);
    assert_eq!(codes(&again), ["E-RECORD-STALE", "E-LOG-ENTRIES-LOST"]);
}

/// A stop while an unreadable log is being replaced leaves it in place, so the next start finds it
/// again and says so.
#[test]
fn a_replacement_that_was_stopped_is_done_and_said_at_the_next_start() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let old = open_with(dir.path(), [0x5A; 32]);
    stale(&old);
    drop(old);
    let stop = armed("diagnostic.staged", Action::Error(ErrorKind::Other));
    let stopped = open_with(dir.path(), [0x77; 32]);
    assert_eq!(stopped.read(), None);
    drop(stopped);
    drop(stop);
    let next = open_with(dir.path(), [0x77; 32]);
    assert_eq!(codes(&next), ["E-LOG-ENTRIES-LOST"]);
    drop(next);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

/// A stop while the very first log is being made: what is left proves no loss, so none is claimed.
#[test]
fn a_stop_while_a_new_log_is_made_is_not_called_a_loss() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let left = tempfile::tempdir().unwrap();
    let stop = armed("diagnostic.staged", Action::Error(ErrorKind::Other));
    let stopped = open_with(dir.path(), [0x5A; 32]);
    stale(&stopped);
    // The folder as a stop at this point leaves it: the log's own name is not taken yet.
    let staged = "diagnostic.db.new";
    assert!(!dir.path().join(DIAGNOSTIC_FILE).exists());
    std::fs::copy(dir.path().join(staged), left.path().join(staged)).unwrap();
    drop(stopped);
    drop(stop);

    let next = open_with(left.path(), [0x5A; 32]);
    assert!(codes(&next).is_empty());
    stale(&next);
    assert_eq!(codes(&next), ["E-RECORD-STALE"]);
    drop(next);
    assert_eq!(std::fs::read_dir(left.path()).unwrap().count(), 1);
}

/// The disk was full after the new log was made and before its first entry: the file is there, and holds nothing.
/// (Break: only a missing file is looked at.)
#[test]
fn a_new_log_that_could_not_take_its_first_entry_is_not_called_empty() {
    let _alone = alone();
    let dir = tempfile::tempdir().unwrap();
    let log = open_with(dir.path(), [0x5A; 32]);
    let full = armed("diagnostic.append", Action::Error(ErrorKind::StorageFull));
    stale(&log);
    drop(full);
    assert!(dir.path().join(DIAGNOSTIC_FILE).exists());
    let page = log.page(&LogQuery::default());
    assert_eq!(page.unwrap_err(), NoPage::NotNow);
}

#[test]
fn a_full_disk_loses_entries_that_the_log_then_admits_to() {
    let _alone = alone();
    let clock = Arc::new(support::clock());
    let dir = tempfile::tempdir().unwrap();
    let key = DataKey::from_bytes([0x5A; 32]).diagnostic_key().unwrap();
    let log = DiagnosticLog::open(dir.path(), key, SizeCap::default(), clock.clone());
    let write = |error: &Error| {
        log::write(|entry| log.append(entry), error, None, None, None, None);
    };
    write(&Error::Stale);
    let full = armed("diagnostic.append", Action::Error(ErrorKind::StorageFull));
    write(&Error::NotFound);
    write(&Error::NotFound);
    drop(full);
    assert_eq!(log.lost(), 2);
    clock.set(clock.now() + time::Duration::seconds(1));
    write(&Error::KindExists);
    let codes: Vec<&str> = log
        .read()
        .unwrap()
        .entries
        .iter()
        .map(|logged| logged.entry.event().code())
        .collect();
    assert_eq!(
        codes,
        ["E-RECORD-STALE", "E-LOG-ENTRIES-LOST", "E-KIND-EXISTS"]
    );
}
