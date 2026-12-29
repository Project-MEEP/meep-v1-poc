//! A recovery open that cannot store a fresh key leaves the keychain slot as it was (spec 002 T052;
//! FR-004, owner decision D27-A). The slot is rewrapped only after the fresh key is stored, so a
//! keychain that comes back still opens the store with no typing.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_storage::keychain::KeyStore;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots::SLOTS_FILE;
use meep_storage::startup::{Recovery, Started};
use support::startup_kit::*;

#[test]
fn a_recovery_that_cannot_store_a_fresh_key_changes_no_slot() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let slots_before = std::fs::read(dir.path().join(SLOTS_FILE)).unwrap();
    keys.refuse_get.set(true);
    keys.refuse_set.set(true);

    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
    let Started::Recovered {
        open,
        keychain_key_stored,
    } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
    else {
        panic!("the recovery key opens the store");
    };
    assert!(!keychain_key_stored);
    drop(open);
    assert!(
        std::fs::read(dir.path().join(SLOTS_FILE)).unwrap() == slots_before,
        "store.keys changed"
    );

    // The keychain comes back with the key it always held: the store opens with no typing.
    keys.refuse_get.set(false);
    keys.refuse_set.set(false);
    assert!(matches!(
        start(dir.path(), &keys, Recovery::NotGiven).unwrap(),
        Started::Opened(_)
    ));
}

/// What happens today when the fresh key is stored but the slot cannot be rewrapped (FR-004,
/// D27-A; the retroactive review of PR #78). The open goes on and reports no stored key, the slot
/// file is unchanged, and the keychain now holds the fresh key, which no slot wraps and which has
/// replaced the key it held before. So the next start asks for the recovery key, which still opens
/// the store; nothing is lost. Whether the earlier key should be put back is owner question D116.
#[test]
fn a_stored_key_whose_slot_cannot_be_rewrapped_leaves_the_recovery_key_needed() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = made_store(dir.path(), &keys);
    let slots_before = std::fs::read(dir.path().join(SLOTS_FILE)).unwrap();
    // The keychain has lost the entry, so start-up asks for the recovery key, and it takes the
    // fresh key. A folder where the rewrap stages its file makes the rewrap fail.
    keys.delete(&id).unwrap();
    let staged = dir.path().join("store.keys.new");
    std::fs::create_dir(&staged).unwrap();
    let sets_before = keys.sets.get();

    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
    let Started::Recovered {
        open,
        keychain_key_stored,
    } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
    else {
        panic!("the recovery key opens the store");
    };
    assert!(!keychain_key_stored);
    assert_eq!(keys.sets.get(), sets_before + 1, "the fresh key was stored");
    drop(open);
    assert!(
        std::fs::read(dir.path().join(SLOTS_FILE)).unwrap() == slots_before,
        "store.keys changed"
    );

    // The keychain comes back, holding the fresh key: it does not open the slot, so the owner is
    // asked for the recovery key, and that key still opens the store.
    std::fs::remove_dir(&staged).unwrap();
    assert!(matches!(
        start(dir.path(), &keys, Recovery::NotGiven),
        Err(meep_storage::startup::Refusal::NeedsRecoveryKey)
    ));
    assert!(matches!(
        start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap(),
        Started::Recovered { .. }
    ));
}
