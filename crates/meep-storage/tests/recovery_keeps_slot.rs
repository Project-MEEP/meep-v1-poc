//! A recovery open that cannot store a fresh key leaves the keychain slot as it was (spec 002 T052;
//! FR-004, owner decision D27-A). The slot is rewrapped only after the fresh key is stored, so a
//! keychain that comes back still opens the store with no typing.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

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
