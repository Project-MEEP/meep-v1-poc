//! A failure at each step before the file is named (spec 002 T084; FR-043, FOUND-06 item 3; WDP-7b
//! 7b2b Revision 1, item 11). Each test arms one failpoint in-process (`failpoint::armed`, which
//! runs them one at a time), and every test in this file arms one, so no test here can hit another
//! test's failpoint. Run with `--features failpoints`. Synthetic values only.

#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::write_backup;
use meep_core::errors::{Cause, Error};
use meep_core::failpoint::{Action, armed};
use meep_core::ports::BackupLedger;
use std::io::ErrorKind;

/// Arm `name` with `kind`, make a backup, and check it failed with that cause and left no file of
/// its own and nothing recorded.
fn fails_cleanly_at(name: &str, kind: ErrorKind) {
    let _armed = armed(name, Action::Error(kind));
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(2);
    let (notes, tasks) = support::fragments();
    let result = write_backup(
        &store.snapshot(),
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir.path(),
    );
    assert_eq!(
        result,
        Err(Error::BackupFailed {
            cause: Cause::Io(kind)
        }),
        "{name}"
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "{name}");
    assert_eq!(store.last_successful_backup().unwrap(), None, "{name}");
}

#[test]
fn disk_full_while_writing_leaves_nothing() {
    fails_cleanly_at("backup.partial.write", ErrorKind::StorageFull);
}

#[test]
fn permission_denied_while_writing_leaves_nothing() {
    fails_cleanly_at("backup.partial.write", ErrorKind::PermissionDenied);
}

#[test]
fn a_failure_after_writing_leaves_nothing() {
    fails_cleanly_at("backup.partial.written", ErrorKind::StorageFull);
}

#[test]
fn a_failure_after_verifying_leaves_nothing() {
    fails_cleanly_at("backup.verified", ErrorKind::StorageFull);
}

/// An injected error at `backup.publish` stands for a refused link.
#[test]
fn a_refused_publish_leaves_nothing() {
    fails_cleanly_at("backup.publish", ErrorKind::PermissionDenied);
}

#[test]
fn a_failure_after_the_snapshot_leaves_nothing() {
    fails_cleanly_at("backup.snapshot", ErrorKind::StorageFull);
}

/// Review N1: after the file has its final name, an injected error at a later failpoint is
/// ignored on purpose; the backup still counts as made.
fn still_made_at(name: &str) {
    let _armed = armed(name, Action::Error(ErrorKind::StorageFull));
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(2);
    let (notes, tasks) = support::fragments();
    let outcome = write_backup(
        &store.snapshot(),
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir.path(),
    )
    .expect(name);
    assert!(dir.path().join(&outcome.file_name).exists(), "{name}");
    assert_eq!(
        store.last_successful_backup().unwrap(),
        Some(support::taken_at()),
        "{name}"
    );
}

#[test]
fn an_error_after_publishing_still_counts_as_made() {
    still_made_at("backup.published");
}

#[test]
fn an_error_after_removing_the_partial_still_counts_as_made() {
    still_made_at("backup.partial.removed");
}

#[test]
fn an_error_after_recording_still_counts_as_made() {
    still_made_at("backup.ledger");
}
