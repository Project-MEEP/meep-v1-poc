//! Crash tests for the missing-records rule (#173): terminated at any failpoint of a save, an
//! update, a delete or a batch, the store never shows a missing record, because the row and its
//! entry share one transaction. Every key is drawn at random (PL-57).

use super::support::{self, child_exit};
use meep_core::address::Address;
use meep_core::ids::RecordId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::missing_records::missing_records;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

const SAVE: [&str; 3] = ["save.after_record", "save.after_key", "save.after_log"];
const DELETE: [&str; 5] = [
    "delete.before_zero",
    "delete.after_zero",
    "delete.after_rows",
    "delete.after_log",
    "delete.checkpoint",
];
const APPLY: [&str; 10] = [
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

fn two_saved() -> (tempfile::TempDir, u8, RecordId, RecordId) {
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
    let save = |text: &str| {
        records
            .save(NOTES, text.as_bytes().to_vec(), Provenance::Entered, vec![])
            .unwrap()
            .id
    };
    let (first, second) = (save("first"), save("second"));
    (dir, fill, first, second)
}

fn nothing_missing(dir: &Path, fill: u8, point: &str) {
    let conn = support::keyed(dir, &[fill; 32]);
    assert_eq!(missing_records(&conn).unwrap(), None, "{point}");
}

fn run(op: &str, dir: &Path, fill: u8, ids: &[RecordId], spec: &str) -> i32 {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"));
    command.arg(op).arg(dir).arg(fill.to_string());
    for id in ids {
        command.arg(id.to_string());
    }
    support::exit_code(command.env(meep_core::failpoint::FAILPOINTS_ENV, spec))
}

/// Terminated anywhere inside a save, no record is missing.
#[test]
fn a_save_terminated_at_any_failpoint_gives_no_alarm() {
    for point in SAVE {
        let (dir, fill, _, _) = two_saved();
        let code = run("save", dir.path(), fill, &[], &format!("{point}=terminate"));
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        nothing_missing(dir.path(), fill, point);
    }
}

/// Terminated anywhere inside a delete, including after its commit, no record is missing.
#[test]
fn a_delete_terminated_at_any_failpoint_gives_no_alarm() {
    for point in DELETE {
        let (dir, fill, first, _) = two_saved();
        let code = run(
            "delete",
            dir.path(),
            fill,
            &[first],
            &format!("{point}=terminate"),
        );
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        nothing_missing(dir.path(), fill, point);
    }
}

/// Terminated anywhere inside a batch (an update, a delete and a save), no record is missing.
#[test]
fn a_batch_terminated_at_any_failpoint_gives_no_alarm() {
    for point in APPLY {
        let (dir, fill, first, second) = two_saved();
        let code = run(
            "apply",
            dir.path(),
            fill,
            &[first, second],
            &format!("{point}=terminate"),
        );
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        nothing_missing(dir.path(), fill, point);
    }
}
