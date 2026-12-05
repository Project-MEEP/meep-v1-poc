# Meep-Directive-ORC_2026-12-04_1924-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-record-store` from `origin/main`. Wave 4d1b of spec 002: the record store's single operations (T062 save, update, read, list), T057's single-operation tests, T055's saved-record part, and the store parts of T056, T128 and T129. |
| Expected base | `origin/main` with wave 4d1a merged (directive `Meep-Directive-ORC_2026-12-04_1923-CT`; it was dry-run on `9e982e2`), or a later `main` that contains it. Check F1 to F7 first; stop if any is false. |
| Supersedes | The record-store part of the 4d draft `Meep-Directive-ORC_2026-12-04_1756-CT`, everything but the registry (which is `Meep-Directive-ORC_2026-12-04_1923-CT`). |
| Not in this directive | `apply` (wave 4d2) and `delete` (wave 4e, Phase 5 T064 to T069): until those land, both are refused with `StoreFailed { cause: None }`, pinned by a test (D48-A). T058's crash tests are 4d2. |
| Standard | STD-02 |

**Owner confirmation (all 2026-12-04 unless dated):**
- **D43-A (2026-12-03):** an alias is unique against live records and against every alias the history log has named.
- **D47-A:** event and address checks use `meep_core::change_log::Registry` (wave 4d1a).
- **D48-A + B:** `delete` and `Change::Delete` are refused with `StoreFailed { cause: None }` and a pinning test, until wave 4e replaces them; that pin stays until 4e. A delete that does not destroy the key would break FR-010.
- **D49-A:** `list` orders by `created_at`, then `id`.
- **D50-A:** an update's `updated_at` is the later of now and the previous `updated_at` plus 1 ns.
- **D51-C:** a stored row whose provenance, authority, address, id or times are not what the store writes is `Unreadable { id }` on read and left out of `list`.
- **D54-A:** one content-free counter, `Records::left_out`, counts each row `list` left out and each list whose query failed. The Diagnostic log reports it once it exists (T133). No diagnostic code is added.
- **D53-A:** the tables are made with the store; `FORMAT_VERSION` stays 1; development stores made earlier are deleted, not migrated.
- **4d split:** 4d1a, then this, then 4e, then 4d2; this wave's size (mostly tests) is accepted.

**Settled by the orchestrator (technical, reversible):**
- `Records` holds the `Store` behind a `Mutex`, because a transaction needs the connection mutably and the ports take `&self`. `Store` gains `pub(crate) fn conn_mut`.
- `OpenStore` keeps the record-wrapping subkey from the data key at open and hands over a `Records` with `into_records`, which keeps the one-running-copy lock (FR-024).
- An update keeps the record's key and seals the new content with a fresh nonce, so purpose values stay stable for a record (FR-012, T066). This answers 0845-CT's open point.
- `sql::query_rows` runs a multi-row query with `prepare` and `query`, not `query_map`, because check-sec05 check 5(e) allows a method-form call in the wrapper only on its `sql` parameter.
- The tables are `STRICT`, with no `CHECK` on provenance or authority, so a damaged row is reported on read (D51-C) rather than impossible to test.
- An alias is drawn at most 16 times; reaching the cap fails the save, never reuses an alias.
- `proptest` 1.12.0 is added as a meep-storage dev-dependency, the version meep-core already uses, for T055. `Cargo.lock` gains one line.

**How to apply the steps.** Each step either creates a file with its EXACT text, or replaces its FIND text with its REPLACE text. Both are copied byte for byte, including blank lines and trailing spaces; the fences (four backticks) are not part of the text. Every FIND occurs exactly once in the file at the moment its step runs, in step order. If one does not, stop and report the step number; don't adjust it.

## Standing rules

- Copy EXACT, FIND and REPLACE text byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: test keys are drawn at random. Never pass a literal byte array to a key parameter, in tests or code. The EXACT tests use `DataKey::from_bytes(rand::random())`.
- Nothing in `records.rs` logs. The change log carries the record's alias, never its id or content (FR-048).

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 4d1a: `docs/directives/Meep-Directive-ORC_2026-12-04_1923-CT.md` exists and `crates/meep-core/src/change_log.rs` has the line `pub struct Registry {`.
- F2. `crates/meep-storage/src/records.rs` exists and has no line `pub struct Records {`.
- F3. None of `crates/meep-storage/tests/record_ops.rs`, `crates/meep-storage/tests/envelope.rs` or `crates/meep-storage/tests/record_alias.rs` exists.
- F4. `crates/meep-storage/src/startup.rs` has the line `    _lock: StoreLock,` once.
- F5. `crates/meep-storage/Cargo.toml` has no `[dev-dependencies]` section.
- F6. `docs/standards/DEV-SETUP.md` exists and has a line starting `- **Checks before a pull request:**`.
- F7. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T055 [P] [US2]`, `- [ ] T056 [P] [US2]`, `- [ ] T057 [P] [US2]`, `- [ ] T062 [US2]`, `- [ ] T128 [P]`, `- [ ] T129 Implement`, `- [ ] T133 Implement`.

---

## S0. Record

- **S0.1** Create branch `feat/002-record-store` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_1924-CT.md`.

## S1. Tests first (T057 single operations, T055 saved part, T056 and T128 store parts)

- **S1.1** Create `crates/meep-storage/tests/record_ops.rs` with exactly the EXACT text.

EXACT:
````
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
````

- **S1.2** Create `crates/meep-storage/tests/envelope.rs` with exactly the EXACT text.

EXACT:
````
//! Every saved record carries the whole envelope (spec 002 T055, the saved-record part; FR-006,
//! FR-007, R9). data-model.md records.id, records.address, records.provenance, records.authority,
//! records.created_at, records.updated_at: whatever is saved, every record the store lists and
//! reads back has an id, the store's one account ID, its address as written, its provenance,
//! `authority` equal to `none` and both timestamps. The envelope's own rules are
//! `crates/meep-core/tests/envelope.rs`. Synthetic values only; keys are random (PL-57).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock};
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use proptest::prelude::*;
use std::sync::Arc;

/// The synthetic fixture addresses (tests/fixtures/records.json), in the case they are written.
const ADDRESSES: [&str; 2] = [
    "Alpha.Meep.Personal.Identity.Names",
    "Alpha.Meep.Personal.Notes.Sample",
];

proptest! {
    // Each case makes a store; a few cases cover the shapes without slowing the suite.
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn every_saved_record_carries_the_whole_envelope(
        saves in prop::collection::vec(
            (0..ADDRESSES.len(), 0..Provenance::ALL.len(), prop::collection::vec(any::<u8>(), 0..64)),
            1..8,
        )
    ) {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(support::clock());
        let data_key = DataKey::from_bytes(rand::random());
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
        let account_id = store.header().unwrap().account_id;
        let records = Records::new(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock.clone() as Arc<dyn Clock>,
            Access::ReadWrite,
        )
        .unwrap();
        for address in ADDRESSES {
            records.register_address(Address::parse(address).unwrap()).unwrap();
        }
        let mut saved = Vec::new();
        for (address, provenance, content) in &saves {
            let provenance = Provenance::ALL[*provenance];
            let envelope = records
                .save(ADDRESSES[*address], content.clone(), provenance, vec![])
                .unwrap();
            saved.push((envelope, ADDRESSES[*address], provenance, content.clone()));
        }
        let listed = records.list(None);
        prop_assert_eq!(listed.len(), saves.len());
        for (envelope, address, provenance, content) in saved {
            let read = records.read(envelope.id).unwrap();
            prop_assert_eq!(&read.envelope, &envelope);
            prop_assert_eq!(read.content, content);
            prop_assert!(listed.contains(&envelope));
            prop_assert_eq!(envelope.account_id, account_id);
            prop_assert_eq!(envelope.address.as_str(), address);
            prop_assert_eq!(envelope.provenance, provenance);
            prop_assert_eq!(envelope.authority(), "none");
            prop_assert_eq!(envelope.created_at, FixedClock::now(&clock));
            prop_assert_eq!(envelope.updated_at, envelope.created_at);
        }
    }
}
````

- **S1.3** Create `crates/meep-storage/tests/record_alias.rs` with exactly the EXACT text.

EXACT:
````
//! The record alias in the store (spec 002 T128, the parts that need the record store; FR-048,
//! LOG-01 item 5, R8, D41 to D43). data-model.md records.alias: kept in `records.alias`, in the
//! alias shape, random even for identical content, unique among records, and never one a log
//! entry has named, so a deleted record's alias is never given to another (D43-A). That it
//! resolves to nothing after delete is Phase 5 (T064, T069). Synthetic values only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::alias::Alias;
use meep_core::clock::parse_rfc3339;
use meep_core::ports::{Actor, EventKind, Outcome};
use meep_storage::log_store::{self, NewEntry};
use meep_storage::records;
use rusqlite::Connection;

/// An empty change log and `records` table on an in-memory database.
fn tables() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    let tx = conn.transaction().unwrap();
    log_store::create(&tx).unwrap();
    records::create(&tx).unwrap();
    tx.commit().unwrap();
    conn
}

fn named_in_log(conn: &mut Connection, alias: &Alias) {
    let tx = conn.transaction().unwrap();
    log_store::append(
        &tx,
        NewEntry {
            ts: parse_rfc3339(support::CREATED_AT).unwrap(),
            record_alias: Some(alias.as_str().to_string()),
            actor: Actor::Owner,
            outcome: Outcome::Ok,
            kind: EventKind::new("record_deleted"),
            details: Vec::new(),
        },
    )
    .unwrap();
    tx.commit().unwrap();
}

#[test]
fn an_alias_named_by_the_log_or_held_by_a_record_is_taken() {
    let mut conn = tables();
    let logged = Alias::new();
    let held = Alias::new();
    let free = Alias::new();
    assert!(!records::alias_taken(&conn, &logged).unwrap());
    named_in_log(&mut conn, &logged);
    conn.execute(
        "INSERT INTO records (id, alias, address, provenance, authority, created_at, updated_at,
            content_ct, content_nonce) VALUES ('synthetic-id', ?1, 'Alpha.Meep.Personal.Notes.Sample',
            'entered', 'none', ?2, ?2, x'00', x'00')",
        (held.as_str(), support::CREATED_AT),
    )
    .unwrap();
    assert!(records::alias_taken(&conn, &logged).unwrap());
    assert!(records::alias_taken(&conn, &held).unwrap());
    assert_eq!(
        records::alias_taken(&conn, &free).unwrap(),
        free == logged || free == held
    );
}

#[test]
fn records_alias_is_unique() {
    let conn = tables();
    let alias = Alias::new();
    let insert = "INSERT INTO records (id, alias, address, provenance, authority, created_at,
        updated_at, content_ct, content_nonce) VALUES (?1, ?2, 'Alpha.Meep.Personal.Notes.Sample',
        'entered', 'none', ?3, ?3, x'00', x'00')";
    conn.execute(insert, ("synthetic-1", alias.as_str(), support::CREATED_AT))
        .unwrap();
    assert!(
        conn.execute(insert, ("synthetic-2", alias.as_str(), support::CREATED_AT))
            .is_err()
    );
}

/// Saved records, read through a second connection to the plaintext test store.
#[cfg(feature = "plaintext-test-store")]
mod saved {
    use meep_core::address::Address;
    use meep_core::alias::Alias;
    use meep_core::ports::{Provenance, RecordStore};
    use meep_storage::keys::DataKey;
    use meep_storage::records::{Access, Records};
    use meep_storage::store::Store;
    use rusqlite::Connection;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

    #[test]
    fn every_saved_record_gets_its_own_alias_in_the_alias_shape() {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(super::support::clock());
        let store = Store::create_plaintext(dir.path(), clock.as_ref()).unwrap();
        let data_key = DataKey::from_bytes(rand::random());
        let records = Records::new(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock,
            Access::ReadWrite,
        )
        .unwrap();
        records
            .register_address(Address::parse(NOTES).unwrap())
            .unwrap();
        // Identical content every time: the alias is never derived from it.
        let ids: Vec<String> = (0..20)
            .map(|_| {
                records
                    .save(NOTES, b"same".to_vec(), Provenance::Entered, vec![])
                    .unwrap()
                    .id
                    .to_string()
            })
            .collect();
        let conn = Connection::open(dir.path().join(super::support::STORE_FILE)).unwrap();
        let mut aliases = BTreeSet::new();
        for id in &ids {
            let alias: String = conn
                .query_row("SELECT alias FROM records WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .unwrap();
            assert!(Alias::from_stored(&alias).is_some(), "{alias}");
            assert!(!alias.contains(id.as_str()));
            aliases.insert(alias);
        }
        assert_eq!(aliases.len(), ids.len());
    }
}
````

- **S1.4** Commit S0.1 and S1.1 to S1.3 as one commit with the subject `Records: record store tests first (002:T057 single ops, T055, T056, T128 store parts; D49, D50, D51, D54)`. No trailers.
- **S1.5** First side: `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test record_ops --test envelope --test record_alias` does not compile. Its errors include these three lines; report them.

  ```
  error[E0432]: unresolved imports `meep_storage::records::Access`, `meep_storage::records::Records`
  error[E0425]: cannot find function `alias_taken` in module `records`
  error[E0433]: cannot find module or crate `proptest` in this scope
  ```

## S2. The record store (T062 single operations; FR-006, FR-009, FR-015, FOUND-08, D43, D47 to D54)

- **S2.1** In `crates/meep-storage/Cargo.toml`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

[features]
````

REPLACE:
````

[dev-dependencies]
# The saved-envelope property test (T055), as in meep-core.
proptest = "1.12.0"

[features]
````

- **S2.2** In `crates/meep-storage/src/sql.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    conn.query_row(sql, params, f)
}
````

REPLACE:
````
    conn.query_row(sql, params, f)
}

/// Run a query with bound parameters and map every row with `f`, in the order the query gives.
pub fn query_rows<T, P, F>(
    conn: &Connection,
    sql: &'static str,
    params: P,
    mut f: F,
) -> rusqlite::Result<Vec<T>>
where
    P: Params,
    F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
{
    let mut statement = conn.prepare(sql)?;
    let mut rows = statement.query(params)?;
    let mut mapped = Vec::new();
    while let Some(row) = rows.next()? {
        mapped.push(f(row)?);
    }
    Ok(mapped)
}
````

- **S2.3** In `crates/meep-storage/src/log_store.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

fn store_failed(e: &rusqlite::Error) -> Error {
    let cause = match e {
````

REPLACE:
````

pub(crate) fn store_failed(e: &rusqlite::Error) -> Error {
    let cause = match e {
````

- **S2.4** In `crates/meep-storage/src/store.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
use crate::log_store;
use crate::sql;
````

REPLACE:
````
use crate::log_store;
use crate::records;
use crate::sql;
````

- **S2.5** In `crates/meep-storage/src/store.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        Store::open_with(dir, None)
    }
````

REPLACE:
````
        Store::open_with(dir, None)
    }

    /// The connection, for the record store's transactions (T062).
    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
````

- **S2.6** In `crates/meep-storage/src/store.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

/// Create the header table and its one row, and the change log with its genesis entry, in one
/// transaction (data-model.md store_header and change_log; PLAN-17, T034).
fn write_header(conn: &mut Connection, clock: &dyn Clock) -> Result<(), Error> {
````

REPLACE:
````

/// Create the header table and its one row, the change log with its genesis entry, and the empty
/// `records` and `record_keys` tables, in one transaction (data-model.md store_header, change_log,
/// records and record_keys; PLAN-17, T034, T062).
fn write_header(conn: &mut Connection, clock: &dyn Clock) -> Result<(), Error> {
````

- **S2.7** In `crates/meep-storage/src/store.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    log_store::create(&tx).map_err(during_create)?;
    log_store::append(&tx, log_store::genesis(now, FORMAT_VERSION)).map_err(during_create)?;
````

REPLACE:
````
    log_store::create(&tx).map_err(during_create)?;
    records::create(&tx).map_err(during_create)?;
    log_store::append(&tx, log_store::genesis(now, FORMAT_VERSION)).map_err(during_create)?;
````

- **S2.8** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//! Per-record keys and record content encryption (spec 002 T061, and T062's sealing; FR-009,
//! PLAN-15). data-model.md `record_keys` and `records.content_ct`, `records.content_nonce`.
//!
````

REPLACE:
````
//! Per-record keys, record content encryption and the record store (spec 002 T061 and T062;
//! FR-006, FR-009, FR-015, PLAN-15). data-model.md `records` and `record_keys`.
//!
````

- **S2.9** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//! another address (D44, D45). Each seal draws a fresh random 24-byte nonce. Anything that does
//! not open is `Unreadable { id }`. The record store (T062) keeps what this returns in its rows;
//! nothing here touches the database, and nothing here logs.

use crate::keys::Subkey;
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use meep_core::address::Address;
use meep_core::errors::{Cause, Error};
use meep_core::ids::RecordId;
use std::fmt;
use subtle::ConstantTimeEq;
use zeroize::{ZeroizeOnDrop, Zeroizing};
````

REPLACE:
````
//! another address (D44, D45). Each seal draws a fresh random 24-byte nonce. Anything that does
//! not open is `Unreadable { id }`.
//!
//! `Records` is the record store (T062): save, update, read and list, each write one transaction
//! holding the record row, its `record_keys` row and its log entries (FR-015, PLAN-18). An update
//! keeps the record's key, so purpose values stay stable for the record (FR-012, T066), and seals
//! the new content with a fresh nonce. Delete and the batch (`apply`) come later (D48-A, wave 4d2).
//! Nothing here logs; the change log carries the record's alias, never its id or content (FR-048).

use crate::keys::Subkey;
use crate::lock::StoreLock;
use crate::log_store::{self, NewEntry, store_failed};
use crate::sql;
use crate::store::Store;
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use meep_core::address::Address;
use meep_core::alias::Alias;
use meep_core::change_log::Registry;
use meep_core::clock::{Clock, parse_rfc3339, to_rfc3339};
use meep_core::detail::{DetailKey, DetailValue};
use meep_core::envelope::AUTHORITY;
use meep_core::errors::{Cause, Error};
use meep_core::ids::{AccountId, RecordId};
use meep_core::ports::{
    Actor, ApplyError, Change, Envelope, Event, EventKind, Outcome, Provenance, Record, RecordStore,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use subtle::ConstantTimeEq;
use time::{Duration, OffsetDateTime, UtcOffset};
use zeroize::{ZeroizeOnDrop, Zeroizing};
````

- **S2.10** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    Error::Unreadable { id: *id }
}
````

REPLACE:
````
    Error::Unreadable { id: *id }
}

/// The `records` and `record_keys` tables (data-model.md). Provenance and authority are checked
/// when a row is read, not by the table, so a damaged row is reported, not hidden (D51-C).
const CREATE_RECORDS: &str = "CREATE TABLE records (
    id TEXT PRIMARY KEY,
    alias TEXT NOT NULL UNIQUE,
    address TEXT NOT NULL,
    provenance TEXT NOT NULL,
    authority TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    content_ct BLOB NOT NULL,
    content_nonce BLOB NOT NULL
) STRICT;
CREATE TABLE record_keys (
    record_id TEXT PRIMARY KEY REFERENCES records (id),
    wrapped_key BLOB NOT NULL,
    wrap_nonce BLOB NOT NULL
) STRICT;";

const INSERT_RECORD: &str = "INSERT INTO records
    (id, alias, address, provenance, authority, created_at, updated_at, content_ct, content_nonce)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";

const INSERT_KEY: &str =
    "INSERT INTO record_keys (record_id, wrapped_key, wrap_nonce) VALUES (?1, ?2, ?3)";

/// An alias is taken while a live record has it or any log entry ever named it (D43-A).
const ALIAS_TAKEN: &str = "SELECT EXISTS (SELECT 1 FROM records WHERE alias = ?1)
    OR EXISTS (SELECT 1 FROM change_log WHERE record_alias = ?1)";

const SELECT_RECORD: &str = "SELECT r.alias, r.address, r.provenance, r.authority, r.created_at,
    r.updated_at, r.content_ct, r.content_nonce, k.wrapped_key, k.wrap_nonce
    FROM records r LEFT JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1";

const SELECT_ENVELOPES: &str =
    "SELECT id, address, provenance, authority, created_at, updated_at FROM records";

const UPDATE_CONTENT: &str =
    "UPDATE records SET content_ct = ?2, content_nonce = ?3, updated_at = ?4 WHERE id = ?1";

/// How many aliases are drawn before a save gives up (D43-A). With 25^8 aliases a second draw is
/// already rare; reaching the cap means something is wrong, and the save fails rather than reuse.
const ALIAS_DRAWS: usize = 16;

/// Create the `records` and `record_keys` tables inside `tx`, with the store (D53-A).
pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
    sql::execute_batch(tx, CREATE_RECORDS).map_err(|e| store_failed(&e))
}

/// Whether the store takes writes. A read-only store refuses every write with `StoreReadOnly`
/// (FR-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadWrite,
    ReadOnly,
}

/// The record store (T062): `RecordStore` over the open store, with the record-wrapping subkey,
/// the store's one account ID (FR-007) and the kind and address registry (D47-A). The connection
/// is behind a mutex because a transaction needs it mutably and the ports take `&self`.
pub struct Records {
    store: Mutex<Store>,
    wrap_subkey: Subkey,
    account_id: AccountId,
    clock: Arc<dyn Clock>,
    registry: Mutex<Registry>,
    access: Access,
    left_out: AtomicU64,
    _lock: Option<StoreLock>,
}

impl Records {
    /// The record store over `store`, whose records are wrapped under `wrap_subkey`.
    pub fn new(
        store: Store,
        wrap_subkey: Subkey,
        clock: Arc<dyn Clock>,
        access: Access,
    ) -> Result<Records, Error> {
        Records::with_lock(store, wrap_subkey, clock, access, None)
    }

    /// As `new`, keeping the one-running-copy lock for as long as the record store lives (FR-024).
    pub(crate) fn with_lock(
        store: Store,
        wrap_subkey: Subkey,
        clock: Arc<dyn Clock>,
        access: Access,
        lock: Option<StoreLock>,
    ) -> Result<Records, Error> {
        let account_id = store.header()?.account_id;
        Ok(Records {
            store: Mutex::new(store),
            wrap_subkey,
            account_id,
            clock,
            registry: Mutex::new(Registry::new()),
            access,
            left_out: AtomicU64::new(0),
            _lock: lock,
        })
    }

    /// Declare an address a feature owns (FOUND-13).
    pub fn register_address(&self, address: Address) -> Result<(), Error> {
        self.registry()?.register_address(&address)
    }

    /// Declare an event kind and the only detail keys it may carry (FR-014).
    pub fn register_kind(&self, kind: EventKind, allowed: &[DetailKey]) -> Result<(), Error> {
        self.registry()?.register_kind(&kind, allowed)
    }

    /// How many times `list` has left something out since this record store was made: one for
    /// each stored row it could not read as an envelope, and one for each list whose query failed
    /// (D51-C, D54-A). A count only, with nothing about the rows. The Diagnostic log reports it
    /// once it exists (T133).
    pub fn left_out(&self) -> u64 {
        self.left_out.load(Ordering::Relaxed)
    }

    fn count_left_out(&self) {
        self.left_out.fetch_add(1, Ordering::Relaxed);
    }

    fn registry(&self) -> Result<MutexGuard<'_, Registry>, Error> {
        self.registry.lock().map_err(|_| poisoned())
    }

    fn store(&self) -> Result<MutexGuard<'_, Store>, Error> {
        self.store.lock().map_err(|_| poisoned())
    }

    fn writable(&self) -> Result<(), Error> {
        match self.access {
            Access::ReadWrite => Ok(()),
            Access::ReadOnly => Err(Error::StoreReadOnly),
        }
    }

    fn now(&self) -> OffsetDateTime {
        self.clock.now().to_offset(UtcOffset::UTC)
    }

    /// The envelope of a row, or `None` when any field is not what the store writes (D51-C).
    fn envelope(&self, id: RecordId, row: &EnvelopeRow) -> Option<Envelope> {
        if row.authority != AUTHORITY {
            return None;
        }
        Some(Envelope {
            id,
            account_id: self.account_id,
            address: Address::parse(&row.address).ok()?,
            provenance: Provenance::from_stored(&row.provenance)?,
            created_at: parse_rfc3339(&row.created_at).ok()?,
            updated_at: parse_rfc3339(&row.updated_at).ok()?,
        })
    }

    /// Record `id`'s row as stored: `NotFound` when there is none, `Unreadable { id }` when it is
    /// not what the store writes.
    fn stored(&self, conn: &Connection, id: RecordId) -> Result<Stored, Error> {
        let row = sql::query_row(conn, SELECT_RECORD, [id.to_string()], |r| {
            Ok(StoredRow {
                alias: r.get(0)?,
                envelope: EnvelopeRow {
                    address: r.get(1)?,
                    provenance: r.get(2)?,
                    authority: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                },
                content_ct: r.get(6)?,
                content_nonce: r.get(7)?,
                wrapped_key: r.get(8)?,
                wrap_nonce: r.get(9)?,
            })
        })
        .optional()
        .map_err(|e| store_failed(&e))?
        .ok_or(Error::NotFound)?;
        let unreadable = || Error::Unreadable { id };
        let envelope = self.envelope(id, &row.envelope).ok_or_else(unreadable)?;
        let alias = Alias::from_stored(&row.alias).ok_or_else(unreadable)?;
        let wrapped = WrappedRecordKey {
            wrapped_key: fixed(row.wrapped_key).ok_or_else(unreadable)?,
            wrap_nonce: fixed(row.wrap_nonce).ok_or_else(unreadable)?,
        };
        let sealed = SealedContent {
            content_ct: row.content_ct,
            content_nonce: fixed(Some(row.content_nonce)).ok_or_else(unreadable)?,
        };
        Ok(Stored {
            alias,
            envelope,
            wrapped,
            sealed,
        })
    }
}

impl RecordStore for Records {
    fn save(
        &self,
        address: &str,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.writable()?;
        let address = Address::parse(address)?;
        {
            let registry = self.registry()?;
            registry.check_address(&address)?;
            registry.check_events(&events)?;
        }
        let now = self.now();
        let id = RecordId::new();
        let key = RecordKey::generate();
        let wrapped = wrap_key(&self.wrap_subkey, &id, &key)?;
        let sealed = seal_content(&key, &id, &address, &content)?;
        let stamp = stamp(now)?;
        let mut store = self.store()?;
        let tx = store
            .conn_mut()
            .transaction()
            .map_err(|e| store_failed(&e))?;
        let alias = fresh_alias(&tx)?;
        sql::execute(
            &tx,
            INSERT_RECORD,
            params![
                id.to_string(),
                alias.as_str(),
                address.as_str(),
                provenance.as_str(),
                AUTHORITY,
                stamp,
                stamp,
                sealed.content_ct,
                sealed.content_nonce.as_slice(),
            ],
        )
        .map_err(|e| store_failed(&e))?;
        sql::execute(
            &tx,
            INSERT_KEY,
            params![
                id.to_string(),
                wrapped.wrapped_key.as_slice(),
                wrapped.wrap_nonce.as_slice(),
            ],
        )
        .map_err(|e| store_failed(&e))?;
        let created = vec![DetailValue::Address(address.clone())];
        append_entries(&tx, now, &alias, "record_created", created, events)?;
        tx.commit().map_err(|e| store_failed(&e))?;
        Ok(Envelope {
            id,
            account_id: self.account_id,
            address,
            provenance,
            created_at: now,
            updated_at: now,
        })
    }

    fn update(
        &self,
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.writable()?;
        let mut store = self.store()?;
        let tx = store
            .conn_mut()
            .transaction()
            .map_err(|e| store_failed(&e))?;
        let stored = self.stored(&tx, id)?;
        if stored.envelope.updated_at != expected_updated_at {
            return Err(Error::Stale);
        }
        self.registry()?.check_events(&events)?;
        let key = unwrap_key(&self.wrap_subkey, &id, &stored.wrapped)?;
        let now = self.now();
        // Strictly later than before, so a clock that went back never puts it before
        // `created_at`, and two updates in one instant still conflict (D50-A).
        let updated_at = now.max(stored.envelope.updated_at + Duration::nanoseconds(1));
        let address = stored.envelope.address.clone();
        let sealed = seal_content(&key, &id, &address, &content)?;
        sql::execute(
            &tx,
            UPDATE_CONTENT,
            params![
                id.to_string(),
                sealed.content_ct,
                sealed.content_nonce.as_slice(),
                stamp(updated_at)?,
            ],
        )
        .map_err(|e| store_failed(&e))?;
        // The foundation's entry carries the address only (D52-A).
        let updated = vec![DetailValue::Address(address)];
        append_entries(&tx, now, &stored.alias, "record_updated", updated, events)?;
        tx.commit().map_err(|e| store_failed(&e))?;
        Ok(Envelope {
            updated_at,
            ..stored.envelope
        })
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        let mut store = self.store()?;
        let stored = self.stored(store.conn_mut(), id)?;
        let key = unwrap_key(&self.wrap_subkey, &id, &stored.wrapped)?;
        let content = open_content(&key, &id, &stored.envelope.address, &stored.sealed)?;
        Ok(Record {
            envelope: stored.envelope,
            content,
        })
    }

    /// Envelopes ordered by `created_at`, then `id` (D49-A). A row that cannot be read as an
    /// envelope is left out, and a store that cannot be queried lists nothing; each is counted
    /// (`left_out`, D51-C, D54-A).
    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        let Ok(mut store) = self.store() else {
            self.count_left_out();
            return Vec::new();
        };
        let rows = sql::query_rows(store.conn_mut(), SELECT_ENVELOPES, [], |r| {
            Ok((
                r.get::<_, String>(0)?,
                EnvelopeRow {
                    address: r.get(1)?,
                    provenance: r.get(2)?,
                    authority: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                },
            ))
        });
        let Ok(rows) = rows else {
            self.count_left_out();
            return Vec::new();
        };
        let mut envelopes = Vec::with_capacity(rows.len());
        for (id, row) in &rows {
            match id.parse().ok().and_then(|id| self.envelope(id, row)) {
                Some(envelope) => envelopes.push(envelope),
                None => self.count_left_out(),
            }
        }
        envelopes.retain(|e| address_prefix.is_none_or(|p| e.address.has_prefix(p)));
        envelopes.sort_by_key(|e| (e.created_at, e.id));
        envelopes
    }

    /// Not yet: delete with crypto-shredding is Phase 5 (T069). Until then it is refused, so no
    /// record is ever removed without its key being destroyed (D48-A, FR-010).
    fn delete(&self, _id: RecordId, _events: Vec<Event>) -> Result<(), Error> {
        self.writable()?;
        Err(Error::StoreFailed { cause: Cause::None })
    }

    /// Not yet: the batch is wave 4d2 (T062, FOUND-09). Until then it is refused as a whole.
    fn apply(&self, _changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        let error = match self.writable() {
            Ok(()) => Error::StoreFailed { cause: Cause::None },
            Err(e) => e,
        };
        Err(ApplyError { index: None, error })
    }
}

/// A record's envelope columns as stored.
struct EnvelopeRow {
    address: String,
    provenance: String,
    authority: String,
    created_at: String,
    updated_at: String,
}

/// A record's row and its key row as stored; the key columns are `None` when the key row is
/// missing.
struct StoredRow {
    alias: String,
    envelope: EnvelopeRow,
    content_ct: Vec<u8>,
    content_nonce: Vec<u8>,
    wrapped_key: Option<Vec<u8>>,
    wrap_nonce: Option<Vec<u8>>,
}

/// A record's row and key, read and checked.
struct Stored {
    alias: Alias,
    envelope: Envelope,
    wrapped: WrappedRecordKey,
    sealed: SealedContent,
}

/// The foundation's entry for the change, then the feature's events in the order given, all with
/// the record's alias (FOUND-08, FR-048).
fn append_entries(
    tx: &Transaction<'_>,
    now: OffsetDateTime,
    alias: &Alias,
    kind: &'static str,
    details: Vec<DetailValue>,
    events: Vec<Event>,
) -> Result<(), Error> {
    let entry = |kind: EventKind, details: Vec<DetailValue>| NewEntry {
        ts: now,
        record_alias: Some(alias.as_str().to_string()),
        actor: Actor::Owner,
        outcome: Outcome::Ok,
        kind,
        details,
    };
    log_store::append(tx, entry(EventKind::new(kind), details))?;
    for event in events {
        log_store::append(tx, entry(event.kind, event.details))?;
    }
    Ok(())
}

/// Whether `alias` is taken: a live record has it, or a log entry ever named it (D43-A).
pub fn alias_taken(conn: &Connection, alias: &Alias) -> Result<bool, Error> {
    sql::query_row(conn, ALIAS_TAKEN, [alias.as_str()], |r| r.get(0)).map_err(|e| store_failed(&e))
}

/// A new alias that is not taken (D43-A).
fn fresh_alias(conn: &Connection) -> Result<Alias, Error> {
    for _ in 0..ALIAS_DRAWS {
        let alias = Alias::new();
        if !alias_taken(conn, &alias)? {
            return Ok(alias);
        }
    }
    Err(Error::StoreFailed { cause: Cause::None })
}

/// The stored text of a time.
fn stamp(t: OffsetDateTime) -> Result<String, Error> {
    to_rfc3339(t).map_err(|_| Error::StoreFailed { cause: Cause::None })
}

/// Exactly `N` bytes, or `None`.
fn fixed<const N: usize>(bytes: Option<Vec<u8>>) -> Option<[u8; N]> {
    bytes?.try_into().ok()
}

fn poisoned() -> Error {
    Error::StoreFailed { cause: Cause::None }
}
````

- **S2.11** In `crates/meep-storage/src/startup.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
use crate::keychain::{KeyStore, KeychainKey};
use crate::keys::DataKey;
use crate::lock::{self, LockOutcome, StoreLock};
use crate::recovery::RecoveryKey;
````

REPLACE:
````
use crate::keychain::{KeyStore, KeychainKey};
use crate::keys::{DataKey, Subkey};
use crate::lock::{self, LockOutcome, StoreLock};
use crate::records::{Access, Records};
use crate::recovery::RecoveryKey;
````

- **S2.12** In `crates/meep-storage/src/startup.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
use std::path::Path;
````

REPLACE:
````
use std::path::Path;
use std::sync::Arc;
````

- **S2.13** In `crates/meep-storage/src/startup.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

/// An open store and the lock that keeps it this program's for as long as it is held (FR-024).
pub struct OpenStore {
    store: Store,
    _lock: StoreLock,
}

impl OpenStore {
    pub fn store(&self) -> &Store {
        &self.store
    }
````

REPLACE:
````

/// An open store, its record-wrapping subkey, and the lock that keeps it this program's for as
/// long as it is held (FR-024).
pub struct OpenStore {
    store: Store,
    record_wrap: Subkey,
    lock: StoreLock,
}

impl OpenStore {
    fn new(store: Store, data_key: &DataKey, lock: StoreLock) -> Result<OpenStore, Error> {
        Ok(OpenStore {
            store,
            record_wrap: data_key.record_wrap_subkey()?,
            lock,
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The record store over this store (T062). It keeps the lock for as long as it lives.
    pub fn into_records(self, clock: Arc<dyn Clock>) -> Result<Records, Error> {
        Records::with_lock(
            self.store,
            self.record_wrap,
            clock,
            Access::ReadWrite,
            Some(self.lock),
        )
    }
````

- **S2.14** In `crates/meep-storage/src/startup.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    });
    match made {
        Ok(store) => Ok(Started::Created {
            open: OpenStore { store, _lock: lock },
            recovery_key,
        }),
        Err(e) => {
````

REPLACE:
````
    });
    match made.and_then(|store| OpenStore::new(store, &data_key, lock)) {
        Ok(open) => Ok(Started::Created { open, recovery_key }),
        Err(e) => {
````

- **S2.15** In `crates/meep-storage/src/startup.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        let store = open_checked(dir, &data_key, &store_id)?;
        return Ok(Started::Opened(OpenStore { store, _lock: lock }));
    }
````

REPLACE:
````
        let store = open_checked(dir, &data_key, &store_id)?;
        let open = OpenStore::new(store, &data_key, lock).map_err(Refusal::Failed)?;
        return Ok(Started::Opened(open));
    }
````

- **S2.16** In `crates/meep-storage/src/startup.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    let store = open_checked(dir, &data_key, &store_id)?;
    // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
````

REPLACE:
````
    let store = open_checked(dir, &data_key, &store_id)?;
    let open = OpenStore::new(store, &data_key, lock).map_err(Refusal::Failed)?;
    // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
````

- **S2.17** In `crates/meep-storage/src/startup.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    Ok(Started::Recovered {
        open: OpenStore { store, _lock: lock },
        keychain_key_stored,
````

REPLACE:
````
    Ok(Started::Recovered {
        open,
        keychain_key_stored,
````

- **S2.18** Build once so `Cargo.lock` takes the new dev-dependency: `git diff --stat -- Cargo.lock` then shows exactly `1 insertion(+)` (the line `"proptest",` in the `meep-storage` package's dependencies). No other lock line changes.
- **S2.19** Second side: the three test files pass:
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test record_ops --test envelope --test record_alias`: record_ops `10`, envelope `1`, record_alias `2` passed, 0 failed.
  - With `--features plaintext-test-store`: record_ops `14`, envelope `1`, record_alias `3` passed.
  - With `--features in-memory-key-store`: record_ops `11`, envelope `1`, record_alias `2` passed.
  - Report the three runs' result lines.
- **S2.20** Commit S2 as one commit with the subject `Records: record store save, update, read and list (002:T062 single ops, T129; FR-006, FR-009, FR-015, FOUND-08, D43, D47 to D54)`. No trailers.

## S3. Developer note and tasks (D53-A; T055, T056, T129 ticked; T057, T062, T128, T133 noted)

- **S3.1** In `docs/standards/DEV-SETUP.md`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
- **Test runs:** set `MEEP_ALLOW_TEST_FEATURES=1` for `cargo test --workspace`. The test-only features are compiled into test builds, and the start-up guard refuses them without this variable (FOUND-07 item 3, D13). CI sets it on the test steps only.
- **Checks before a pull request:** `for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done && bash .github/scripts/guard.sh`.
````

REPLACE:
````
- **Test runs:** set `MEEP_ALLOW_TEST_FEATURES=1` for `cargo test --workspace`. The test-only features are compiled into test builds, and the start-up guard refuses them without this variable (FOUND-07 item 3, D13). CI sets it on the test steps only.
- **Stores made before the record store:** a development store created before the `records` and `record_keys` tables existed (directive `Meep-Directive-ORC_2026-12-04_1924-CT`, T062) has none, and every record operation on it fails with `E-STORE-WRITE-FAILED`. Delete its folder and start again. There is no migration, and `format_version` stays 1, because no such store left a developer machine (owner decision D53-A).
- **Checks before a pull request:** `for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done && bash .github/scripts/guard.sh`.
````

- **S3.2** In `specs/002-foundation/tasks.md`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
- [x] T054 [P] [US2] Write failing tests in `crates/meep-core/tests/address.rs` from `tests/fixtures/addresses.json`: exactly five segments, each starting with a letter and holding only letters, digits and hyphens; each invalid case refused with the reason; two addresses differing only in case compare equal while the written case is kept (FR-008, R16, SC-008); done early in the ports PR because the fakes (T020) need the address checker
- [ ] T055 [P] [US2] Write failing tests in `crates/meep-storage/tests/envelope.rs` (a property test with `proptest`): every saved record carries id, account ID, address, provenance, `authority` equal to `none` and created and last-changed timestamps; the account ID is the same on every record; provenance is one of entered, imported, restored; cite data-model.md records.id, records.address, records.provenance, records.authority, records.created_at, records.updated_at (FR-006, FR-007, R9)
  - **Note 2026-12-02 (orchestrator, reversible):** the envelope's own rules are tested in `crates/meep-core/tests/envelope.rs` (directive `Meep-Directive-ORC_2026-12-02_2155-CT`): `authority` is always `none`, provenance is one of entered, imported, restored, and the label "Alpha" is not an account ID. The saved-record part (every record the store saves carries the whole envelope, with the store's one account ID) needs the record store and lands with T062.
- [ ] T056 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_crypto.rs`: content is encrypted with the record's own key; moving the ciphertext to another record id or address makes it unreadable; each record has a different key; cite data-model.md records.content_ct, records.content_nonce, record_keys.record_id, record_keys.wrapped_key, record_keys.wrap_nonce (FR-009, PLAN-15)
  - **Note 2026-12-04 (orchestrator, reversible):** the parts that need no record store are tested in `crates/meep-storage/tests/record_crypto.rs` (directive `Meep-Directive-ORC_2026-12-04_0845-CT`): each record's own key, content and key bound to the record id and address (D44, D45), a different key per record, a fresh nonce per seal. That a saved record's row holds exactly this is tested with T062.
- [ ] T057 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_ops.rs`: save, read, list (with an address prefix), update with `expected_updated_at` (a changed record returns `Stale`), `NotFound`, `StoreReadOnly` (FR-006, FR-015, ports contract); every call also takes the feature's events: valid events are appended after the foundation's own entry in the same transaction, and one invalid event fails the call with nothing changed (FOUND-08, FR-014); and the batch: `apply` with two updates and one save lands together with the log entries in the order given; a stale update, an unknown kind or an invalid event in any change leaves every record and the log unchanged and reports the failing position; a crash failpoint inside a batch leaves none of it (FOUND-09, FR-058, FR-015)
- [ ] T058 [P] [US2] Write failing crash tests in `crates/meep-storage/tests/crash/save.rs`: terminating the process at each failpoint during a save, and injecting disk-full and permission-denied errors, leaves no record, no key and no log entry and returns `save-failed` (FR-015, SC-005, PLAN-18)
````

REPLACE:
````
- [x] T054 [P] [US2] Write failing tests in `crates/meep-core/tests/address.rs` from `tests/fixtures/addresses.json`: exactly five segments, each starting with a letter and holding only letters, digits and hyphens; each invalid case refused with the reason; two addresses differing only in case compare equal while the written case is kept (FR-008, R16, SC-008); done early in the ports PR because the fakes (T020) need the address checker
- [x] T055 [P] [US2] Write failing tests in `crates/meep-storage/tests/envelope.rs` (a property test with `proptest`): every saved record carries id, account ID, address, provenance, `authority` equal to `none` and created and last-changed timestamps; the account ID is the same on every record; provenance is one of entered, imported, restored; cite data-model.md records.id, records.address, records.provenance, records.authority, records.created_at, records.updated_at (FR-006, FR-007, R9)
  - **Note 2026-12-02 (orchestrator, reversible):** the envelope's own rules are tested in `crates/meep-core/tests/envelope.rs` (directive `Meep-Directive-ORC_2026-12-02_2155-CT`): `authority` is always `none`, provenance is one of entered, imported, restored, and the label "Alpha" is not an account ID. The saved-record part (every record the store saves carries the whole envelope, with the store's one account ID) needs the record store and lands with T062.
  - **Note 2026-12-04 (orchestrator, reversible):** the saved-record part is the property test in `crates/meep-storage/tests/envelope.rs` (directive `Meep-Directive-ORC_2026-12-04_1924-CT`): every record the real store saves, lists and reads back carries the whole envelope, with the store's one account ID and `authority` equal to `none`.
- [x] T056 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_crypto.rs`: content is encrypted with the record's own key; moving the ciphertext to another record id or address makes it unreadable; each record has a different key; cite data-model.md records.content_ct, records.content_nonce, record_keys.record_id, record_keys.wrapped_key, record_keys.wrap_nonce (FR-009, PLAN-15)
  - **Note 2026-12-04 (orchestrator, reversible):** the parts that need no record store are tested in `crates/meep-storage/tests/record_crypto.rs` (directive `Meep-Directive-ORC_2026-12-04_0845-CT`): each record's own key, content and key bound to the record id and address (D44, D45), a different key per record, a fresh nonce per seal. That a saved record's row holds exactly this is tested with T062.
  - **Note 2026-12-04 (orchestrator, reversible):** the store parts are tested in `crates/meep-storage/tests/record_ops.rs` (directive `Meep-Directive-ORC_2026-12-04_1924-CT`): another record's ciphertext moved into a row, or a missing `record_keys` row, makes the record `Unreadable`.
- [ ] T057 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_ops.rs`: save, read, list (with an address prefix), update with `expected_updated_at` (a changed record returns `Stale`), `NotFound`, `StoreReadOnly` (FR-006, FR-015, ports contract); every call also takes the feature's events: valid events are appended after the foundation's own entry in the same transaction, and one invalid event fails the call with nothing changed (FOUND-08, FR-014); and the batch: `apply` with two updates and one save lands together with the log entries in the order given; a stale update, an unknown kind or an invalid event in any change leaves every record and the log unchanged and reports the failing position; a crash failpoint inside a batch leaves none of it (FOUND-09, FR-058, FR-015)
  - **Note 2026-12-04 (orchestrator, reversible):** the single operations are tested in `crates/meep-storage/tests/record_ops.rs` (directive `Meep-Directive-ORC_2026-12-04_1924-CT`): save, read, list with a prefix in `created_at`-then-id order (D49-A), update with `Stale`, `NotFound`, `StoreReadOnly`, the feature's events after the foundation's entry, and a refused call that leaves no row and no entry. The batch cases are wave 4d2.
- [ ] T058 [P] [US2] Write failing crash tests in `crates/meep-storage/tests/crash/save.rs`: terminating the process at each failpoint during a save, and injecting disk-full and permission-denied errors, leaves no record, no key and no log entry and returns `save-failed` (FR-015, SC-005, PLAN-18)
````

- **S3.3** In `specs/002-foundation/tasks.md`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
- [ ] T062 [US2] Implement `RecordStore` in `crates/meep-storage/src/records.rs`: save, update, read, list, each one transaction holding the record, its key and its log entry; content encrypted with XChaCha20-Poly1305 binding the record id and address; cite data-model.md records.address, records.content_ct, records.content_nonce, records.created_at, records.updated_at (FR-006, FR-009, FR-015, FOUND-01, PLAN-18) **[UNBLOCKS 001]**; accept and validate the feature's events on each write and append them after the foundation's own entry in the same transaction (FOUND-08, FR-014); implement `apply(changes)` as one transaction over the same code paths, validating every change and event before writing, so the batch and the single calls cannot drift apart (FOUND-09, FR-058, PLAN-18); needs T127 (SQL wrapper) and T129 (alias) done first (FR-051, FR-048)
- [ ] T063 [US2] Run the acceptance feature `tests/acceptance/features/envelope.feature` (Story 2 scenarios 1 to 6) and quickstart scenarios 5 and 6; fix until green (ENG-02)
````

REPLACE:
````
- [ ] T062 [US2] Implement `RecordStore` in `crates/meep-storage/src/records.rs`: save, update, read, list, each one transaction holding the record, its key and its log entry; content encrypted with XChaCha20-Poly1305 binding the record id and address; cite data-model.md records.address, records.content_ct, records.content_nonce, records.created_at, records.updated_at (FR-006, FR-009, FR-015, FOUND-01, PLAN-18) **[UNBLOCKS 001]**; accept and validate the feature's events on each write and append them after the foundation's own entry in the same transaction (FOUND-08, FR-014); implement `apply(changes)` as one transaction over the same code paths, validating every change and event before writing, so the batch and the single calls cannot drift apart (FOUND-09, FR-058, PLAN-18); needs T127 (SQL wrapper) and T129 (alias) done first (FR-051, FR-048)
  - **Note 2026-12-04 (orchestrator, reversible):** save, update, read and list are done in `crates/meep-storage/src/records.rs` (`Records`, directive `Meep-Directive-ORC_2026-12-04_1924-CT`): the `records` and `record_keys` tables made with the store (no migration, D53-A), one transaction per write, events checked by the shared `Registry` (D47-A), an update keeps the record key and is strictly later than the last change (D50-A), `record_updated` carries the address only (D52-A), and a row that is not what the store writes is `Unreadable` on read and left out of `list`, counted with any failed list query (D51-C, D54-A). `apply` is wave 4d2; `delete` and `apply` are refused until then (D48-A).
- [ ] T063 [US2] Run the acceptance feature `tests/acceptance/features/envelope.feature` (Story 2 scenarios 1 to 6) and quickstart scenarios 5 and 6; fix until green (ENG-02)
````

- **S3.4** In `specs/002-foundation/tasks.md`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
  - **Note 2026-12-03 (orchestrator, reversible):** the parts that need no record store are tested in `crates/meep-core/tests/alias.rs` (directive `Meep-Directive-ORC_2026-12-03_0123-CT`): random, only from the alphabet (D41), two groups of four (D42), no fixture word, exact read-back. Stored in `records.alias`, unique at save, and resolving to nothing after `delete` need the record store and land with T062.
- [ ] T129 Implement alias generation in `crates/meep-core/src/alias.rs` and store it with the record in `crates/meep-storage/src/records.rs` (data-model.md records.alias, PLAN-28); the history log writes `record_alias` and never the id (change_log.record_alias, FR-048)
  - **Note 2026-12-03 (orchestrator, reversible):** generation is done: `meep_core::alias::Alias` (`new`, `from_stored`, `as_str`), the alphabet `256789BCDFGHJKMNPQRSTVWXZ` (D41) and two groups of four joined by a hyphen (D42). Storing it in `records.alias`, the uniqueness check at save (D43) and the history log's `record_alias` land with T062.
- [ ] T130 [P] Write failing tests in `crates/meep-core/tests/log_api.rs`: a compile-fail test that a `&str` or `String` cannot be passed as data; entries carry only the allowed members and value facts (grapheme count, byte count, script class, NFC-changed flag); an input containing newlines or a fake log line cannot add an entry (FR-047, FR-049, LOG-01 items 4 and 6)
- [ ] T131 Implement the typed log module in `crates/meep-core/src/log/` (`FieldRef`, `RuleId`, shape types, the logging functions) and the History-log fields `actor` and `outcome` in `crates/meep-core/src/change_log.rs` (change_log.actor, change_log.outcome, FR-046, FR-049)
- [ ] T132 [P] Write failing tests in `crates/meep-storage/tests/diagnostic_log.rs`: the Diagnostic log is encrypted (a raw-byte scan finds no canary and no plaintext), is trimmed to its size cap oldest first, is local only (no network crate, FR-027), and before the store is unlocked only the boot log is written: it holds fixed error codes and timestamps and no path, user name or free text, is size-capped, and after unlock its entries appear in the Diagnostic log and the boot log is empty (FR-046, LOG-01 item 3, PLAN-28)
- [ ] T133 Implement the Diagnostic log in `crates/meep-storage/src/diagnostic.rs` under an HKDF subkey of the store key, with the size cap as a setting, and the boot log before the key exists, moved in and cleared after unlock (FR-046, LOG-01 item 3, PLAN-28)
- [ ] T134 [P] Write the canary test in `tests/acceptance/tests/log_canaries.rs`: seed unique canary strings through the synthetic fixtures (names, addresses, a fake credential and recovery key), run saves, edits, deletes, a backup, a restore and forced failures, then scan the History log, the Diagnostic log, panic output, and standard output and error; fail if any canary appears (FR-050, LOG-01 item 9)
````

REPLACE:
````
  - **Note 2026-12-03 (orchestrator, reversible):** the parts that need no record store are tested in `crates/meep-core/tests/alias.rs` (directive `Meep-Directive-ORC_2026-12-03_0123-CT`): random, only from the alphabet (D41), two groups of four (D42), no fixture word, exact read-back. Stored in `records.alias`, unique at save, and resolving to nothing after `delete` need the record store and land with T062.
  - **Note 2026-12-04 (orchestrator, reversible):** kept in `records.alias`, unique, in the alias shape and different for identical content: `crates/meep-storage/tests/record_alias.rs` (directive `Meep-Directive-ORC_2026-12-04_1924-CT`); an alias any log entry has named is never given again (D43-A). That the alias resolves to nothing after `delete` is Phase 5 (T064, T069).
- [x] T129 Implement alias generation in `crates/meep-core/src/alias.rs` and store it with the record in `crates/meep-storage/src/records.rs` (data-model.md records.alias, PLAN-28); the history log writes `record_alias` and never the id (change_log.record_alias, FR-048)
  - **Note 2026-12-03 (orchestrator, reversible):** generation is done: `meep_core::alias::Alias` (`new`, `from_stored`, `as_str`), the alphabet `256789BCDFGHJKMNPQRSTVWXZ` (D41) and two groups of four joined by a hyphen (D42). Storing it in `records.alias`, the uniqueness check at save (D43) and the history log's `record_alias` land with T062.
  - **Note 2026-12-04 (orchestrator, reversible):** the store keeps the alias in `records.alias` and draws again while a live record or any log entry has it, at most 16 times (D43-A); the history log writes `record_alias` and never the id (directive `Meep-Directive-ORC_2026-12-04_1924-CT`).
- [ ] T130 [P] Write failing tests in `crates/meep-core/tests/log_api.rs`: a compile-fail test that a `&str` or `String` cannot be passed as data; entries carry only the allowed members and value facts (grapheme count, byte count, script class, NFC-changed flag); an input containing newlines or a fake log line cannot add an entry (FR-047, FR-049, LOG-01 items 4 and 6)
- [ ] T131 Implement the typed log module in `crates/meep-core/src/log/` (`FieldRef`, `RuleId`, shape types, the logging functions) and the History-log fields `actor` and `outcome` in `crates/meep-core/src/change_log.rs` (change_log.actor, change_log.outcome, FR-046, FR-049)
- [ ] T132 [P] Write failing tests in `crates/meep-storage/tests/diagnostic_log.rs`: the Diagnostic log is encrypted (a raw-byte scan finds no canary and no plaintext), is trimmed to its size cap oldest first, is local only (no network crate, FR-027), and before the store is unlocked only the boot log is written: it holds fixed error codes and timestamps and no path, user name or free text, is size-capped, and after unlock its entries appear in the Diagnostic log and the boot log is empty (FR-046, LOG-01 item 3, PLAN-28)
- [ ] T133 Implement the Diagnostic log in `crates/meep-storage/src/diagnostic.rs` under an HKDF subkey of the store key, with the size cap as a setting, and the boot log before the key exists, moved in and cleared after unlock (FR-046, LOG-01 item 3, PLAN-28)
  - **Note 2026-12-04 (orchestrator, reversible):** when the Diagnostic log exists it reports `Records::left_out`, the count of stored rows `list` left out as unreadable and of list queries that failed (D51-C, D54-A, directive `Meep-Directive-ORC_2026-12-04_1924-CT`).
- [ ] T134 [P] Write the canary test in `tests/acceptance/tests/log_canaries.rs`: seed unique canary strings through the synthetic fixtures (names, addresses, a fake credential and recovery key), run saves, edits, deletes, a backup, a restore and forced failures, then scan the History log, the Diagnostic log, panic output, and standard output and error; fail if any canary appears (FR-050, LOG-01 item 9)
````

- Commit S3 as one commit with the subject `Docs: record store tasks and the no-migration note (002:T055, T056, T057, T062, T128, T129, T133; D53-A, D54-A)`. No trailers.

## S4. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed.

```
set -euo pipefail
count() { # $1 = output file, $2 = expected passed
  grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'
}
run() { # $1 = expected passed, then the cargo test arguments
  local want="$1"; shift
  local out; out="$(mktemp)"
  MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
  count "$out" "$want"
}
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-storage/Cargo.toml crates/meep-storage/src/log_store.rs crates/meep-storage/src/records.rs crates/meep-storage/src/sql.rs crates/meep-storage/src/startup.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/envelope.rs crates/meep-storage/tests/record_alias.rs crates/meep-storage/tests/record_ops.rs docs/directives/Meep-Directive-ORC_2026-12-04_1924-CT.md docs/standards/DEV-SETUP.md specs/002-foundation/tasks.md " ]
[ "$(git diff --numstat origin/main...HEAD -- Cargo.lock)" = "$(printf '1\t0\tCargo.lock')" ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 274 --workspace
run 112 -p meep-storage --features plaintext-test-store
run 140 -p meep-storage --features in-memory-key-store
run 102 -p meep-storage --features failpoints
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=274`, `passed=112`, `passed=140` and `passed=102`, each with `failed=0`. On the 4d1a base they are 260, 94, 126 and 89. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the owner decisions this directive cites, and the tasks ticked and noted.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
