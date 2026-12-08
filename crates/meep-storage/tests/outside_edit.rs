//! The test-only hook that edits a store outside Meep (spec 002 T081; owner decisions D74-B,
//! D80-A). Each named edit lands where it says, the store's own rules still refuse a change or a
//! removal of an entry, and a damaged page reads as unreadable data at the next start. Stores are
//! made by a real first run with random keys (PL-57); content is synthetic.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keychain::InMemoryKeyStore;
use meep_storage::outside_edit::OutsideEdit;
use meep_storage::records::Records;
use meep_storage::startup::{self, OpenStore, Recovery};
use std::path::Path;
use std::sync::Arc;
use support::startup_kit::open_store;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

fn start(dir: &Path, keys: &InMemoryKeyStore) -> OpenStore {
    open_store(startup::start(dir, keys, Recovery::NotGiven, &support::clock()).unwrap())
}

fn records(dir: &Path, keys: &InMemoryKeyStore) -> Records {
    let records = start(dir, keys)
        .into_records(Arc::new(support::clock()))
        .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

/// A store a first run made, holding three saved records: log entries 0 to 3. Meep has stopped.
fn store_with_three_records(dir: &Path, keys: &InMemoryKeyStore) {
    drop(start(dir, keys));
    let records = records(dir, keys);
    for i in 0..3 {
        let content = format!("synthetic record {i} {}", "x".repeat(900)).into_bytes();
        records
            .save(NOTES, content, Provenance::Entered, vec![])
            .unwrap();
    }
}

fn edited(edit: fn(&mut OutsideEdit, u64) -> Result<(), Error>) -> Result<u64, Error> {
    let dir = tempfile::tempdir().unwrap();
    let keys = InMemoryKeyStore::new();
    store_with_three_records(dir.path(), &keys);
    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
    edit(&mut outside, 2).unwrap();
    drop(outside);
    records(dir.path(), &keys).verify()
}

/// FR-013, SC-003: an edited, removed or moved entry breaks the chain at that entry.
#[test]
fn each_hand_edit_breaks_the_chain_at_the_entry_it_names() {
    let broken = Err(Error::ChainBroken { first_seq: 2 });
    assert_eq!(edited(OutsideEdit::edit_entry), broken, "edited");
    assert_eq!(edited(OutsideEdit::remove_entry), broken, "removed");
    assert_eq!(edited(OutsideEdit::move_entry), broken, "moved");
}

/// FR-014: with the store's rules in place, changing or removing an entry is refused and the
/// history still verifies.
#[test]
fn changing_or_removing_an_entry_under_the_rules_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let keys = InMemoryKeyStore::new();
    store_with_three_records(dir.path(), &keys);
    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
    assert!(outside.try_change_entry(1).is_err());
    assert!(outside.try_remove_entry(1).is_err());
    drop(outside);
    assert_eq!(records(dir.path(), &keys).verify(), Ok(4));
}

/// An edit that names no entry is an error, so a missed edit is never taken for one that landed.
#[test]
fn an_edit_of_an_entry_that_does_not_exist_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let keys = InMemoryKeyStore::new();
    store_with_three_records(dir.path(), &keys);
    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
    assert!(outside.edit_entry(99).is_err());
    drop(outside);
    assert_eq!(records(dir.path(), &keys).verify(), Ok(4));
}

/// DL35, D152 (break: an empty store log verifies): a store's whole history erased, entries and head
/// alike, is a broken history at its first entry, never a sound history of nothing. Nothing that a
/// real store holds (its `store_created` entry) may vanish silently.
#[test]
fn an_erased_history_is_broken_at_its_first_entry() {
    let dir = tempfile::tempdir().unwrap();
    let keys = InMemoryKeyStore::new();
    store_with_three_records(dir.path(), &keys);
    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
    outside.erase_history().unwrap();
    drop(outside);
    let records = start(dir.path(), &keys)
        .into_records(Arc::new(support::clock()))
        .unwrap();
    assert_eq!(records.verify(), Err(Error::ChainBroken { first_seq: 0 }));
}

/// FR-033, D75-A: a damaged last page is unreadable data at the next start, not a broken history.
#[test]
fn a_damaged_last_page_reads_as_unreadable_data() {
    let dir = tempfile::tempdir().unwrap();
    let keys = InMemoryKeyStore::new();
    store_with_three_records(dir.path(), &keys);
    OutsideEdit::open(dir.path(), &keys)
        .unwrap()
        .damage_last_page()
        .unwrap();
    let ids: Vec<MessageId> = start(dir.path(), &keys)
        .warnings()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, vec![MessageId::StoreDamagedReadonlyInterim]);
}
