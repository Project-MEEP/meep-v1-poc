//! Key slots (spec 002 T148, and T044's key_slots part; FR-055, FOUND-12, FR-004, FR-005, FR-054,
//! ACCESS-02, R7). Data-model.md key_slots.method, key_slots.wrapped_data_key,
//! key_slots.wrap_nonce, key_slots.key_id and key_slots.created_at. The slots live in `store.keys`
//! beside `store.db` (owner decision D25). The rewrap rule (adding or replacing a slot leaves every
//! database page unchanged) is tested inside the crate, in `src/slots.rs`, because v1.0 exposes no
//! operation to add or replace a method (FOUND-02 item 3).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use data_encoding::HEXLOWER;
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::keys::DataKey;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots::{self, Method, NONCE_LEN, SLOTS_FILE, WRAPPED_LEN};
use meep_storage::store::Store;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

/// Synthetic keys, never real ones.
const DATA_KEY: [u8; 32] = [0x5A; 32];
const KEYCHAIN_KEY: [u8; 32] = [0xC3; 32];
const RECOVERY_KEY: [u8; 32] = [0x17; 32];

/// A key store kept in this test, so the tests need no test-only feature and no real keychain.
#[derive(Default)]
struct LocalKeyStore(RefCell<HashMap<StoreId, [u8; 32]>>);

impl KeyStore for LocalKeyStore {
    fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        Ok(self
            .0
            .borrow()
            .get(store_id)
            .map(|k| KeychainKey::from_bytes(*k)))
    }
    fn set(&self, _store_id: &StoreId, _key: &KeychainKey) -> Result<(), Error> {
        unreachable!("the slot code never writes the keychain")
    }
    fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
        self.0.borrow_mut().remove(store_id);
        Ok(())
    }
}

/// A closed store in a fresh directory, with both slots written, and a key store holding the
/// keychain slot's wrapping key.
fn store_with_slots() -> (tempfile::TempDir, StoreId, LocalKeyStore) {
    let dir = tempfile::tempdir().unwrap();
    let data_key = DataKey::from_bytes(DATA_KEY);
    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &support::clock()).unwrap();
    let store_id = store.header().unwrap().store_id;
    drop(store);
    slots::create(
        dir.path(),
        &store_id,
        &data_key,
        &KeychainKey::from_bytes(KEYCHAIN_KEY),
        &RecoveryKey::from_bytes(RECOVERY_KEY),
        &support::clock(),
    )
    .unwrap();
    let keys = LocalKeyStore::default();
    keys.0.borrow_mut().insert(store_id, KEYCHAIN_KEY);
    (dir, store_id, keys)
}

fn same(a: &DataKey, b: &DataKey) -> bool {
    a.db_subkey().unwrap().ct_eq(&b.db_subkey().unwrap())
}

/// Every byte of every file in the store directory.
fn all_bytes(dir: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        bytes.extend(std::fs::read(entry.unwrap().path()).unwrap());
    }
    bytes
}

#[test]
fn the_store_opens_through_the_keychain_slot_and_through_the_recovery_slot() {
    let (dir, _, keys) = store_with_slots();
    let through_keychain = slots::unwrap_with_keychain(dir.path(), &keys)
        .unwrap()
        .expect("the keychain holds the wrapping key");
    let through_recovery =
        slots::unwrap_with_recovery(dir.path(), &RecoveryKey::from_bytes(RECOVERY_KEY)).unwrap();
    let expected = DataKey::from_bytes(DATA_KEY);
    assert!(same(&through_keychain, &expected));
    assert!(same(&through_recovery, &expected));
    drop(Store::open(dir.path(), &through_keychain.db_key().unwrap()).unwrap());
    drop(Store::open(dir.path(), &through_recovery.db_key().unwrap()).unwrap());
}

#[test]
fn the_slots_hold_the_data_model_fields() {
    let (dir, store_id, _) = store_with_slots();
    let file = slots::read(dir.path()).unwrap();
    assert_eq!(file.format_version, 1);
    assert_eq!(file.store_id, store_id);
    assert_eq!(file.slots.len(), 2, "v1.0 has two methods (FR-055)");
    let keychain = file.slot(Method::Keychain).unwrap();
    let recovery = file.slot(Method::Recovery).unwrap();
    assert_eq!(
        (keychain.slot_id, keychain.method.as_str()),
        (1, "keychain")
    );
    assert_eq!(
        (recovery.slot_id, recovery.method.as_str()),
        (2, "recovery")
    );
    assert_eq!(WRAPPED_LEN, 48, "32-byte ciphertext and 16-byte tag");
    assert_eq!(NONCE_LEN, 24, "XChaCha20-Poly1305");
    assert_eq!(keychain.key_id, None);
    let expected_id = RecoveryKey::from_bytes(RECOVERY_KEY).key_id().stored();
    assert_eq!(recovery.key_id.as_deref(), Some(expected_id.as_str()));
    assert_eq!(keychain.created_at, support::CREATED_AT);
    assert_eq!(recovery.created_at, support::CREATED_AT);
    assert_ne!(keychain.wrapped_data_key, recovery.wrapped_data_key);
}

#[test]
fn every_wrap_has_a_fresh_nonce() {
    let (one, _, _) = store_with_slots();
    let (two, _, _) = store_with_slots();
    let one = slots::read(one.path()).unwrap();
    let two = slots::read(two.path()).unwrap();
    let mut nonces: Vec<[u8; NONCE_LEN]> = one
        .slots
        .iter()
        .chain(&two.slots)
        .map(|s| s.wrap_nonce)
        .collect();
    nonces.sort_unstable();
    nonces.dedup();
    assert_eq!(nonces.len(), 4, "four wraps, four different nonces");
}

#[test]
fn no_copy_of_the_data_key_or_the_keychain_key_is_in_the_files() {
    let (dir, _, _) = store_with_slots();
    let bytes = all_bytes(dir.path());
    for secret in [DATA_KEY, KEYCHAIN_KEY, RECOVERY_KEY] {
        assert!(!support::contains(&bytes, &secret), "raw bytes");
        let hex = HEXLOWER.encode(&secret);
        assert!(!support::contains(&bytes, hex.as_bytes()), "hex text");
    }
}

#[test]
fn a_wrong_key_is_refused_and_a_missing_keychain_entry_is_not_an_error() {
    let (dir, store_id, keys) = store_with_slots();
    let wrong = RecoveryKey::from_bytes([0x18; 32]);
    assert!(matches!(
        slots::unwrap_with_recovery(dir.path(), &wrong),
        Err(Error::StoreKeyRejected)
    ));
    keys.0.borrow_mut().insert(store_id, [0xC4; 32]);
    assert!(matches!(
        slots::unwrap_with_keychain(dir.path(), &keys),
        Err(Error::StoreKeyRejected)
    ));
    keys.delete(&store_id).unwrap();
    assert!(
        slots::unwrap_with_keychain(dir.path(), &keys)
            .unwrap()
            .is_none()
    );
}

/// D25: the associated data binds a slot to its store. Both stores' keychain slots are sealed
/// under the same wrapping key, so only the associated data can refuse a slot moved between them.
#[test]
fn a_slot_moved_to_another_store_is_refused() {
    let (one, _, _) = store_with_slots();
    let (two, two_id, two_keys) = store_with_slots();
    let first = slots::read(one.path()).unwrap();
    let text = std::fs::read_to_string(two.path().join(SLOTS_FILE)).unwrap();
    let theirs = slots::read(two.path()).unwrap();
    let own = theirs.slot(Method::Keychain).unwrap();
    let moved = first.slot(Method::Keychain).unwrap();
    let rewritten = text
        .replacen(
            &HEXLOWER.encode(&own.wrapped_data_key),
            &HEXLOWER.encode(&moved.wrapped_data_key),
            1,
        )
        .replacen(
            &HEXLOWER.encode(&own.wrap_nonce),
            &HEXLOWER.encode(&moved.wrap_nonce),
            1,
        );
    std::fs::write(two.path().join(SLOTS_FILE), rewritten).unwrap();
    assert_eq!(slots::read(two.path()).unwrap().store_id, two_id);
    assert!(matches!(
        slots::unwrap_with_keychain(two.path(), &two_keys),
        Err(Error::StoreKeyRejected)
    ));
}

#[test]
fn creating_slots_twice_is_refused_and_a_missing_file_is_store_missing() {
    let (dir, store_id, _) = store_with_slots();
    let again = slots::create(
        dir.path(),
        &store_id,
        &DataKey::from_bytes(DATA_KEY),
        &KeychainKey::from_bytes(KEYCHAIN_KEY),
        &RecoveryKey::from_bytes(RECOVERY_KEY),
        &support::clock(),
    );
    assert!(matches!(again, Err(Error::StoreExists)));
    let empty = tempfile::tempdir().unwrap();
    assert!(matches!(
        slots::read(empty.path()),
        Err(Error::StoreMissing)
    ));
}

/// FR-054, ACCESS-02: the data key is reached through the keychain or the recovery key and nothing
/// else. The two unwrap functions take only the store directory and that one key source: no
/// account, sign-in, network address or provider handle appears anywhere on the path.
#[test]
fn no_outside_provider_is_on_the_path_to_the_data_key() {
    let (dir, _, keys) = store_with_slots();
    let by_keychain: fn(&Path, &dyn KeyStore) -> Result<Option<DataKey>, Error> =
        slots::unwrap_with_keychain;
    let by_recovery: fn(&Path, &RecoveryKey) -> Result<DataKey, Error> =
        slots::unwrap_with_recovery;
    assert!(by_keychain(dir.path(), &keys).unwrap().is_some());
    assert!(by_recovery(dir.path(), &RecoveryKey::from_bytes(RECOVERY_KEY)).is_ok());
}
