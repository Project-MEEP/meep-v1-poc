//! The `KeyStore` rules, held by the in-memory double and, from T048, by the operating-system
//! keychain (FR-005, PLAN-15, FOUND-07, FOUND-12). Each rule is a generic function so the OS
//! implementation can run the same checks.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::ids::StoreId;
use meep_storage::keychain::{InMemoryKeyStore, KeyStore, KeychainKey};

fn key(b: u8) -> KeychainKey {
    KeychainKey::from_bytes([b; 32])
}

fn round_trip<K: KeyStore>(ks: &K) {
    let id = StoreId::new();
    ks.set(&id, &key(0x31)).unwrap();
    let got = ks.get(&id).unwrap().expect("set entry is there");
    assert!(got.ct_eq(&key(0x31)));
}

fn never_set_is_none<K: KeyStore>(ks: &K) {
    assert!(ks.get(&StoreId::new()).unwrap().is_none());
}

fn set_replaces<K: KeyStore>(ks: &K) {
    let id = StoreId::new();
    ks.set(&id, &key(0x31)).unwrap();
    ks.set(&id, &key(0x32)).unwrap();
    let got = ks.get(&id).unwrap().expect("entry is there");
    assert!(got.ct_eq(&key(0x32)));
    assert!(!got.ct_eq(&key(0x31)));
}

fn delete_removes<K: KeyStore>(ks: &K) {
    let id = StoreId::new();
    ks.set(&id, &key(0x31)).unwrap();
    ks.delete(&id).unwrap();
    assert!(ks.get(&id).unwrap().is_none());
}

fn delete_missing_is_ok<K: KeyStore>(ks: &K) {
    ks.delete(&StoreId::new()).unwrap();
}

fn entries_are_separate<K: KeyStore>(ks: &K) {
    let (a, b) = (StoreId::new(), StoreId::new());
    ks.set(&a, &key(0x41)).unwrap();
    ks.set(&b, &key(0x42)).unwrap();
    ks.delete(&a).unwrap();
    assert!(ks.get(&a).unwrap().is_none());
    assert!(
        ks.get(&b)
            .unwrap()
            .expect("b is untouched")
            .ct_eq(&key(0x42))
    );
}

// FR-005, PLAN-15: a key that is set can be read back.
#[test]
fn a_key_that_is_set_is_read_back() {
    round_trip(&InMemoryKeyStore::new());
}

// PLAN-15: an entry that was never set reads as absent, not as an error.
#[test]
fn an_entry_never_set_reads_as_none() {
    never_set_is_none(&InMemoryKeyStore::new());
}

// FOUND-12: setting a new wrapping key replaces the old one.
#[test]
fn set_replaces_the_key_held_for_a_store() {
    set_replaces(&InMemoryKeyStore::new());
}

// FR-015, PLAN-16: a deleted entry reads as absent.
#[test]
fn a_deleted_entry_reads_as_none() {
    delete_removes(&InMemoryKeyStore::new());
}

// PLAN-16: deleting an entry that is not there succeeds, so a retried delete is safe.
#[test]
fn deleting_a_missing_entry_succeeds() {
    delete_missing_is_ok(&InMemoryKeyStore::new());
}

// data-model.md store_header.store_id: each store has its own entry.
#[test]
fn entries_for_different_stores_are_separate() {
    entries_are_separate(&InMemoryKeyStore::new());
}

// FR-003: a keychain key never shows in debug output.
#[test]
fn a_keychain_key_never_shows_in_debug_output() {
    assert_eq!(format!("{:?}", key(0x42)), "KeychainKey(<redacted>)");
}
