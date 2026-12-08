//! The fake snapshot's `left_out` (spec 002 T092; WDP-7b 7b2a revision 1, item 9): zero unless a
//! test sets a count, so a writer's handling of a snapshot that left records out (D145) can be
//! tested without a damaged store. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::fragment::Snapshot;
use meep_core::ports::{ChangeLog, KeyCustody, Provenance, RecordStore};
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

#[test]
fn a_fake_snapshot_leaves_nothing_out_by_default() {
    let snapshot = store().snapshot();
    assert_eq!(snapshot.left_out(), 0);
    assert_eq!(snapshot.list(None).len(), 1);
}

#[test]
fn a_test_can_set_the_count_and_it_stays_the_same() {
    let mut snapshot = store().snapshot();
    snapshot.set_left_out(2);
    assert_eq!(snapshot.left_out(), 2);
    snapshot.list(None);
    snapshot.list(Some("Beta"));
    assert_eq!(snapshot.left_out(), 2);
}

/// D147: the fake reports a record whose key alone was destroyed, and still reads it as
/// `Unreadable`, as the store does.
#[test]
fn a_fake_snapshot_reports_a_destroyed_key() {
    let s = store();
    let id = s.list(None)[0].id;
    s.destroy_record_key(id).unwrap();
    let snapshot = s.snapshot();
    assert_eq!(snapshot.key_destroyed(), [id]);
    assert_eq!(snapshot.left_out(), 0);
    assert_eq!(snapshot.read(id), Err(Error::Unreadable { id }));
}
