//! A keychain entry that is not a key, because it does not hold exactly 32 bytes (FR-004, FOUND-12): the
//! keychain answered, so the entry counts as a lost key and not as a keychain that cannot be reached. The
//! recovery key then opens the store and replaces the entry, and the next start needs no typing.
//!
//! The keychain is `FileKeyStore`, which reads an entry by the same rule as `OsKeyStore`. Needs the
//! test-only `failpoints` feature. Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::Error;
use meep_storage::keychain::{FileKeyStore, KeyStore};
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots;
use meep_storage::startup::{self, Recovery, Refusal, Started};
use std::path::{Path, PathBuf};

/// A store made by using the product, whose keychain entry was then replaced by `bytes` bytes.
struct Store {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    keys: FileKeyStore,
    recovery: RecoveryKey,
}

impl Store {
    fn with_entry_of(bytes: usize) -> Store {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, keychain) = (tmp.path().join("store"), tmp.path().join("keychain.json"));
        let keys = FileKeyStore::at(&keychain);
        let Ok(Started::Created { mut setup }) =
            startup::start(&dir, &keys, Recovery::NotGiven, &support::clock())
        else {
            panic!("the first run makes the store");
        };
        let printed = setup.show_once().unwrap().printed();
        let open = setup.confirm_first_run(&printed).unwrap();
        let recovery_key = RecoveryKey::parse(&printed).unwrap();
        drop(open);
        replace_entry(&keychain, &dir, bytes);
        Store {
            _tmp: tmp,
            dir,
            keys,
            recovery: recovery_key,
        }
    }

    fn start(&self, recovery: Recovery<'_>) -> Result<Started, Refusal> {
        startup::start(&self.dir, &self.keys, recovery, &support::clock())
    }
}

/// Put an entry of `bytes` bytes in the keychain file for the store in `dir`.
fn replace_entry(keychain: &Path, dir: &Path, bytes: usize) {
    let id = slots::read(dir).unwrap().store_id.to_string();
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(keychain).unwrap()).unwrap();
    doc["entries"][&id] = serde_json::Value::from("5a".repeat(bytes));
    std::fs::write(keychain, serde_json::to_vec(&doc).unwrap()).unwrap();
}

const WRONG_LENGTHS: [usize; 4] = [0, 16, 31, 33];

/// FOUND-12 (break: a wrong length read as a keychain failure): such an entry is refused as a key that
/// does not fit, never returned as one and never read as "no entry".
#[test]
fn an_entry_of_the_wrong_length_is_a_rejected_key() {
    for bytes in WRONG_LENGTHS {
        let store = Store::with_entry_of(bytes);
        let id = slots::read(&store.dir).unwrap().store_id;
        let read = store.keys.get(&id);
        assert!(
            matches!(read, Err(Error::StoreKeyRejected)),
            "{bytes} bytes"
        );
    }
}

/// FR-004 (the same break): the start asks for the recovery key, which opens the store and replaces the
/// entry, so the next start opens it with no typing.
#[test]
fn an_entry_of_the_wrong_length_is_a_lost_key_that_recovery_replaces() {
    for bytes in WRONG_LENGTHS {
        let store = Store::with_entry_of(bytes);
        let refusal = store.start(Recovery::NotGiven).err().unwrap();
        assert_eq!(refusal, Refusal::NeedsRecoveryKey, "{bytes} bytes");
        let started = store.start(Recovery::Key(&store.recovery)).unwrap();
        assert!(
            matches!(
                started,
                Started::Recovered {
                    keychain_key_stored: true,
                    ..
                }
            ),
            "{bytes} bytes"
        );
        drop(started);
        let next = store.start(Recovery::NotGiven).unwrap();
        assert!(matches!(next, Started::Opened(_)), "{bytes} bytes");
    }
}
