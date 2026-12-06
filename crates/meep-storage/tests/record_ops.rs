//! The record store's operations (spec 002 T057; T062; FR-006, FR-008, FR-014, FR-015, FR-028,
//! FR-058, FOUND-08, FOUND-09, FOUND-13, D47 to D52, D61-A): save, read, list with an address
//! prefix, update with `expected_updated_at`, `NotFound`, `StoreReadOnly`, the feature's events
//! after the foundation's own entry, and nothing changed when anything is refused; and the batch
//! (`apply`): changes land together with the log in the order given, and a refusal anywhere leaves
//! every record and the log unchanged and names its position. Delete is tested in `delete.rs`, and
//! crashes inside a batch in `crash/apply.rs`. Synthetic values only; every key is drawn at random
//! (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock};
use meep_core::detail::{DetailKey, DetailValue, PartRole};
use meep_core::errors::{AddressReason, Error};
use meep_core::ids::RecordId;
use meep_core::ports::{ApplyError, Change, Envelope, Event, EventKind, Provenance, RecordStore};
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

fn batch_save(address: &str, content: &[u8], events: Vec<Event>) -> Change {
    Change::Save {
        address: address.to_string(),
        content: content.to_vec(),
        provenance: Provenance::Entered,
        events,
    }
}

fn batch_update(saved: &Envelope, content: &[u8], events: Vec<Event>) -> Change {
    Change::Update {
        id: saved.id,
        expected_updated_at: saved.updated_at,
        content: content.to_vec(),
        events,
    }
}

/// FOUND-09, FR-058: two updates and one save land together, each reported in order.
#[test]
fn two_updates_and_a_save_land_together() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let a = records
        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let b = records
        .save(NAMES, b"b".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let done = records
        .apply(vec![
            batch_update(&a, b"a2", vec![name_added()]),
            batch_update(&b, b"b2", vec![]),
            batch_save(NOTES, b"c", vec![name_added()]),
        ])
        .unwrap();
    assert_eq!(done.len(), 3);
    assert_eq!((done[0].id, done[1].id), (a.id, b.id));
    assert!(done[0].updated_at > a.updated_at && done[1].updated_at > b.updated_at);
    for (envelope, content) in done.iter().zip([&b"a2"[..], b"b2", b"c"]) {
        let read = records.read(envelope.id).unwrap();
        assert_eq!(
            (&read.envelope, read.content.as_slice()),
            (envelope, content)
        );
    }
    assert_eq!(records.list(None).len(), 3);
}

/// FOUND-09, D61-A: a refusal in any change leaves every record unchanged and names the change's
/// position; the records before it in the batch do not land either.
#[test]
fn a_refusal_anywhere_in_a_batch_changes_nothing_and_names_its_position() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let a = records
        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let stale = Change::Update {
        id: a.id,
        expected_updated_at: a.updated_at - Duration::seconds(1),
        content: Vec::new(),
        events: vec![],
    };
    let refused_detail = Event {
        kind: EventKind::new("name_added"),
        details: vec![DetailValue::Address(Address::parse(NOTES).unwrap())],
    };
    let cases = [
        (
            vec![batch_save(NOTES, b"x", vec![]), stale],
            1,
            Error::Stale,
        ),
        (
            vec![
                batch_update(&a, b"x", vec![]),
                batch_save(NOTES, b"y", vec![unknown_event()]),
            ],
            1,
            Error::UnknownKind,
        ),
        (
            vec![batch_save(NOTES, b"x", vec![refused_detail])],
            0,
            Error::DetailRefused {
                key: DetailKey::Address,
            },
        ),
        (
            vec![
                batch_save(NOTES, b"x", vec![]),
                batch_save(NOTES, b"y", vec![]),
                Change::Delete {
                    id: RecordId::new(),
                    events: vec![],
                },
            ],
            2,
            Error::NotFound,
        ),
        (
            vec![
                batch_update(&a, b"x", vec![]),
                batch_save("Alpha.Meep.Personal.Never.Registered", b"y", vec![]),
            ],
            1,
            Error::AddressInvalid {
                reason: AddressReason::Unregistered,
            },
        ),
    ];
    for (changes, index, error) in cases {
        assert_eq!(
            records.apply(changes),
            Err(ApplyError {
                index: Some(index),
                error
            })
        );
        assert_eq!(records.list(None), std::slice::from_ref(&a));
        assert_eq!(records.read(a.id).unwrap().content, b"a");
    }
}

/// D61-A, NAMES-05: each change sees the ones before it, so changing one record twice in a batch
/// is `Stale` at the second, and a record deleted earlier in the batch is `NotFound` later in it.
#[test]
fn a_change_sees_the_changes_before_it_in_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let a = records
        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    assert_eq!(
        records.apply(vec![
            batch_update(&a, b"first", vec![]),
            batch_update(&a, b"second", vec![]),
        ]),
        Err(ApplyError {
            index: Some(1),
            error: Error::Stale
        })
    );
    let delete = Change::Delete {
        id: a.id,
        events: vec![],
    };
    assert_eq!(
        records.apply(vec![delete.clone(), batch_update(&a, b"x", vec![])]),
        Err(ApplyError {
            index: Some(1),
            error: Error::NotFound
        })
    );
    assert_eq!(
        records.apply(vec![delete.clone(), delete]),
        Err(ApplyError {
            index: Some(1),
            error: Error::NotFound
        })
    );
    assert_eq!(records.read(a.id).unwrap().content, b"a");
}

/// The ports contract: a deleted record is reported by its last envelope, and is gone (D55-A).
#[test]
fn a_batch_reports_a_deleted_record_by_its_last_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let a = records
        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let done = records
        .apply(vec![
            Change::Delete {
                id: a.id,
                events: vec![name_added()],
            },
            batch_save(NOTES, b"b", vec![]),
        ])
        .unwrap();
    assert_eq!(done[0], a);
    assert_eq!(records.read(a.id), Err(Error::NotFound));
    assert_eq!(records.list(None), [done[1].clone()]);
}

/// The ports contract: a batch of one behaves like the matching single call; an empty batch
/// changes nothing; a read-only store refuses any batch as a whole.
#[test]
fn a_batch_of_one_behaves_like_the_single_call() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, data_key) = records_in(dir.path(), &clock);
    let single = records
        .save(NOTES, b"a".to_vec(), Provenance::Imported, vec![])
        .unwrap();
    let batch = records
        .apply(vec![Change::Save {
            address: NOTES.to_string(),
            content: b"a".to_vec(),
            provenance: Provenance::Imported,
            events: vec![],
        }])
        .unwrap()
        .remove(0);
    assert_eq!(
        (
            &batch.address,
            batch.provenance,
            batch.created_at,
            batch.updated_at
        ),
        (
            &single.address,
            single.provenance,
            single.created_at,
            single.updated_at
        )
    );
    let updated = records
        .apply(vec![batch_update(&batch, b"b", vec![])])
        .unwrap()
        .remove(0);
    assert_eq!(records.read(batch.id).unwrap().envelope, updated);
    assert_eq!(
        records.apply(vec![batch_update(&batch, b"c", vec![])]),
        Err(ApplyError {
            index: Some(0),
            error: records
                .update(batch.id, batch.updated_at, b"c".to_vec(), vec![])
                .unwrap_err()
        })
    );
    assert_eq!(records.apply(vec![]), Ok(vec![]));
    // Both were made in the same instant, so the list orders them by id (D49-A).
    let mut expected = vec![single, updated];
    expected.sort_by_key(|e| (e.created_at, e.id));
    assert_eq!(records.list(None), expected);
    drop(records);
    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    let read_only = over(store, &data_key, &clock, Access::ReadOnly);
    assert_eq!(
        read_only.apply(vec![]),
        Err(ApplyError {
            index: None,
            error: Error::StoreReadOnly
        })
    );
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
/// T077's read half (D63-A): the record store reads its log back by `seq`, with the alias and the
/// details each change logged; a deletion logs the date only (R8, FR-011).
#[test]
fn the_record_store_reads_its_log_back_by_seq() {
    let dir = tempfile::tempdir().unwrap();
    let clock = clock();
    let (records, _) = records_in(dir.path(), &clock);
    let saved = records
        .save(
            NOTES,
            CONTENT.to_vec(),
            Provenance::Entered,
            vec![name_added()],
        )
        .unwrap();
    records.delete(saved.id, vec![]).unwrap();
    let log = records.read_log(0..u64::MAX);
    let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "store_created",
            "record_created",
            "name_added",
            "record_deleted"
        ]
    );
    assert_eq!(log.iter().map(|e| e.seq).collect::<Vec<_>>(), [0, 1, 2, 3]);
    let alias = log[1].record_alias.clone().unwrap();
    assert!(
        log[1..]
            .iter()
            .all(|e| e.record_alias.as_ref() == Some(&alias))
    );
    assert_eq!(log[0].record_alias, None);
    assert_eq!(
        log[1].details,
        [DetailValue::Address(Address::parse(NOTES).unwrap())]
    );
    assert_eq!(log[2].details, name_added().details);
    assert!(log[3].details.is_empty());
    assert_eq!(log[3].ts, clock.now().replace_time(time::Time::MIDNIGHT));
    assert_eq!(records.read_log(2..3), log[2..3]);
    assert_eq!(records.left_out(), 0);
}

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

    /// FOUND-08, FOUND-09: per change in the order given, the foundation's entry and then that
    /// change's events, each under its own record's alias; one time for the batch, the date only
    /// for the deletion's entries (R8).
    #[test]
    fn a_batch_logs_each_change_then_its_events_in_the_order_given() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let a = records
            .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let b = records
            .save(NOTES, b"b".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        let (alias_a, alias_b) = (stored_alias(&conn, a.id), stored_alias(&conn, b.id));
        let before = log(&conn).len();
        let done = records
            .apply(vec![
                batch_update(&a, b"a2", vec![name_added()]),
                batch_save(NAMES, b"c", vec![name_added()]),
                Change::Delete {
                    id: b.id,
                    events: vec![name_added()],
                },
            ])
            .unwrap();
        let alias_c = stored_alias(&conn, done[1].id);
        let entries: Vec<(String, Option<String>)> = log(&conn)[before..]
            .iter()
            .map(|e| (e.0.clone(), e.1.clone()))
            .collect();
        let expected: Vec<(String, Option<String>)> = [
            ("record_updated", &alias_a),
            ("name_added", &alias_a),
            ("record_created", &alias_c),
            ("name_added", &alias_c),
            ("record_deleted", &alias_b),
            ("name_added", &alias_b),
        ]
        .iter()
        .map(|(kind, alias)| (kind.to_string(), Some(alias.to_string())))
        .collect();
        assert_eq!(entries, expected);
        let mut statement = conn
            .prepare("SELECT ts FROM change_log ORDER BY seq")
            .unwrap();
        let times: Vec<String> = statement
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let now = support::CREATED_AT;
        let date = "2026-11-29T00:00:00Z";
        assert_eq!(times[before..], [now, now, now, now, date, date]);
    }

    /// FOUND-09, FR-015: a batch refused at its last change leaves no row and no entry of the
    /// changes before it.
    #[test]
    fn a_refused_batch_leaves_no_row_and_no_entry() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let a = records
            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        let before = log(&conn);
        let refused = records.apply(vec![
            batch_save(NOTES, b"x", vec![name_added()]),
            batch_update(&a, b"y", vec![]),
            Change::Delete {
                id: a.id,
                events: vec![unknown_event()],
            },
        ]);
        assert_eq!(
            refused,
            Err(ApplyError {
                index: Some(2),
                error: Error::UnknownKind
            })
        );
        assert_eq!(log(&conn), before);
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(
            (
                count("SELECT count(*) FROM records"),
                count("SELECT count(*) FROM record_keys")
            ),
            (1, 1)
        );
        assert_eq!(records.read(a.id).unwrap().content, CONTENT);
    }

    /// D62: a record whose stored envelope does not read is `Unreadable` in a batch, which must
    /// report a deleted record by its envelope; the single delete still deletes it (D51-C).
    #[test]
    fn a_damaged_record_is_unreadable_in_a_batch_and_still_deletes_alone() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let a = records
            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        conn.execute(
            "UPDATE records SET authority = 'full' WHERE id = ?1",
            params![a.id.to_string()],
        )
        .unwrap();
        let before = log(&conn);
        assert_eq!(
            records.apply(vec![Change::Delete {
                id: a.id,
                events: vec![]
            }]),
            Err(ApplyError {
                index: Some(0),
                error: Error::Unreadable { id: a.id }
            })
        );
        assert_eq!(log(&conn), before);
        assert_eq!(records.delete(a.id, vec![]), Ok(()));
        assert_eq!(records.read(a.id), Err(Error::NotFound));
    }

    #[test]
    fn an_envelope_that_is_not_text_is_unreadable_and_still_deletes_alone() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let a = records
            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let b = records
            .save(NOTES, b"second".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        conn.execute(
            "UPDATE records SET address = CAST(x'80' AS TEXT) WHERE id = ?1",
            params![a.id.to_string()],
        )
        .unwrap();
        let before = log(&conn);
        assert_eq!(records.read(a.id), Err(Error::Unreadable { id: a.id }));
        assert_eq!(records.list(None), std::slice::from_ref(&b));
        assert_eq!(records.left_out(), 1);
        assert_eq!(
            records.apply(vec![Change::Delete {
                id: a.id,
                events: vec![]
            }]),
            Err(ApplyError {
                index: Some(0),
                error: Error::Unreadable { id: a.id }
            })
        );
        assert_eq!(log(&conn), before);
        assert_eq!(records.delete(a.id, vec![]), Ok(()));
        assert_eq!(records.read(a.id), Err(Error::NotFound));
        assert_eq!(records.list(None), [b]);
    }

    /// PL-64, D51-C, D54-A: a log entry the store did not write is left out of a log read and
    /// counted; the other entries still read.
    #[test]
    fn a_log_entry_that_does_not_read_is_left_out_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        records
            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        conn.execute_batch(
            "DROP TRIGGER change_log_no_update;
             UPDATE change_log SET ts = 'not a time' WHERE seq = 1;",
        )
        .unwrap();
        let log = records.read_log(0..u64::MAX);
        assert_eq!(log.iter().map(|e| e.seq).collect::<Vec<_>>(), [0]);
        assert_eq!(records.left_out(), 1);
    }

    // D66-A, FR-015 (Codex P1 on #104): once the log's last entry is cut outside Meep, every
    // write is refused with the cut named, nothing lands, and verify still names it.
    #[test]
    fn every_write_is_refused_after_the_logs_last_entry_was_cut() {
        use meep_core::ports::KeyCustody;
        let dir = tempfile::tempdir().unwrap();
        let clock = clock();
        let records = plaintext_records(dir.path(), &clock);
        let a = records
            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        records
            .save(NOTES, b"second".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = raw(dir.path());
        conn.execute_batch(
            "DROP TRIGGER change_log_no_delete;
             DELETE FROM change_log WHERE seq = (SELECT max(seq) FROM change_log);",
        )
        .unwrap();
        let before = log(&conn);
        let listed = records.list(None);
        let cut = Error::ChainBroken { first_seq: 2 };
        assert_eq!(
            records.save(NOTES, b"third".to_vec(), Provenance::Entered, vec![]),
            Err(cut.clone())
        );
        assert_eq!(
            records.update(a.id, a.updated_at, b"changed".to_vec(), vec![]),
            Err(cut.clone())
        );
        assert_eq!(records.delete(a.id, vec![]), Err(cut.clone()));
        assert_eq!(
            records.apply(vec![Change::Delete {
                id: a.id,
                events: vec![]
            }]),
            Err(ApplyError {
                index: None,
                error: cut.clone()
            })
        );
        assert_eq!(records.destroy_record_key(a.id), Err(cut.clone()));
        let key_rows: i64 = conn
            .query_row(
                "SELECT count(*) FROM record_keys WHERE record_id = ?1",
                params![a.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(key_rows, 1);
        assert_eq!(log(&conn), before);
        assert_eq!(records.list(None), listed);
        assert_eq!(records.read(a.id).unwrap().content, CONTENT);
        assert_eq!(records.verify(), Err(cut));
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
