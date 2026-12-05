# Meep-Directive-ORC_2026-12-05_0555-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-delete` from `origin/main`. Wave 4e of spec 002 (Phase 5, User Story 3): delete with crypto-shredding (T069), purpose values and key custody (T068), and their tests T064 to T067. |
| Expected base | `origin/main` with wave 4d1b merged (directive `Meep-Directive-ORC_2026-12-04_1924-CT` and its addendum `Meep-Directive-ORC_2026-12-04_2130-CT`; dry-run on `ed9b6d9`, `main` after that wave merged), or a later `main` that contains it. Check F1 to F6 first; stop if any is false. |
| Supersedes | The draft `Meep-Directive-ORC_2026-12-04_1815-CT` (scope and owner questions D55 to D58). |
| Not in this directive | `apply` and T058's crash tests (wave 4d2): the batch stays refused, pinned by a test (D48-B). T070 (the deletion acceptance run and the FR-010 limits doc) goes with the acceptance wave (D57-A). |
| Standard | STD-02 |

**Owner confirmation (2026-12-04 unless dated):**
- **D55-A:** after a full `delete`, every call for the record's id is `NotFound`: `read`, `purpose_value`, `destroy_record_key`, `update`, `delete`. `RecordKeyDestroyed` is only for a record whose key alone was destroyed (the restore path). Nothing is kept about deleted ids. The fake changes to match.
- **D56-A:** the checkpoint after a delete's commit never fails the delete. One that cannot finish is owed, retried before the next write, and counted with a content-free counter, as D54-A.
- **D57-A:** T070 goes with the acceptance wave.
- **D58-A:** order 4d1a, 4d1b, this wave, then 4d2.
- **D48-A + B:** the delete refusal and its pin go now; the batch refusal (`apply`, including `Change::Delete`) and its pin stay until 4d2.
- **D43-A (2026-12-03), D47-A, FOUND-13 (2026-11-22):** an alias named by the log is never given again; events are checked by the shared `Registry`; the address registry is checked on save and update (FOUND-13 item 4).

**Settled by the orchestrator (technical, reversible):**
- `delete` order: `StoreReadOnly`; an owed checkpoint is retried; `NotFound` (or `Unreadable` for a stored alias that is not one); every event checked; then in one transaction the wrapped key is overwritten with zeros of the same length, the key row and the record row are deleted, and `record_deleted` and the feature's events are appended with the date only (UTC midnight, as the fake); commit; checkpoint.
- The stored address is not checked on delete. FOUND-13 item 4 and the ports contract name save and update; the contract's delete errors have no `AddressInvalid`. A record stays deletable whatever is registered (R8). The fake already does this.
- The checkpoint never waits for a reader: the busy timeout is 0 for the `wal_checkpoint(TRUNCATE)` and put back after it, and a result row whose first column is 1 is a failure. Waiting would hold the delete, which FR-041 forbids during a backup. An owed checkpoint is retried before every write (`save`, `update`, `delete`, `destroy_record_key`); at close, SQLite's own close checkpoint folds the log in. `Records::checkpoints_failed` counts each attempt that could not finish.
- `Records` implements `KeyCustody` in `records.rs`, because it holds the store and the record-wrapping subkey. The derivation is `keys::purpose_value`: HMAC-SHA-256 of the input under HKDF-SHA-256 of the record key, no salt, label `meep/purpose/<purpose>` (data-model.md key hierarchy). `hmac` 0.13.0 is added; `Cargo.lock` already has it through `hkdf`, so the lock gains one line. A key that does not unwrap is `Unreadable { id }`.
- `destroy_record_key` zeroes and deletes the key row only, writes no log entry (its caller, restore, logs), is not an error for a key already destroyed, and is `NotFound` with no record.
- The fake keeps its SHA-256 purpose construction: it already has every property the tests check (stable, per record, per purpose), and the fake is a test aid, not cryptography, so `meep-core` takes no new dependency. The fake drops its `destroyed` set for D55-A. (Draft 1815-CT item 6 proposed the HKDF-plus-HMAC construction for the fake too.)
- Failpoints: `delete.before_zero`, `delete.after_zero`, `delete.after_rows`, `delete.after_log` (before the commit) and `delete.checkpoint` (after the commit). The draft's "after the log append" and "before the commit" are the same point.
- The crash tests run `crash_child delete`. Each test's data key is 32 copies of a random byte; the parent reads the stored rows through a raw connection that derives the database key itself (`support::keyed`), so no crate-only access is added.
- The scan test's content is 2,000 random bytes, so the sealed content is one run of bytes in one page. Freed pages are covered by the scan helper's own test (T032).

**How to apply the steps.** Each step either creates a file with its EXACT text, or replaces its FIND text with its REPLACE text. Both are copied byte for byte, including blank lines and trailing spaces; the fences (four backticks) are not part of the text. Every FIND occurs exactly once in the file at the moment its step runs, in step order. If one does not, stop and report the step number; don't adjust it.

## Standing rules

- Copy EXACT, FIND and REPLACE text byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: test keys are drawn at random. Never pass a literal byte array to a key parameter, in tests or code.
- Nothing in `records.rs` or `shred.rs` logs. The change log carries the record's alias, never its id or content (FR-048).

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 4d1b: `docs/directives/Meep-Directive-ORC_2026-12-04_1924-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-04_2130-CT.md` exist, and `crates/meep-storage/src/records.rs` has the line `    fn delete(&self, _id: RecordId, _events: Vec<Event>) -> Result<(), Error> {` once.
- F2. None of `crates/meep-storage/src/shred.rs`, `crates/meep-storage/tests/delete.rs`, `crates/meep-storage/tests/destruction_scan.rs`, `crates/meep-storage/tests/purpose_value.rs` or `crates/meep-storage/tests/crash/delete.rs` exists.
- F3. `crates/meep-storage/Cargo.toml` has the line `hkdf = "0.13.0"` and no line starting `hmac`; `Cargo.lock` has a package `hmac` at version `0.13.0`.
- F4. `crates/meep-core/src/testing.rs` has the line `    destroyed: BTreeSet<RecordId>,` once.
- F5. `crates/meep-storage/tests/record_ops.rs` has the line `fn delete_and_the_batch_are_refused_until_their_waves() {` once.
- F6. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T064 [P] [US3]`, `- [ ] T065 [P] [US3]`, `- [ ] T066 [P] [US3]`, `- [ ] T067 [P] [US3]`, `- [ ] T068 [US3]`, `- [ ] T069 [US3]`.

---

## S0. Record

- **S0.1** Create branch `feat/002-delete` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_0555-CT.md`.

## S1. Tests first (T064, T065, T066, T067; the fake's D55-A tests; the D48-A delete pin removed)

- **S1.1** Create `crates/meep-storage/tests/delete.rs` with exactly the EXACT text.

EXACT:
````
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
````

- **S1.2** Create `crates/meep-storage/tests/destruction_scan.rs` with exactly the EXACT text.

EXACT:
````
//! Raw-byte proof that a delete leaves nothing (spec 002 T065; T069; SC-002, FR-010, PLAN-16,
//! D56-A). On the plaintext test store, page bytes are visible: after a delete, neither the
//! record's random content, its sealed content, its wrapped key nor its own key is in the store
//! file, its write-ahead log or its free pages, and the log is truncated. On the encrypted store,
//! there is no key row left. A checkpoint blocked by a reader is retried before the next write.
//! Synthetic values only; every key is drawn at random (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::ids::RecordId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

/// The encrypted store keeps no key row for a deleted record (T065).
#[test]
fn the_encrypted_store_keeps_no_key_row_after_a_delete() {
    let dir = tempfile::tempdir().unwrap();
    let data_key: [u8; 32] = rand::random();
    let records = records(
        Store::create(
            dir.path(),
            &DataKey::from_bytes(data_key).db_key().unwrap(),
            &support::clock(),
        )
        .unwrap(),
        DataKey::from_bytes(data_key).record_wrap_subkey().unwrap(),
    );
    let saved = records
        .save(NOTES, b"content".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let conn = support::keyed(dir.path(), &data_key);
    assert_eq!(key_rows(&conn, saved.id), 1);
    records.delete(saved.id, vec![]).unwrap();
    assert_eq!(key_rows(&conn, saved.id), 0);
}

fn records(store: Store, wrap: meep_storage::keys::Subkey) -> Records {
    let records = Records::new(store, wrap, Arc::new(support::clock()), Access::ReadWrite).unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

fn key_rows(conn: &rusqlite::Connection, id: RecordId) -> i64 {
    conn.query_row(
        "SELECT count(*) FROM record_keys WHERE record_id = ?1",
        [id.to_string()],
        |r| r.get(0),
    )
    .unwrap()
}

#[cfg(feature = "plaintext-test-store")]
mod plaintext {
    use super::*;
    use meep_storage::keys::Subkey;
    use rusqlite::Connection;
    use std::path::Path;
    use support::scan::scan;

    /// A plaintext store in `dir` and its record store under a random record-wrapping subkey,
    /// whose bytes are returned so the test can unwrap a record key itself.
    fn plaintext(dir: &Path) -> (Records, [u8; 32]) {
        let wrap: [u8; 32] = rand::random();
        let store = Store::create_plaintext(dir, &support::clock()).unwrap();
        (records(store, Subkey::from_bytes(wrap)), wrap)
    }

    /// 2,000 random bytes: the sealed content stays in one page, so it is one run of bytes there.
    fn content() -> Vec<u8> {
        (0..125).flat_map(|_| rand::random::<[u8; 16]>()).collect()
    }

    /// The record's sealed content, its wrapped key and nonce, and its own key, as needles.
    fn needles(conn: &Connection, wrap: &[u8; 32], id: RecordId) -> Vec<Vec<u8>> {
        let (content_ct, wrapped, nonce): (Vec<u8>, Vec<u8>, Vec<u8>) = conn
            .query_row(
                "SELECT r.content_ct, k.wrapped_key, k.wrap_nonce
                     FROM records r JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let key = support::unwrap_record_key(wrap, id, &wrapped, &nonce);
        vec![content_ct, wrapped, nonce, key]
    }

    fn wal_len(dir: &Path) -> u64 {
        std::fs::metadata(dir.join(support::WAL_FILE)).map_or(0, |m| m.len())
    }

    /// SC-002, FR-010: the content, the sealed content, the wrapped key and the record key are
    /// gone from the store file, the log and the free pages, and the log is truncated.
    #[test]
    fn a_deleted_record_leaves_no_bytes_anywhere() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let content = content();
        let saved = records
            .save(NOTES, content.clone(), Provenance::Entered, vec![])
            .unwrap();
        let kept = records
            .save(NOTES, b"kept".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let mut needles = needles(&conn, &wrap, saved.id);
        // The control: once folded into the store file, the scan sees the stored bytes. The record
        // key itself is never stored, only wrapped.
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        assert!(!scan(dir.path(), &needles[3]).anywhere());
        for needle in &needles[..3] {
            assert!(scan(dir.path(), needle).store_file);
        }
        needles.push(content);
        records.delete(saved.id, vec![]).unwrap();
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
        assert_eq!(key_rows(&conn, saved.id), 0);
        assert_eq!(wal_len(dir.path()), 0);
        assert_eq!(records.checkpoints_failed(), 0);
        assert_eq!(records.read(kept.id).unwrap().content, b"kept");
    }

    /// D56-A, FR-041: a reader holding the log blocks the checkpoint; the delete still succeeds at
    /// once, the failure is counted, and the checkpoint is retried before each later write until
    /// it finishes, which removes the bytes the log still held.
    #[test]
    fn a_checkpoint_blocked_by_a_reader_is_retried_before_the_next_write() {
        let dir = tempfile::tempdir().unwrap();
        let (records, wrap) = plaintext(dir.path());
        let saved = records
            .save(NOTES, content(), Provenance::Entered, vec![])
            .unwrap();
        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        let needles = needles(&conn, &wrap, saved.id);
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        let reader = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
        reader
            .execute_batch("BEGIN; SELECT count(*) FROM records;")
            .unwrap();
        let started = std::time::Instant::now();
        records.delete(saved.id, vec![]).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert_eq!(records.checkpoints_failed(), 1);
        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
        records
            .save(NOTES, b"while read".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        assert_eq!(records.checkpoints_failed(), 2);
        reader.execute_batch("COMMIT;").unwrap();
        records
            .save(NOTES, b"after".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        assert_eq!(records.checkpoints_failed(), 2);
        for needle in &needles {
            let found = scan(dir.path(), needle);
            assert!(!found.anywhere(), "{found:?}");
        }
    }
}
````

- **S1.3** Create `crates/meep-storage/tests/purpose_value.rs` with exactly the EXACT text.

EXACT:
````
//! Purpose values (spec 002 T066; T068; FR-012, FR-025, NAMES-02, PLAN-15, D55-A): stable for the
//! same record, purpose and input, through an update and a reopen; different by purpose, record
//! and input; not holding the input; `RecordKeyDestroyed` once the key alone is destroyed, and
//! `NotFound` after a delete. On the plaintext test store the value is recomputed from the record
//! key as data-model.md states it. Synthetic values only; every key is drawn at random (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{KeyCustody, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const PURPOSE: &str = "fingerprint";

fn over(store: Store, data_key: &DataKey) -> Records {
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
}

fn encrypted(dir: &Path) -> (Records, DataKey) {
    let data_key = DataKey::from_bytes(rand::random());
    let store = Store::create(dir, &data_key.db_key().unwrap(), &support::clock()).unwrap();
    (over(store, &data_key), data_key)
}

fn save(records: &Records) -> RecordId {
    records
        .save(NOTES, b"same".to_vec(), Provenance::Entered, vec![])
        .unwrap()
        .id
}

#[test]
fn a_purpose_value_is_stable_for_its_record_purpose_and_input() {
    let dir = tempfile::tempdir().unwrap();
    let (records, data_key) = encrypted(dir.path());
    let id = save(&records);
    let input: [u8; 32] = rand::random();
    let value = records.purpose_value(id, PURPOSE, &input).unwrap();
    assert_eq!(value.len(), 32);
    assert_eq!(records.purpose_value(id, PURPOSE, &input).unwrap(), value);
    // An update keeps the record key, so the value stays (FR-012).
    let envelope = records.read(id).unwrap().envelope;
    records
        .update(id, envelope.updated_at, b"changed".to_vec(), vec![])
        .unwrap();
    assert_eq!(records.purpose_value(id, PURPOSE, &input).unwrap(), value);
    drop(records);
    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    let records = over(store, &data_key);
    assert_eq!(records.purpose_value(id, PURPOSE, &input).unwrap(), value);
}

#[test]
fn a_purpose_value_differs_by_purpose_record_and_input_and_hides_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _) = encrypted(dir.path());
    let (a, b) = (save(&records), save(&records));
    let input = b"tinput".to_vec();
    let value = records.purpose_value(a, PURPOSE, &input).unwrap();
    assert_ne!(value, records.purpose_value(b, PURPOSE, &input).unwrap());
    assert_ne!(value, records.purpose_value(a, "other", &input).unwrap());
    assert_ne!(value, records.purpose_value(a, PURPOSE, b"other").unwrap());
    // The purpose is the whole rest of the label: moving a byte between purpose and input changes
    // the value.
    assert_ne!(
        records.purpose_value(a, "fingerprin", b"ttinput").unwrap(),
        records.purpose_value(a, PURPOSE, &input).unwrap()
    );
    assert!(!support::contains(&value, b"input"));
}

#[test]
fn a_destroyed_key_or_a_deleted_record_gives_no_value() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _) = encrypted(dir.path());
    let (a, b) = (save(&records), save(&records));
    records.purpose_value(a, PURPOSE, b"x").unwrap();
    records.destroy_record_key(a).unwrap();
    for purpose in [PURPOSE, "other"] {
        assert_eq!(
            records.purpose_value(a, purpose, b"x"),
            Err(Error::RecordKeyDestroyed)
        );
    }
    records.delete(b, vec![]).unwrap();
    assert_eq!(
        records.purpose_value(b, PURPOSE, b"x"),
        Err(Error::NotFound)
    );
    assert_eq!(
        records.purpose_value(RecordId::new(), PURPOSE, b"x"),
        Err(Error::NotFound)
    );
}

/// data-model.md key hierarchy: HKDF-SHA-256 of the record key, label `meep/purpose/<purpose>`,
/// then HMAC-SHA-256 of the input, recomputed by the test from the stored wrapped key.
#[cfg(feature = "plaintext-test-store")]
#[test]
fn a_purpose_value_is_hmac_under_the_purpose_subkey_of_the_record_key() {
    use hmac::{Hmac, KeyInit, Mac};
    use meep_storage::keys::Subkey;

    let dir = tempfile::tempdir().unwrap();
    let wrap: [u8; 32] = rand::random();
    let store = Store::create_plaintext(dir.path(), &support::clock()).unwrap();
    let records = Records::new(
        store,
        Subkey::from_bytes(wrap),
        Arc::new(support::clock()),
        Access::ReadWrite,
    )
    .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    let id = save(&records);
    let conn = rusqlite::Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
    let (wrapped, nonce): (Vec<u8>, Vec<u8>) = conn
        .query_row(
            "SELECT wrapped_key, wrap_nonce FROM record_keys WHERE record_id = ?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let record_key = support::unwrap_record_key(&wrap, id, &wrapped, &nonce);
    // Random, then overwritten: no constant ever reaches a key parameter (PL-57).
    let mut subkey: [u8; 32] = rand::random();
    hkdf::Hkdf::<sha2::Sha256>::new(None, &record_key)
        .expand(b"meep/purpose/fingerprint", &mut subkey)
        .unwrap();
    let mut mac = <Hmac<sha2::Sha256> as KeyInit>::new_from_slice(&subkey).unwrap();
    mac.update(b"input");
    let expected = mac.finalize().into_bytes().to_vec();
    assert_eq!(
        records.purpose_value(id, PURPOSE, b"input").unwrap(),
        expected
    );
}
````

- **S1.4** Create `crates/meep-storage/tests/crash/delete.rs` with exactly the EXACT text.

EXACT:
````
//! Crash and fault tests for delete (spec 002 T067; T069; FR-015, SC-005, D56-A). A child process
//! deletes a record and is terminated at each failpoint, or gets an injected disk-full or
//! permission-denied error. Afterwards the store holds either the whole record (its content, its
//! key row and no `record_deleted`) or none of it (no row, no key row and one `record_deleted`),
//! never a half-deleted state and never a log entry without the deletion. A failed checkpoint after
//! the commit does not fail the delete (D56-A). Every key is drawn at random (PL-57).

use super::support::{self, child_exit};
use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const CONTENT: &[u8] = b"Synthetic record content for the delete crash tests.";

/// Failpoints inside the delete's transaction, in the order they are reached.
const BEFORE_COMMIT: [&str; 4] = [
    "delete.before_zero",
    "delete.after_zero",
    "delete.after_rows",
    "delete.after_log",
];

/// The failpoint after the commit, before the checkpoint.
const AFTER_COMMIT: &str = "delete.checkpoint";

/// A store under the data key of 32 random `fill` bytes, holding one saved record.
fn saved_store() -> (tempfile::TempDir, u8, RecordId) {
    let dir = tempfile::tempdir().unwrap();
    let fill: u8 = rand::random();
    let records = open(dir.path(), fill, true);
    let id = records
        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
        .unwrap()
        .id;
    (dir, fill, id)
}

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
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

/// Run `crash_child delete` on record `id` with the failpoints in `spec`; its exit code.
fn run_delete(dir: &Path, fill: u8, id: RecordId, spec: &str) -> i32 {
    std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
        .arg("delete")
        .arg(dir)
        .arg(fill.to_string())
        .arg(id.to_string())
        .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
        .status()
        .expect("start crash_child")
        .code()
        .expect("crash_child exited with a code")
}

/// What the store holds for record `id`: its content when it reads, its key rows, its record rows,
/// and the number of `record_deleted` entries.
#[derive(Debug, PartialEq, Eq)]
struct Held {
    content: Option<Vec<u8>>,
    key_rows: i64,
    record_rows: i64,
    deleted_entries: i64,
}

fn held(dir: &Path, fill: u8, id: RecordId) -> Held {
    let content = match open(dir, fill, false).read(id) {
        Ok(record) => Some(record.content),
        Err(error) => {
            assert_eq!(error, Error::NotFound, "a half-deleted record");
            None
        }
    };
    let conn = support::keyed(dir, &[fill; 32]);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [id.to_string()], |r| r.get(0)).unwrap() };
    Held {
        content,
        key_rows: count("SELECT count(*) FROM record_keys WHERE record_id = ?1"),
        record_rows: count("SELECT count(*) FROM records WHERE id = ?1"),
        deleted_entries: conn
            .query_row(
                "SELECT count(*) FROM change_log WHERE kind = 'record_deleted'",
                [],
                |r| r.get(0),
            )
            .unwrap(),
    }
}

fn whole() -> Held {
    Held {
        content: Some(CONTENT.to_vec()),
        key_rows: 1,
        record_rows: 1,
        deleted_entries: 0,
    }
}

fn gone() -> Held {
    Held {
        content: None,
        key_rows: 0,
        record_rows: 0,
        deleted_entries: 1,
    }
}

/// FR-015, SC-005: terminated anywhere before the commit, the record is whole.
#[test]
fn a_delete_terminated_before_its_commit_leaves_the_whole_record() {
    for point in BEFORE_COMMIT {
        let (dir, fill, id) = saved_store();
        let code = run_delete(dir.path(), fill, id, &format!("{point}=terminate"));
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        assert_eq!(held(dir.path(), fill, id), whole(), "{point}");
    }
}

/// FR-015: terminated after the commit and before the checkpoint, the record is gone and the log
/// has its one deletion entry.
#[test]
fn a_delete_terminated_after_its_commit_leaves_nothing() {
    let (dir, fill, id) = saved_store();
    let code = run_delete(dir.path(), fill, id, &format!("{AFTER_COMMIT}=terminate"));
    assert_eq!(code, child_exit::TERMINATED);
    assert_eq!(held(dir.path(), fill, id), gone());
}

/// FR-015, SC-005: a disk-full or permission-denied error inside the transaction fails the delete
/// and leaves the whole record.
#[test]
fn an_injected_error_inside_a_delete_leaves_the_whole_record() {
    for point in BEFORE_COMMIT {
        for action in ["disk-full", "permission-denied"] {
            let (dir, fill, id) = saved_store();
            let code = run_delete(dir.path(), fill, id, &format!("{point}={action}"));
            assert_eq!(code, child_exit::STORE_ERROR, "{point} {action}");
            assert_eq!(held(dir.path(), fill, id), whole(), "{point} {action}");
        }
    }
}

/// D56-A: a checkpoint that fails after the commit does not fail the delete.
#[test]
fn a_failed_checkpoint_after_the_commit_still_deletes() {
    for action in ["disk-full", "permission-denied"] {
        let (dir, fill, id) = saved_store();
        let code = run_delete(dir.path(), fill, id, &format!("{AFTER_COMMIT}={action}"));
        assert_eq!(code, child_exit::OK, "{action}");
        assert_eq!(held(dir.path(), fill, id), gone(), "{action}");
    }
}
````

- **S1.5** In `crates/meep-storage/tests/crash/main.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
mod support;
````

REPLACE:
````
mod support;

mod delete;
````

- **S1.6** In `crates/meep-storage/tests/support/mod.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}
````

REPLACE:
````
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// A second, raw connection to the encrypted store in `dir` made under the data key `data_key`.
/// The test derives the database key itself (HKDF-SHA-256, label `meep/db-key/v1`), so it checks
/// the stored rows without any crate-only access (T065, T067).
pub fn keyed(dir: &std::path::Path, data_key: &[u8; 32]) -> rusqlite::Connection {
    // Random, then overwritten: no constant ever reaches a key parameter (PL-57).
    let mut db_key: [u8; 32] = rand::random();
    hkdf::Hkdf::<sha2::Sha256>::new(None, data_key)
        .expand(meep_storage::keys::DB_KEY_LABEL, &mut db_key)
        .expect("derive the database key");
    let conn = rusqlite::Connection::open(dir.join(STORE_FILE)).expect("open the store file");
    let hex = data_encoding::HEXLOWER.encode(&db_key);
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{hex}'\"; PRAGMA cipher_compatibility = 4;"
    ))
    .expect("key the raw connection");
    conn
}

/// Record `id`'s own key, unwrapped by the test from its stored `wrapped_key` and `wrap_nonce`
/// under the record-wrapping subkey `wrap` (data-model.md record_keys; D44), so a test can look
/// for the key's bytes (T065) or recompute a purpose value (T066).
pub fn unwrap_record_key(
    wrap: &[u8; 32],
    id: meep_core::ids::RecordId,
    wrapped: &[u8],
    nonce: &[u8],
) -> Vec<u8> {
    use chacha20poly1305::aead::{AeadInOut, KeyInit};
    use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
    let cipher = XChaCha20Poly1305::new_from_slice(wrap).expect("a 32-byte subkey");
    let mut aad = meep_storage::records::RECORD_KEY_AAD_LABEL.to_vec();
    aad.extend_from_slice(id.as_uuid().as_bytes());
    let (body, tag) = wrapped.split_at(32);
    let mut key = body.to_vec();
    let nonce: [u8; 24] = nonce.try_into().expect("a 24-byte nonce");
    cipher
        .decrypt_inout_detached(
            &XNonce::from(nonce),
            &aad,
            key.as_mut_slice().into(),
            &Tag::try_from(tag).expect("a 16-byte tag"),
        )
        .expect("the stored key unwraps");
    key
}
````

- **S1.7** In `crates/meep-storage/tests/record_ops.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//! events after the foundation's own entry, and nothing changed when anything is refused. The
//! batch (`apply`) is wave 4d2 and delete is Phase 5; until then both are refused (D48-A).
//! Synthetic values only; every key is drawn at random (PL-57).
````

REPLACE:
````
//! events after the foundation's own entry, and nothing changed when anything is refused. The
//! batch (`apply`) is wave 4d2 and is refused until then (D48-A); delete is tested in `delete.rs`.
//! Synthetic values only; every key is drawn at random (PL-57).
````

- **S1.8** In `crates/meep-storage/tests/record_ops.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
#[test]
fn delete_and_the_batch_are_refused_until_their_waves() {
    // D48-A: no record is removed until delete destroys its key (Phase 5, T069); the batch is
    // wave 4d2. Both are refused and change nothing.
    let dir = tempfile::tempdir().unwrap();
````

REPLACE:
````
#[test]
fn the_batch_is_refused_until_its_wave() {
    // D48-A: the batch is wave 4d2; until then it is refused and changes nothing.
    let dir = tempfile::tempdir().unwrap();
````

- **S1.9** In `crates/meep-storage/tests/record_ops.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    let refused = Error::StoreFailed { cause: Cause::None };
    assert_eq!(records.delete(saved.id, vec![]), Err(refused.clone()));
    assert_eq!(
````

REPLACE:
````
    let refused = Error::StoreFailed { cause: Cause::None };
    assert_eq!(
````

- **S1.10** In `crates/meep-core/tests/fakes.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    assert_eq!(s.read(e.id).unwrap_err(), Error::NotFound);
    assert_eq!(
        s.purpose_value(e.id, "fingerprint", b"x"),
        Err(Error::RecordKeyDestroyed)
    );
    assert!(!s.holds_bytes(b"secret-sentinel"));
````

REPLACE:
````
    assert_eq!(s.read(e.id).unwrap_err(), Error::NotFound);
    // Nothing is kept about a deleted record, as in the real store (D55-A).
    assert_eq!(
        s.purpose_value(e.id, "fingerprint", b"x"),
        Err(Error::NotFound)
    );
    assert_eq!(s.destroy_record_key(e.id), Err(Error::NotFound));
    assert!(!s.holds_bytes(b"secret-sentinel"));
````

- **S1.11** In `crates/meep-core/tests/fakes.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    assert_eq!(s.read(e.id).unwrap_err(), Error::Unreadable { id: e.id });
}
````

REPLACE:
````
    assert_eq!(s.read(e.id).unwrap_err(), Error::Unreadable { id: e.id });
    assert_eq!(
        s.purpose_value(e.id, "fingerprint", b"x"),
        Err(Error::RecordKeyDestroyed)
    );
    // Destroying it again is not an error; the record still deletes (D55-A).
    s.destroy_record_key(e.id).unwrap();
    s.delete(e.id, vec![]).unwrap();
    assert_eq!(
        s.purpose_value(e.id, "fingerprint", b"x"),
        Err(Error::NotFound)
    );
}
````

- **S1.12** In `crates/meep-storage/src/bin/crash_child.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//!
//! Usage: `crash_child <create|open|hold> <absolute store dir> <key fill byte>`. Failpoints come
//! from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after` wrap the operation; the
//! store core's own failpoints fire inside it as they are added. `hold` opens the store, writes
//! `ready` on stdout and keeps it open until stdin closes (the two-process helper).

#![forbid(unsafe_code)]

use meep_core::clock::SystemClock;
use meep_storage::store::{DbKey, Store};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
````

REPLACE:
````
//!
//! Usage: `crash_child <create|open|hold> <absolute store dir> <key fill byte>`, or
//! `crash_child delete <absolute store dir> <key fill byte> <record id>`. Failpoints come from
//! `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after` wrap the operation; the store's
//! own failpoints fire inside it. `hold` opens the store, writes `ready` on stdout and keeps it open
//! until stdin closes (the two-process helper). `delete` opens the store under the data key of 32
//! fill bytes and deletes the record with the record store, where the `delete.*` failpoints fire
//! (T067).

#![forbid(unsafe_code)]

use meep_core::clock::SystemClock;
use meep_core::ids::RecordId;
use meep_core::ports::RecordStore;
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::{DbKey, Store};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
````

- **S1.13** In `crates/meep-storage/src/bin/crash_child.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    let dir = Path::new(dir);
    let key = DbKey::from_bytes([fill; 32]);
````

REPLACE:
````
    let dir = Path::new(dir);
    if op == "delete" {
        let Some(Ok(id)) = args.get(4).map(|id| id.parse::<RecordId>()) else {
            return ExitCode::from(EXIT_USAGE);
        };
        return match delete(dir, fill, id) {
            Ok(()) => ExitCode::from(EXIT_OK),
            Err(_) => ExitCode::from(EXIT_STORE_ERROR),
        };
    }
    let key = DbKey::from_bytes([fill; 32]);
````

- **S1.14** In `crates/meep-storage/src/bin/crash_child.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

/// Tell the parent the store is open, then wait until the parent closes stdin.
````

REPLACE:
````

/// Delete record `id` with the record store over the store in `dir` (T067).
fn delete(dir: &Path, fill: u8, id: RecordId) -> Result<(), meep_core::errors::Error> {
    let data_key = DataKey::from_bytes([fill; 32]);
    let store = Store::open(dir, &data_key.db_key()?)?;
    let records = Records::new(
        store,
        data_key.record_wrap_subkey()?,
        Arc::new(SystemClock),
        Access::ReadWrite,
    )?;
    records.delete(id, Vec::new())
}

/// Tell the parent the store is open, then wait until the parent closes stdin.
````

- **S1.15** Commit S0.1 and S1.1 to S1.14 as one commit with the subject `Delete: tests first (002:T064, T065, T066, T067; D55-A, D56-A)`. No trailers.
- **S1.16** First side. Report each result line.
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test delete --test purpose_value` does not compile. Its errors include these two lines:

    ```
    error[E0599]: no method named `destroy_record_key` found for struct `Records` in the current scope
    error[E0599]: no method named `purpose_value` found for struct `Records` in the current scope
    ```
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features failpoints --test crash`: 6 passed, 3 failed (`a_delete_terminated_before_its_commit_leaves_the_whole_record`, `a_delete_terminated_after_its_commit_leaves_nothing`, `a_failed_checkpoint_after_the_commit_still_deletes`).
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --features testing --test fakes`: 21 passed, 2 failed (`delete_makes_the_content_unreadable_and_destroys_the_key`, `a_destroyed_key_without_a_delete_makes_the_record_unreadable`).

## S2. Delete, purpose values and key custody (T068, T069; FR-009 to FR-012, FR-015, FR-041, R8, PLAN-15, PLAN-16, D55-A, D56-A)

- **S2.1** In `crates/meep-storage/Cargo.toml`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
hkdf = "0.13.0"
sha2 = "0.11.1"
````

REPLACE:
````
hkdf = "0.13.0"
# A purpose value is HMAC-SHA-256 under a purpose subkey of the record key (T068, FR-012, PLAN-15).
hmac = "0.13.0"
sha2 = "0.11.1"
````

- **S2.2** In `crates/meep-storage/src/store.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
pub const FORMAT_VERSION: u32 = 1;
/// D9 item d: how long a busy database is waited for.
const BUSY_TIMEOUT_MS: u64 = 5000;
/// One SQLCipher page (PLAN-14): the smallest file that can be a store.
````

REPLACE:
````
pub const FORMAT_VERSION: u32 = 1;
/// D9 item d: how long a busy database is waited for. A checkpoint never waits (T069, FR-041).
pub(crate) const BUSY_TIMEOUT_MS: u64 = 5000;
/// One SQLCipher page (PLAN-14): the smallest file that can be a store.
````

- **S2.3** In `crates/meep-storage/src/lib.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
pub mod recovery;
pub mod slots;
````

REPLACE:
````
pub mod recovery;
mod shred;
pub mod slots;
````

- **S2.4** In `crates/meep-storage/src/keys.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//!
//! Every secret is wiped when dropped, cannot be copied, cloned, printed or serialized, and its
//! `Debug` output never shows the bytes. Nothing here logs.

use crate::store::DbKey;
use hkdf::Hkdf;
use meep_core::errors::{Cause, Error};
````

REPLACE:
````
//!
//! A purpose value (T068, FR-012) is HMAC-SHA-256 of the feature's input under a purpose subkey,
//! HKDF-SHA-256 of the record's own key with the label `meep/purpose/<purpose>`. It is tied to that
//! record's key, so it means nothing once the key is destroyed, and the input cannot be read back.
//!
//! Every secret is wiped when dropped, cannot be copied, cloned, printed or serialized, and its
//! `Debug` output never shows the bytes. Nothing here logs.

use crate::records::RecordKey;
use crate::store::DbKey;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use meep_core::errors::{Cause, Error};
````

- **S2.5** In `crates/meep-storage/src/keys.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
pub const RECOVERY_WRAP_LABEL: &[u8] = b"meep/recovery-wrap/v1";
````

REPLACE:
````
pub const RECOVERY_WRAP_LABEL: &[u8] = b"meep/recovery-wrap/v1";
/// The start of a purpose subkey's HKDF label; the purpose follows (data-model.md key hierarchy).
pub const PURPOSE_LABEL: &[u8] = b"meep/purpose/";
````

- **S2.6** In `crates/meep-storage/src/keys.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

/// HKDF-SHA-256 to 32 bytes. Expanding 32 bytes cannot fail; if the library ever says otherwise
````

REPLACE:
````

/// The purpose value for `purpose` and `input` under `record_key` (T068, FR-012, PLAN-15):
/// HMAC-SHA-256 of `input` under HKDF-SHA-256 of the record key, no salt, label
/// `meep/purpose/<purpose>`. The purpose is the whole rest of the label, so two purposes never
/// share a subkey. The subkey is wiped when this returns; nothing is kept.
pub fn purpose_value(
    record_key: &RecordKey,
    purpose: &str,
    input: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut label = Vec::with_capacity(PURPOSE_LABEL.len() + purpose.len());
    label.extend_from_slice(PURPOSE_LABEL);
    label.extend_from_slice(purpose.as_bytes());
    let subkey = derive(None, record_key.expose(), &label)?;
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(subkey.expose())
        .map_err(|_| Error::StoreFailed { cause: Cause::None })?;
    mac.update(input);
    Ok(mac.finalize().into_bytes().to_vec())
}

/// HKDF-SHA-256 to 32 bytes. Expanding 32 bytes cannot fail; if the library ever says otherwise
````

- **S2.7** Create `crates/meep-storage/src/shred.rs` with exactly the EXACT text.

EXACT:
````
//! Delete with crypto-shredding (spec 002 T069; FR-009, FR-010, FR-011, R8, PLAN-16). Inside the
//! delete's one transaction the record's wrapped key is overwritten with zeros, then its key row
//! and its record row are deleted; `secure_delete` (on since T023, checked at open) zeroes the
//! freed space. After the commit the write-ahead log is folded into the store file and truncated,
//! so no copy of the old pages stays in the log (data-model.md record_keys.wrapped_key,
//! record_keys.wrap_nonce, records.content_ct).
//!
//! A checkpoint never waits: while a reader holds the log it fails at once, and the record store
//! retries it before its next write (D56-A). Waiting would hold the delete, which FR-041 forbids
//! during a backup. The failpoints (`delete.*`) are for the crash tests (T067) and compile to
//! nothing without the test-only `failpoints` feature. Nothing here logs.

use crate::log_store::store_failed;
use crate::sql;
use crate::store::BUSY_TIMEOUT_MS;
use meep_core::errors::{Cause, Error};
use meep_core::ids::RecordId;
use rusqlite::{Connection, Transaction};
use std::time::Duration;

/// Overwrite the wrapped key and its nonce with zeros of the same length, in place.
const ZERO_KEY: &str = "UPDATE record_keys SET wrapped_key = zeroblob(length(wrapped_key)),
    wrap_nonce = zeroblob(length(wrap_nonce)) WHERE record_id = ?1";

const DELETE_KEY: &str = "DELETE FROM record_keys WHERE record_id = ?1";

const DELETE_RECORD: &str = "DELETE FROM records WHERE id = ?1";

/// Its first column is 1 when the checkpoint could not finish (a reader holds the log).
const CHECKPOINT: &str = "PRAGMA wal_checkpoint(TRUNCATE)";

/// Destroy record `id`'s key inside `tx`: zeros over the wrapped key, then the row deleted. A record
/// whose key row is already gone (destroyed by restore) is not an error.
pub(crate) fn destroy_key(tx: &Transaction<'_>, id: &RecordId) -> Result<(), Error> {
    failpoint("delete.before_zero")?;
    sql::execute(tx, ZERO_KEY, [id.to_string()]).map_err(|e| store_failed(&e))?;
    failpoint("delete.after_zero")?;
    sql::execute(tx, DELETE_KEY, [id.to_string()]).map_err(|e| store_failed(&e))?;
    Ok(())
}

/// Destroy record `id`'s key, then delete its row, inside `tx`.
pub(crate) fn shred(tx: &Transaction<'_>, id: &RecordId) -> Result<(), Error> {
    destroy_key(tx, id)?;
    sql::execute(tx, DELETE_RECORD, [id.to_string()]).map_err(|e| store_failed(&e))?;
    failpoint("delete.after_rows")
}

/// Fold the write-ahead log into the store file and truncate it, without waiting for readers.
/// `Err` when it could not finish; the busy timeout is put back either way.
pub(crate) fn checkpoint(conn: &Connection) -> Result<(), Error> {
    failpoint("delete.checkpoint")?;
    conn.busy_timeout(Duration::ZERO)
        .map_err(|e| store_failed(&e))?;
    let blocked = sql::query_row(conn, CHECKPOINT, [], |r| r.get::<_, i64>(0));
    conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
        .map_err(|e| store_failed(&e))?;
    match blocked.map_err(|e| store_failed(&e))? {
        0 => Ok(()),
        _ => Err(Error::StoreFailed { cause: Cause::None }),
    }
}

/// A crash-test failpoint (T067); an injected error is a store failure with its I/O kind.
pub(crate) fn failpoint(name: &str) -> Result<(), Error> {
    meep_core::failpoint!(name).map_err(|e| Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    })
}
````

- **S2.8** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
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
````

REPLACE:
````
//!
//! `Records` is the record store (T062): save, update, read, list and delete, each write one
//! transaction holding the record row, its `record_keys` row and its log entries (FR-015,
//! PLAN-18). An update keeps the record's key, so purpose values stay stable for the record
//! (FR-012, T066), and seals the new content with a fresh nonce. Delete destroys the key and the
//! record in `shred.rs` (T069) and logs only the date. `Records` is also the key custody (T068):
//! purpose values and destroying a record's key. After a full delete nothing is kept about the
//! record, so every call for its id is `NotFound`; `RecordKeyDestroyed` is only for a record whose
//! key alone was destroyed (D55-A). The batch (`apply`) comes later (wave 4d2). Nothing here logs;
//! the change log carries the record's alias, never its id or content (FR-048).

use crate::keys::{self, Subkey};
use crate::lock::StoreLock;
use crate::log_store::{self, NewEntry, store_failed};
use crate::shred;
use crate::sql;
````

- **S2.9** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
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

REPLACE:
````
use meep_core::ports::{
    Actor, ApplyError, Change, Envelope, Event, EventKind, KeyCustody, Outcome, Provenance, Record,
    RecordStore,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use subtle::ConstantTimeEq;
use time::{Duration, OffsetDateTime, Time, UtcOffset};
use zeroize::{ZeroizeOnDrop, Zeroizing};
````

- **S2.10** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        self.0.as_slice().ct_eq(other.0.as_slice()).into()
    }
````

REPLACE:
````
        self.0.as_slice().ct_eq(other.0.as_slice()).into()
    }

    /// The raw bytes, for the crate's own derivation only (purpose values, T068).
    pub(crate) fn expose(&self) -> &[u8; 32] {
        &self.0
    }
````

- **S2.11** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

/// How many aliases are drawn before a save gives up (D43-A). With 25^8 aliases a second draw is
````

REPLACE:
````

const SELECT_ALIAS: &str = "SELECT alias FROM records WHERE id = ?1";

const SELECT_KEY: &str = "SELECT k.wrapped_key, k.wrap_nonce
    FROM records r LEFT JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1";

/// How many aliases are drawn before a save gives up (D43-A). With 25^8 aliases a second draw is
````

- **S2.12** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    left_out: AtomicU64,
    _lock: Option<StoreLock>,
````

REPLACE:
````
    left_out: AtomicU64,
    checkpoint_owed: AtomicBool,
    checkpoints_failed: AtomicU64,
    _lock: Option<StoreLock>,
````

- **S2.13** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
            left_out: AtomicU64::new(0),
            _lock: lock,
````

REPLACE:
````
            left_out: AtomicU64::new(0),
            checkpoint_owed: AtomicBool::new(false),
            checkpoints_failed: AtomicU64::new(0),
            _lock: lock,
````

- **S2.14** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        self.left_out.fetch_add(1, Ordering::Relaxed);
    }
````

REPLACE:
````
        self.left_out.fetch_add(1, Ordering::Relaxed);
    }

    /// How many checkpoints after a delete or a destroyed key could not finish since this record
    /// store was made, retries included (D56-A). A count only. The Diagnostic log reports it once
    /// it exists (T133).
    pub fn checkpoints_failed(&self) -> u64 {
        self.checkpoints_failed.load(Ordering::Relaxed)
    }

    /// Fold and truncate the write-ahead log after a delete. One that cannot finish is owed and
    /// counted, never a failure of the committed change (D56-A).
    fn checkpoint(&self, conn: &Connection) {
        let done = shred::checkpoint(conn).is_ok();
        self.checkpoint_owed.store(!done, Ordering::Relaxed);
        if !done {
            self.checkpoints_failed.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Before each write, retry a checkpoint that is owed (D56-A). When the store closes, SQLite's
    /// own checkpoint folds the log in.
    fn settle(&self, conn: &Connection) {
        if self.checkpoint_owed.load(Ordering::Relaxed) {
            self.checkpoint(conn);
        }
    }
````

- **S2.15** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
            updated_at: parse_rfc3339(&row.updated_at).ok()?,
        })
````

REPLACE:
````
            updated_at: parse_rfc3339(&row.updated_at).ok()?,
        })
    }

    /// Record `id`'s alias: `NotFound` when there is no record, `Unreadable { id }` when the stored
    /// alias is not one.
    fn alias(&self, conn: &Connection, id: RecordId) -> Result<Alias, Error> {
        let stored: String = sql::query_row(conn, SELECT_ALIAS, [id.to_string()], |r| r.get(0))
            .optional()
            .map_err(|e| store_failed(&e))?
            .ok_or(Error::NotFound)?;
        Alias::from_stored(&stored).ok_or(Error::Unreadable { id })
    }

    /// Record `id`'s wrapped key: `NotFound` when there is no record, `RecordKeyDestroyed` when the
    /// record is there without its key (D55-A).
    fn wrapped_key(&self, conn: &Connection, id: RecordId) -> Result<WrappedRecordKey, Error> {
        let (key, nonce) = sql::query_row(conn, SELECT_KEY, [id.to_string()], |r| {
            Ok((
                r.get::<_, Option<Vec<u8>>>(0)?,
                r.get::<_, Option<Vec<u8>>>(1)?,
            ))
        })
        .optional()
        .map_err(|e| store_failed(&e))?
        .ok_or(Error::NotFound)?;
        if key.is_none() && nonce.is_none() {
            return Err(Error::RecordKeyDestroyed);
        }
        let unreadable = || Error::Unreadable { id };
        Ok(WrappedRecordKey {
            wrapped_key: fixed(key).ok_or_else(unreadable)?,
            wrap_nonce: fixed(nonce).ok_or_else(unreadable)?,
        })
````

- **S2.16** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        let stamp = stamp(now)?;
        let mut store = self.store()?;
        let tx = store
            .conn_mut()
````

REPLACE:
````
        let stamp = stamp(now)?;
        let mut store = self.store()?;
        self.settle(store.conn_mut());
        let tx = store
            .conn_mut()
````

- **S2.17** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        let mut store = self.store()?;
        let tx = store
````

REPLACE:
````
        let mut store = self.store()?;
        self.settle(store.conn_mut());
        let tx = store
````

- **S2.18** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

    /// Not yet: delete with crypto-shredding is Phase 5 (T069). Until then it is refused, so no
    /// record is ever removed without its key being destroyed (D48-A, FR-010).
    fn delete(&self, _id: RecordId, _events: Vec<Event>) -> Result<(), Error> {
        self.writable()?;
        Err(Error::StoreFailed { cause: Cause::None })
    }
````

REPLACE:
````

    /// One transaction: the record's key is zeroed and deleted, the record is deleted, and
    /// `record_deleted` and the feature's events are appended with the date only (T069; FR-010,
    /// FR-011, R8). The stored address is not checked: FOUND-13 item 4 names save and update, and
    /// a record must stay deletable whatever is registered. Then the log is checkpointed (D56-A).
    fn delete(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error> {
        self.writable()?;
        let mut store = self.store()?;
        self.settle(store.conn_mut());
        let tx = store
            .conn_mut()
            .transaction()
            .map_err(|e| store_failed(&e))?;
        let alias = self.alias(&tx, id)?;
        self.registry()?.check_events(&events)?;
        shred::shred(&tx, &id)?;
        // Only the date is kept for a deletion (FR-011, R8).
        let date = self.now().replace_time(Time::MIDNIGHT);
        append_entries(&tx, date, &alias, "record_deleted", Vec::new(), events)?;
        shred::failpoint("delete.after_log")?;
        tx.commit().map_err(|e| store_failed(&e))?;
        self.checkpoint(store.conn_mut());
        Ok(())
    }
````

- **S2.19** In `crates/meep-storage/src/records.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        Err(ApplyError { index: None, error })
    }
````

REPLACE:
````
        Err(ApplyError { index: None, error })
    }
}

impl KeyCustody for Records {
    /// HMAC-SHA-256 under the record key's purpose subkey (`keys::purpose_value`, T068).
    /// `RecordKeyDestroyed` once the key alone was destroyed; `NotFound` after a delete (D55-A).
    fn purpose_value(
        &self,
        record: RecordId,
        purpose: &str,
        input: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let mut store = self.store()?;
        let wrapped = self.wrapped_key(store.conn_mut(), record)?;
        let key = unwrap_key(&self.wrap_subkey, &record, &wrapped)?;
        keys::purpose_value(&key, purpose, input)
    }

    /// Zero and delete the record's key, leaving its row, in one transaction (the restore path,
    /// FR-010). A key already destroyed is not an error. No log entry: the caller logs.
    fn destroy_record_key(&self, record: RecordId) -> Result<(), Error> {
        self.writable()?;
        let mut store = self.store()?;
        self.settle(store.conn_mut());
        let tx = store
            .conn_mut()
            .transaction()
            .map_err(|e| store_failed(&e))?;
        self.alias(&tx, record)?;
        shred::destroy_key(&tx, &record)?;
        tx.commit().map_err(|e| store_failed(&e))?;
        self.checkpoint(store.conn_mut());
        Ok(())
    }
````

- **S2.20** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//! rules as the real store: an envelope on every record, addresses checked, stale updates
//! refused, delete destroys the key, an append-only log with registered kinds and no content,
//! read-only mode, and all-or-nothing writes and batches. Kinds and addresses are checked by the
````

REPLACE:
````
//! rules as the real store: an envelope on every record, addresses checked, stale updates
//! refused, delete destroys the key and keeps nothing about the record (D55-A), an append-only log with registered kinds and no content,
//! read-only mode, and all-or-nothing writes and batches. Kinds and addresses are checked by the
````

- **S2.21** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
````

REPLACE:
````
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ops::Range;
````

- **S2.22** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    keys: BTreeMap<RecordId, [u8; 32]>,
    destroyed: BTreeSet<RecordId>,
    registry: Registry,
````

REPLACE:
````
    keys: BTreeMap<RecordId, [u8; 32]>,
    registry: Registry,
````

- **S2.23** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
                keys: BTreeMap::new(),
                destroyed: BTreeSet::new(),
                registry: Registry::new(),
````

REPLACE:
````
                keys: BTreeMap::new(),
                registry: Registry::new(),
````

- **S2.24** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
                self.push_events(date_only, &alias, events);
                self.records.remove(&id);
                self.keys.remove(&id);
                self.destroyed.insert(id);
                Ok(last)
````

REPLACE:
````
                self.push_events(date_only, &alias, events);
                // Nothing is kept about a deleted record: every later call for it is `NotFound`
                // (D55-A).
                self.records.remove(&id);
                self.keys.remove(&id);
                Ok(last)
````

- **S2.25** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        let Some(key) = state.keys.get(&record) else {
            return Err(if state.destroyed.contains(&record) {
                Error::RecordKeyDestroyed
````

REPLACE:
````
        let Some(key) = state.keys.get(&record) else {
            // The key alone was destroyed (restore) while the record is still there (D55-A).
            return Err(if state.records.contains_key(&record) {
                Error::RecordKeyDestroyed
````

- **S2.26** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        }
        if state.keys.remove(&record).is_some() {
            state.destroyed.insert(record);
            Ok(())
        } else if state.destroyed.contains(&record) {
            Ok(())
````

REPLACE:
````
        }
        state.keys.remove(&record);
        if state.records.contains_key(&record) {
            Ok(())
````

- **S2.27** Build once so `Cargo.lock` takes the new dependency: `git diff --stat -- Cargo.lock` then shows exactly `1 insertion(+)` (the line `"hmac",` in the `meep-storage` package's dependencies). No other lock line changes.
- **S2.28** Second side. Report each result line.
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test delete --test destruction_scan --test purpose_value`: delete `6`, destruction_scan `1`, purpose_value `3` passed, 0 failed.
  - With `--features plaintext-test-store`: delete `8`, destruction_scan `3`, purpose_value `4` passed.
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features failpoints --test crash`: `9` passed.
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --features testing --test fakes`: `23` passed.
- **S2.29** Commit S2 as one commit with the subject `Delete: crypto-shredding, purpose values and key custody (002:T068, T069; FR-010, FR-011, FR-012, D55-A, D56-A)`. No trailers.

## S3. Tasks (T064 to T069 ticked; T068 and T069 noted)

- **S3.1** In `specs/002-foundation/tasks.md`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````

- [ ] T064 [P] [US3] Write failing tests in `crates/meep-storage/tests/delete.rs`: after delete the content cannot be read by any feature; the log shows only `record_deleted`, the record alias and the date; deleting an unknown id returns `NotFound`; a read-only store refuses (FR-010, FR-011, R8)
- [ ] T065 [P] [US3] Write failing raw-byte tests in `crates/meep-storage/tests/destruction_scan.rs` using the scan helper: after delete, neither the sentinel content nor the fake record key appears in the database file, its write-ahead log or its free pages; the encrypted store has no key row for the record; the log is checkpointed and truncated (SC-002, FR-010, PLAN-16)
- [ ] T066 [P] [US3] Write failing tests in `crates/meep-storage/tests/purpose_value.rs`: a purpose value is stable for the same record, purpose and input, differs by purpose, is non-reversible, and after the record key is destroyed the call returns `RecordKeyDestroyed` and no earlier value can be recomputed (FR-012, NAMES-02, PLAN-15)
- [ ] T067 [P] [US3] Write failing crash tests in `crates/meep-storage/tests/crash/delete.rs`: terminating the process at each failpoint during a delete, and injecting disk-full and permission-denied errors, leaves either the full record or nothing, never a half-deleted state, and never a log entry without the deletion (FR-015, SC-005)
- [ ] T068 [US3] Implement `KeyCustody::purpose_value` and `destroy_record_key` in `crates/meep-storage/src/keys.rs`: HKDF of the record key with `meep/purpose/<purpose>`; `destroy_record_key` is used only by delete and restore; cite data-model.md record_keys.wrapped_key (FR-012, FR-025, PLAN-15)
- [ ] T069 [US3] Implement delete with crypto-shredding in `crates/meep-storage/src/shred.rs`: one transaction that overwrites the wrapped-key row with zeros, deletes it, deletes the record and appends `record_deleted`, then checkpoints and truncates the write-ahead log, with `secure_delete` on; cite data-model.md record_keys.wrapped_key, record_keys.wrap_nonce, records.content_ct, change_log.kind (FR-009, FR-010, FR-011, R8, PLAN-16) **[UNBLOCKS 001]**
- [ ] T070 [US3] Run the acceptance feature `tests/acceptance/features/deletion.feature` (Story 3 scenarios 1 to 5) and quickstart scenarios 7 to 9; document in `docs/` the limits stated in FR-010 (copies outside Meep and earlier backups cannot be recalled); fix until green (SC-002) Also list what survives in the change log after a deletion: the earlier entries for that record keep its alias, address, event kinds, changed part roles and positions, and dates; the deletion entry holds only the fact and the date; part roles such as `particle` can hint at a naming tradition (LOG-02, FR-011).
````

REPLACE:
````

- [x] T064 [P] [US3] Write failing tests in `crates/meep-storage/tests/delete.rs`: after delete the content cannot be read by any feature; the log shows only `record_deleted`, the record alias and the date; deleting an unknown id returns `NotFound`; a read-only store refuses (FR-010, FR-011, R8)
- [x] T065 [P] [US3] Write failing raw-byte tests in `crates/meep-storage/tests/destruction_scan.rs` using the scan helper: after delete, neither the sentinel content nor the fake record key appears in the database file, its write-ahead log or its free pages; the encrypted store has no key row for the record; the log is checkpointed and truncated (SC-002, FR-010, PLAN-16)
- [x] T066 [P] [US3] Write failing tests in `crates/meep-storage/tests/purpose_value.rs`: a purpose value is stable for the same record, purpose and input, differs by purpose, is non-reversible, and after the record key is destroyed the call returns `RecordKeyDestroyed` and no earlier value can be recomputed (FR-012, NAMES-02, PLAN-15)
- [x] T067 [P] [US3] Write failing crash tests in `crates/meep-storage/tests/crash/delete.rs`: terminating the process at each failpoint during a delete, and injecting disk-full and permission-denied errors, leaves either the full record or nothing, never a half-deleted state, and never a log entry without the deletion (FR-015, SC-005)
- [x] T068 [US3] Implement `KeyCustody::purpose_value` and `destroy_record_key` in `crates/meep-storage/src/keys.rs`: HKDF of the record key with `meep/purpose/<purpose>`; `destroy_record_key` is used only by delete and restore; cite data-model.md record_keys.wrapped_key (FR-012, FR-025, PLAN-15)
  - **Note 2026-12-05 (orchestrator, reversible):** the derivation is `keys::purpose_value` (HMAC-SHA-256 of the input under the HKDF purpose subkey); `Records` implements `KeyCustody` in `records.rs` because it holds the store and the record-wrapping subkey (directive `Meep-Directive-ORC_2026-12-05_0555-CT`). After a delete nothing is kept about the record, so the call is `NotFound`; `RecordKeyDestroyed` is only for a record whose key alone was destroyed (D55-A). The fake follows.
- [x] T069 [US3] Implement delete with crypto-shredding in `crates/meep-storage/src/shred.rs`: one transaction that overwrites the wrapped-key row with zeros, deletes it, deletes the record and appends `record_deleted`, then checkpoints and truncates the write-ahead log, with `secure_delete` on; cite data-model.md record_keys.wrapped_key, record_keys.wrap_nonce, records.content_ct, change_log.kind (FR-009, FR-010, FR-011, R8, PLAN-16) **[UNBLOCKS 001]**
  - **Note 2026-12-05 (orchestrator, reversible):** done in `shred.rs`, called by `Records::delete` (directive `Meep-Directive-ORC_2026-12-05_0555-CT`). The deletion entry and the feature's events carry the date only. The stored address is not checked on delete (FOUND-13 item 4 names save and update). The checkpoint never waits for a reader (FR-041); one that cannot finish is owed, retried before the next write and counted in `Records::checkpoints_failed` (D56-A).
- [ ] T070 [US3] Run the acceptance feature `tests/acceptance/features/deletion.feature` (Story 3 scenarios 1 to 5) and quickstart scenarios 7 to 9; document in `docs/` the limits stated in FR-010 (copies outside Meep and earlier backups cannot be recalled); fix until green (SC-002) Also list what survives in the change log after a deletion: the earlier entries for that record keep its alias, address, event kinds, changed part roles and positions, and dates; the deletion entry holds only the fact and the date; part roles such as `particle` can hint at a naming tradition (LOG-02, FR-011).
````

- **S3.2** Commit S3 as one commit with the subject `Docs: delete tasks (002:T064 to T069; D55-A, D56-A)`. No trailers.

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-core/src/testing.rs crates/meep-core/tests/fakes.rs crates/meep-storage/Cargo.toml crates/meep-storage/src/bin/crash_child.rs crates/meep-storage/src/keys.rs crates/meep-storage/src/lib.rs crates/meep-storage/src/records.rs crates/meep-storage/src/shred.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/crash/delete.rs crates/meep-storage/tests/crash/main.rs crates/meep-storage/tests/delete.rs crates/meep-storage/tests/destruction_scan.rs crates/meep-storage/tests/purpose_value.rs crates/meep-storage/tests/record_ops.rs crates/meep-storage/tests/support/mod.rs docs/directives/Meep-Directive-ORC_2026-12-05_0555-CT.md specs/002-foundation/tasks.md " ]
[ "$(git diff --numstat origin/main...HEAD -- Cargo.lock)" = "$(printf '1\t0\tCargo.lock')" ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 285 --workspace
run 128 -p meep-storage --features plaintext-test-store
run 151 -p meep-storage --features in-memory-key-store
run 117 -p meep-storage --features failpoints
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=285`, `passed=128`, `passed=151` and `passed=117`, each with `failed=0`. On the 4d1b base they are 275, 113, 141 and 103. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the owner decisions this directive cites, and the tasks ticked.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
