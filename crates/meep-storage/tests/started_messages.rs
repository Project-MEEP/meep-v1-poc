//! How the store was opened maps to its owner message (spec 002 T052; FR-002, FR-004, PLAN-26,
//! owner decisions D27-A and D29).
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{Recovery, Started};
use support::startup_kit::*;

fn message(id: MessageId) -> Option<OwnerMessage> {
    Some(OwnerMessage {
        id,
        args: Vec::new(),
    })
}

/// FR-002: a first run is told its recovery key is shown once.
#[test]
fn a_first_run_has_the_recovery_key_message() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
    assert!(matches!(started, Started::Created { .. }));
    assert_eq!(
        started.message(),
        message(MessageId::StoreCreatedRecoveryKey)
    );
}

/// FR-003: a normal open says nothing.
#[test]
fn a_normal_open_has_no_message() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
    assert!(matches!(started, Started::Opened(_)));
    assert_eq!(started.message(), None);
}

/// FR-004, D29: the recovery key opened the store and a fresh key was stored on this computer.
#[test]
fn a_recovery_that_stored_a_fresh_key_says_so() {
    let dir = tempfile::tempdir().unwrap();
    made_store(dir.path(), &Keys::new());
    // A key store that holds nothing for this store: the key on this computer is missing.
    let keys = Keys::new();
    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
    let started = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap();
    assert!(matches!(
        started,
        Started::Recovered {
            keychain_key_stored: true,
            ..
        }
    ));
    assert_eq!(started.message(), message(MessageId::StoreRecoveredNewKey));
}

/// FR-004, D27-A, D29: the recovery key opened the store but no fresh key could be stored.
#[test]
fn a_recovery_that_could_not_store_a_fresh_key_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    keys.refuse_get.set(true);
    keys.refuse_set.set(true);
    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
    let started = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap();
    assert!(matches!(
        started,
        Started::Recovered {
            keychain_key_stored: false,
            ..
        }
    ));
    assert_eq!(
        started.message(),
        message(MessageId::StoreRecoveredKeyNotStored)
    );
}
