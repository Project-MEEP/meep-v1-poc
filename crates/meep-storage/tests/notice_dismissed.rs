//! A dismissed tray notice in the History log (spec 002 T136; LOG-01 item 7, UI-03, FR-049): one
//! `notice_dismissed` entry for each dismissal, by the owner, linked to the entry before it, with only the
//! number of the dismissed entry (spec 010 T037, FR-014 to FR-016); and the `FoundationLog` port it goes through, on a real store
//! (contracts/ports.md). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::address::Address;
use meep_core::clock::Clock;
use meep_core::detail::{DetailKey, DetailValue};
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{
    Actor, BackupLedger, EventKind, FoundationLog, LogEntryView, Outcome, Provenance, RecordStore,
};
use meep_core::ui::tray::{NOTICES, dismiss, entries};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const CONTENT: &str = "Synthetic record content, used only by these tests.";

/// A new, closed store and its data key. The folder is returned so it outlives the test.
fn made() -> (tempfile::TempDir, [u8; 32]) {
    let dir = tempfile::tempdir().unwrap();
    let raw: [u8; 32] = rand::random();
    let db_key = DataKey::from_bytes(raw).db_key().unwrap();
    drop(Store::create(dir.path(), &db_key, &support::clock()).unwrap());
    (dir, raw)
}

fn opened(dir: &Path, raw: &[u8; 32], access: Access) -> Records {
    let data_key = DataKey::from_bytes(*raw);
    let store = Store::open(dir, &data_key.db_key().unwrap()).unwrap();
    let wrap = data_key.record_wrap_subkey().unwrap();
    Records::new(store, wrap, Arc::new(support::clock()), access).unwrap()
}

fn log(records: &Records) -> Vec<LogEntryView> {
    records.read_log(0..u64::MAX)
}

fn save_note(records: &Records) -> RecordId {
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
        .save(
            NOTES,
            CONTENT.as_bytes().to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap()
        .id
}

/// A backup recorded in the store; gives the number of its entry.
fn backup(records: &Records) -> u64 {
    records.record_backup(support::clock().now(), 1).unwrap()
}

fn in_tray(records: &Records) -> Vec<u64> {
    entries(records).unwrap().iter().map(|e| e.seq).collect()
}

/// A dismissal is one whole entry, and the chain still verifies. (Break: the entry is by the system; another
/// number is stored; the store has no entry.)
#[test]
fn a_dismissal_is_one_entry_by_the_owner_linked_to_the_one_before() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let seq = backup(&records);
    let mut expected = log(&records);
    dismiss(&records, seq).unwrap();
    expected.push(LogEntryView {
        seq: seq + 1,
        ts: support::clock().now(),
        record_alias: None,
        actor: Actor::Owner,
        outcome: Outcome::Ok,
        kind: EventKind::new("notice_dismissed"),
        details: vec![DetailValue::EntrySeq(seq)],
    });
    assert_eq!(log(&records), expected);
    assert_eq!(records.verify(), Ok(expected.len() as u64));
}

/// FR-016: what was dismissed stays dismissed after Meep is closed and opened again, and the rest is still there.
/// (Break: the dismissal is kept in memory only.)
#[test]
fn the_tray_is_the_same_after_a_restart() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let (first, second) = (backup(&records), backup(&records));
    assert_eq!(in_tray(&records), [second, first]);
    dismiss(&records, first).unwrap();
    drop(records);
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    assert_eq!(in_tray(&records), [second]);
}

/// FR-013, data-model.md "Only new events": in a new store the first backup is listed, and an entry without the detail
/// `notice`, as an earlier Meep wrote it, is not, also after a restart. (Breaks: the store does not write the detail;
/// the tray does not look at it.)
#[test]
fn only_an_entry_written_as_a_notice_is_listed() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    assert!(in_tray(&records).is_empty());
    let first = backup(&records);
    records
        .append(
            EventKind::new("backup_made"),
            None,
            vec![DetailValue::AsOf(support::clock().now())],
        )
        .unwrap();
    assert_eq!(in_tray(&records), [first]);
    drop(records);
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    assert_eq!(in_tray(&records), [first]);
    let next = backup(&records);
    assert_eq!(in_tray(&records), [next, first]);
}

/// Do the change that writes the History entry of a listed kind, as the program does it; gives the entry's number.
/// A kind added to the tray's list gets its line here, or the test below fails.
fn raise(records: &Records, kind: &str) -> u64 {
    match kind {
        "backup_made" => backup(records),
        other => panic!("{other}: add the change that writes it, so that its notice is tested"),
    }
}

/// FR-012, FR-013: for every kind in the tray's list, the change that writes its entry raises the notice. (Breaks: a
/// writer that leaves out the detail `notice` or a value its text needs; a listed kind whose writer no test runs.)
#[test]
fn every_listed_kind_is_shown_when_its_change_is_made() {
    for notice in NOTICES {
        let (dir, raw) = made();
        let records = opened(dir.path(), &raw, Access::ReadWrite);
        let seq = raise(&records, notice.kind);
        let written = log(&records).into_iter().find(|entry| entry.seq == seq);
        assert_eq!(written.unwrap().kind, EventKind::new(notice.kind));
        assert_eq!(in_tray(&records), [seq], "{}", notice.kind);
    }
}

/// FR-044: a dismissal this version cannot read does not count, so its entry is listed. (Break: any entry of that
/// kind hides the entry before it.)
#[test]
fn a_dismissal_that_cannot_be_read_hides_nothing() {
    for details in [r#"{"entry_seq":"01"}"#, r#"{"a_future_key":"1"}"#] {
        let (dir, raw) = made();
        let records = opened(dir.path(), &raw, Access::ReadWrite);
        let seq = backup(&records);
        dismiss(&records, seq).unwrap();
        drop(records);
        let conn = support::keyed(dir.path(), &raw);
        conn.execute_batch("DROP TRIGGER change_log_no_update")
            .unwrap();
        conn.execute(
            "UPDATE change_log SET details = ?1 WHERE kind = 'notice_dismissed'",
            [details],
        )
        .unwrap();
        drop(conn);
        let records = opened(dir.path(), &raw, Access::ReadOnly);
        assert_eq!(in_tray(&records), [seq], "{details}");
    }
}

/// FR-013: a History that cannot be read is an error, for the list and for a dismissal, never an empty tray.
/// (Break: the failed read reads as no entries.)
#[test]
fn a_history_that_cannot_be_read_is_no_empty_tray() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let seq = backup(&records);
    support::keyed(dir.path(), &raw)
        .execute_batch("DROP TABLE change_log")
        .unwrap();
    assert!(matches!(entries(&records), Err(Error::StoreFailed { .. })));
    assert!(matches!(
        dismiss(&records, seq),
        Err(Error::StoreFailed { .. })
    ));
    assert!(log(&records).is_empty(), "the plain read still gives none");
    assert_eq!(records.left_out(), 1, "counted by the plain read alone");
}

/// FR-028, spec 010 FR-015: a view-only store lists the tray, says beforehand that it takes no change, and refuses
/// one. (Breaks: the port does not ask whether the store takes writes; every store says that it does.)
#[test]
fn a_view_only_store_lists_the_tray_and_takes_no_dismissal() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    assert!(records.takes_changes());
    let seq = backup(&records);
    drop(records);
    let records = opened(dir.path(), &raw, Access::ReadOnly);
    assert!(!records.takes_changes());
    let before = log(&records);
    assert_eq!(in_tray(&records), [seq]);
    assert_eq!(dismiss(&records, seq), Err(Error::StoreReadOnly));
    assert_eq!(log(&records), before);
}

/// LOG-01 item 2, FR-049: the stored row has the entry's number and nothing of any record. It is read on another
/// connection, so it was committed. (Break: the entry carries a record's alias.)
#[test]
fn a_dismissal_holds_no_record_data() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let id = save_note(&records);
    let alias = log(&records).last().unwrap().record_alias.clone().unwrap();
    let seq = backup(&records);
    dismiss(&records, seq).unwrap();
    drop(records);
    let conn = support::keyed(dir.path(), &raw);
    let row: Vec<Option<String>> = conn
        .query_row(
            "SELECT CAST(seq AS TEXT), ts, record_alias, actor, outcome, kind, details, prev_hash, hash
             FROM change_log ORDER BY seq DESC LIMIT 1",
            [],
            |r| (0..9usize).map(|i| r.get(i)).collect(),
        )
        .unwrap();
    assert_eq!(row[2], None);
    assert_eq!(row[5].as_deref(), Some("notice_dismissed"));
    assert_eq!(
        row[6].as_deref(),
        Some(format!(r#"{{"entry_seq":"{seq}"}}"#).as_str()),
        "the entry's number and nothing else"
    );
    let text = row.into_iter().flatten().collect::<Vec<_>>().join("\n");
    for record_data in [CONTENT, NOTES, alias.as_str(), id.to_string().as_str()] {
        assert!(!text.contains(record_data), "{record_data}");
    }
}

/// FR-014: the port takes registered kinds with their own details only, and writes nothing else. (Break: the kind
/// and the details are not checked.)
#[test]
fn the_port_refuses_an_unknown_kind_and_another_detail() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let before = log(&records);
    assert_eq!(
        records.append(EventKind::new("notice_shown"), None, vec![]),
        Err(Error::UnknownKind)
    );
    assert_eq!(
        records.append(
            EventKind::new("notice_dismissed"),
            None,
            vec![DetailValue::RecordCount(1)]
        ),
        Err(Error::DetailRefused {
            key: DetailKey::RecordCount
        })
    );
    assert_eq!(log(&records), before);
}

/// FR-048: an entry about a record has its alias. A record that is not there is refused, never logged as an entry
/// about no record. (Break: an unknown record is logged without an alias.)
#[test]
fn the_port_stores_a_records_alias_and_refuses_an_unknown_record() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let id = save_note(&records);
    let before = log(&records);
    let kind = || EventKind::new("record_updated");
    assert_eq!(
        records.append(kind(), Some(RecordId::new()), vec![]),
        Err(Error::NotFound)
    );
    assert_eq!(log(&records), before);
    records.append(kind(), Some(id), vec![]).unwrap();
    let after = log(&records);
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(
        after.last().unwrap().record_alias,
        before.last().unwrap().record_alias
    );
}

/// D66-A: a log whose head is gone takes no entry, so a dismissal can't hide a log that was cut short. (Break: the
/// end of the chain is not checked before an entry is added.)
#[test]
fn a_log_without_its_head_takes_no_dismissal() {
    let (dir, raw) = made();
    support::keyed(dir.path(), &raw)
        .execute_batch("DELETE FROM change_log_head")
        .unwrap();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let before = log(&records);
    assert_eq!(
        records.append(
            EventKind::new("notice_dismissed"),
            None,
            vec![DetailValue::EntrySeq(0)]
        ),
        Err(Error::ChainBroken { first_seq: 1 })
    );
    assert_eq!(log(&records), before);
}
