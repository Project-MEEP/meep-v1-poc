//! Crash and fault tests for the batch (spec 002 T057; FOUND-09, FR-058, FR-015, SC-005). A child
//! process runs one batch that updates one record, deletes another and saves a new one, and is
//! terminated at each failpoint inside it, or gets an injected disk-full error. Afterwards the
//! store holds none of the batch; terminated after the commit, it holds all of it. Every key is
//! drawn at random (PL-57).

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
const FIRST: &[u8] = b"first";
const SECOND: &[u8] = b"second";
const UPDATED: &[u8] = b"Synthetic content updated in a batch.";

/// Every failpoint the batch reaches before its commit, in order: the update, the delete, the
/// save, then the batch's own.
const BEFORE_COMMIT: [&str; 10] = [
    "update.after_row",
    "update.after_log",
    "delete.before_zero",
    "delete.after_zero",
    "delete.after_rows",
    "delete.after_log",
    "save.after_record",
    "save.after_key",
    "save.after_log",
    "apply.before_commit",
];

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

/// A store under the data key of 32 random `fill` bytes, holding two saved records.
fn two_saved() -> (tempfile::TempDir, u8, RecordId, RecordId) {
    let dir = tempfile::tempdir().unwrap();
    let fill: u8 = rand::random();
    let records = open(dir.path(), fill, true);
    let save = |content: &[u8]| {
        records
            .save(NOTES, content.to_vec(), Provenance::Entered, vec![])
            .unwrap()
            .id
    };
    let (first, second) = (save(FIRST), save(SECOND));
    (dir, fill, first, second)
}

/// Run `crash_child apply`, updating `first` and deleting `second`; its exit code.
fn run_apply(dir: &Path, fill: u8, first: RecordId, second: RecordId, spec: &str) -> i32 {
    std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
        .arg("apply")
        .arg(dir)
        .arg(fill.to_string())
        .arg(first.to_string())
        .arg(second.to_string())
        .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
        .status()
        .expect("start crash_child")
        .code()
        .expect("crash_child exited with a code")
}

/// What the store holds: the first record's content, whether the second still reads, and the
/// record rows, key rows and log entries.
#[derive(Debug, PartialEq, Eq)]
struct Held {
    first: Vec<u8>,
    second: bool,
    records: i64,
    keys: i64,
    entries: i64,
}

fn held(dir: &Path, fill: u8, first: RecordId, second: RecordId) -> Held {
    let records = open(dir, fill, false);
    let second = match records.read(second) {
        Ok(_) => true,
        Err(error) => {
            assert_eq!(error, Error::NotFound, "a half-deleted record");
            false
        }
    };
    let first = records.read(first).unwrap().content;
    drop(records);
    let conn = support::keyed(dir, &[fill; 32]);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    Held {
        first,
        second,
        records: count("SELECT count(*) FROM records"),
        keys: count("SELECT count(*) FROM record_keys"),
        entries: count("SELECT count(*) FROM change_log"),
    }
}

/// The store before the batch: both records, as saved.
fn untouched(entries: i64) -> Held {
    Held {
        first: FIRST.to_vec(),
        second: true,
        records: 2,
        keys: 2,
        entries,
    }
}

/// The store after the batch: the first record updated, the second gone, a new one saved, and
/// one log entry per change.
fn landed(entries: i64) -> Held {
    Held {
        first: UPDATED.to_vec(),
        second: false,
        records: 2,
        keys: 2,
        entries: entries + 3,
    }
}

fn entries(dir: &Path, fill: u8) -> i64 {
    support::keyed(dir, &[fill; 32])
        .query_row("SELECT count(*) FROM change_log", [], |r| r.get(0))
        .unwrap()
}

/// FOUND-09, FR-015: terminated anywhere inside the batch, none of it is stored.
#[test]
fn a_batch_terminated_before_its_commit_leaves_none_of_it() {
    for point in BEFORE_COMMIT {
        let (dir, fill, first, second) = two_saved();
        let before = entries(dir.path(), fill);
        let code = run_apply(
            dir.path(),
            fill,
            first,
            second,
            &format!("{point}=terminate"),
        );
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        assert_eq!(
            held(dir.path(), fill, first, second),
            untouched(before),
            "{point}"
        );
    }
}

/// FOUND-09, FR-015: a disk-full error anywhere inside the batch fails it as a store failure of
/// the whole batch (no change's position) and stores none of it.
#[test]
fn an_injected_error_inside_a_batch_leaves_none_of_it() {
    for point in BEFORE_COMMIT {
        let (dir, fill, first, second) = two_saved();
        let before = entries(dir.path(), fill);
        let code = run_apply(
            dir.path(),
            fill,
            first,
            second,
            &format!("{point}=disk-full"),
        );
        assert_eq!(code, child_exit::STORE_ERROR, "{point}");
        assert_eq!(
            held(dir.path(), fill, first, second),
            untouched(before),
            "{point}"
        );
    }
}

/// FR-015, D56-A: terminated after the commit and before the checkpoint, all of the batch is
/// stored; with no failpoint, the same.
#[test]
fn a_batch_past_its_commit_is_stored_whole() {
    for spec in ["delete.checkpoint=terminate", ""] {
        let (dir, fill, first, second) = two_saved();
        let before = entries(dir.path(), fill);
        let code = run_apply(dir.path(), fill, first, second, spec);
        let expected = if spec.is_empty() {
            child_exit::OK
        } else {
            child_exit::TERMINATED
        };
        assert_eq!(code, expected, "{spec}");
        assert_eq!(
            held(dir.path(), fill, first, second),
            landed(before),
            "{spec}"
        );
    }
}
