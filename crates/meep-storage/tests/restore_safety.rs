//! The safety copy's verify (directive 7c2b section 4.4; M13; Q3 as Executive Coordination ruled it:
//! opened `immutable=1`, test `the_safety_copy_verify_writes_nothing`, break M15). A store made by
//! using the product (a first start, records saved through the record store), closed, and its two files
//! copied into a folder as commit sets them aside in `restore.old/`. Synthetic values only.
//! Needs the test-only `in-memory-key-store` feature.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_core::address::Address;
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::ids::StoreId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keychain::InMemoryKeyStore;
use meep_storage::restore::safety::verify_safety_copy_with;
use meep_storage::slots;
use meep_storage::startup::{self, Recovery, Started};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";

/// Every name in `folder`, with each file's SHA-256: the listing and bytes the verify must not change.
fn listing(folder: &Path) -> BTreeMap<String, [u8; 32]> {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let bytes = std::fs::read(e.path()).unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                Sha256::digest(&bytes).into(),
            )
        })
        .collect()
}

/// A store with two saved notes, closed, and its two files copied into `<tmp>/restore.old`.
fn set_aside(tmp: &Path, keys: &InMemoryKeyStore) -> (std::path::PathBuf, StoreId) {
    let dir = tmp.join("store");
    let clock = Arc::new(FixedClock::new(
        parse_rfc3339("2026-12-09T10:11:12Z").unwrap(),
    ));
    let open = match startup::start(&dir, keys, Recovery::NotGiven, clock.as_ref()).unwrap() {
        Started::Created { mut setup } => {
            let printed = setup.show_once().expect("first display").printed();
            setup.confirm_first_run(&printed).expect("confirmed")
        }
        _ => panic!("a first run creates the store"),
    };
    let records = open.into_records(clock).unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    for text in ["synthetic note one", "synthetic note two"] {
        records
            .save(
                NOTES,
                text.as_bytes().to_vec(),
                Provenance::Entered,
                Vec::new(),
            )
            .unwrap();
    }
    drop(records);
    let old = tmp.join("restore.old");
    std::fs::create_dir(&old).unwrap();
    for name in ["store.db", "store.keys"] {
        std::fs::copy(dir.join(name), old.join(name)).unwrap();
    }
    let id = slots::read(&old).unwrap().store_id;
    (old, id)
}

/// Q3, V7, M15 (break M15: the copy opened with the normal read-only open): the verify opens the copy
/// with its own keys and its checks pass, and the folder's listing and bytes are the same before, while
/// it is open and after; no `-wal` or `-shm` is ever made there.
#[test]
fn the_safety_copy_verify_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let keys = InMemoryKeyStore::new();
    let (old, id) = set_aside(tmp.path(), &keys);
    let before = listing(&old);
    assert_eq!(
        before.keys().cloned().collect::<Vec<_>>(),
        vec!["store.db".to_string(), "store.keys".to_string()]
    );
    let mut during = BTreeMap::new();
    assert!(
        verify_safety_copy_with(&old, &id, &keys, &mut || during = listing(&old)),
        "the copy verifies"
    );
    assert_eq!(during, before, "nothing made or changed while it is open");
    assert_eq!(listing(&old), before, "nothing made or changed after");
}

/// M13 (break SV1: the store id the record names not checked): a copy is verified only as the store
/// the record names; with another store's id, or a keychain without the copy's entry, it does not verify,
/// and nothing in the folder changes. (D197: the answer is "not verified", no longer a refusal.)
#[test]
fn a_copy_that_is_not_the_old_store_does_not_verify() {
    let tmp = tempfile::tempdir().unwrap();
    let keys = InMemoryKeyStore::new();
    let (old, id) = set_aside(tmp.path(), &keys);
    let before = listing(&old);
    assert!(verify_safety_copy_with(&old, &id, &keys, &mut || {}));
    assert!(!verify_safety_copy_with(
        &old,
        &StoreId::new(),
        &keys,
        &mut || {}
    ));
    assert!(!verify_safety_copy_with(
        &old,
        &id,
        &InMemoryKeyStore::new(),
        &mut || {}
    ));
    assert_eq!(listing(&old), before);
}

/// Folder names only Unix allows: with a backslash, and on Linux one that is not UTF-8 (macOS refuses it).
#[cfg(unix)]
fn unix_names() -> Vec<std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    let names = [r"back\slash", r"\first", r"both\a?b=1"].map(std::ffi::OsString::from);
    let not_utf8 = std::ffi::OsString::from_vec(b"not-utf8-\xff".to_vec());
    let linux = cfg!(target_os = "linux").then_some(not_utf8);
    names.into_iter().chain(linux).collect()
}

#[cfg(not(unix))]
fn unix_names() -> Vec<std::ffi::OsString> {
    Vec::new()
}

/// #229: a sound copy verifies whatever the folder's name
/// holds. On Unix a backslash is part of a name, not a separator, and on Linux a name need not be UTF-8.
/// Beside each stands the folder that name would give if it were misread, without a store.
#[test]
fn a_copy_verifies_whatever_the_folder_is_called() {
    let names = ["plain", "a b#c%41&d+e", "é"].map(std::ffi::OsString::from);
    for name in names.into_iter().chain(unix_names()) {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join(&name);
        std::fs::create_dir(&folder).unwrap();
        let misread = name.to_string_lossy().replace('\\', "/");
        std::fs::create_dir_all(tmp.path().join(misread.trim_start_matches('/'))).unwrap();
        let keys = InMemoryKeyStore::new();
        let (old, id) = set_aside(&folder, &keys);
        assert!(
            verify_safety_copy_with(&old, &id, &keys, &mut || {}),
            "{name:?}"
        );
    }
}
