//! Crash and fault tests for delete (spec 002 T067; T069; FR-015, SC-005, D56-A). A child process
//! deletes a record and is terminated at each failpoint, or gets an injected disk-full or
//! permission-denied error. Afterwards the store holds either the whole record (its content, its
//! key row and no `record_deleted`) or none of it (no row, no key row and one `record_deleted`),
//! never a half-deleted state and never a log entry without the deletion. A failed checkpoint after
//! the commit does not fail the delete (D56-A). Every key is drawn at random (PL-57).

use super::support::{self, child_exit};
use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const CONTENT: &[u8] = b"Synthetic record content for the delete crash tests.";

/// Failpoints inside the delete's transaction, in the order they are reached.
const BEFORE_COMMIT: [&str; 4] = [
    "delete.before_zero",
    "delete.after_zero",
    "delete.after_rows",
    "delete.after_log",
];

/// The failpoint after the commit, before the checkpoint.
const AFTER_COMMIT: &str = "delete.checkpoint";

/// A store under the data key of 32 random `fill` bytes, holding one saved record.
fn saved_store() -> (tempfile::TempDir, u8, RecordId) {
    let dir = tempfile::tempdir().unwrap();
    let fill: u8 = rand::random();
    let records = open(dir.path(), fill, true);
    let id = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap()
        .id;
    (dir, fill, id)
}

fn open(dir: &Path, fill: u8, create: bool) -> Records {
    let data_key = DataKey::from_bytes([fill; 32]);
    let db_key = data_key.db_key().unwrap();
    let store = if create {
        Store::create(dir, &db_key, &support::clock())
    } else {
        Store::open(dir, &db_key)
    }
    .unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        Arc::new(support::clock()),
        Access::ReadWrite,
    )
    .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

/// Run `crash_child delete` on record `id` with the failpoints in `spec`; its exit code.
fn run_delete(dir: &Path, fill: u8, id: RecordId, spec: &str) -> i32 {
    std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
        .arg("delete")
        .arg(dir)
        .arg(fill.to_string())
        .arg(id.to_string())
        .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
        .status()
        .expect("start crash_child")
        .code()
        .expect("crash_child exited with a code")
}

/// What the store holds for record `id`: its content when it reads, its key rows, its record rows,
/// and the number of `record_deleted` entries.
#[derive(Debug, PartialEq, Eq)]
struct Held {
    content: Option<Vec<u8>>,
    key_rows: i64,
    record_rows: i64,
    deleted_entries: i64,
}

fn held(dir: &Path, fill: u8, id: RecordId) -> Held {
    let content = match open(dir, fill, false).read(id) {
        Ok(record) => Some(record.content),
        Err(error) => {
            assert_eq!(error, Error::NotFound, "a half-deleted record");
            None
        }
    };
    let conn = support::keyed(dir, &[fill; 32]);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [id.to_string()], |r| r.get(0)).unwrap() };
    Held {
        content,
        key_rows: count("SELECT count(*) FROM record_keys WHERE record_id = ?1"),
        record_rows: count("SELECT count(*) FROM records WHERE id = ?1"),
        deleted_entries: conn
            .query_row(
                "SELECT count(*) FROM change_log WHERE kind = 'record_deleted'",
                [],
                |r| r.get(0),
            )
            .unwrap(),
    }
}

fn whole() -> Held {
    Held {
        content: Some(CONTENT.to_vec()),
        key_rows: 1,
        record_rows: 1,
        deleted_entries: 0,
    }
}

fn gone() -> Held {
    Held {
        content: None,
        key_rows: 0,
        record_rows: 0,
        deleted_entries: 1,
    }
}

/// FR-015, SC-005: terminated anywhere before the commit, the record is whole.
#[test]
fn a_delete_terminated_before_its_commit_leaves_the_whole_record() {
    for point in BEFORE_COMMIT {
        let (dir, fill, id) = saved_store();
        let code = run_delete(dir.path(), fill, id, &format!("{point}=terminate"));
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        assert_eq!(held(dir.path(), fill, id), whole(), "{point}");
    }
}

/// FR-015: terminated after the commit and before the checkpoint, the record is gone and the log
/// has its one deletion entry. D71-A: the log the delete left is folded in when a writable record
/// store opens again, before any write.
#[test]
fn a_delete_terminated_after_its_commit_leaves_nothing() {
    let (dir, fill, id) = saved_store();
    let code = run_delete(dir.path(), fill, id, &format!("{AFTER_COMMIT}=terminate"));
    assert_eq!(code, child_exit::TERMINATED);
    assert!(wal_len(dir.path()) > 0);
    let reopened = open(dir.path(), fill, false);
    assert_eq!(wal_len(dir.path()), 0);
    assert_eq!(reopened.checkpoints_failed(), 0);
    drop(reopened);
    assert_eq!(held(dir.path(), fill, id), gone());
}

/// The length of the store's write-ahead log, 0 when there is none.
fn wal_len(dir: &Path) -> u64 {
    std::fs::metadata(dir.join(support::WAL_FILE)).map_or(0, |m| m.len())
}

/// FR-015, SC-005: a disk-full or permission-denied error inside the transaction fails the delete
/// and leaves the whole record.
#[test]
fn an_injected_error_inside_a_delete_leaves_the_whole_record() {
    for point in BEFORE_COMMIT {
        for action in ["disk-full", "permission-denied"] {
            let (dir, fill, id) = saved_store();
            let code = run_delete(dir.path(), fill, id, &format!("{point}={action}"));
            assert_eq!(code, child_exit::STORE_ERROR, "{point} {action}");
            assert_eq!(held(dir.path(), fill, id), whole(), "{point} {action}");
        }
    }
}

/// D56-A: a checkpoint that fails after the commit does not fail the delete.
#[test]
fn a_failed_checkpoint_after_the_commit_still_deletes() {
    for action in ["disk-full", "permission-denied"] {
        let (dir, fill, id) = saved_store();
        let code = run_delete(dir.path(), fill, id, &format!("{AFTER_COMMIT}={action}"));
        assert_eq!(code, child_exit::OK, "{action}");
        assert_eq!(held(dir.path(), fill, id), gone(), "{action}");
    }
}
