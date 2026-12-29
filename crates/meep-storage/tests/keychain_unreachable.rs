//! A keychain that cannot be reached is an outcome of its own (spec 002 T042; FR-004, owner
//! decisions D27-A and D167 C2 b; issue #178): without a recovery key the start is refused with
//! `store-keychain-unreachable`, with the right one the store opens, and no key is stored or
//! removed because of it. A keychain that answers "no entry" or a key that does not open the slot
//! still asks for the recovery key.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::messages::MessageId;
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{Recovery, Refusal, Started};
use support::startup_kit::*;

fn unreachable_keychain() -> (tempfile::TempDir, Keys) {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    keys.refuse_get.set(true);
    (dir, keys)
}

/// D167 C2 b: no recovery key given, so the start is refused with the keychain's own message.
#[test]
fn without_a_recovery_key_the_start_is_refused_as_unreachable() {
    let (dir, keys) = unreachable_keychain();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();

    assert_eq!(refusal, Refusal::KeychainUnreachable);
    assert_eq!(refusal.message().id, MessageId::StoreKeychainUnreachable);
}

/// An unreachable keychain never becomes "lost both keys", even when the owner says both are lost.
#[test]
fn an_unreachable_keychain_is_never_lost_both_keys() {
    let (dir, keys) = unreachable_keychain();

    let refusal = start(dir.path(), &keys, Recovery::Lost).err().unwrap();

    assert_eq!(refusal, Refusal::KeychainUnreachable);
}

/// FR-004: the right recovery key opens the store, and nothing is written to the keychain.
#[test]
fn with_the_recovery_key_the_store_opens_and_no_key_is_stored() {
    let (dir, keys) = unreachable_keychain();
    let sets = keys.sets.get();
    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);

    let Started::Recovered {
        open,
        keychain_key_stored,
    } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
    else {
        panic!("the recovery key opens the store");
    };

    assert!(!keychain_key_stored);
    assert_eq!(keys.sets.get(), sets, "a key was stored");
    drop(open);
}

/// A wrong recovery key is a wrong key, not an unreachable keychain.
#[test]
fn with_a_wrong_recovery_key_the_start_is_refused_as_a_wrong_key() {
    let (dir, keys) = unreachable_keychain();
    let wrong = RecoveryKey::from_bytes([0x18; 32]);

    let refusal = start(dir.path(), &keys, Recovery::Key(&wrong))
        .err()
        .unwrap();

    assert_eq!(refusal, Refusal::WrongKey);
}

/// A reachable keychain with no entry keeps its own answer.
#[test]
fn a_reachable_keychain_with_no_entry_asks_for_the_recovery_key() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = made_store(dir.path(), &keys);
    keys.delete(&id).unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();

    assert_eq!(refusal, Refusal::NeedsRecoveryKey);
    assert_eq!(refusal.message().id, MessageId::StoreNeedsRecoveryKey);
}

/// A reachable keychain whose key does not open the slot keeps its own answer.
#[test]
fn a_reachable_key_that_does_not_open_the_slot_asks_for_the_recovery_key() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = made_store(dir.path(), &keys);
    keys.set(&id, &KeychainKey::from_bytes([0x42; 32])).unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();

    assert_eq!(refusal, Refusal::NeedsRecoveryKey);
}

/// A refusal changes no file and leaves the keychain's entry: once the keychain is back, the
/// store opens with no typing.
#[test]
fn a_refusal_changes_nothing_on_disk_or_in_the_keychain() {
    let (dir, keys) = unreachable_keychain();
    let (before, sets) = (files(dir.path()), keys.sets.get());

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();

    assert_eq!(refusal, Refusal::KeychainUnreachable);
    assert!(files(dir.path()) == before, "a file changed");
    assert_eq!(keys.sets.get(), sets, "a key was stored");
    keys.refuse_get.set(false);
    assert!(matches!(
        start(dir.path(), &keys, Recovery::NotGiven).unwrap(),
        Started::Opened(_)
    ));
}
