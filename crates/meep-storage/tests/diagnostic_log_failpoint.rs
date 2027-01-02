//! A full disk under the Diagnostic log (spec 002 T132; LOG-01, FR-046). In a file of its own: the
//! armed failpoint is process-wide. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::clock::Clock;
use meep_core::errors::Error;
use meep_core::failpoint::{Action, armed};
use meep_core::log;
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, SizeCap};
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

/// A stop right after the new log took the name, with the write-ahead log of the old one still beside it. Under
/// another key it makes the new log unreadable, and the loss is said again. Under this key its pages may take the
/// new log over, mark included, but then the old entry is back: a loss is never unsaid.
#[test]
fn a_stop_beside_the_old_write_ahead_log_leaves_no_loss_unsaid() {
    let _alone = alone();
    let wal = "diagnostic.db-wal";
    for (new_key, same_key) in [([0x77; 32], false), ([0x5A; 32], true)] {
        // The write-ahead log of a killed Meep, whose log itself has gone.
        let dir = tempfile::tempdir().unwrap();
        let running = tempfile::tempdir().unwrap();
        let old = open_with(running.path(), [0x5A; 32]);
        stale(&old);
        let old_wal = std::fs::read(running.path().join(wal)).unwrap();
        assert!(!old_wal.is_empty());
        std::fs::write(dir.path().join(wal), &old_wal).unwrap();
        drop(old);

        let stop = armed("diagnostic.renamed", Action::Error(ErrorKind::Other));
        let stopped = open_with(dir.path(), new_key);
        // The folder as a kill at this point leaves it.
        let left = tempfile::tempdir().unwrap();
        for name in [DIAGNOSTIC_FILE, wal] {
            std::fs::copy(dir.path().join(name), left.path().join(name)).unwrap();
        }
        drop(stopped);
        drop(stop);
        assert!(std::fs::read(left.path().join(wal)).unwrap() == old_wal);

        let next = open_with(left.path(), new_key);
        let found = codes(&next);
        let entry_is_back = same_key && found == ["E-RECORD-STALE"];
        assert!(
            entry_is_back || found == ["E-LOG-ENTRIES-LOST"],
            "same key: {same_key}, {found:?}"
        );
        stale(&next);
        assert_eq!(codes(&next).len(), 2, "same key: {same_key}");
        assert_eq!(next.lost(), 0, "same key: {same_key}");
    }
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
