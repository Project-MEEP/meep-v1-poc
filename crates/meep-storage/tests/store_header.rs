//! A store made by a newer Meep is refused (spec 002 T044's format-version part, T051; FR-007, R7,
//! R9, owner decision D24): a store whose data-model.md store_header.format_version is newer than
//! this Meep opens, and a `store.keys` with a newer layout, are both refused with
//! `store-version-too-new`, and a slot file that belongs to another store is refused. The
//! store_header fields themselves are covered by `tests/store_core.rs` (T023), and the key_slots
//! formats by `tests/key_slots.rs` (T148).
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use data_encoding::HEXLOWER;
use hkdf::Hkdf;
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_storage::slots::SLOTS_FILE;
use meep_storage::startup::{Recovery, Refusal};
use meep_storage::store::{FORMAT_VERSION, NEWEST_FORMAT_VERSION};
use sha2::Sha256;
use support::STORE_FILE;
use support::startup_kit::*;

/// Set the header's format version of a store made by `made_store`, reaching the database with the
/// key derived from the synthetic data key (HKDF-SHA-256, no salt, `meep/db-key/v1`).
fn set_format_version(dir: &std::path::Path, version: u32) {
    let mut db_key = [0u8; 32];
    Hkdf::<Sha256>::new(None, &DATA_KEY)
        .expand(b"meep/db-key/v1", &mut db_key)
        .unwrap();
    let conn = rusqlite::Connection::open(dir.join(STORE_FILE)).unwrap();
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{}'\";",
        HEXLOWER.encode(&db_key)
    ))
    .unwrap();
    conn.execute(
        "UPDATE store_header SET format_version = ?1 WHERE id = 1",
        [version],
    )
    .unwrap();
}

/// T044, D24: a header format version newer than this Meep opens is refused with its own message.
#[test]
fn a_store_with_a_newer_format_version_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    set_format_version(dir.path(), NEWEST_FORMAT_VERSION + 1);
    let slots_before = std::fs::read(dir.path().join(SLOTS_FILE)).unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::Failed(Error::StoreTooNew));
    assert_eq!(refusal.message().id, MessageId::StoreVersionTooNew);
    assert_eq!(
        std::fs::read(dir.path().join(SLOTS_FILE)).unwrap(),
        slots_before
    );
}

/// D24: the version comes before the rest of the header, which a newer Meep may have changed. The same header
/// with a version this Meep knows, or one that does not read, is damage and not a newer store.
#[test]
fn a_newer_store_whose_header_has_other_columns_is_refused_as_newer() {
    let newer = (NEWEST_FORMAT_VERSION + 1).to_string();
    let known = NEWEST_FORMAT_VERSION.to_string();
    for (version, is_newer) in [
        (newer.as_str(), true),
        (known.as_str(), false),
        ("'none'", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        made_store(dir.path(), &keys);
        support::keyed(dir.path(), &DATA_KEY)
            .execute_batch(&format!(
                "DROP TABLE store_header; CREATE TABLE store_header (format_version);
                 INSERT INTO store_header VALUES ({version});"
            ))
            .unwrap();
        let before = std::fs::read(dir.path().join(STORE_FILE)).unwrap();

        let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
        if is_newer {
            assert_eq!(refusal, Refusal::Failed(Error::StoreTooNew));
        } else {
            assert!(
                matches!(refusal, Refusal::Failed(Error::StoreOpenFailed { .. })),
                "{version}: {refusal:?}"
            );
            assert_eq!(refusal.message().id, MessageId::StoreUnreadable);
        }
        assert!(
            std::fs::read(dir.path().join(STORE_FILE)).unwrap() == before,
            "{version}"
        );
    }
}

/// Every version up to the newest still opens, so the check compares and does not refuse every store.
#[test]
fn a_store_up_to_the_newest_format_version_opens() {
    for version in [FORMAT_VERSION, NEWEST_FORMAT_VERSION] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        made_store(dir.path(), &keys);
        set_format_version(dir.path(), version);
        assert!(start(dir.path(), &keys, Recovery::NotGiven).is_ok());
    }
}

/// D24: a slot file with a newer layout is refused with the same message, and kept as it is.
#[test]
fn a_slot_file_with_a_newer_layout_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let path = dir.path().join(SLOTS_FILE);
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    doc["format_version"] = serde_json::json!(2);
    let newer = serde_json::to_vec(&doc).unwrap();
    std::fs::write(&path, &newer).unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::Failed(Error::StoreTooNew));
    assert_eq!(refusal.message().id, MessageId::StoreVersionTooNew);
    assert_eq!(std::fs::read(&path).unwrap(), newer);
}

/// A slot file from another store does not open this store's database, and the owner is told the
/// data file cannot be read rather than that the key is wrong.
#[test]
fn a_slot_file_from_another_store_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let open = open_store(start(other.path(), &keys, Recovery::NotGiven).unwrap());
    drop(open);
    std::fs::copy(other.path().join(SLOTS_FILE), dir.path().join(SLOTS_FILE)).unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert!(matches!(
        refusal,
        Refusal::Failed(Error::StoreOpenFailed { .. })
    ));
    assert_eq!(refusal.message().id, MessageId::StoreUnreadable);
}
