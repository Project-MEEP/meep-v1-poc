//! Notices on the real store (spec 010 T037, T038; FR-012, FR-014, FR-015, FR-041, SC-004): a change and its
//! notice are one transaction, a dismissal deletes the record, destroys its key and leaves one
//! `notice_dismissed` entry, and a store that cannot be written holds the notice in memory. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::address::Address;
use meep_core::detail::{DetailValue, NoticeId};
use meep_core::errors::Error;
use meep_core::ports::{Change, Provenance, RecordStore};
use meep_core::ui::notices::{self, ADDRESS, EntryKey, Notice, Raised, Tray, raise_with};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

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
    let records = Records::new(store, wrap, Arc::new(support::clock()), access).unwrap();
    for address in [NOTES, ADDRESS] {
        records
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    records
}

fn notice(id: NoticeId) -> Notice {
    Notice::new(id, vec![]).unwrap()
}

fn count(dir: &Path, raw: &[u8; 32], sql: &str) -> i64 {
    support::keyed(dir, raw)
        .query_row(sql, [], |r| r.get(0))
        .unwrap()
}

fn kinds(records: &Records, kind: &str) -> usize {
    records
        .read_log(0..u64::MAX)
        .iter()
        .filter(|e| e.kind.as_str() == kind)
        .count()
}

/// FR-012: the change and its notice are stored together, and the log holds one entry for each.
#[test]
fn a_change_and_its_notice_are_stored_together() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let note = records
        .save(NOTES, b"before".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let entries = records.read_log(0..u64::MAX).len();
    let update = Change::Update {
        id: note.id,
        expected_updated_at: note.updated_at,
        content: b"after".to_vec(),
        events: vec![],
    };
    raise_with(
        &records,
        &support::clock(),
        vec![update],
        &notice(NoticeId::SaveFailed),
    )
    .unwrap();
    assert_eq!(records.read(note.id).unwrap().content, b"after");
    assert_eq!(records.list(Some(ADDRESS)).len(), 1);
    assert_eq!(records.read_log(0..u64::MAX).len(), entries + 2);
    assert_eq!(records.verify().unwrap() as usize, entries + 2);
}

/// FR-012: a refused change stores no notice.
#[test]
fn a_refused_change_stores_no_notice() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let note = records
        .save(NOTES, b"before".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let entries = records.read_log(0..u64::MAX).len();
    let stale = Change::Update {
        id: note.id,
        expected_updated_at: note.updated_at - time::Duration::seconds(5),
        content: b"after".to_vec(),
        events: vec![],
    };
    let refused = raise_with(
        &records,
        &support::clock(),
        vec![stale],
        &notice(NoticeId::SaveFailed),
    );
    assert_eq!(refused.unwrap_err().error, Error::Stale);
    assert!(records.list(Some(ADDRESS)).is_empty());
    assert_eq!(records.read(note.id).unwrap().content, b"before");
    assert_eq!(records.read_log(0..u64::MAX).len(), entries);
}

/// FR-014, SC-004: the record, its key and nothing else are gone, and one entry with the notice's ID is there.
#[test]
fn a_dismissal_deletes_the_record_and_its_key_and_leaves_one_entry() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let tray = Tray::new();
    assert_eq!(
        tray.raise(&records, &support::clock(), notice(NoticeId::BackupFailed)),
        Raised::Stored
    );
    let key = tray.entries(&records).remove(0).key;
    let before = records.read_log(0..u64::MAX).len();
    drop(records);
    assert_eq!(
        count(dir.path(), &raw, "SELECT count(*) FROM record_keys"),
        1
    );
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    tray.dismiss(&records, key).unwrap();
    assert!(tray.entries(&records).is_empty());
    assert_eq!(kinds(&records, "notice_dismissed"), 1);
    assert_eq!(kinds(&records, "record_deleted"), 1);
    assert_eq!(records.read_log(0..u64::MAX).len(), before + 2);
    let entry = records
        .read_log(0..u64::MAX)
        .into_iter()
        .find(|e| e.kind.as_str() == "notice_dismissed")
        .unwrap();
    assert_eq!(
        entry.details,
        vec![DetailValue::NoticeId(NoticeId::BackupFailed)]
    );
    assert_eq!(records.verify().unwrap() as usize, before + 2);
    drop(records);
    assert_eq!(
        count(dir.path(), &raw, "SELECT count(*) FROM record_keys"),
        0
    );
    assert_eq!(count(dir.path(), &raw, "SELECT count(*) FROM records"), 0);
    let EntryKey::Stored(id) = key else {
        panic!("a stored notice")
    };
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    assert_eq!(notices::dismiss(&records, id), Err(Error::NotFound));
    assert_eq!(kinds(&records, "notice_dismissed"), 1);
}

/// FR-015, FR-041: a store that cannot be written refuses the dismissal and keeps the notice, and holds a new
/// notice in memory, stored nowhere.
#[test]
fn a_view_only_store_keeps_its_notices_and_holds_new_ones_in_memory() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let tray = Tray::new();
    tray.raise(&records, &support::clock(), notice(NoticeId::SaveFailed));
    drop(records);

    let records = opened(dir.path(), &raw, Access::ReadOnly);
    let stored = tray.entries(&records).remove(0).key;
    let log = records.read_log(0..u64::MAX);
    assert_eq!(tray.dismiss(&records, stored), Err(Error::StoreReadOnly));
    let raised = tray.raise(&records, &support::clock(), notice(NoticeId::BackupFailed));
    assert_eq!(raised, Raised::Held);
    let entries = tray.entries(&records);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries.iter().filter(|e| e.is_held()).count(), 1);
    assert_eq!(records.read_log(0..u64::MAX), log);
    drop(records);
    assert_eq!(count(dir.path(), &raw, "SELECT count(*) FROM records"), 1);
}

/// FR-014, SC-004: a known and an unknown-coded notice are each dismissed with exactly one entry, the records
/// are gone, the chain verifies and the store opens again. `save` and `update` still refuse the kind.
#[test]
fn a_known_and_an_unknown_coded_notice_each_leave_one_entry_and_the_store_opens_again() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let tray = Tray::new();
    tray.raise(&records, &support::clock(), notice(NoticeId::SaveFailed));
    let unknown =
        br#"{"notice":"from-the-future","args":{},"raised_at":"2027-01-01T00:00:00Z","order":9}"#;
    records
        .save(ADDRESS, unknown.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let entries = tray.entries(&records);
    assert_eq!(entries.len(), 2);
    let before = records.read_log(0..u64::MAX).len();
    for entry in &entries {
        tray.dismiss(&records, entry.key).unwrap();
    }
    assert!(records.list(Some(ADDRESS)).is_empty());
    assert_eq!(kinds(&records, "notice_dismissed"), 2);
    assert_eq!(kinds(&records, "record_deleted"), 2);
    assert_eq!(records.read_log(0..u64::MAX).len(), before + 4);
    let mut details: Vec<_> = records
        .read_log(0..u64::MAX)
        .into_iter()
        .filter(|e| e.kind.as_str() == "notice_dismissed")
        .map(|e| e.details)
        .collect();
    details.sort_by_key(Vec::len);
    assert_eq!(
        details,
        vec![vec![], vec![DetailValue::NoticeId(NoticeId::SaveFailed)]]
    );
    assert_eq!(records.verify().unwrap() as usize, before + 4);
    // The kind stays refused through `save` and `update`.
    let event = || meep_core::ports::Event {
        kind: meep_core::ports::EventKind::new("notice_dismissed"),
        details: vec![],
    };
    let note = records
        .save(NOTES, b"x".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    assert!(matches!(
        records.save(NOTES, b"x".to_vec(), Provenance::Entered, vec![event()]),
        Err(Error::KindExists)
    ));
    assert!(matches!(
        records.update(note.id, note.updated_at, b"y".to_vec(), vec![event()]),
        Err(Error::KindExists)
    ));
    drop(records);
    let again = opened(dir.path(), &raw, Access::ReadWrite);
    assert_eq!(again.verify().unwrap() as usize, before + 5);
    assert!(again.list(Some(ADDRESS)).is_empty());
}
