//! The fake store's backup ledger follows the store's seq rules (spec 002 T091, FR-042; WDP-7b
//! finding F6 and revision 1, N6): `backup_made` is a real log entry with the next dense seq,
//! and "changed after" leaves only the ledger's own entry out, so core tests see the same three
//! cases as the storage test. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::ports::{BackupLedger, ChangeLog, Provenance, RecordStore};
use meep_core::testing::FakeStore;
use std::sync::Arc;
use time::macros::datetime;

const ADDR: &str = "Alpha.Meep.Personal.Notes.Sample";

fn store() -> FakeStore {
    let s = FakeStore::new(Arc::new(FixedClock::new(datetime!(2026-12-07 14:00 UTC))));
    s.register_address(Address::parse(ADDR).unwrap()).unwrap();
    s.save(ADDR, b"first".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    s
}

fn head(s: &FakeStore) -> u64 {
    s.read_log(0..u64::MAX).last().unwrap().seq
}

#[test]
fn a_backup_with_no_later_change_is_not_changed_after() {
    let s = store();
    let snapshot = head(&s);
    let own = s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
    assert_eq!(own, snapshot + 1);
    assert!(!s.changed_after(snapshot, Some(own)).unwrap());
}

#[test]
fn a_save_before_or_after_the_record_is_changed_after() {
    let s = store();
    let snapshot = head(&s);
    s.save(ADDR, b"second".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let own = s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
    assert!(s.changed_after(snapshot, Some(own)).unwrap());

    let s = store();
    let snapshot = head(&s);
    let own = s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
    s.save(ADDR, b"third".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    assert!(s.changed_after(snapshot, Some(own)).unwrap());
}

#[test]
fn with_no_own_entry_every_later_entry_counts() {
    let s = store();
    let snapshot = head(&s);
    assert!(!s.changed_after(snapshot, None).unwrap());
    s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
    assert!(s.changed_after(snapshot, None).unwrap());
}

#[test]
fn the_last_backup_time_is_kept_and_a_read_only_store_refuses() {
    let s = store();
    assert_eq!(s.last_successful_backup().unwrap(), None);
    s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
    assert_eq!(
        s.last_successful_backup().unwrap(),
        Some(datetime!(2026-12-07 14:30 UTC))
    );
    s.set_read_only(true);
    assert_eq!(
        s.record_backup(datetime!(2026-12-07 15:00 UTC), 1),
        Err(Error::StoreReadOnly)
    );
}
