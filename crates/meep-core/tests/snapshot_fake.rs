//! The fake snapshot's `left_out` (spec 002 T092; WDP-7b 7b2a revision 1, item 9): zero unless a
//! test sets a count, so a writer's handling of a snapshot that left records out (D145) can be
//! tested without a damaged store. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::change_log::{ChainHash, ChainedEntry};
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

/// A record a test leaves out is no longer listed and counts once, whatever is listed after
/// (replaces the old `set_left_out` count test, WDP-7b 7b2c Revision 1).
#[test]
fn a_test_can_leave_a_record_out_and_the_count_stays_the_same() {
    let s = store();
    let mut snapshot = s.snapshot();
    let id = snapshot.list(None)[0].id;
    snapshot.leave_out(id);
    assert_eq!(snapshot.left_out(), 1);
    assert!(snapshot.list(None).is_empty());
    snapshot.list(Some("Beta"));
    assert_eq!(snapshot.left_out(), 1);
    assert_eq!(snapshot.read(id), Err(Error::Unreadable { id }));
}

/// Partition N3: the fake's rows partition exactly as a real snapshot's do. Every record is
/// listed or left out, never both, whatever a test leaves out, makes unreadable or destroys; a
/// destroyed key is left out as damage (D152 B), so `key_destroyed` stays empty.
#[test]
fn the_fake_snapshot_partitions_its_rows() {
    let s = store();
    for text in ["b", "c", "d"] {
        s.save(ADDR, text.as_bytes().to_vec(), Provenance::Entered, vec![])
            .unwrap();
    }
    let ids: Vec<_> = s.list(None).iter().map(|e| e.id).collect();
    s.destroy_record_key(ids[2]).unwrap();
    s.destroy_record_key(ids[3]).unwrap();
    let mut snapshot = s.snapshot();
    snapshot.leave_out(ids[0]);
    snapshot.set_unreadable(ids[1]);
    snapshot.leave_out(ids[3]);
    let listed: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
    assert_eq!(listed.len() as u64 + snapshot.left_out(), 4);
    assert!(snapshot.key_destroyed().is_empty());
    assert_eq!(listed, [ids[1]]);
    assert!(
        snapshot
            .key_destroyed()
            .iter()
            .all(|id| listed.contains(id))
    );
}

/// D152 B: the fake counts a record whose key alone was destroyed as left out (damage), as the store
/// does, never as a skipped "destroyed" key, and still reads it as `Unreadable`.
#[test]
fn a_fake_snapshot_counts_a_destroyed_key_as_left_out() {
    let s = store();
    let id = s.list(None)[0].id;
    s.destroy_record_key(id).unwrap();
    let snapshot = s.snapshot();
    assert!(snapshot.key_destroyed().is_empty());
    assert_eq!(snapshot.left_out(), 1);
    assert_eq!(snapshot.read(id), Err(Error::Unreadable { id }));
}

/// N2, FOUND-10 (break: no genesis): a new store's snapshot has a head, the genesis at seq 0.
/// A store with no head is a broken store, never an empty one.
#[test]
fn a_new_fake_snapshot_has_the_genesis_head() {
    let s = FakeStore::new(Arc::new(FixedClock::new(datetime!(2026-12-07 14:00 UTC))));
    assert_eq!(s.snapshot().log_head().map(|h| h.seq), Some(0));
}

/// R5, FOUND-10 (break: the hash at any seq read as the last one): the fake's `log_hash_at` is its
/// chain at that seq, computed as its head is. With the genesis entry and three saves, the head's
/// seq gives the head's hash; seq 0 gives the genesis entry sealed from the genesis hash, which is
/// not the head's; one past the head is no entry.
#[test]
fn the_fake_log_hash_at_is_the_chain_at_that_seq() {
    let s = store();
    for text in ["second", "third"] {
        s.save(ADDR, text.as_bytes().to_vec(), Provenance::Entered, vec![])
            .unwrap();
    }
    let snapshot = s.snapshot();
    let head = snapshot.log_head().unwrap();
    assert_eq!(head.seq, 3);
    assert_eq!(snapshot.log_hash_at(head.seq), Ok(Some(head.hash)));
    let genesis = s.read_log(0..1).remove(0);
    let first = ChainedEntry::seal(genesis, ChainHash::GENESIS)
        .unwrap()
        .hash();
    assert_eq!(snapshot.log_hash_at(0), Ok(Some(first)));
    assert_ne!(first, head.hash);
    assert_eq!(snapshot.log_hash_at(head.seq + 1), Ok(None));
}
