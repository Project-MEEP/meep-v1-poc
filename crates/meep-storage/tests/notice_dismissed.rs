//! A dismissed tray notice in the History log (spec 002 T136; LOG-01 item 7, UI-03, FR-049): one
//! `notice_dismissed` entry for each dismissal, by the owner, linked to the entry before it, with only the
//! notice's registered ID; and the `FoundationLog` port it goes through, on a real store
//! (contracts/ports.md). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::change_log::record_notice_dismissed;
use meep_core::clock::Clock;
use meep_core::detail::{DetailKey, DetailValue, NoticeId};
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{
    Actor, EventKind, FoundationLog, LogEntryView, Outcome, Provenance, RecordStore,
};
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

/// Every notice Meep has gives one whole entry, and the chain still verifies. (Break: the entry is by the system;
/// another notice's ID is stored; the store has no entry.)
#[test]
fn a_dismissal_is_one_entry_by_the_owner_linked_to_the_one_before() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    for notice in NoticeId::ALL {
        let before = log(&records);
        record_notice_dismissed(&records, *notice).unwrap();
        let mut expected = before.clone();
        expected.push(LogEntryView {
            seq: before.last().unwrap().seq + 1,
            ts: support::clock().now(),
            record_alias: None,
            actor: Actor::Owner,
            outcome: Outcome::Ok,
            kind: EventKind::new("notice_dismissed"),
            details: vec![DetailValue::NoticeId(*notice)],
        });
        assert_eq!(log(&records), expected, "{notice}");
        assert_eq!(records.verify(), Ok(expected.len() as u64), "{notice}");
    }
}

/// Every dismissal is recorded (UI-03; spec 010 SC-004): the ID names the kind of notice, so the same ID again is
/// another notice. (Break: an ID that the log already has is skipped.)
#[test]
fn the_same_notice_dismissed_twice_gives_two_entries() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let before = log(&records).len();
    record_notice_dismissed(&records, NoticeId::SaveFailed).unwrap();
    record_notice_dismissed(&records, NoticeId::SaveFailed).unwrap();
    assert_eq!(log(&records).len(), before + 2);
    assert_eq!(records.verify(), Ok(before as u64 + 2));
}

/// FR-028: a view-only store refuses every write. (Break: the port does not ask whether the store takes writes.)
#[test]
fn a_view_only_store_refuses_a_dismissal_and_stays_as_it_is() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadOnly);
    let before = log(&records);
    assert_eq!(
        record_notice_dismissed(&records, NoticeId::BackupMade),
        Err(Error::StoreReadOnly)
    );
    assert_eq!(log(&records), before);
}

/// LOG-01 item 2, FR-049: the stored row has the notice's ID and nothing of any record. It is read on another
/// connection, so it was committed. (Break: the entry carries a record's alias.)
#[test]
fn a_dismissal_holds_no_record_data() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let id = save_note(&records);
    let alias = log(&records).last().unwrap().record_alias.clone().unwrap();
    record_notice_dismissed(&records, NoticeId::BackupFailed).unwrap();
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
        Some(r#"{"notice_id":"backup-failed"}"#),
        "the notice's ID and nothing else"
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
        record_notice_dismissed(&records, NoticeId::BackupMade),
        Err(Error::ChainBroken { first_seq: 1 })
    );
    assert_eq!(log(&records), before);
}
