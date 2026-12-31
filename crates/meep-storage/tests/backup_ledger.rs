//! The backup ledger on a real store (spec 002 T091, FR-042, FR-044, SC-016; owner decisions
//! D97-A, D98-A; WDP-7b finding F6 and revision 1, S1). "Changed after" is decided by `seq` and
//! leaves only the ledger's own `backup_made` out, so a backup with no later change never shows
//! `backup-changes-after`. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::ports::{BackupLedger, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
const AS_OF: &str = "2026-12-07T14:30:00Z";

fn records_in(dir: &Path) -> Records {
    let clock = Arc::new(support::clock());
    let data_key = DataKey::from_bytes(rand::random());
    let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock as Arc<FixedClock>,
        Access::ReadWrite,
    )
    .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

/// The `seq` of the newest change-log entry: the snapshot's view of the head.
fn head(records: &Records) -> u64 {
    records.read_log(0..u64::MAX).last().unwrap().seq
}

fn save(records: &Records) {
    records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
}

#[test]
fn a_backup_with_no_later_change_is_not_changed_after() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path());
    let snapshot = head(&records);
    let own = records
        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
        .unwrap();
    assert_eq!(
        own,
        snapshot + 1,
        "the ledger's entry takes the next dense seq"
    );
    assert!(!records.changed_after(snapshot, Some(own)).unwrap());
}

#[test]
fn a_save_between_the_snapshot_and_the_record_is_changed_after() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path());
    let snapshot = head(&records);
    save(&records);
    let own = records
        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
        .unwrap();
    assert!(records.changed_after(snapshot, Some(own)).unwrap());
}

#[test]
fn a_save_after_the_record_is_changed_after() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path());
    let snapshot = head(&records);
    let own = records
        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
        .unwrap();
    save(&records);
    assert!(records.changed_after(snapshot, Some(own)).unwrap());
}

/// D98-A: when recording failed there is no own entry, so every later entry counts, including
/// one that is a `backup_made` (S1, case 4).
#[test]
fn with_no_own_entry_any_later_entry_is_changed_after() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path());
    let snapshot = head(&records);
    records
        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
        .unwrap();
    assert!(records.changed_after(snapshot, None).unwrap());
}

/// S1, case 5: with no own entry and nothing after the snapshot, nothing changed.
#[test]
fn with_no_own_entry_and_nothing_later_is_not_changed_after() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path());
    let snapshot = head(&records);
    assert!(!records.changed_after(snapshot, None).unwrap());
}

#[test]
fn the_last_backup_time_is_none_until_a_backup_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path());
    assert_eq!(records.last_successful_backup().unwrap(), None);
    let as_of = parse_rfc3339(AS_OF).unwrap();
    records.record_backup(as_of, 3).unwrap();
    assert_eq!(records.last_successful_backup().unwrap(), Some(as_of));
}

#[test]
fn recording_a_backup_appends_backup_made_and_the_chain_still_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path());
    let own = records
        .record_backup(parse_rfc3339(AS_OF).unwrap(), 2)
        .unwrap();
    let entry = records.read_log(own..own + 1).pop().unwrap();
    assert_eq!(entry.kind.as_str(), "backup_made");
    assert_eq!(entry.record_alias, None);
    records.verify().unwrap();
}

#[test]
fn a_read_only_store_refuses_to_record_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let data_key = DataKey::from_bytes(rand::random());
    let clock = Arc::new(support::clock());
    drop(Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap());
    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock,
        Access::ReadOnly,
    )
    .unwrap();
    assert_eq!(
        records.record_backup(parse_rfc3339(AS_OF).unwrap(), 0),
        Err(Error::StoreReadOnly)
    );
}

/// An unreadable stored time is an error, never a silent "no backup yet" (WDP-7b revision 2). A time that
/// UTC can't hold is one too.
#[test]
fn an_unreadable_last_backup_time_is_an_error() {
    for stored in [
        "not a time",
        "9999-12-31T23:59:59-01:00",
        "0000-01-01T00:00:00+01:00",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let raw: [u8; 32] = rand::random();
        let data_key = DataKey::from_bytes(raw);
        let clock = Arc::new(support::clock());
        drop(Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap());
        let conn = support::keyed(dir.path(), &raw);
        let changed = conn.execute(
            "UPDATE store_header SET last_successful_backup_at = ?1 WHERE id = 1",
            [stored],
        );
        assert_eq!(changed, Ok(1));
        drop(conn);
        let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
        let records = Records::new(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock,
            Access::ReadWrite,
        )
        .unwrap();
        assert_eq!(
            records.last_successful_backup(),
            Err(Error::StoreFailed { cause: Cause::None }),
            "{stored}"
        );
    }
}
