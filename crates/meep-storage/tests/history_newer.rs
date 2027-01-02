//! T155: history entries that a newer Meep wrote (a kind this Meep has not registered, or a
//! detail key or value code it does not know, each well formed) are kept unchanged, are not
//! counted as unreadable, and are reported once for each opened store: code `W-HISTORY-NEWER`,
//! message `history-from-newer-version`. A damaged row, and a kind that is not a well-formed
//! name, stay damage. Synthetic values only.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::fragment::Snapshot;
use meep_core::messages::MessageId;
use meep_core::ports::{EventKind, Provenance, RecordStore};
use meep_storage::diagnostic::{DiagnosticLog, SizeCap};
use meep_storage::keys::DataKey;
use meep_storage::records::Records;
use meep_storage::startup::Recovery;
use std::path::Path;
use std::sync::Arc;
use support::startup_kit::{DATA_KEY, Keys, made_store, open_store, start};

/// One stored row as its text members.
type Row = (String, String, String, String, String);

fn opened(dir: &Path, keys: &Keys) -> Records {
    open_store(start(dir, keys, Recovery::NotGiven).unwrap())
        .into_records(Arc::new(support::clock()))
        .unwrap()
}

/// A store in a new folder, opened. The folder is returned so it outlives the test.
fn store() -> (tempfile::TempDir, Keys, Records) {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(root.path(), &keys);
    let records = opened(root.path(), &keys);
    (root, keys, records)
}

/// Add the next entry with this kind and stored details, as a newer Meep could have written it.
fn add(dir: &Path, kind: &str, details: &str) -> i64 {
    let conn = support::keyed(dir, &DATA_KEY);
    conn.execute(
        "INSERT INTO change_log SELECT (SELECT MAX(seq) + 1 FROM change_log), ts, record_alias,
         actor, outcome, ?1, ?2, lower(hex(randomblob(32))), lower(hex(randomblob(32)))
         FROM change_log WHERE seq = 0",
        [kind, details],
    )
    .unwrap();
    conn.query_row("SELECT MAX(seq) FROM change_log", [], |r| r.get(0))
        .unwrap()
}

/// Let the log's head name the last entry, as its writer would have: a snapshot refuses one that does not.
fn name_the_last(dir: &Path) {
    support::keyed(dir, &DATA_KEY)
        .execute_batch(
            "UPDATE change_log_head SET (seq, hash) =
             (SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1);",
        )
        .unwrap();
}

fn row(dir: &Path, seq: i64) -> Row {
    support::keyed(dir, &DATA_KEY)
        .query_row(
            "SELECT ts, kind, details, prev_hash, hash FROM change_log WHERE seq = ?1",
            [seq],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap()
}

/// The codes in the Diagnostic log once the record store is closed.
fn told_at_close(dir: &Path, records: Records) -> Vec<&'static str> {
    drop(records);
    let key = DataKey::from_bytes(DATA_KEY).diagnostic_key().unwrap();
    let log = DiagnosticLog::open(dir, key, SizeCap::default(), Arc::new(support::clock()));
    let entries = log.read().unwrap().entries;
    entries.iter().map(|l| l.entry.event().code()).collect()
}

#[test]
fn entries_of_a_newer_meep_are_kept_unchanged_and_reported_once() {
    let (root, _keys, records) = store();
    let dir = root.path();
    let before = records.read_log(0..u64::MAX).len();
    let unknown_key = add(
        dir,
        "record_created",
        r#"{"a_future_key":"a-future-value"}"#,
    );
    let unknown_code = add(dir, "notice_dismissed", r#"{"name_use":"a_future_use"}"#);
    let unknown_kind = add(dir, "a_future_kind", "{}");
    let rows: Vec<Row> = [unknown_key, unknown_code, unknown_kind]
        .iter()
        .map(|seq| row(dir, *seq))
        .collect();
    assert!(records.history_from_newer().is_none());
    for _ in 0..3 {
        // The entry with a kind only is shown; the two with codes this version cannot type are not.
        assert_eq!(records.read_log(0..u64::MAX).len(), before + 1);
    }
    assert_eq!(records.left_out(), 0);
    let message = records.history_from_newer().unwrap();
    assert_eq!(message.id, MessageId::HistoryFromNewerVersion);
    assert!(message.args.is_empty());
    let after: Vec<Row> = [unknown_key, unknown_code, unknown_kind]
        .iter()
        .map(|seq| row(dir, *seq))
        .collect();
    assert_eq!(rows, after);
    assert_eq!(told_at_close(dir, records), ["W-HISTORY-NEWER"]);
}

#[test]
fn each_way_an_entry_can_be_newer_is_reported_alone() {
    for (kind, details) in [
        ("record_created", r#"{"a_future_key":"a-future-value"}"#),
        ("notice_dismissed", r#"{"name_use":"a_future_use"}"#),
        ("a_future_kind", "{}"),
    ] {
        let (root, _keys, records) = store();
        add(root.path(), kind, details);
        records.read_log(0..u64::MAX);
        assert_eq!(records.left_out(), 0, "{kind} {details}");
        assert!(records.history_from_newer().is_some(), "{kind} {details}");
    }
}

#[test]
fn a_store_without_such_entries_reports_nothing() {
    let (root, _keys, records) = store();
    assert!(!records.read_log(0..u64::MAX).is_empty());
    assert!(records.history_from_newer().is_none());
    assert!(told_at_close(root.path(), records).is_empty());
}

#[test]
fn a_kind_that_is_not_a_well_formed_name_is_damage_not_newer() {
    let too_long = "a".repeat(65);
    let longest = "a".repeat(64);
    for kind in [
        "Bad-Kind",
        "has space",
        "9lives",
        "",
        "a.b",
        too_long.as_str(),
    ] {
        let (root, _keys, records) = store();
        add(root.path(), kind, "{}");
        records.read_log(0..u64::MAX);
        assert_eq!(records.left_out(), 1, "{kind:?}");
        assert!(records.history_from_newer().is_none(), "{kind:?}");
    }
    let (root, _keys, records) = store();
    add(root.path(), &longest, "{}");
    records.read_log(0..u64::MAX);
    assert_eq!(records.left_out(), 0);
    assert!(records.history_from_newer().is_some());
}

#[test]
fn a_damaged_row_still_counts_and_is_not_newer() {
    for details in [
        "not json",
        r#"{"date":"not-a-date"}"#,
        r#"{"a_future_key":"x","date":"not-a-date"}"#,
        r#"{"a_future_key":5}"#,
        r#"{"Bad-Key":"x"}"#,
        r#"{"name_use":"Bad Use"}"#,
    ] {
        let (root, _keys, records) = store();
        add(root.path(), "record_created", details);
        records.read_log(0..u64::MAX);
        assert_eq!(records.left_out(), 1, "{details}");
        assert!(records.history_from_newer().is_none(), "{details}");
    }
}

#[test]
fn a_feature_kind_read_before_it_is_registered_is_not_newer() {
    let (root, _keys, records) = store();
    add(root.path(), "name_added", "{}");
    assert_eq!(records.read_log(0..u64::MAX).len(), 2);
    // The feature registers its kinds after the history was read.
    records
        .register_kind(EventKind::new("name_added"), &[])
        .unwrap();
    assert_eq!(records.left_out(), 0);
    assert!(records.history_from_newer().is_none());
    assert!(told_at_close(root.path(), records).is_empty());
}

#[test]
fn a_kind_no_feature_registers_is_newer_when_asked_and_at_the_close() {
    let (root, _keys, records) = store();
    add(root.path(), "name_added", "{}");
    add(root.path(), "a_future_kind", "{}");
    records.read_log(0..u64::MAX);
    records
        .register_kind(EventKind::new("name_added"), &[])
        .unwrap();
    assert!(records.history_from_newer().is_some());
    assert_eq!(told_at_close(root.path(), records), ["W-HISTORY-NEWER"]);
}

#[test]
fn many_unregistered_kinds_are_taken_as_newer() {
    let (root, _keys, records) = store();
    for n in 0..17 {
        add(root.path(), &format!("late_kind_{n}"), "{}");
    }
    records.read_log(0..u64::MAX);
    for n in 0..17 {
        records
            .register_kind(EventKind::new(format!("late_kind_{n}")), &[])
            .unwrap();
    }
    assert!(records.history_from_newer().is_some());
}

/// A store opened for viewing only, because its history does not verify, shows and reports a newer entry the
/// same way, and leaves its row as it is.
#[test]
fn a_view_only_store_keeps_and_reports_a_newer_entry() {
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(root.path(), &keys);
    // The entry's hashes are not the chain's, so the history does not verify and the store opens view only.
    let seq = add(root.path(), "a_future_kind", "{}");
    let before = row(root.path(), seq);
    let records = opened(root.path(), &keys);
    assert!(records.verify().is_err());
    let address = "Alpha.Meep.Personal.Notes.Sample";
    records
        .register_address(Address::parse(address).unwrap())
        .unwrap();
    let saved = records.save(address, b"synthetic".to_vec(), Provenance::Entered, vec![]);
    assert_eq!(saved, Err(Error::StoreReadOnly));
    assert_eq!(records.read_log(0..u64::MAX).len(), 2);
    assert_eq!(records.left_out(), 0);
    assert_eq!(
        records.history_from_newer().unwrap().id,
        MessageId::HistoryFromNewerVersion
    );
    let told = told_at_close(root.path(), records);
    assert_eq!(
        told.iter()
            .filter(|code| **code == "W-HISTORY-NEWER")
            .count(),
        1
    );
    assert_eq!(row(root.path(), seq), before);
}

/// Spec 010 FR-042 (break: such a row is skipped): a snapshot gives the whole history or none of it, so a restore
/// never takes a store for empty by what it could not read.
#[test]
fn a_snapshot_gives_no_part_of_a_history_with_a_row_it_cannot_show() {
    for details in [
        r#"{"a_future_key":"a-future-value"}"#,
        r#"{"date":"not-a-date"}"#,
    ] {
        let (root, _keys, records) = store();
        let whole = records.snapshot().unwrap().log_entries_after_first();
        assert!(whole.is_some(), "every row reads");
        add(root.path(), "record_created", details);
        name_the_last(root.path());
        let snapshot = records.snapshot().unwrap();
        assert!(snapshot.log_entries_after_first().is_none(), "{details}");
    }
}
