//! Crash and fault tests for notices (spec 010 T037; FR-012, FR-014, FR-015, SC-004). A child process raises
//! a notice with a change, or dismisses a notice, and is terminated at each failpoint inside the transaction,
//! or gets an injected disk-full error. Afterwards the store holds the change and its notice, or neither; the
//! notice, or its deletion with its one `notice_dismissed` entry, never half. Every key is drawn at random (PL-57).

use super::support::{self, child_exit};
use meep_core::address::Address;
use meep_core::detail::NoticeId;
use meep_core::ids::RecordId;
use meep_core::ports::{Provenance, RecordStore};
use meep_core::ui::notices::{ADDRESS, EntryKey, Notice, Tray};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const BEFORE: &[u8] = b"Synthetic content before the notice.";
const AFTER: &[u8] = b"Synthetic content updated with a notice.";

/// Failpoints a batch of one update and one save reaches before its commit, in order.
const RAISE_POINTS: [&str; 6] = [
    "update.after_row",
    "update.after_log",
    "save.after_record",
    "save.after_key",
    "save.after_log",
    "apply.before_commit",
];

/// Failpoints inside the delete of a dismissal, before its commit.
const DISMISS_POINTS: [&str; 4] = [
    "delete.before_zero",
    "delete.after_zero",
    "delete.after_rows",
    "delete.after_log",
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
    for address in [NOTES, ADDRESS] {
        records
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    records
}

/// What the store holds, counted in its own tables.
#[derive(Debug, PartialEq, Eq)]
struct Held {
    note: Vec<u8>,
    notices: i64,
    records: i64,
    keys: i64,
    entries: i64,
    dismissed: i64,
    deleted: i64,
}

fn held(dir: &Path, fill: u8, note: RecordId) -> Held {
    let records = open(dir, fill, false);
    let content = records.read(note).unwrap().content;
    let notices = records.list(Some(ADDRESS)).len() as i64;
    drop(records);
    let conn = support::keyed(dir, &[fill; 32]);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    Held {
        note: content,
        notices,
        records: count("SELECT count(*) FROM records"),
        keys: count("SELECT count(*) FROM record_keys"),
        entries: count("SELECT count(*) FROM change_log"),
        dismissed: count("SELECT count(*) FROM change_log WHERE kind = 'notice_dismissed'"),
        deleted: count("SELECT count(*) FROM change_log WHERE kind = 'record_deleted'"),
    }
}

/// A store with one note and, when `with_notice`, one stored notice.
fn store_with(with_notice: bool) -> (tempfile::TempDir, u8, RecordId, Option<RecordId>) {
    let dir = tempfile::tempdir().unwrap();
    let fill: u8 = rand::random();
    let records = open(dir.path(), fill, true);
    let note = records
        .save(NOTES, BEFORE.to_vec(), Provenance::Entered, vec![])
        .unwrap()
        .id;
    let notice = with_notice
        .then(|| {
            let tray = Tray::new();
            let notice = Notice::new(NoticeId::SaveFailed, Vec::new()).unwrap();
            tray.raise(&records, &support::clock(), notice);
            match tray.entries(&records).remove(0).key {
                EntryKey::Stored(id) => Some(id),
                EntryKey::Held(_) => None,
            }
        })
        .flatten();
    (dir, fill, note, notice)
}

fn run(op: &str, dir: &Path, fill: u8, id: RecordId, spec: &str) -> i32 {
    support::exit_code(
        std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
            .arg(op)
            .arg(dir)
            .arg(fill.to_string())
            .arg(id.to_string())
            .env(meep_core::failpoint::FAILPOINTS_ENV, spec),
    )
}

/// FR-012: stopped or failed anywhere inside the batch, neither the change nor its notice is stored.
#[test]
fn a_change_and_its_notice_land_together_or_not_at_all() {
    for point in RAISE_POINTS {
        for (action, exit) in [
            ("terminate", child_exit::TERMINATED),
            ("disk-full", child_exit::STORE_ERROR),
        ] {
            let (dir, fill, note, _) = store_with(false);
            let before = held(dir.path(), fill, note);
            let code = run(
                "notice-raise",
                dir.path(),
                fill,
                note,
                &format!("{point}={action}"),
            );
            assert_eq!(code, exit, "{point} {action}");
            assert_eq!(held(dir.path(), fill, note), before, "{point} {action}");
            assert_eq!(before.note, BEFORE);
            assert_eq!(before.notices, 0);
        }
    }
}

/// FR-012: with nothing in the way, both are stored, and the log has one entry for each.
#[test]
fn a_batch_that_finishes_stores_the_change_and_its_notice() {
    let (dir, fill, note, _) = store_with(false);
    let before = held(dir.path(), fill, note);
    assert_eq!(
        run("notice-raise", dir.path(), fill, note, ""),
        child_exit::OK
    );
    let after = held(dir.path(), fill, note);
    assert_eq!(after.note, AFTER);
    assert_eq!(after.notices, 1);
    assert_eq!(after.records, before.records + 1);
    assert_eq!(after.keys, before.keys + 1);
    assert_eq!(after.entries, before.entries + 2);
}

/// FR-014, FR-015, SC-004: stopped or failed anywhere inside a dismissal, the notice is whole and no entry was
/// made.
#[test]
fn a_dismissal_stopped_halfway_leaves_the_notice_and_no_entry() {
    for point in DISMISS_POINTS {
        for (action, exit) in [
            ("terminate", child_exit::TERMINATED),
            ("disk-full", child_exit::STORE_ERROR),
        ] {
            let (dir, fill, note, notice) = store_with(true);
            let notice = notice.unwrap();
            let before = held(dir.path(), fill, note);
            let code = run(
                "notice-dismiss",
                dir.path(),
                fill,
                notice,
                &format!("{point}={action}"),
            );
            assert_eq!(code, exit, "{point} {action}");
            assert_eq!(held(dir.path(), fill, note), before, "{point} {action}");
            assert_eq!(
                (before.notices, before.dismissed, before.deleted),
                (1, 0, 0)
            );
        }
    }
}

/// FR-014, SC-004: a dismissal that finishes deletes the record and its key and leaves exactly one
/// `notice_dismissed` entry, and the deletion's own.
#[test]
fn a_dismissal_that_finishes_leaves_exactly_one_entry() {
    let (dir, fill, note, notice) = store_with(true);
    let before = held(dir.path(), fill, note);
    let code = run("notice-dismiss", dir.path(), fill, notice.unwrap(), "");
    assert_eq!(code, child_exit::OK);
    let after = held(dir.path(), fill, note);
    assert_eq!(after.notices, 0);
    assert_eq!(after.records, before.records - 1);
    assert_eq!(after.keys, before.keys - 1);
    assert_eq!(after.dismissed, 1);
    assert_eq!(after.deleted, 1);
    assert_eq!(after.entries, before.entries + 2);
}
