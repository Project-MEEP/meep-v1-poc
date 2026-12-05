//! Delete (spec 002 T064; T069; FR-010, FR-011, FR-015, FR-028, FR-048, R8, D43-A, D55-A): after a
//! delete the record cannot be read, listed or used for a purpose value, and nothing about it is
//! kept; the log shows only `record_deleted`, the record's alias and the date; an unknown id is
//! `NotFound`; a read-only store refuses; an invalid event changes nothing; and the alias is never
//! given again. Synthetic values only; every key is drawn at random (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::detail::{DetailKey, DetailValue, PartRole};
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{Envelope, Event, EventKind, KeyCustody, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";

fn clock() -> Arc<FixedClock> {
    Arc::new(support::clock())
}

/// A new encrypted store in `dir` under a random data key, its record store with `NOTES` and the
/// kind `name_added` registered, and one saved record.
fn saved(dir: &Path) -> (Records, DataKey, Envelope) {
    let data_key = DataKey::from_bytes(rand::random());
    let store = Store::create(dir, &data_key.db_key().unwrap(), &support::clock()).unwrap();
    let records = over(store, &data_key, Access::ReadWrite);
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    (records, data_key, saved)
}

fn over(store: Store, data_key: &DataKey, access: Access) -> Records {
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock(),
        access,
    )
    .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
        .register_kind(EventKind::new("name_added"), &[DetailKey::ChangedParts])
        .unwrap();
    records
}

fn reopened(dir: &Path, data_key: &DataKey) -> Store {
    Store::open(dir, &data_key.db_key().unwrap()).unwrap()
}

fn name_added() -> Event {
    Event {
        kind: EventKind::new("name_added"),
        details: vec![DetailValue::ChangedParts(vec![(PartRole::Family, 1)])],
    }
}

#[test]
fn a_deleted_record_is_gone_for_every_call() {
    let dir = tempfile::tempdir().unwrap();
    let (records, data_key, saved) = saved(dir.path());
    let other = records
        .save(NOTES, b"other".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    records.delete(saved.id, vec![name_added()]).unwrap();
    // Nothing is kept about it: every call for its id is `NotFound` (D55-A).
    assert_eq!(records.read(saved.id), Err(Error::NotFound));
    assert_eq!(records.list(None), std::slice::from_ref(&other));
    assert_eq!(
        records.purpose_value(saved.id, "fingerprint", b"x"),
        Err(Error::NotFound)
    );
    assert_eq!(records.destroy_record_key(saved.id), Err(Error::NotFound));
    assert_eq!(
        records.update(saved.id, saved.updated_at, Vec::new(), vec![]),
        Err(Error::NotFound)
    );
    assert_eq!(records.delete(saved.id, vec![]), Err(Error::NotFound));
    // The other record is untouched, and the deletion survives closing the store.
    assert_eq!(records.read(other.id).unwrap().content, b"other");
    drop(records);
    let records = over(
        reopened(dir.path(), &data_key),
        &data_key,
        Access::ReadWrite,
    );
    assert_eq!(records.read(saved.id), Err(Error::NotFound));
    assert_eq!(records.read(other.id).unwrap().content, b"other");
}

#[test]
fn deleting_an_unknown_record_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _, saved) = saved(dir.path());
    assert_eq!(
        records.delete(RecordId::new(), vec![]),
        Err(Error::NotFound)
    );
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
}

#[test]
fn a_read_only_store_refuses_delete_and_key_destruction() {
    let dir = tempfile::tempdir().unwrap();
    let (records, data_key, saved) = saved(dir.path());
    drop(records);
    let records = over(reopened(dir.path(), &data_key), &data_key, Access::ReadOnly);
    assert_eq!(records.delete(saved.id, vec![]), Err(Error::StoreReadOnly));
    assert_eq!(
        records.destroy_record_key(saved.id),
        Err(Error::StoreReadOnly)
    );
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
}

#[test]
fn an_invalid_event_leaves_the_record_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _, saved) = saved(dir.path());
    let unknown = Event {
        kind: EventKind::new("never_registered"),
        details: Vec::new(),
    };
    assert_eq!(
        records.delete(saved.id, vec![name_added(), unknown]),
        Err(Error::UnknownKind)
    );
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
    assert_eq!(records.list(None), [saved]);
}

#[test]
fn a_record_whose_key_was_destroyed_still_deletes() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _, saved) = saved(dir.path());
    // The restore path: the key alone is destroyed, and the record stays (D55-A).
    records.destroy_record_key(saved.id).unwrap();
    assert_eq!(
        records.read(saved.id),
        Err(Error::Unreadable { id: saved.id })
    );
    assert_eq!(
        records.purpose_value(saved.id, "fingerprint", b"x"),
        Err(Error::RecordKeyDestroyed)
    );
    records.destroy_record_key(saved.id).unwrap();
    records.delete(saved.id, vec![]).unwrap();
    assert_eq!(records.read(saved.id), Err(Error::NotFound));
    assert!(records.list(None).is_empty());
}

#[test]
fn a_record_deletes_whatever_address_is_registered() {
    // FOUND-13 item 4 checks the address on save and update only; a record stays deletable after
    // a reopen that has not registered its address yet.
    let dir = tempfile::tempdir().unwrap();
    let (records, data_key, saved) = saved(dir.path());
    drop(records);
    let records = Records::new(
        reopened(dir.path(), &data_key),
        data_key.record_wrap_subkey().unwrap(),
        clock(),
        Access::ReadWrite,
    )
    .unwrap();
    records.delete(saved.id, vec![]).unwrap();
    assert_eq!(records.read(saved.id), Err(Error::NotFound));
}

/// The stored log and rows, read through a second connection to the plaintext test store.
#[cfg(feature = "plaintext-test-store")]
mod stored {
    use super::*;
    use meep_storage::records::alias_taken;
    use rusqlite::Connection;

    fn plaintext_saved(dir: &Path) -> (Records, Envelope) {
        let store = Store::create_plaintext(dir, &support::clock()).unwrap();
        let records = over(
            store,
            &DataKey::from_bytes(rand::random()),
            Access::ReadWrite,
        );
        let saved = records
            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        (records, saved)
    }

    /// `(ts, kind, record_alias, details)` of every entry, in `seq` order.
    fn log(conn: &Connection) -> Vec<(String, String, Option<String>, String)> {
        let mut statement = conn
            .prepare("SELECT ts, kind, record_alias, details FROM change_log ORDER BY seq")
            .unwrap();
        statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn the_log_shows_only_the_deletion_the_alias_and_the_date() {
        let dir = tempfile::tempdir().unwrap();
        let (records, saved) = plaintext_saved(dir.path());
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let alias: String = conn
            .query_row("SELECT alias FROM records", [], |r| r.get(0))
            .unwrap();
        let before = log(&conn);
        records.delete(saved.id, vec![name_added()]).unwrap();
        let after = log(&conn);
        assert_eq!(after[..before.len()], before[..]);
        // The foundation's entry, then the feature's event, both with the date only (FR-011).
        let date = "2026-11-29T00:00:00Z".to_string();
        assert_eq!(
            after[before.len()..],
            [
                (
                    date.clone(),
                    "record_deleted".to_string(),
                    Some(alias.clone()),
                    "{}".to_string()
                ),
                (
                    date,
                    "name_added".to_string(),
                    Some(alias.clone()),
                    r#"{"changed_parts":"family[1]"}"#.to_string()
                ),
            ]
        );
        let text = format!("{after:?}");
        assert!(!text.contains(&saved.id.to_string()));
        // The alias resolves to nothing, and is never given again (FR-048, D43-A).
        let rows: i64 = conn
            .query_row(
                "SELECT count(*) FROM records WHERE alias = ?1",
                [&alias],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 0);
        let alias = meep_core::alias::Alias::from_stored(&alias).unwrap();
        assert!(alias_taken(&conn, &alias).unwrap());
    }

    #[test]
    fn a_refused_delete_leaves_the_rows_and_the_log() {
        let dir = tempfile::tempdir().unwrap();
        let (records, saved) = plaintext_saved(dir.path());
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let before = log(&conn);
        let unknown = Event {
            kind: EventKind::new("never_registered"),
            details: Vec::new(),
        };
        assert!(records.delete(saved.id, vec![unknown]).is_err());
        assert_eq!(log(&conn), before);
        let keys: i64 = conn
            .query_row("SELECT count(*) FROM record_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(keys, 1);
    }
}
