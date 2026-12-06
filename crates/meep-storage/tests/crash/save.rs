//! Crash and fault tests for save (spec 002 T058; FR-015, SC-005, PLAN-18). A child process saves
//! one record and is terminated at each failpoint, or gets an injected disk-full or
//! permission-denied error. Afterwards the store holds no new record, no new key and no new log
//! entry, and an injected error fails the save with `StoreFailed` (`save-failed`). Every key is
//! drawn at random (PL-57).

use super::support::{self, child_exit};
use meep_core::address::Address;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

/// Failpoints inside the save's transaction, in the order they are reached.
const POINTS: [&str; 3] = ["save.after_record", "save.after_key", "save.after_log"];

/// A store under the data key of 32 random `fill` bytes, holding one saved record.
fn saved_store() -> (tempfile::TempDir, u8) {
    let dir = tempfile::tempdir().unwrap();
    let fill: u8 = rand::random();
    let data_key = DataKey::from_bytes([fill; 32]);
    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &support::clock()).unwrap();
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
        .save(NOTES, b"first".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    (dir, fill)
}

/// Record rows, key rows and log entries in the store.
fn counts(dir: &Path, fill: u8) -> (i64, i64, i64) {
    let conn = support::keyed(dir, &[fill; 32]);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    (
        count("SELECT count(*) FROM records"),
        count("SELECT count(*) FROM record_keys"),
        count("SELECT count(*) FROM change_log"),
    )
}

/// FR-015, SC-005: terminated anywhere inside the save, nothing of it is stored.
#[test]
fn a_save_terminated_at_any_failpoint_leaves_nothing() {
    for point in POINTS {
        let (dir, fill) = saved_store();
        let before = counts(dir.path(), fill);
        let code = support::run_child("save", dir.path(), fill, &format!("{point}=terminate"));
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        assert_eq!(counts(dir.path(), fill), before, "{point}");
    }
}

/// FR-015, PLAN-18: a disk-full or permission-denied error inside the save fails it with
/// `StoreFailed` (`save-failed`) and stores nothing of it.
#[test]
fn an_injected_error_inside_a_save_fails_it_and_leaves_nothing() {
    for point in POINTS {
        for action in ["disk-full", "permission-denied"] {
            let (dir, fill) = saved_store();
            let before = counts(dir.path(), fill);
            let code = support::run_child("save", dir.path(), fill, &format!("{point}={action}"));
            assert_eq!(code, child_exit::STORE_ERROR, "{point} {action}");
            assert_eq!(counts(dir.path(), fill), before, "{point} {action}");
        }
    }
}

/// The control: with no failpoint armed, the save lands whole, with its record, its key and its
/// one log entry.
#[test]
fn a_save_with_no_failpoint_lands_whole() {
    let (dir, fill) = saved_store();
    let (records, keys, entries) = counts(dir.path(), fill);
    assert_eq!(
        support::run_child("save", dir.path(), fill, ""),
        child_exit::OK
    );
    assert_eq!(
        counts(dir.path(), fill),
        (records + 1, keys + 1, entries + 1)
    );
}
