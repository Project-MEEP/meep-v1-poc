//! The store closes and its lock stays, so that a last step can happen under it (SEC-08, "The order at
//! the end"; FR-024).
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_storage::lock::{self, LockOutcome, StoreLock};
use meep_storage::records::Records;
use meep_storage::startup::{self, Recovery, Refusal, Started};
use std::path::Path;
use std::sync::Arc;
use support::startup_kit::*;

fn records_of(dir: &Path, keys: &Keys) -> Records {
    let started = start(dir, keys, Recovery::NotGiven).unwrap();
    let clock = Arc::new(support::clock());
    open_store(started).into_records(clock).unwrap()
}

fn is_held(dir: &Path) -> bool {
    matches!(lock::acquire(dir), LockOutcome::Held)
}

/// The log beside the database is folded in and removed when the last connection closes, so its
/// absence shows that the store is closed.
fn is_closed(dir: &Path) -> bool {
    !dir.join("store.db-wal").exists()
}

#[test]
fn a_closed_store_still_has_its_lock_until_the_lock_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let records = records_of(dir.path(), &keys);
    assert!(records.store_lock().is_some());
    assert!(!is_closed(dir.path()));

    let lock: StoreLock = records.close().expect("the lock");
    assert!(is_closed(dir.path()));
    assert!(is_held(dir.path()), "still this Meep's");
    drop(lock);
    assert!(!is_held(dir.path()), "released");
}

/// A start under a lock that was taken before is the same start.
#[test]
fn a_start_goes_on_under_the_lock_it_was_given() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let LockOutcome::Acquired(lock) = startup::try_lock(dir.path()).unwrap() else {
        panic!("the lock is free");
    };
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::AlreadyOpen)
    );
    let started = startup::start_holding(
        dir.path(),
        lock,
        &keys,
        Recovery::NotGiven,
        &support::clock(),
    );
    let Ok(Started::Opened(open)) = started else {
        panic!("the store opens");
    };
    assert!(is_held(dir.path()));
    drop(open);
    assert!(!is_held(dir.path()));
}

/// The first try makes the folder, as a start does: without it the lock could not be told.
#[test]
fn the_first_try_makes_the_store_folder() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("Meep").join("store");
    assert!(matches!(
        startup::try_lock(&dir),
        Ok(LockOutcome::Acquired(_))
    ));
}
