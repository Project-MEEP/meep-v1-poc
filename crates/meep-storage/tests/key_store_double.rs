//! The `KeyStore` rules, held by the in-memory double (FR-005, PLAN-15, FOUND-07, FOUND-12). The
//! rules live in `key_store_rules/`, so the operating-system keychain (`os_keystore.rs`, T046)
//! runs the same checks.
#![cfg(feature = "in-memory-key-store")]

mod key_store_rules;

use key_store_rules::*;
use meep_core::ids::StoreId;
use meep_storage::keychain::InMemoryKeyStore;

// FR-005, PLAN-15: a key that is set can be read back.
#[test]
fn a_key_that_is_set_is_read_back() {
    round_trip(&InMemoryKeyStore::new(), &StoreId::new());
}

// PLAN-15: an entry that was never set reads as absent, not as an error.
#[test]
fn an_entry_never_set_reads_as_none() {
    never_set_is_none(&InMemoryKeyStore::new(), &StoreId::new());
}

// FOUND-12: setting a new wrapping key replaces the old one.
#[test]
fn set_replaces_the_key_held_for_a_store() {
    set_replaces(&InMemoryKeyStore::new(), &StoreId::new());
}

// FR-015, PLAN-16: a deleted entry reads as absent.
#[test]
fn a_deleted_entry_reads_as_none() {
    delete_removes(&InMemoryKeyStore::new(), &StoreId::new());
}

// PLAN-16: deleting an entry that is not there succeeds, so a retried delete is safe.
#[test]
fn deleting_a_missing_entry_succeeds() {
    delete_missing_is_ok(&InMemoryKeyStore::new(), &StoreId::new());
}

// data-model.md store_header.store_id: each store has its own entry.
#[test]
fn entries_for_different_stores_are_separate() {
    entries_are_separate(&InMemoryKeyStore::new(), &StoreId::new(), &StoreId::new());
}

// FR-003: a keychain key never shows in debug output.
#[test]
fn a_keychain_key_never_shows_in_debug_output() {
    assert_eq!(format!("{:?}", key(0x42)), "KeychainKey(<redacted>)");
}
