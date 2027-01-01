//! A refused start changes nothing it did not make (spec 002 T041, T051; FR-007, owner decisions
//! D24 and D26; Codex review of PR #75). A log or shared-memory file with no database beside it is
//! kept, not removed as if a first run had made it; and a store made by a newer Meep is refused
//! before any read-write connection, so a pending log is neither applied nor removed.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use data_encoding::HEXLOWER;
use hkdf::Hkdf;
use meep_core::errors::Error;
use meep_storage::slots::SLOTS_FILE;
use meep_storage::startup::{CREATING_FILE, Recovery, Refusal};
use meep_storage::store::NEWEST_FORMAT_VERSION;
use sha2::Sha256;
use support::startup_kit::*;
use support::{STORE_FILE, WAL_FILE};

const SHM_FILE: &str = "store.db-shm";

/// D26: a first run removes only what it made. A log file found with no database beside it was
/// not made by this run, so start refuses before writing anything and the file is kept as it was.
#[test]
fn a_log_file_with_no_database_is_kept_and_start_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let log = b"MEEP-SYNTHETIC-LOG-BYTES".to_vec();
    std::fs::write(dir.path().join(WAL_FILE), &log).unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::Failed(Error::StoreExists));
    assert!(
        std::fs::read(dir.path().join(WAL_FILE)).ok() == Some(log),
        "the log file changed or was removed"
    );
    for made in [STORE_FILE, SHM_FILE, SLOTS_FILE, CREATING_FILE] {
        assert!(!dir.path().join(made).exists(), "{made}");
    }
    assert_eq!(keys.sets.get(), 0, "nothing was put in the keychain");
}

/// D24: a store made by a newer Meep, with a log not yet written back, is refused and neither
/// `store.db` nor its log changes.
#[test]
fn a_newer_store_with_a_pending_log_is_refused_and_both_files_are_kept() {
    let made = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(made.path(), &keys);

    // The crash-state copy, as in tests/engine_behavior.rs: the files are copied while the
    // connection that wrote the newer version is still open, so the copy has a pending log.
    let conn = keyed(made.path());
    conn.execute(
        "UPDATE store_header SET format_version = ?1 WHERE id = 1",
        [NEWEST_FORMAT_VERSION + 1],
    )
    .unwrap();
    let crashed = tempfile::tempdir().unwrap();
    for (name, bytes) in files(made.path()) {
        std::fs::write(crashed.path().join(name.file_name().unwrap()), bytes).unwrap();
    }
    drop(conn);
    let db_before = std::fs::read(crashed.path().join(STORE_FILE)).unwrap();
    let log_before = std::fs::read(crashed.path().join(WAL_FILE)).unwrap();
    assert!(!log_before.is_empty(), "the copy has a pending log");

    let refusal = start(crashed.path(), &keys, Recovery::NotGiven)
        .err()
        .unwrap();
    assert_eq!(refusal, Refusal::Failed(Error::StoreTooNew));
    assert!(
        std::fs::read(crashed.path().join(STORE_FILE)).unwrap() == db_before,
        "store.db changed"
    );
    assert!(
        std::fs::read(crashed.path().join(WAL_FILE)).ok() == Some(log_before),
        "the pending log changed or was removed"
    );
}

/// A raw connection to a store made by `made_store`, keyed with the database key derived from the
/// synthetic data key (HKDF-SHA-256, no salt, `meep/db-key/v1`).
fn keyed(dir: &std::path::Path) -> rusqlite::Connection {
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
    conn
}
