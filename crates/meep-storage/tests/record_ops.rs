//! The record store's single operations (spec 002 T057, the parts that need no batch; T062;
//! FR-006, FR-008, FR-014, FR-015, FR-028, FOUND-08, FOUND-13, D47 to D52): save, read, list with
//! an address prefix, update with `expected_updated_at`, `NotFound`, `StoreReadOnly`, the feature's
//! events after the foundation's own entry, and nothing changed when anything is refused. The
//! batch (`apply`) is wave 4d2 and delete is Phase 5; until then both are refused (D48-A).
//! Synthetic values only; every key is drawn at random (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock};
use meep_core::detail::{DetailKey, DetailValue, PartRole};
use meep_core::errors::{AddressReason, Cause, Error};
use meep_core::ids::RecordId;
use meep_core::ports::{ApplyError, Change, Event, EventKind, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;
use time::Duration;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const NAMES: &str = "Alpha.Meep.Personal.Identity.Names";
const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";

/// A fixed clock at the harness's creation time, shared with the record store.
fn clock() -> Arc<FixedClock> {
    Arc::new(support::clock())
}

/// A new encrypted store in `dir` under a random data key, and the record store over it with both
/// fixture addresses and the feature kind `name_added` registered. Returns the data key too, so a
/// test can open the store again.
fn records_in(dir: &Path, clock: &Arc<FixedClock>) -> (Records, DataKey) {
    let data_key = DataKey::from_bytes(rand::random());
    let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
    let records = over(store, &data_key, clock, Access::ReadWrite);
    (records, data_key)
}

fn over(store: Store, data_key: &DataKey, clock: &Arc<FixedClock>, access: Access) -> Records {
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock.clone(),
        access,
    )
    .unwrap();
    for address in [NOTES, NAMES] {
        records
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    records
        .register_kind(EventKind::new("name_added"), &[DetailKey::ChangedParts])
        .unwrap();
    records
}

fn name_added() -> Event {
    Event {
        kind: EventKind::new("name_added"),
        details: vec![DetailValue::ChangedParts(vec![(PartRole::Family, 1)])],
    }
}

fn unknown_event() -> Event {
    Event {
        kind: EventKind::new("never_registered"),
        details: Vec::new(),
    }
}

#[test]
fn a_saved_record_reads_back_with_its_whole_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, data_key) = records_in(dir.path(), &clock);
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Imported, vec![])
        .unwrap();
    assert_eq!(saved.address.as_str(), NOTES);
    assert_eq!(saved.provenance, Provenance::Imported);
    assert_eq!(saved.authority(), "none");
    assert_eq!(saved.created_at, clock.now());
    assert_eq!(saved.updated_at, saved.created_at);
    let read = records.read(saved.id).unwrap();
    assert_eq!(read.envelope, saved);
    assert_eq!(read.content, CONTENT);
    // The store's one account ID, the same on every record (FR-007).
    let other = records
        .save(NAMES, Vec::new(), Provenance::Entered, vec![])
        .unwrap();
    assert_eq!(other.account_id, saved.account_id);
    assert_ne!(other.id, saved.id);
    drop(records);
    let reopened = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    assert_eq!(reopened.header().unwrap().account_id, saved.account_id);
    // The record survives closing and opening the store.
    let records = over(reopened, &data_key, &clock, Access::ReadWrite);
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
}

#[test]
fn list_filters_by_address_prefix_and_orders_by_creation_then_id() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let start = clock.now();
    let latest = records
        .save(NOTES, Vec::new(), Provenance::Entered, vec![])
        .unwrap();
    // The clock goes back: these two were created earlier, in the same instant (D49-A).
    clock.set(start - Duration::hours(1));
    let a = records
        .save(NAMES, Vec::new(), Provenance::Entered, vec![])
        .unwrap();
    let b = records
        .save(NOTES, Vec::new(), Provenance::Entered, vec![])
        .unwrap();
    let (first, second) = if a.id < b.id { (a, b) } else { (b, a) };
    assert_eq!(
        records.list(None),
        [first.clone(), second.clone(), latest.clone()]
    );
    // A prefix of whole segments, compared ignoring case.
    let notes: Vec<RecordId> = records
        .list(Some("alpha.meep.personal.notes"))
        .iter()
        .map(|e| e.id)
        .collect();
    let expected: Vec<RecordId> = [&first, &second, &latest]
        .iter()
        .filter(|e| e.address.as_str() == NOTES)
        .map(|e| e.id)
        .collect();
    assert_eq!(notes, expected);
    assert!(records.list(Some("Alpha.Meep.Personal.Note")).is_empty());
    assert_eq!(records.left_out(), 0);
}

#[test]
fn an_update_replaces_the_content_and_a_stale_one_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    clock.set(clock.now() + Duration::minutes(5));
    let updated = records
        .update(saved.id, saved.updated_at, b"second".to_vec(), vec![])
        .unwrap();
    assert_eq!(updated.updated_at, clock.now());
    assert_eq!(updated.created_at, saved.created_at);
    assert_eq!(
        (updated.id, updated.address.clone(), updated.provenance),
        (saved.id, saved.address.clone(), saved.provenance)
    );
    assert_eq!(records.read(saved.id).unwrap().envelope, updated);
    // The record changed since `saved` was read (NAMES-05).
    assert_eq!(
        records.update(saved.id, saved.updated_at, b"third".to_vec(), vec![]),
        Err(Error::Stale)
    );
    let read = records.read(saved.id).unwrap();
    assert_eq!(read.content, b"second");
    assert_eq!(read.envelope, updated);
}

#[test]
fn an_update_after_the_clock_went_back_is_still_later() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let saved = records
        .save(NOTES, Vec::new(), Provenance::Entered, vec![])
        .unwrap();
    clock.set(saved.created_at - Duration::hours(2));
    let first = records
        .update(saved.id, saved.updated_at, b"one".to_vec(), vec![])
        .unwrap();
    // Never before the previous change, so never before `created_at` (D50-A).
    assert_eq!(
        first.updated_at,
        saved.updated_at + Duration::nanoseconds(1)
    );
    // Two updates in one instant still differ, so the second one's check is exact.
    let second = records
        .update(saved.id, first.updated_at, b"two".to_vec(), vec![])
        .unwrap();
    assert_eq!(
        second.updated_at,
        saved.updated_at + Duration::nanoseconds(2)
    );
    // The stored time round-trips exactly, nanoseconds included.
    assert_eq!(records.read(saved.id).unwrap().envelope, second);
    assert_eq!(
        records.update(saved.id, first.updated_at, Vec::new(), vec![]),
        Err(Error::Stale)
    );
}

#[test]
fn a_missing_record_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let missing = RecordId::new();
    assert_eq!(records.read(missing), Err(Error::NotFound));
    assert_eq!(
        records.update(missing, clock.now(), Vec::new(), vec![]),
        Err(Error::NotFound)
    );
}

#[test]
fn a_refused_save_or_update_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let unregistered = "Alpha.Meep.Personal.Other.Thing";
    assert_eq!(
        records.save(unregistered, Vec::new(), Provenance::Entered, vec![]),
        Err(Error::AddressInvalid {
            reason: AddressReason::Unregistered
        })
    );
    assert_eq!(
        records.save("Alpha.Meep.Notes", Vec::new(), Provenance::Entered, vec![]),
        Err(Error::AddressInvalid {
            reason: AddressReason::WrongSegmentCount
        })
    );
    // One invalid event among valid ones refuses the whole call (FOUND-08).
    assert_eq!(
        records.save(
            NOTES,
            Vec::new(),
            Provenance::Entered,
            vec![name_added(), unknown_event()]
        ),
        Err(Error::UnknownKind)
    );
    assert_eq!(
        records.save(
            NOTES,
            Vec::new(),
            Provenance::Entered,
            vec![Event {
                kind: EventKind::new("name_added"),
                details: vec![DetailValue::Address(Address::parse(NOTES).unwrap())],
            }]
        ),
        Err(Error::DetailRefused {
            key: DetailKey::Address
        })
    );
    assert!(records.list(None).is_empty());
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    assert_eq!(
        records.update(
            saved.id,
            saved.updated_at,
            b"changed".to_vec(),
            vec![unknown_event()]
        ),
        Err(Error::UnknownKind)
    );
    let read = records.read(saved.id).unwrap();
    assert_eq!((read.envelope, read.content), (saved, CONTENT.to_vec()));
}

#[test]
fn an_update_at_an_address_not_registered_since_reopening_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, data_key) = records_in(dir.path(), &clock);
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    drop(records);
    // Opened again with nothing registered: the stored address is checked too (FOUND-13).
    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    let bare = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock.clone(),
        Access::ReadWrite,
    )
    .unwrap();
    assert_eq!(
        bare.update(saved.id, saved.updated_at, b"changed".to_vec(), vec![]),
        Err(Error::AddressInvalid {
            reason: AddressReason::Unregistered
        })
    );
    drop(bare);
    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    let records = over(store, &data_key, &clock, Access::ReadWrite);
    let read = records.read(saved.id).unwrap();
    assert_eq!(
        (read.envelope, read.content),
        (saved.clone(), CONTENT.to_vec())
    );
    // The refused update wrote nothing, so the original timestamp still matches.
    assert!(
        records
            .update(saved.id, saved.updated_at, b"changed".to_vec(), vec![])
            .is_ok()
    );
}

#[test]
fn a_read_only_store_refuses_every_write_and_still_reads() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, data_key) = records_in(dir.path(), &clock);
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    drop(records);
    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    let records = over(store, &data_key, &clock, Access::ReadOnly);
    assert_eq!(
        records.save(NOTES, Vec::new(), Provenance::Entered, vec![]),
        Err(Error::StoreReadOnly)
    );
    assert_eq!(
        records.update(saved.id, saved.updated_at, Vec::new(), vec![]),
        Err(Error::StoreReadOnly)
    );
    assert_eq!(records.delete(saved.id, vec![]), Err(Error::StoreReadOnly));
    assert_eq!(
        records.apply(vec![Change::Delete {
            id: saved.id,
            events: vec![]
        }]),
        Err(ApplyError {
            index: None,
            error: Error::StoreReadOnly
        })
    );
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
    assert_eq!(records.list(None), [saved]);
}

#[test]
fn delete_and_the_batch_are_refused_until_their_waves() {
    // D48-A: no record is removed until delete destroys its key (Phase 5, T069); the batch is
    // wave 4d2. Both are refused and change nothing.
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let refused = Error::StoreFailed { cause: Cause::None };
    assert_eq!(records.delete(saved.id, vec![]), Err(refused.clone()));
    assert_eq!(
        records.apply(vec![Change::Save {
            address: NOTES.to_string(),
            content: Vec::new(),
            provenance: Provenance::Entered,
            events: vec![],
        }]),
        Err(ApplyError {
            index: None,
            error: refused
        })
    );
    assert_eq!(records.list(None), std::slice::from_ref(&saved));
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
}

#[test]
fn the_record_store_can_be_shared_between_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<Records>();
}

#[test]
fn a_feature_kind_or_address_is_registered_once() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    assert_eq!(
        records.register_address(Address::parse(&NOTES.to_ascii_uppercase()).unwrap()),
        Err(Error::AddressInvalid {
            reason: AddressReason::AlreadyRegistered
        })
    );
    assert_eq!(
        records.register_kind(EventKind::new("name_added"), &[]),
        Err(Error::KindExists)
    );
    assert_eq!(
        records.register_kind(EventKind::new("record_created"), &[]),
        Err(Error::KindExists)
    );
}

/// The stored log and rows, read through a second connection to the plaintext test store.
#[cfg(feature = "plaintext-test-store")]
mod stored {
    use super::*;
    use meep_core::alias::Alias;
    use rusqlite::{Connection, params};

    fn plaintext_records(dir: &Path, clock: &Arc<FixedClock>) -> Records {
        let store = Store::create_plaintext(dir, clock.as_ref()).unwrap();
        let data_key = DataKey::from_bytes(rand::random());
        over(store, &data_key, clock, Access::ReadWrite)
    }

    fn raw(dir: &Path) -> Connection {
        Connection::open(dir.join(support::STORE_FILE)).unwrap()
    }

    /// `(kind, record_alias, details)` of every entry, in `seq` order.
    fn log(conn: &Connection) -> Vec<(String, Option<String>, String)> {
        let mut statement = conn
            .prepare("SELECT kind, record_alias, details FROM change_log ORDER BY seq")
            .unwrap();
        statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn stored_alias(conn: &Connection, id: RecordId) -> String {
        conn.query_row(
            "SELECT alias FROM records WHERE id = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn the_features_events_follow_the_foundation_entry_under_the_records_alias() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let saved = records
            .save(
                NOTES,
                CONTENT.to_vec(),
                Provenance::Entered,
                vec![name_added()],
            )
            .unwrap();
        records
            .update(
                saved.id,
                saved.updated_at,
                b"x".to_vec(),
                vec![name_added()],
            )
            .unwrap();
        let conn = raw(dir.path());
        let entries = log(&conn);
        let kinds: Vec<&str> = entries.iter().map(|e| e.0.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "store_created",
                "record_created",
                "name_added",
                "record_updated",
                "name_added"
            ]
        );
        let alias = stored_alias(&conn, saved.id);
        assert!(Alias::from_stored(&alias).is_some(), "{alias}");
        for entry in &entries[1..] {
            assert_eq!(entry.1.as_deref(), Some(alias.as_str()));
        }
        // The foundation's entries carry the address only (D52-A); nothing carries the id.
        let address = r#"{"address":"Alpha.Meep.Personal.Notes.Sample"}"#;
        assert_eq!(entries[1].2, address);
        assert_eq!(entries[3].2, address);
        assert_eq!(entries[2].2, r#"{"changed_parts":"family[1]"}"#);
        let id = saved.id.to_string();
        assert!(entries.iter().all(|e| !e.2.contains(&id)));
    }

    #[test]
    fn a_refused_call_leaves_no_row_and_no_entry() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let saved = records
            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        let before = log(&conn);
        assert_eq!(
            records.save(
                NOTES,
                Vec::new(),
                Provenance::Entered,
                vec![name_added(), unknown_event()]
            ),
            Err(Error::UnknownKind)
        );
        assert_eq!(
            records.update(
                saved.id,
                saved.updated_at,
                Vec::new(),
                vec![unknown_event()]
            ),
            Err(Error::UnknownKind)
        );
        assert_eq!(
            records.update(
                saved.id,
                clock.now() - Duration::seconds(1),
                Vec::new(),
                vec![]
            ),
            Err(Error::Stale)
        );
        assert_eq!(log(&conn), before);
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM records", [], |r| r.get(0))
            .unwrap();
        let keys: i64 = conn
            .query_row("SELECT count(*) FROM record_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!((rows, keys), (1, 1));
    }

    #[test]
    fn a_damaged_row_is_unreadable_and_left_out_of_the_list() {
        // D51-C: a row whose provenance or authority is not what the store writes.
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let good = records
            .save(NOTES, Vec::new(), Provenance::Entered, vec![])
            .unwrap();
        let bad_provenance = records
            .save(NOTES, Vec::new(), Provenance::Entered, vec![])
            .unwrap();
        let bad_authority = records
            .save(NAMES, Vec::new(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        conn.execute(
            "UPDATE records SET provenance = 'invented' WHERE id = ?1",
            params![bad_provenance.id.to_string()],
        )
        .unwrap();
        conn.execute(
            "UPDATE records SET authority = 'full' WHERE id = ?1",
            params![bad_authority.id.to_string()],
        )
        .unwrap();
        assert_eq!(
            records.read(bad_provenance.id),
            Err(Error::Unreadable {
                id: bad_provenance.id
            })
        );
        assert_eq!(
            records.read(bad_authority.id),
            Err(Error::Unreadable {
                id: bad_authority.id
            })
        );
        assert_eq!(
            records.update(
                bad_authority.id,
                bad_authority.updated_at,
                Vec::new(),
                vec![]
            ),
            Err(Error::Unreadable {
                id: bad_authority.id
            })
        );
        assert_eq!(records.list(None), [good]);
        assert_eq!(records.left_out(), 2);
        // A list whose query fails lists nothing and is counted too (D54-A).
        conn.execute_batch("DROP TABLE record_keys; DROP TABLE records;")
            .unwrap();
        assert!(records.list(None).is_empty());
        assert_eq!(records.left_out(), 3);
    }

    #[test]
    fn moved_content_or_a_missing_key_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let a = records
            .save(NOTES, b"first".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let b = records
            .save(NOTES, b"second".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        // Another record's ciphertext, moved into this row (FR-009).
        conn.execute(
            "UPDATE records SET (content_ct, content_nonce) =
                (SELECT content_ct, content_nonce FROM records WHERE id = ?2) WHERE id = ?1",
            params![a.id.to_string(), b.id.to_string()],
        )
        .unwrap();
        assert_eq!(records.read(a.id), Err(Error::Unreadable { id: a.id }));
        conn.execute(
            "DELETE FROM record_keys WHERE record_id = ?1",
            params![b.id.to_string()],
        )
        .unwrap();
        assert_eq!(records.read(b.id), Err(Error::Unreadable { id: b.id }));
    }
}

/// The record store a start hands over keeps the store's lock and opens its records (T062).
#[cfg(feature = "in-memory-key-store")]
#[test]
fn a_started_store_hands_over_its_record_store() {
    use meep_storage::startup::Recovery;
    use support::startup_kit::{Keys, open_store, start};

    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let records = open.into_records(clock()).unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    let saved = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
    // The lock moved with it: a second start is refused while the record store lives.
    assert!(start(dir.path(), &keys, Recovery::NotGiven).is_err());
    drop(records);
    let reopened = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let records = reopened.into_records(clock()).unwrap();
    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
}
