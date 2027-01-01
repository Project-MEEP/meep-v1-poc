//! Opening with and without a key (spec 002 T039; FR-001, FR-003, FR-004, SC-001, R2). Start-up
//! opens a store with the key kept on this computer or with the recovery key, and refuses it with
//! no key and with a wrong key without revealing anything about its contents.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::messages::MessageId;
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{Recovery, Refusal, Started};
use support::startup_kit::*;

/// FR-003, FR-004, SC-001: the normal key opens with no typing; the recovery key opens too.
#[test]
fn the_store_opens_with_the_normal_key_and_with_the_recovery_key() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);

    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
    assert!(matches!(started, Started::Opened(_)));
    let open = open_store(started);
    assert_eq!(open.store().header().unwrap().store_id, store_id);
    drop(open);

    keys.delete(&store_id).unwrap();
    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
    let started = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap();
    assert!(matches!(started, Started::Recovered { .. }));
    assert_eq!(
        open_store(started).store().header().unwrap().store_id,
        store_id
    );
}

/// FR-003, R2: with no key the owner is asked for the recovery key, and a wrong key is refused.
/// Neither refusal carries anything from the store, and neither changes a file but the boot log.
#[test]
fn no_key_and_a_wrong_key_are_refused_and_reveal_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();
    let before = files(dir.path());

    let no_key = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(no_key, Refusal::NeedsRecoveryKey);
    let wrong = RecoveryKey::from_bytes([0x18; 32]);
    let wrong_key = start(dir.path(), &keys, Recovery::Key(&wrong))
        .err()
        .unwrap();
    assert_eq!(wrong_key, Refusal::WrongKey);
    assert_eq!(wrong_key.message().id, MessageId::StoreWrongKey);

    for refusal in [&no_key, &wrong_key] {
        assert!(refusal.message().args.is_empty());
        let shown = format!("{refusal:?}");
        assert!(!shown.contains(&store_id.to_string()), "{shown}");
    }
    let lines = ["E-STORE-NEEDS-RECOVERY-KEY", "E-STORE-KEY-REJECTED"];
    let after = files(dir.path());
    let expected = with_boot_log(before, dir.path(), &lines);
    assert_eq!(
        after, expected,
        "only the boot log is new, with a line for each"
    );
}

/// FR-004: a key on this computer that does not open the slot counts as lost, so the owner is
/// asked for the recovery key rather than told the store is broken.
#[test]
fn a_wrong_key_on_this_computer_asks_for_the_recovery_key() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.set(&store_id, &KeychainKey::from_bytes([0x3C; 32]))
        .unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::NeedsRecoveryKey);
    assert_eq!(refusal.message().id, MessageId::StoreNeedsRecoveryKey);
}
