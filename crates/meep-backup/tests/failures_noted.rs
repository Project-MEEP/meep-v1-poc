//! Every failed backup, rescue or preview leaves one line in the log of the store it was taken from, and so
//! does each thing a made backup left undone (spec 002 FR-046, LOG-01; contracts/logging.md, "Failed
//! actions"). Synthetic values only.
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::restore_check::{LiveStore, restore_preview};
use meep_backup::{write_backup, write_rescue};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::BackupFragment;
use meep_core::log::Entry;
use meep_core::messages::Severity;
use meep_core::ports::BackupLedger;
use meep_core::testing::{FakeSnapshot, FakeStore};
use rescue_source::Damaged;
use std::io::{Cursor, ErrorKind};
use std::path::Path;
use time::OffsetDateTime;

fn codes(snapshot: &FakeSnapshot) -> Vec<&'static str> {
    snapshot.noted().iter().map(|e| e.event().code()).collect()
}

fn the_one(snapshot: &FakeSnapshot) -> Entry {
    let noted = snapshot.noted();
    let [entry] = noted.as_slice() else {
        panic!("one line, not {noted:?}");
    };
    entry.clone()
}

/// A ledger that can neither record a backup nor say what changed.
struct Broken;

impl BackupLedger for Broken {
    fn record_backup(&self, _: OffsetDateTime, _: u32) -> Result<u64, Error> {
        Err(Error::StoreReadOnly)
    }
    fn changed_after(&self, _: u64, _: Option<u64>) -> Result<bool, Error> {
        Err(Error::StoreReadOnly)
    }
    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
        Err(Error::StoreReadOnly)
    }
}

fn backup(store: &FakeStore, snapshot: &FakeSnapshot, dir: &Path) -> Result<(), Error> {
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let clock = support::store(0).1;
    write_backup(snapshot, &fragments, store, clock.as_ref(), dir).map(|_| ())
}

#[test]
fn a_failed_backup_leaves_one_line_with_its_cause() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = support::store(1);
    let snapshot = store.snapshot();
    let error = backup(&store, &snapshot, &dir.path().join("not-there")).unwrap_err();
    let line = the_one(&snapshot);
    assert_eq!(line.event().code(), error.diagnostic_code());
    assert_eq!(line.cause(), Cause::Io(ErrorKind::NotFound));
    assert_eq!(line.level(), Severity::Error);
}

/// A refusal before the first step is a failed action too.
#[test]
fn a_refused_backup_leaves_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = support::store(1);
    let mut snapshot = store.snapshot();
    snapshot.set_left_out(1);
    assert!(backup(&store, &snapshot, dir.path()).is_err());
    assert_eq!(codes(&snapshot), ["E-BACKUP-RECORDS-LEFT-OUT"]);
}

#[test]
fn a_backup_that_is_made_leaves_no_line() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = support::store(1);
    let snapshot = store.snapshot();
    backup(&store, &snapshot, dir.path()).unwrap();
    assert!(codes(&snapshot).is_empty());
}

/// Issue #176: the codes of a backup that counts as made are no longer dropped.
#[test]
fn a_made_backup_leaves_one_line_for_each_thing_left_undone() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let snapshot = store.snapshot();
    write_backup(
        &snapshot,
        &[&notes, &tasks],
        &Broken,
        clock.as_ref(),
        dir.path(),
    )
    .unwrap();
    assert_eq!(
        codes(&snapshot),
        ["W-BACKUP-RECORD-FAILED", "W-BACKUP-CHANGES-UNKNOWN"]
    );
    assert!(
        snapshot
            .noted()
            .iter()
            .all(|e| e.level() == Severity::Warning)
    );
}

fn rescue(source: &Damaged, dir: &Path) -> Result<(), Error> {
    let (notes, tasks) = support::fragments();
    write_rescue(source, &[&notes, &tasks], &source.clock, dir).map(|_| ())
}

#[test]
fn a_failed_rescue_leaves_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let source = Damaged::with_notes(1);
    assert!(rescue(&source, &dir.path().join("not-there")).is_err());
    let line = the_one(&source.inner);
    assert_eq!(line.cause(), Cause::Io(ErrorKind::NotFound));
}

#[test]
fn a_rescue_that_finds_a_partial_file_leaves_its_code() {
    let dir = tempfile::tempdir().unwrap();
    let partial = "meep-rescue-backup-20250101T000000Z.zip.partial";
    std::fs::write(dir.path().join(partial), b"synthetic").unwrap();
    let source = Damaged::with_notes(1);
    rescue(&source, dir.path()).unwrap();
    assert_eq!(codes(&source.inner), ["W-BACKUP-STALE-PARTIAL-KEPT"]);
}

/// The live store's log takes the line; a preview that reads its backup leaves none.
#[test]
fn a_preview_that_cannot_read_its_backup_leaves_one_line() {
    let (store, _) = support::store(1);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let live = store.snapshot();
    let preview = |bytes: Vec<u8>| {
        restore_preview(LiveStore::Read(&live), &mut Cursor::new(bytes), &fragments)
    };
    let good = meep_backup::build_archive(&live, &fragments, support::README).unwrap();
    preview(good).unwrap();
    assert!(codes(&live).is_empty());
    let error = preview(b"no archive".to_vec()).unwrap_err();
    assert_eq!(codes(&live), [error.diagnostic_code()]);
}
