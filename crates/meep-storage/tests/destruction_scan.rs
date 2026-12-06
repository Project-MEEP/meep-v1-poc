//! Raw-byte proof that a delete leaves nothing (spec 002 T065; T069; SC-002, FR-010, PLAN-16,
//! D56-A). On the plaintext test store, page bytes are visible: after a delete, neither the
//! record's random content, its sealed content, its wrapped key nor its own key is in the store
//! file, its write-ahead log or its free pages, and the log is truncated. On the encrypted store,
//! there is no key row left. A checkpoint blocked by a reader is retried before the next write.
//! A delete inside a batch (`apply`, FOUND-09) leaves nothing either.
//! Synthetic values only; every key is drawn at random (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::ids::RecordId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

/// The encrypted store keeps no key row for a deleted record (T065).
#[test]
fn the_encrypted_store_keeps_no_key_row_after_a_delete() {
    let dir = tempfile::tempdir().unwrap();
    let data_key: [u8; 32] = rand::random();
    let records = records(
        Store::create(
            dir.path(),
            &DataKey::from_bytes(data_key).db_key().unwrap(),
            &support::clock(),
        )
        .unwrap(),
        DataKey::from_bytes(data_key).record_wrap_subkey().unwrap(),
    );
    let saved = records
        .save(NOTES, b"content".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let conn = support::keyed(dir.path(), &data_key);
    assert_eq!(key_rows(&conn, saved.id), 1);
    records.delete(saved.id, vec![]).unwrap();
    assert_eq!(key_rows(&conn, saved.id), 0);
}

fn records(store: Store, wrap: meep_storage::keys::Subkey) -> Records {
    let records = Records::new(store, wrap, Arc::new(support::clock()), Access::ReadWrite).unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

fn key_rows(conn: &rusqlite::Connection, id: RecordId) -> i64 {
    conn.query_row(
        "SELECT count(*) FROM record_keys WHERE record_id = ?1",
        [id.to_string()],
        |r| r.get(0),
    )
    .unwrap()
}

#[cfg(feature = "plaintext-test-store")]
mod plaintext {
    use super::*;
    use meep_core::ports::Change;
    use meep_storage::keys::Subkey;
    use rusqlite::Connection;
    use std::path::Path;
    use support::scan::scan;

    /// A plaintext store in `dir` and its record store under a random record-wrapping subkey,
    /// whose bytes are returned so the test can unwrap a record key itself.
    fn plaintext(dir: &Path) -> (Records, [u8; 32]) {
        let wrap: [u8; 32] = rand::random();
        let store = Store::create_plaintext(dir, &support::clock()).unwrap();
        (records(store, Subkey::from_bytes(wrap)), wrap)
    }

    /// 2,000 random bytes: the sealed content stays in one page, so it is one run of bytes there.
    fn content() -> Vec<u8> {
        (0..125).flat_map(|_| rand::random::<[u8; 16]>()).collect()
    }

    /// The record's sealed content, its wrapped key and nonce, and its own key, as needles.
    fn needles(conn: &Connection, wrap: &[u8; 32], id: RecordId) -> Vec<Vec<u8>> {
        let (content_ct, wrapped, nonce): (Vec<u8>, Vec<u8>, Vec<u8>) = conn
            .query_row(
                "SELECT r.content_ct, k.wrapped_key, k.wrap_nonce
                     FROM records r JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let key = support::unwrap_record_key(wrap, id, &wrapped, &nonce);
        vec![content_ct, wrapped, nonce, key]
    }

    fn wal_len(dir: &Path) -> u64 {
        std::fs::metadata(dir.join(support::WAL_FILE)).map_or(0, |m| m.len())
    }

    /// SC-002, FR-010: the content, the sealed content, the wrapped key and the record key are
    /// gone from the store file, the log and the free pages, and the log is truncated.
    #[test]
    fn a_deleted_record_leaves_no_bytes_anywhere() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let content = content();
        let saved = records
            .save(NOTES, content.clone(), Provenance::Entered, vec![])
            .unwrap();
        let kept = records
            .save(NOTES, b"kept".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let mut needles = needles(&conn, &wrap, saved.id);
        // The control: once folded into the store file, the scan sees the stored bytes. The record
        // key itself is never stored, only wrapped.
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        assert!(!scan(dir.path(), &needles[3]).anywhere());
        for needle in &needles[..3] {
            assert!(scan(dir.path(), needle).store_file);
        }
        needles.push(content);
        records.delete(saved.id, vec![]).unwrap();
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
        assert_eq!(key_rows(&conn, saved.id), 0);
        assert_eq!(wal_len(dir.path()), 0);
        assert_eq!(records.checkpoints_failed(), 0);
        assert_eq!(records.read(kept.id).unwrap().content, b"kept");
    }

    /// D56-A, FR-041: a reader holding the log blocks the checkpoint; the delete still succeeds at
    /// once, the failure is counted, and the checkpoint is retried before each later write until
    /// it finishes, which removes the bytes the log still held.
    #[test]
    fn a_checkpoint_blocked_by_a_reader_is_retried_before_the_next_write() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let saved = records
            .save(NOTES, content(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let needles = needles(&conn, &wrap, saved.id);
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        let reader = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM records;")
            .unwrap();
        let started = std::time::Instant::now();
        records.delete(saved.id, vec![]).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert_eq!(records.checkpoints_failed(), 1);
        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
        records
            .save(NOTES, b"while read".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        assert_eq!(records.checkpoints_failed(), 2);
        reader.execute_batch("COMMIT;").unwrap();
        records
            .save(NOTES, b"after".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        assert_eq!(records.checkpoints_failed(), 2);
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
    }

    /// D56-A, FR-010: a checkpoint still owed when the record store goes away (a crash after the
    /// commit, or a close while another connection holds the log) is owed again by the next record
    /// store opened on the same store, and is done before its first write.
    #[test]
    fn a_checkpoint_owed_when_the_store_closed_is_done_before_the_first_write_after_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let saved = records
            .save(NOTES, content(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let needles = needles(&conn, &wrap, saved.id);
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        let reader = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM records;")
            .unwrap();
        records.delete(saved.id, vec![]).unwrap();
        assert_eq!(records.checkpoints_failed(), 1);
        // Another connection is still open, so closing the record store folds nothing in.
        drop(records);
        reader.execute_batch("COMMIT;").unwrap();
        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
        let reopened = super::records(
            Store::open_plaintext(dir.path()).unwrap(),
            Subkey::from_bytes(wrap),
        );
        reopened
            .save(
                NOTES,
                b"after reopening".to_vec(),
                Provenance::Entered,
                vec![],
            )
            .unwrap();
        assert_eq!(reopened.checkpoints_failed(), 0);
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
    }

    /// D71-A, D56-A, FR-041: a checkpoint still owed when the record store closes, once no other
    /// connection holds the log, is done by the close: no write is needed and nothing is left.
    #[test]
    fn a_checkpoint_owed_when_the_store_closes_is_done_by_the_close() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let saved = records
            .save(NOTES, content(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let needles = needles(&conn, &wrap, saved.id);
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        drop(conn);
        let reader = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM records;")
            .unwrap();
        records.delete(saved.id, vec![]).unwrap();
        assert_eq!(records.checkpoints_failed(), 1);
        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
        reader.execute_batch("COMMIT;").unwrap();
        drop(reader);
        drop(records);
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
    }

    /// D71-A, D56-A: a checkpoint still owed when the record store closed (another connection held
    /// the log) is done when a writable record store opens again, before any write.
    #[test]
    fn a_checkpoint_owed_when_the_store_closed_is_done_when_it_opens_again() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let saved = records
            .save(NOTES, content(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let needles = needles(&conn, &wrap, saved.id);
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        let reader = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM records;")
            .unwrap();
        records.delete(saved.id, vec![]).unwrap();
        // Another connection is still open, so closing the record store folds nothing in.
        drop(records);
        reader.execute_batch("COMMIT;").unwrap();
        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
        let reopened = super::records(
            Store::open_plaintext(dir.path()).unwrap(),
            Subkey::from_bytes(wrap),
        );
        assert_eq!(reopened.checkpoints_failed(), 0);
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
        drop(reader);
        drop(conn);
    }

    /// FOUND-09, SC-002, D56-A: a delete inside a batch leaves no bytes either; the batch is
    /// checkpointed after its commit, and the log is truncated.
    #[test]
    fn a_delete_in_a_batch_leaves_no_bytes_anywhere() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let content = content();
        let saved = records
            .save(NOTES, content.clone(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let mut needles = needles(&conn, &wrap, saved.id);
        needles.push(content);
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        records
            .apply(vec![
                Change::Delete {
                    id: saved.id,
                    events: vec![],
                },
                Change::Save {
                    address: NOTES.to_string(),
                    content: b"kept".to_vec(),
                    provenance: Provenance::Entered,
                    events: vec![],
                },
            ])
            .unwrap();
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
        assert_eq!(wal_len(dir.path()), 0);
        assert_eq!(records.checkpoints_failed(), 0);
    }
}
