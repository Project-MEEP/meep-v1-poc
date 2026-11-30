//! The `KeyStore` rules every implementation holds (FR-005, PLAN-15, FOUND-07, FOUND-12): the
//! in-memory double (`key_store_double.rs`) and the operating-system keychain (`os_keystore.rs`)
//! run the same generic checks. Each test target includes this with `mod key_store_rules;`.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::ids::StoreId;
use meep_storage::keychain::{KeyStore, KeychainKey};

pub fn key(b: u8) -> KeychainKey {
    KeychainKey::from_bytes([b; 32])
}

pub fn round_trip<K: KeyStore>(ks: &K, id: &StoreId) {
    ks.set(id, &key(0x31)).unwrap();
    let got = ks.get(id).unwrap().expect("set entry is there");
    assert!(got.ct_eq(&key(0x31)));
}

pub fn never_set_is_none<K: KeyStore>(ks: &K, id: &StoreId) {
    assert!(ks.get(id).unwrap().is_none());
}

pub fn set_replaces<K: KeyStore>(ks: &K, id: &StoreId) {
    ks.set(id, &key(0x31)).unwrap();
    ks.set(id, &key(0x32)).unwrap();
    let got = ks.get(id).unwrap().expect("entry is there");
    assert!(got.ct_eq(&key(0x32)));
    assert!(!got.ct_eq(&key(0x31)));
}

pub fn delete_removes<K: KeyStore>(ks: &K, id: &StoreId) {
    ks.set(id, &key(0x31)).unwrap();
    ks.delete(id).unwrap();
    assert!(ks.get(id).unwrap().is_none());
}

pub fn delete_missing_is_ok<K: KeyStore>(ks: &K, id: &StoreId) {
    ks.delete(id).unwrap();
}

pub fn entries_are_separate<K: KeyStore>(ks: &K, a: &StoreId, b: &StoreId) {
    ks.set(a, &key(0x41)).unwrap();
    ks.set(b, &key(0x42)).unwrap();
    ks.delete(a).unwrap();
    assert!(ks.get(a).unwrap().is_none());
    assert!(
        ks.get(b)
            .unwrap()
            .expect("b is untouched")
            .ct_eq(&key(0x42))
    );
}
