//! A keychain that cannot be reached counts as a missing key (spec 002 T042; FR-004, owner
//! decision D27-A; Codex review of PR #75): start asks for the recovery key, and the recovery key
//! opens the store without the keychain.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{Recovery, Refusal, Started};
use support::startup_kit::*;

/// FR-004, D27-A: with the keychain unreachable, start asks for the recovery key; the recovery key
/// opens the store, and the owner is told no fresh key could be stored on this computer.
#[test]
fn with_the_keychain_unreachable_the_recovery_key_opens_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    keys.refuse_get.set(true);
    keys.refuse_set.set(true);

    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err().unwrap(),
        Refusal::NeedsRecoveryKey
    );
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
}
