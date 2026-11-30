//! The store file cannot be read without the key (spec 002 T040; FR-001, R2). The raw bytes of a
//! store made by start-up hold none of its content, and a copy of its files in another folder does
//! not open without a key.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::Error;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots::SLOTS_FILE;
use meep_storage::startup::{Recovery, Refusal};
use meep_storage::store::{DbKey, Store};
use support::startup_kit::*;
use support::{STORE_FILE, WAL_FILE, contains};

/// FR-001, R2: none of the store's content is in the database file or its log in the clear: not
/// its ids, not its table names, not the SQLite file header and not the first history entry.
#[test]
fn the_raw_bytes_of_the_store_file_hold_none_of_its_content() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let header = open.store().header().unwrap();
    drop(open);

    let store_id = header.store_id.to_string();
    let account_id = header.account_id.to_string();
    let needles: [&[u8]; 6] = [
        store_id.as_bytes(),
        account_id.as_bytes(),
        b"store_header",
        b"change_log",
        b"SQLite format 3",
        b"store_created",
    ];
    for name in [STORE_FILE, WAL_FILE, "store.db-shm"] {
        let Ok(bytes) = std::fs::read(dir.path().join(name)) else {
            continue;
        };
        for needle in needles {
            assert!(
                !contains(&bytes, needle),
                "{name} holds {:?} in the clear",
                String::from_utf8_lossy(needle)
            );
        }
    }
}

/// FR-001, R2: copied to another folder, the files open neither through start-up without a key
/// nor through the database with a guessed key.
#[test]
fn a_copy_of_the_files_in_another_folder_does_not_open_without_a_key() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    drop(open_store(
        start(dir.path(), &keys, Recovery::NotGiven).unwrap(),
    ));
    let copy = tempfile::tempdir().unwrap();
    for name in [STORE_FILE, SLOTS_FILE] {
        std::fs::copy(dir.path().join(name), copy.path().join(name)).unwrap();
    }

    let elsewhere = Keys::new();
    let refusal = start(copy.path(), &elsewhere, Recovery::NotGiven)
        .err()
        .unwrap();
    assert_eq!(refusal, Refusal::NeedsRecoveryKey);
    let guess = RecoveryKey::from_bytes([0x18; 32]);
    let refusal = start(copy.path(), &elsewhere, Recovery::Key(&guess))
        .err()
        .unwrap();
    assert_eq!(refusal, Refusal::WrongKey);
    assert!(matches!(
        Store::open(copy.path(), &DbKey::from_bytes([0x00; 32])),
        Err(Error::StoreKeyRejected)
    ));
}
