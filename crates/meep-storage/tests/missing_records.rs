//! The missing-records rule (#173 slice 1): records the history says should exist but which have
//! no row. Stores are made by the real record store with random keys (PL-57); content is
//! synthetic. A row is removed "outside Meep" through a second, raw connection.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::address::Address;
use meep_core::clock::parse_rfc3339;
use meep_core::detail::DetailValue;
use meep_core::errors::Error;
use meep_core::fragment::{RestoreSink, RestoredRecord};
use meep_core::ids::RecordId;
use meep_core::ports::{Event, EventKind, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::missing_records::missing_records;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const FEATURE_EVENT: &str = "sample_feature_event";

fn records_in(dir: &Path, fill: u8) -> Records {
    let data_key = DataKey::from_bytes([fill; 32]);
    let store = Store::create(dir, &data_key.db_key().unwrap(), &support::clock()).unwrap();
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
        .register_kind(EventKind::new(FEATURE_EVENT), &[])
        .unwrap();
    records
}

fn save(records: &Records, text: &str) -> RecordId {
    records
        .save(NOTES, text.as_bytes().to_vec(), Provenance::Entered, vec![])
        .unwrap()
        .id
}

/// Remove a record's rows the way an outside tool would: the history stays as it is.
fn remove_row_outside(dir: &Path, fill: u8, id: RecordId) {
    let conn = support::keyed(dir, &[fill; 32]);
    let id = id.to_string();
    conn.execute("DELETE FROM record_keys WHERE record_id = ?1", [&id])
        .unwrap();
    conn.execute("DELETE FROM records WHERE id = ?1", [&id])
        .unwrap();
}

fn missing(dir: &Path, fill: u8) -> Option<NonZeroU64> {
    missing_records(&support::keyed(dir, &[fill; 32])).unwrap()
}

fn count(n: u64) -> Option<NonZeroU64> {
    NonZeroU64::new(n)
}

/// A store whose records came from a restore: `n` rows, one `restored_from_backup`, no entry per row.
fn restored_store(dir: &Path, fill: u8, n: usize) -> (Records, Vec<RecordId>) {
    let records = records_in(dir, fill);
    let at = parse_rfc3339(support::CREATED_AT).unwrap();
    let ids: Vec<RecordId> = (0..n).map(|_| RecordId::new()).collect();
    records
        .restore_records(|sink: &dyn RestoreSink| {
            for (i, id) in ids.iter().enumerate() {
                sink.restore(RestoredRecord {
                    id: *id,
                    address: Address::parse(NOTES).unwrap(),
                    provenance: Provenance::Entered,
                    created_at: at,
                    updated_at: at,
                    content: format!("synthetic restored {i}").into_bytes(),
                })?;
            }
            Ok(())
        })
        .unwrap();
    (records, ids)
}

/// A whole store has nothing missing.
#[test]
fn a_whole_store_has_nothing_missing() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    save(&records, "one");
    save(&records, "two");
    assert_eq!(missing(dir.path(), 7), None);
}

/// By name: a row removed outside Meep is counted.
#[test]
fn a_row_removed_outside_meep_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    let gone = save(&records, "one");
    save(&records, "two");
    remove_row_outside(dir.path(), 7, gone);
    assert_eq!(missing(dir.path(), 7), count(1));
}

/// By name: two removed rows are two.
#[test]
fn every_removed_row_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    let (a, b) = (save(&records, "one"), save(&records, "two"));
    save(&records, "three");
    remove_row_outside(dir.path(), 7, a);
    remove_row_outside(dir.path(), 7, b);
    assert_eq!(missing(dir.path(), 7), count(2));
}

/// By name: an updated record whose row is removed is counted too.
#[test]
fn an_updated_record_removed_outside_meep_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    let id = save(&records, "one");
    let at = records.read(id).unwrap().envelope.updated_at;
    records.update(id, at, b"changed".to_vec(), vec![]).unwrap();
    remove_row_outside(dir.path(), 7, id);
    assert_eq!(missing(dir.path(), 7), count(1));
}

/// By number: a restored record that was never edited has no entry of its own; removing its row
/// is counted.
#[test]
fn a_restored_never_edited_record_that_is_removed_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let (_records, ids) = restored_store(dir.path(), 7, 3);
    assert_eq!(missing(dir.path(), 7), None);
    remove_row_outside(dir.path(), 7, ids[1]);
    assert_eq!(missing(dir.path(), 7), count(1));
}

/// By number: restored, then created and deleted in Meep, adds up (restored + created - deleted).
#[test]
fn restored_created_and_deleted_records_add_up() {
    let dir = tempfile::tempdir().unwrap();
    let (records, ids) = restored_store(dir.path(), 7, 2);
    let fresh = save(&records, "new");
    records.delete(ids[0], vec![]).unwrap();
    assert_eq!(missing(dir.path(), 7), None);
    remove_row_outside(dir.path(), 7, fresh);
    assert_eq!(missing(dir.path(), 7), count(1));
}

/// A deleted record with a later feature event under the same alias gives no alarm.
#[test]
fn a_deleted_record_with_a_later_feature_event_gives_no_alarm() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    let id = save(&records, "one");
    let event = Event {
        kind: EventKind::new(FEATURE_EVENT),
        details: vec![],
    };
    records.delete(id, vec![event]).unwrap();
    assert_eq!(missing(dir.path(), 7), None);
}

/// A restore with records and no history entry per record gives no alarm.
#[test]
fn a_record_restored_without_a_history_entry_gives_no_alarm() {
    let dir = tempfile::tempdir().unwrap();
    let (_records, _ids) = restored_store(dir.path(), 7, 4);
    assert_eq!(missing(dir.path(), 7), None);
}

/// The restore entry stores the number of records it wrote.
#[test]
fn the_restore_entry_stores_the_record_count() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _ids) = restored_store(dir.path(), 7, 3);
    let log = records.read_log(0..10);
    let entry = log
        .iter()
        .find(|e| e.kind.as_str() == "restored_from_backup")
        .unwrap();
    assert!(entry.details.contains(&DetailValue::RecordCount(3)));
}

/// An old store whose restore entry lacks the number gives no alarm from the number rule.
#[test]
fn an_old_store_without_the_number_gives_no_alarm() {
    let dir = tempfile::tempdir().unwrap();
    let (_records, ids) = restored_store(dir.path(), 7, 3);
    // Make the entry an old one: details with the date only. The triggers that keep the log
    // append-only are dropped on this raw connection, as an outside tool could.
    {
        let conn = support::keyed(dir.path(), &[7; 32]);
        conn.execute_batch("DROP TRIGGER change_log_no_update;")
            .unwrap();
        conn.execute(
            "UPDATE change_log SET details = '{\"date\":\"2026-11-29\"}' WHERE kind = 'restored_from_backup'",
            [],
        )
        .unwrap();
    }
    remove_row_outside(dir.path(), 7, ids[0]);
    assert_eq!(missing(dir.path(), 7), None);
}

/// The answer is a number only: nothing of the store's text is in its debug form.
#[test]
fn the_answer_carries_no_names() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    let gone = save(&records, "one");
    remove_row_outside(dir.path(), 7, gone);
    let answer = missing(dir.path(), 7);
    assert_eq!(format!("{answer:?}"), "Some(1)");
}

/// Make the restore entry an old one (the date only), as a store from before the number holds it.
/// The triggers that keep the log append-only are dropped on this raw connection.
fn drop_number_from_restore_entry(dir: &Path, fill: u8) {
    let conn = support::keyed(dir, &[fill; 32]);
    conn.execute_batch("DROP TRIGGER change_log_no_update;")
        .unwrap();
    conn.execute(
        "UPDATE change_log SET details = '{\"date\":\"2026-11-29\"}' WHERE kind = 'restored_from_backup'",
        [],
    )
    .unwrap();
}

/// A restore whose entry lacks the number, then an edit of a restored record, then its row
/// removed: counted by name through the `record_updated` entry.
#[test]
fn an_edited_restored_record_removed_after_an_old_restore_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let (records, ids) = restored_store(dir.path(), 7, 2);
    drop_number_from_restore_entry(dir.path(), 7);
    let at = records.read(ids[0]).unwrap().envelope.updated_at;
    records
        .update(ids[0], at, b"edited".to_vec(), vec![])
        .unwrap();
    assert_eq!(missing(dir.path(), 7), None);
    remove_row_outside(dir.path(), 7, ids[0]);
    assert_eq!(missing(dir.path(), 7), count(1));
}

/// Plant `details` on the entry at `seq` through a raw connection (the append-only trigger dropped).
fn plant_details(dir: &Path, fill: u8, seq: i64, details: &str) {
    let conn = support::keyed(dir, &[fill; 32]);
    conn.execute_batch("DROP TRIGGER IF EXISTS change_log_no_update;")
        .unwrap();
    conn.execute(
        "UPDATE change_log SET details = ?1 WHERE seq = ?2",
        rusqlite::params![details, seq],
    )
    .unwrap();
}

/// The rule reads only the kind, the alias and `record_count`: an unknown detail on an entry gives
/// the same count as without it, and no error.
#[test]
fn an_entry_with_an_unknown_detail_gives_the_same_count() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    let gone = save(&records, "one");
    save(&records, "two");
    plant_details(
        dir.path(),
        7,
        1,
        "{\"unknown_key\":\"1\",\"address\":\"x\"}",
    );
    assert_eq!(missing(dir.path(), 7), None);
    remove_row_outside(dir.path(), 7, gone);
    assert_eq!(missing(dir.path(), 7), count(1));
}

/// A restore entry whose `record_count` is not a canonical number cannot be trusted: an error
/// at its number, never a count.
#[test]
fn a_restore_entry_with_a_broken_record_count_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let (_records, _ids) = restored_store(dir.path(), 7, 2);
    plant_details(dir.path(), 7, 1, "{\"record_count\":\"007\"}");
    let conn = support::keyed(dir.path(), &[7; 32]);
    assert_eq!(
        missing_records(&conn),
        Err(Error::ChainBroken { first_seq: 1 })
    );
}

/// A kind from a newer Meep is ignored: no alarm.
#[test]
fn an_unknown_kind_from_a_newer_meep_gives_no_alarm() {
    let dir = tempfile::tempdir().unwrap();
    let records = records_in(dir.path(), 7);
    save(&records, "one");
    {
        let conn = support::keyed(dir.path(), &[7; 32]);
        conn.execute_batch("DROP TRIGGER change_log_next_seq_only;")
            .unwrap();
        conn.execute(
            "INSERT INTO change_log (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
             VALUES (99, '2026-11-29T16:00:00Z', 'zzzzzzzz', 'owner', 'ok', 'newer_kind_from_later', '{\"x\":\"y\"}', ?1, ?1)",
            [&"0".repeat(64)],
        )
        .unwrap();
    }
    assert_eq!(missing(dir.path(), 7), None);
}

/// #173 slice 4: what the rule adds at a start. `n` restored records (one `restored_from_backup`
/// entry) and `n` `record_created` entries, one per alias, so both parts of the rule read `n`
/// rows. The entries are inserted raw: only the rule is timed, not the chain check, and its
/// answer is not the point. Run with `cargo test -p meep-storage --test missing_records
/// --release -- --ignored --nocapture measure`, once per build, and read the printed times.
#[test]
#[ignore = "a measurement, not a check: prints the time the rule adds at a start"]
fn measure_the_time_the_rule_adds_at_a_start() {
    for n in [50_usize, 10_000, 100_000] {
        let dir = tempfile::tempdir().unwrap();
        let (records, _ids) = restored_store(dir.path(), 7, n);
        drop(records);
        let conn = support::keyed(dir.path(), &[7; 32]);
        conn.execute_batch("DROP TRIGGER change_log_next_seq_only;")
            .unwrap();
        conn.execute(
            "INSERT INTO change_log (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
             SELECT 1000 + rowid, '2026-11-29T16:00:00Z', alias, 'owner', 'ok', 'record_created', '{}', ?1, ?1
             FROM records",
            [&"0".repeat(64)],
        )
        .unwrap();
        let mut times = Vec::new();
        for _ in 0..5 {
            let begun = std::time::Instant::now();
            let _answer = missing_records(&conn).unwrap();
            times.push(begun.elapsed());
        }
        times.sort();
        println!(
            "records and entries {n}: median {:?}, fastest {:?}, slowest {:?}",
            times[2], times[0], times[4]
        );
    }
}
