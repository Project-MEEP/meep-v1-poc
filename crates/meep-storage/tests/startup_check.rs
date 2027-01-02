//! The start-up check (spec 002 T079, T080; FR-013, FR-028, FR-033, FR-034, FOUND-03, FOUND-04,
//! owner decision D72-A). A later run checks the store's pages and then its history before handing
//! it over. A sound store opens read-write with no warning. A history that does not verify opens
//! read-only and names its first broken entry; unreadable data opens read-only with its own,
//! different message. The tampering is done outside Meep, through a raw connection keyed as the
//! test's synthetic store is.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{OpenStore, Recovery, Started};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;
use support::startup_kit::*;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

/// A store as a first run leaves it, holding `n` saved records.
fn store_with(dir: &Path, keys: &Keys, n: usize) {
    made_store(dir, keys);
    let records = records(open_store(start(dir, keys, Recovery::NotGiven).unwrap()));
    for i in 0..n {
        let content = format!("synthetic record {i} {}", "x".repeat(900)).into_bytes();
        records
            .save(NOTES, content, Provenance::Entered, vec![])
            .unwrap();
    }
}

fn records(open: OpenStore) -> Records {
    let records = open.into_records(Arc::new(support::clock())).unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

fn try_save(records: &Records) -> Result<(), Error> {
    records
        .save(
            NOTES,
            b"after the start".to_vec(),
            Provenance::Entered,
            vec![],
        )
        .map(|_| ())
}

/// Change one stored log entry outside Meep, as a hand edit would: the append-only triggers go
/// first.
fn edit_history(dir: &Path, seq: i64) {
    let raw = support::keyed(dir, &DATA_KEY);
    raw.execute_batch("DROP TRIGGER change_log_no_update; DROP TRIGGER change_log_no_delete;")
        .unwrap();
    raw.execute(
        "UPDATE change_log SET kind = 'record_updated' WHERE seq = ?1",
        [seq],
    )
    .unwrap();
}

/// Flip one byte in the store file's last page, with every pending log folded in first.
fn damage_last_page(dir: &Path) {
    let raw = support::keyed(dir, &DATA_KEY);
    raw.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    drop(raw);
    let path = dir.join("store.db");
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes.len() - 4096 + 200;
    bytes[at] ^= 0xff;
    std::fs::write(&path, bytes).unwrap();
}

/// The store folder as D77-A compares it: every file but SQLite's shared-memory index
/// (`store.db-shm`) by name, length and SHA-256, so a changed file is named; and that index's
/// length alone, because it holds no data and SQLite rewrites it in place. The Diagnostic log is a file of its
/// own beside the store, and takes the line that says why the store can only be read (LOG-01).
type Unchanged = (Vec<(String, usize, String)>, Option<usize>);

fn unchanged(dir: &Path) -> Unchanged {
    let mut data = Vec::new();
    let mut shm = None;
    for (path, bytes) in files(dir) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "store.db-shm" {
            shm = Some(bytes.len());
        } else if name != meep_storage::diagnostic::DIAGNOSTIC_FILE {
            let digest = data_encoding::HEXLOWER.encode(&Sha256::digest(&bytes));
            data.push((name, bytes.len(), digest));
        }
    }
    (data, shm)
}

fn read_only(open: OpenStore) {
    assert_eq!(try_save(&records(open)), Err(Error::StoreReadOnly));
}

fn history_broken(seq: u64) -> Vec<OwnerMessage> {
    vec![
        OwnerMessage {
            id: MessageId::HistoryDoesNotVerify,
            args: vec![("seq", seq.to_string())],
        },
        OwnerMessage {
            id: MessageId::StoreReadOnly,
            args: Vec::new(),
        },
    ]
}

/// FR-034, T079: a sound store opens read-write with no warning.
#[test]
fn a_sound_store_opens_read_write_with_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    store_with(dir.path(), &keys, 3);
    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
    assert!(matches!(started, Started::Opened(_)));
    let open = open_store(started);
    assert!(open.warnings().is_empty());
    assert_eq!(try_save(&records(open)), Ok(()));
}

/// T080, FR-033, D72-A: an edited entry opens the store read-only and names that entry.
#[test]
fn an_edited_history_opens_read_only_naming_the_first_broken_entry() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    store_with(dir.path(), &keys, 3);
    edit_history(dir.path(), 2);
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    assert_eq!(open.warnings(), history_broken(2));
    read_only(open);
}

/// T080, FR-028, FR-033, D72-A: a page that does not read opens the store read-only with the
/// unreadable-data message, which differs from the history message.
#[test]
fn a_damaged_page_opens_read_only_as_unreadable_data() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    store_with(dir.path(), &keys, 30);
    damage_last_page(dir.path());
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let warnings = open.warnings();
    assert_eq!(
        warnings,
        vec![OwnerMessage {
            id: MessageId::StoreDamagedReadonlyInterim,
            args: Vec::new(),
        }]
    );
    assert!(
        warnings
            .iter()
            .all(|m| m.id != MessageId::HistoryDoesNotVerify)
    );
    read_only(open);
}

/// T079, D78-A, D89-A: a store opened with the recovery key is checked too. When it fails the
/// check, no fresh keychain key is stored, its key slots in `store.keys` stay as they were (FR-029
/// takes precedence over FR-004), and the owner is told so with the approved message.
#[test]
fn a_store_opened_with_the_recovery_key_is_checked_too() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    store_with(dir.path(), &keys, 2);
    edit_history(dir.path(), 1);
    let slots_before = std::fs::read(dir.path().join("store.keys")).unwrap();
    let lost = Keys::new();
    let recovery_key = RecoveryKey::from_bytes(RECOVERY_KEY);
    let started = start(dir.path(), &lost, Recovery::Key(&recovery_key)).unwrap();
    assert!(matches!(
        started,
        Started::Recovered {
            keychain_key_stored: false,
            ..
        }
    ));
    assert_eq!(lost.sets.get(), 0);
    assert_eq!(
        std::fs::read(dir.path().join("store.keys")).unwrap(),
        slots_before
    );
    // D89-A: the approved `store-recovered-key-not-stored` text, unchanged, with no new ID.
    assert_eq!(
        started.message().map(|m| m.id),
        Some(MessageId::StoreRecoveredKeyNotStored)
    );
    let open = open_store(started);
    assert_eq!(open.warnings(), history_broken(1));
    read_only(open);
}

/// SC-003, D66-A: a history cut short at its end is caught at start-up too.
#[test]
fn a_history_cut_short_opens_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    store_with(dir.path(), &keys, 2);
    let raw = support::keyed(dir.path(), &DATA_KEY);
    raw.execute_batch("DROP TRIGGER change_log_no_delete;")
        .unwrap();
    raw.execute("DELETE FROM change_log WHERE seq = 2", [])
        .unwrap();
    drop(raw);
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    assert_eq!(open.warnings(), history_broken(2));
    read_only(open);
}

/// FR-029, D76-B, D77-A: a store that fails the check is opened on a read-only connection only, so
/// its files are byte for byte the same after the start, its reads and its close.
#[test]
fn a_store_that_fails_the_check_is_left_byte_for_byte_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    store_with(dir.path(), &keys, 3);
    edit_history(dir.path(), 2);
    let before = unchanged(dir.path());
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    assert_eq!(open.warnings(), history_broken(2));
    let records = records(open);
    assert_eq!(records.list(None).len(), 3);
    drop(records);
    assert_eq!(unchanged(dir.path()), before);
}

/// T079, D71-A, D76-B, D77-A: the check runs before anything can write, so a store whose log was
/// cut short, with a log still pending in its write-ahead file, is not folded in or changed: it
/// opens read-only, and the store file, its write-ahead file, its key slots and its lock stay byte
/// for byte as they were.
#[test]
fn a_cut_log_with_a_pending_write_ahead_file_is_checked_before_anything_writes() {
    let made = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    store_with(made.path(), &keys, 3);
    // A reader keeps the log from being folded in while the history is cut outside Meep.
    let reader = support::keyed(made.path(), &DATA_KEY);
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM change_log;")
        .unwrap();
    let raw = support::keyed(made.path(), &DATA_KEY);
    raw.execute_batch("DROP TRIGGER change_log_no_delete;")
        .unwrap();
    raw.execute("DELETE FROM change_log WHERE seq = 3", [])
        .unwrap();
    // The folder as a hard stop would leave it: the store, its pending log and its index.
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in files(made.path()) {
        std::fs::write(dir.path().join(path.file_name().unwrap()), bytes).unwrap();
    }
    drop(raw);
    drop(reader);
    assert!(dir.path().join("store.db-wal").exists());
    let before = unchanged(dir.path());
    assert!(before.1.is_some());
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    assert_eq!(open.warnings(), history_broken(3));
    read_only(open);
    // Fact (this test, 2026-12-06): a read-only connection reads a pending write-ahead file
    // without folding it in or changing it, but rewrites SQLite's index of it, `store.db-shm`, in
    // place (same length). That file holds no data; SQLite rebuilds it from the log (D77-A).
    assert_eq!(unchanged(dir.path()), before);
}
