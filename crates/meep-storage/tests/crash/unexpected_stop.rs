//! Crash and restart (spec 002 T076; FR-034, SC-013, FOUND-04, owner decision D72-A). A child
//! process is killed while it has the store open; the next start finds nothing to clear, checks
//! the store's pages and its history, and opens it normally. When the history was edited outside
//! Meep before that start, the damaged path applies: the store opens read-only with its warning.
//! Every key is drawn at random (PL-57).
#![allow(clippy::panic)]

use super::support::{self, child_exit};
use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_core::messages::MessageId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::keys::DataKey;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots;
use meep_storage::startup::{self, OpenStore, Recovery, Started};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

/// The keychain of this test: one key for one store.
struct OneKey {
    store_id: StoreId,
    key: [u8; 32],
}

impl KeyStore for OneKey {
    fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        Ok((*store_id == self.store_id).then(|| KeychainKey::from_bytes(self.key)))
    }

    fn set(&self, _: &StoreId, _: &KeychainKey) -> Result<(), Error> {
        Ok(())
    }

    fn delete(&self, _: &StoreId) -> Result<(), Error> {
        Ok(())
    }
}

/// A store laid out as a first run leaves it, under the data key of 32 random `fill` bytes, which
/// the crash child's record operations use too.
fn first_run_store() -> (tempfile::TempDir, u8, OneKey) {
    let dir = tempfile::tempdir().unwrap();
    let fill: u8 = rand::random();
    let data_key = DataKey::from_bytes([fill; 32]);
    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &support::clock()).unwrap();
    let store_id = store.header().unwrap().store_id;
    drop(store);
    let keychain: [u8; 32] = rand::random();
    slots::create(
        dir.path(),
        &store_id,
        &data_key,
        &KeychainKey::from_bytes(keychain),
        &RecoveryKey::from_bytes(rand::random()),
        &support::clock(),
    )
    .unwrap();
    (
        dir,
        fill,
        OneKey {
            store_id,
            key: keychain,
        },
    )
}

fn start(dir: &Path, keys: &OneKey) -> OpenStore {
    match startup::start(dir, keys, Recovery::NotGiven, &support::clock()).unwrap() {
        Started::Opened(open) => open,
        _ => panic!("a later run opens with the key on this computer"),
    }
}

fn saves(open: OpenStore) -> Result<usize, Error> {
    let records = open.into_records(Arc::new(support::clock())).unwrap();
    records.register_address(Address::parse(NOTES).unwrap())?;
    let before = records.list(None).len();
    records.save(
        NOTES,
        b"after the restart".to_vec(),
        Provenance::Entered,
        vec![],
    )?;
    Ok(before)
}

/// FR-034, SC-013: killed inside a save, the next start needs nothing cleared and opens normally;
/// the unfinished save left nothing.
#[test]
fn a_start_after_a_kill_inside_a_save_opens_normally() {
    let (dir, fill, keys) = first_run_store();
    assert_eq!(
        support::run_child("save", dir.path(), fill, "save.after_log=terminate"),
        child_exit::TERMINATED
    );
    let open = start(dir.path(), &keys);
    assert!(open.warnings().is_empty());
    assert_eq!(saves(open), Ok(0));
}

/// FR-034, FOUND-04: killed with the store open after a save committed, the next start opens
/// normally and the committed record is there.
#[test]
fn a_start_after_a_kill_after_a_commit_opens_normally() {
    let (dir, fill, keys) = first_run_store();
    assert_eq!(
        support::run_child("save", dir.path(), fill, ""),
        child_exit::OK
    );
    assert_eq!(
        support::run_child("save", dir.path(), fill, "save.after_log=terminate"),
        child_exit::TERMINATED
    );
    let open = start(dir.path(), &keys);
    assert!(open.warnings().is_empty());
    assert_eq!(saves(open), Ok(1));
}

/// T076, D72-A: when the history was edited outside Meep before the restart, the damaged path
/// applies: read-only, with the history warning.
#[test]
fn a_start_after_a_kill_with_an_edited_history_opens_read_only() {
    let (dir, fill, keys) = first_run_store();
    assert_eq!(
        support::run_child("save", dir.path(), fill, ""),
        child_exit::OK
    );
    assert_eq!(
        support::run_child("save", dir.path(), fill, "save.after_log=terminate"),
        child_exit::TERMINATED
    );
    let raw = support::keyed(dir.path(), &[fill; 32]);
    raw.execute_batch("DROP TRIGGER change_log_no_update;")
        .unwrap();
    raw.execute("UPDATE change_log SET ts = ts || ' ' WHERE seq = 1", [])
        .unwrap();
    drop(raw);
    let open = start(dir.path(), &keys);
    let ids: Vec<MessageId> = open.warnings().iter().map(|m| m.id).collect();
    assert_eq!(
        ids,
        [MessageId::HistoryDoesNotVerify, MessageId::StoreReadOnly]
    );
    assert_eq!(saves(open), Err(Error::StoreReadOnly));
}
