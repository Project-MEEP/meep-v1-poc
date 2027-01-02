//! Lost keys (spec 002 T042; FR-004, R7). With the normal key missing the recovery key opens the
//! store and a fresh normal key is put back; with both missing the store stays closed with
//! `store-lost-both-keys`, and no input of any kind opens it.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Cause, Error};
use meep_core::messages::MessageId;
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots::{SLOTS_FILE, WRAPPED_LEN};
use meep_storage::startup::{Recovery, Refusal, Started};
use support::startup_kit::*;

/// FR-004: the recovery key opens the store when the normal key is missing, a fresh normal key is
/// stored, the next start needs no typing, and the old normal key no longer opens it.
#[test]
fn with_the_normal_key_missing_the_recovery_key_opens_and_a_fresh_key_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();

    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
    let Started::Recovered {
        open,
        keychain_key_stored,
    } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
    else {
        panic!("the recovery key opens the store");
    };
    assert!(keychain_key_stored);
    drop(open);
    let fresh = keys.get(&store_id).unwrap().unwrap();
    assert!(!fresh.ct_eq(&KeychainKey::from_bytes(KEYCHAIN_KEY)));

    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
    assert!(matches!(started, Started::Opened(_)));
    drop(started);

    keys.set(&store_id, &KeychainKey::from_bytes(KEYCHAIN_KEY))
        .unwrap();
    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::NeedsRecoveryKey, "the old key is retired");
}

/// FR-004, R7: with both keys missing the store stays closed, the owner is told plainly, and no
/// file changes but the boot log, which holds one line for the refusal (T133).
#[test]
fn with_both_keys_missing_the_store_stays_closed_with_store_lost_both_keys() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();
    let before = files(dir.path());

    let refusal = start(dir.path(), &keys, Recovery::Lost).err().unwrap();
    assert_eq!(refusal, Refusal::LostBothKeys);
    let message = refusal.message();
    assert_eq!(message.id, MessageId::StoreLostBothKeys);
    assert!(message.args.is_empty());
    let lines = ["E-STORE-LOST-BOTH-KEYS"];
    assert_eq!(files(dir.path()), with_boot_log(before, dir.path(), &lines));
}

/// FR-004: no bypass. With the normal key missing, every input but the store's own recovery key
/// leaves the store closed: no key, "lost", a wrong key, and the recovery key of another store.
#[test]
fn no_input_but_the_recovery_key_opens_a_store_whose_normal_key_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();

    let other_dir = tempfile::tempdir().unwrap();
    let Started::Created { mut setup } =
        start(other_dir.path(), &Keys::new(), Recovery::NotGiven).unwrap()
    else {
        panic!("the other store is created");
    };
    let other_key = setup.show_once().unwrap();
    let wrong = RecoveryKey::from_bytes([0x18; 32]);
    let attempts = [
        (Recovery::NotGiven, Refusal::NeedsRecoveryKey),
        (Recovery::Lost, Refusal::LostBothKeys),
        (Recovery::Key(&wrong), Refusal::WrongKey),
        (Recovery::Key(other_key), Refusal::WrongKey),
    ];
    for (input, expected) in attempts {
        assert_eq!(start(dir.path(), &keys, input).err().unwrap(), expected);
    }
    assert!(keys.get(&store_id).unwrap().is_none(), "nothing was stored");
}

/// FR-004, FR-056 (break: every key that does not open the slot is called wrong): a damaged recovery slot names the
/// right key by its ID, so that key is not called wrong. Another key still is.
#[test]
fn a_damaged_recovery_slot_does_not_call_the_right_key_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();
    let path = dir.path().join(SLOTS_FILE);
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for slot in doc["slots"].as_array_mut().unwrap() {
        if slot["method"] == "recovery" {
            slot["wrapped_data_key"] = "00".repeat(WRAPPED_LEN).into();
        }
    }
    std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();

    let right = RecoveryKey::from_bytes(RECOVERY_KEY);
    let wrong = RecoveryKey::from_bytes([0x18; 32]);
    let damaged = Refusal::Failed(Error::StoreOpenFailed { cause: Cause::None });
    for (key, expected) in [(&right, damaged), (&wrong, Refusal::WrongKey)] {
        let refused = start(dir.path(), &keys, Recovery::Key(key)).err();
        assert_eq!(refused, Some(expected));
    }
}
