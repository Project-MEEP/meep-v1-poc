# Meep-Directive-ORC_2026-12-07_1335-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-backup-snapshot` from `origin/main`. Wave 7b2a of spec 002 (Story 5): the store snapshot (T092). Design: `Meep-WDP-7b_2026-12-07_1200-CT`, the 7b2a addendum and its Revision 1 (Executive Coordination's independent review: 1 blocker, 8 should-fix and 3 nits, all folded in) |
| Expected base | `origin/main` at `0c5e8bd` or later. Check F1 to F4 first |
| Owner gate | "7b go" (owner, 2026-12-07, relayed by Executive Coordination). D51-C, D54-A, D56-A, D101-A |
| Not in this directive | The writer (T091 rest) and everything carried with it: steps 1 to 7, verify, READ-ME (D104-A), D103 cleanup, crash tests (D102-A), the D98-A spec Clarification, `E-BACKUP-RECORD-FAILED` and the `unsound_local_offset` CI guard (its own commit, `.github/`). All move to 7b2b, which also waits on D145 (what a snapshot with `left_out > 0` means for a backup) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**What it builds:**
- **`Records::snapshot()`** returns a `StoreSnapshot` (new `crates/meep-storage/src/snapshot.rs`). It opens its own connection with `Store::open_read_only` while holding no lock. Then, under the write mutex, it runs `BEGIN`, reads the log head as the first statement (`log_store::head`, the same read and check as `chain_end`, so a mismatch is `ChainBroken`), takes `as_of`, and releases the mutex. `left_out` is counted once, over every row.
- **Drop:** `ROLLBACK`, close the connection, then `Records::snapshot_closed` retries an owed checkpoint under the mutex (D56-A, D101-A).
- **`Records::with_snapshot_source(dir, DbKey)`:** start-up's `into_records` calls it. `Records::new` is unchanged. A store built without a source returns `StoreFailed`. Only the `DbKey` is held; the root `DataKey` is still dropped after start-up.
- **Shared reads:** the record store's `list` and `read` move into the free functions `list_in` and `read_in` (with the private `envelope_of` and `stored_in`). The record store and the snapshot both call them. The move does not change behaviour, and every existing test passes unchanged.
- **Port:** `Snapshot::left_out()`. The fake gets `FakeSnapshot::set_left_out(n)`. `contracts/ports.md` and `tasks.md` (T092 ticked, with a note) are updated.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.lock` does not change.

## Stop-if facts

- F1. `crates/meep-core/src/fragment.rs` has no `fn left_out`.
- F2. `crates/meep-storage/src/` has no `snapshot.rs`.
- F3. `crates/meep-storage/src/records.rs` has no `fn snapshot` and no `fn with_snapshot_source`.
- F4. `crates/meep-storage/src/log_store.rs` has `pub fn chain_end(tx: &Transaction<'_>)` once.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-07_1335-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/crates/meep-core/tests/snapshot_fake.rs b/crates/meep-core/tests/snapshot_fake.rs
new file mode 100644
index 0000000..b1de86f
--- /dev/null
+++ b/crates/meep-core/tests/snapshot_fake.rs
@@ -0,0 +1,42 @@
+//! The fake snapshot's `left_out` (spec 002 T092; WDP-7b 7b2a revision 1, item 9): zero unless a
+//! test sets a count, so a writer's handling of a snapshot that left records out (D145) can be
+//! tested without a damaged store. Synthetic values only.
+
+#![cfg(feature = "testing")]
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_core::address::Address;
+use meep_core::clock::FixedClock;
+use meep_core::fragment::Snapshot;
+use meep_core::ports::{ChangeLog, Provenance, RecordStore};
+use meep_core::testing::FakeStore;
+use std::sync::Arc;
+use time::macros::datetime;
+
+const ADDR: &str = "Alpha.Meep.Personal.Notes.Sample";
+
+fn store() -> FakeStore {
+    let s = FakeStore::new(Arc::new(FixedClock::new(datetime!(2026-12-07 14:00 UTC))));
+    s.register_address(Address::parse(ADDR).unwrap()).unwrap();
+    s.save(ADDR, b"first".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    s
+}
+
+#[test]
+fn a_fake_snapshot_leaves_nothing_out_by_default() {
+    let snapshot = store().snapshot();
+    assert_eq!(snapshot.left_out(), 0);
+    assert_eq!(snapshot.list(None).len(), 1);
+}
+
+#[test]
+fn a_test_can_set_the_count_and_it_stays_the_same() {
+    let mut snapshot = store().snapshot();
+    snapshot.set_left_out(2);
+    assert_eq!(snapshot.left_out(), 2);
+    snapshot.list(None);
+    snapshot.list(Some("Beta"));
+    assert_eq!(snapshot.left_out(), 2);
+}
diff --git a/crates/meep-storage/tests/snapshot.rs b/crates/meep-storage/tests/snapshot.rs
new file mode 100644
index 0000000..8bea6a1
--- /dev/null
+++ b/crates/meep-storage/tests/snapshot.rs
@@ -0,0 +1,313 @@
+//! The store snapshot on a real store (spec 002 T092; FR-041, FOUND-10; WDP-7b, 7b2a addendum and
+//! revision 1). One moment for the head and `as_of`; never blocks a save, even while it opens;
+//! stays the same under concurrent saves and deletes; reads as the record store reads; counts
+//! what it cannot read once (D51-C, D54-A); folds in a delete it held up when it closes (D101-A).
+//! Test 6 (the snapshot's connection cannot write) is a unit test in `src/snapshot.rs`. Synthetic
+//! values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_core::address::Address;
+use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
+use meep_core::errors::{Cause, Error};
+use meep_core::fragment::Snapshot;
+use meep_core::ports::{Envelope, Provenance, RecordStore};
+use meep_storage::keys::DataKey;
+use meep_storage::records::{Access, Records};
+use meep_storage::store::Store;
+use rusqlite::params;
+use std::path::Path;
+use std::sync::Arc;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
+const LATER: &str = "2026-12-07T16:00:00Z";
+
+struct Fixture {
+    records: Records,
+    clock: Arc<FixedClock>,
+    data_key: [u8; 32],
+}
+
+fn fixture(dir: &Path) -> Fixture {
+    let clock = Arc::new(support::clock());
+    let bytes: [u8; 32] = rand::random();
+    let data_key = DataKey::from_bytes(bytes);
+    let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock.clone() as Arc<dyn Clock>,
+        Access::ReadWrite,
+    )
+    .unwrap()
+    .with_snapshot_source(dir, data_key.db_key().unwrap());
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    Fixture {
+        records,
+        clock,
+        data_key: bytes,
+    }
+}
+
+/// Save a record, then damage its authority so it is not what the store writes (D51-C).
+fn plant_unreadable(f: &Fixture, dir: &Path) -> Envelope {
+    let bad = save(&f.records, CONTENT);
+    support::keyed(dir, &f.data_key)
+        .execute(
+            "UPDATE records SET authority = 'full' WHERE id = ?1",
+            params![bad.id.to_string()],
+        )
+        .unwrap();
+    bad
+}
+
+fn wal_len(dir: &Path) -> u64 {
+    std::fs::metadata(dir.join(support::WAL_FILE)).map_or(0, |m| m.len())
+}
+
+fn save(records: &Records, content: &[u8]) -> Envelope {
+    records
+        .save(NOTES, content.to_vec(), Provenance::Entered, vec![])
+        .unwrap()
+}
+
+/// 7b2a test 1: `as_of` and the head are one moment. A save after the snapshot is not in its
+/// list, its head is still the head before that save, and its `as_of` is the clock's time when
+/// it was taken.
+#[test]
+fn as_of_and_the_head_are_fixed_together() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let before = save(&f.records, CONTENT);
+    let taken_at = f.clock.now();
+    let head_before = f.records.read_log(0..u64::MAX).last().unwrap().seq;
+
+    let snapshot = f.records.snapshot().unwrap();
+    f.clock.set(parse_rfc3339(LATER).unwrap());
+    let after = save(&f.records, b"Saved after the snapshot.");
+
+    assert_eq!(snapshot.as_of(), taken_at);
+    assert_eq!(snapshot.list(None), std::slice::from_ref(&before));
+    assert_eq!(snapshot.log_head().unwrap().seq, head_before);
+    assert_eq!(snapshot.read(after.id), Err(Error::NotFound));
+    drop(snapshot);
+
+    let next = f.records.snapshot().unwrap();
+    assert!(next.log_head().unwrap().seq > head_before);
+    assert_eq!(next.as_of(), parse_rfc3339(LATER).unwrap());
+    assert_eq!(next.list(None).len(), 2);
+}
+
+/// 7b2a test 1, the hash: the head's hash is the newest entry's stored hash at that moment.
+#[test]
+fn the_head_carries_the_newest_entry_hash() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    save(&f.records, CONTENT);
+    let conn = support::keyed(dir.path(), &f.data_key);
+    let (seq, hash): (i64, String) = conn
+        .query_row(
+            "SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1",
+            [],
+            |r| Ok((r.get(0)?, r.get(1)?)),
+        )
+        .unwrap();
+    let snapshot = f.records.snapshot().unwrap();
+    let head = snapshot.log_head().unwrap();
+    assert_eq!(head.seq, u64::try_from(seq).unwrap());
+    assert_eq!(head.hash.to_hex(), hash);
+}
+
+/// 7b2a test 2: a save while a snapshot is open commits at once (FR-041, never blocked), and
+/// the record store sees it.
+#[test]
+fn a_save_during_an_open_snapshot_is_not_blocked() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let snapshot = f.records.snapshot().unwrap();
+    let saved = save(&f.records, CONTENT);
+    assert_eq!(f.records.list(None), std::slice::from_ref(&saved));
+    assert_eq!(f.records.read(saved.id).unwrap().content, CONTENT);
+    assert!(snapshot.list(None).is_empty());
+}
+
+/// 7b2a test 3: the snapshot decrypts the same content the record store gives.
+#[test]
+fn read_gives_the_same_record_as_the_record_store() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let saved = save(&f.records, CONTENT);
+    let snapshot = f.records.snapshot().unwrap();
+    assert_eq!(snapshot.read(saved.id), f.records.read(saved.id));
+    assert_eq!(snapshot.read(saved.id).unwrap().content, CONTENT);
+}
+
+/// 7b2a test 4: the account ID is the store header's.
+#[test]
+fn account_id_is_the_header_account_id() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let saved = save(&f.records, CONTENT);
+    let snapshot = f.records.snapshot().unwrap();
+    assert_eq!(snapshot.account_id(), saved.account_id);
+    let conn = support::keyed(dir.path(), &f.data_key);
+    let header: String = conn
+        .query_row("SELECT account_id FROM store_header", [], |r| r.get(0))
+        .unwrap();
+    assert_eq!(snapshot.account_id().to_string(), header);
+}
+
+/// 7b2a test 5 (revision 1 item 6): a row the snapshot cannot read is left out of its list and
+/// counted once, when it is taken, so the count is the same on every call whatever the prefix;
+/// reading it is `Unreadable`.
+#[test]
+fn an_unreadable_row_is_left_out_and_counted_once() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let good = save(&f.records, CONTENT);
+    let bad = plant_unreadable(&f, dir.path());
+    let snapshot = f.records.snapshot().unwrap();
+    assert_eq!(snapshot.left_out(), 1);
+    assert_eq!(snapshot.list(None), [good]);
+    assert_eq!(snapshot.list(Some("Alpha.Meep")).len(), 1);
+    assert!(snapshot.list(Some("Beta")).is_empty());
+    assert_eq!(snapshot.left_out(), 1);
+    assert_eq!(snapshot.read(bad.id), Err(Error::Unreadable { id: bad.id }));
+}
+
+/// Revision 1 item 7: the shared read functions are behaviour-neutral. The record store and the
+/// snapshot list, read and leave out the same on one store, a damaged row included.
+#[test]
+fn the_snapshot_reads_as_the_record_store_reads() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let a = save(&f.records, CONTENT);
+    let b = save(&f.records, b"A second synthetic record.");
+    let bad = plant_unreadable(&f, dir.path());
+    let snapshot = f.records.snapshot().unwrap();
+    let before = f.records.left_out();
+    assert_eq!(snapshot.list(None), f.records.list(None));
+    assert_eq!(f.records.left_out() - before, snapshot.left_out());
+    for id in [a.id, b.id, bad.id] {
+        assert_eq!(snapshot.read(id), f.records.read(id));
+    }
+}
+
+/// Revision 1 item 1: saves on another thread complete while snapshots are being opened and
+/// closed; opening one never holds the write mutex over the key setup.
+#[test]
+fn saves_complete_while_snapshots_are_opened() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    std::thread::scope(|s| {
+        s.spawn(|| {
+            for _ in 0..20 {
+                let snapshot = f.records.snapshot().unwrap();
+                assert_eq!(snapshot.left_out(), 0);
+            }
+        });
+        for _ in 0..20 {
+            save(&f.records, CONTENT);
+        }
+    });
+    assert_eq!(f.records.list(None).len(), 20);
+}
+
+/// Revision 1 items 2 and 8 (test 7): while another thread saves and deletes, the snapshot's ids,
+/// head and contents stay what they were when it was taken.
+#[test]
+fn the_snapshot_holds_still_under_concurrent_saves_and_deletes() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let kept = save(&f.records, CONTENT);
+    let snapshot = f.records.snapshot().unwrap();
+    let ids: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
+    let head = snapshot.log_head();
+    let first = snapshot.read(kept.id).unwrap();
+    std::thread::scope(|s| {
+        s.spawn(|| {
+            for _ in 0..20 {
+                let extra = save(&f.records, b"Churn.");
+                f.records.delete(extra.id, vec![]).unwrap();
+            }
+            f.records.delete(kept.id, vec![]).unwrap();
+        });
+        for _ in 0..20 {
+            let now: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
+            assert_eq!(now, ids);
+            assert_eq!(snapshot.log_head(), head);
+            assert_eq!(snapshot.read(kept.id).unwrap(), first);
+        }
+    });
+    assert_eq!(f.records.read(kept.id), Err(Error::NotFound));
+    assert_eq!(snapshot.read(kept.id).unwrap(), first);
+}
+
+/// Revision 1 item 8 (test 8): a record deleted after the snapshot is still listed and still reads
+/// in it.
+#[test]
+fn a_record_deleted_after_the_snapshot_is_still_in_it() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let saved = save(&f.records, CONTENT);
+    let snapshot = f.records.snapshot().unwrap();
+    f.records.delete(saved.id, vec![]).unwrap();
+    assert_eq!(f.records.read(saved.id), Err(Error::NotFound));
+    assert_eq!(snapshot.list(None), std::slice::from_ref(&saved));
+    assert_eq!(snapshot.read(saved.id).unwrap().content, CONTENT);
+}
+
+/// Revision 1 item 3 (D101-A, FR-010): a delete while a snapshot holds the log open cannot fold
+/// the log in, so the checkpoint is owed; closing the snapshot retries it and the log is emptied.
+#[test]
+fn a_delete_during_a_snapshot_is_folded_in_when_the_snapshot_closes() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let saved = save(&f.records, CONTENT);
+    let failed = f.records.checkpoints_failed();
+    let snapshot = f.records.snapshot().unwrap();
+    f.records.delete(saved.id, vec![]).unwrap();
+    assert_eq!(
+        f.records.checkpoints_failed(),
+        failed + 1,
+        "the open snapshot held it up"
+    );
+    assert!(wal_len(dir.path()) > 0);
+    drop(snapshot);
+    assert_eq!(
+        f.records.checkpoints_failed(),
+        failed + 1,
+        "the retry on close succeeded"
+    );
+    assert_eq!(
+        wal_len(dir.path()),
+        0,
+        "the log was folded in and truncated"
+    );
+}
+
+/// A record store made without a snapshot source refuses to take one.
+#[test]
+fn a_record_store_without_a_source_refuses_a_snapshot() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = Arc::new(support::clock());
+    let data_key = DataKey::from_bytes(rand::random());
+    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock as Arc<dyn Clock>,
+        Access::ReadWrite,
+    )
+    .unwrap();
+    assert!(matches!(
+        records.snapshot(),
+        Err(Error::StoreFailed { cause: Cause::None })
+    ));
+}
````

- **S1.2** Commit S0.1 and S1.1 with the subject `Backup: snapshot tests first (002:T092; FR-041, D51-C, D101-A)`.
- **S1.3** First side: `cargo test -p meep-storage --test snapshot` and `cargo test -p meep-core --features testing --test snapshot_fake` do not compile. The errors name only the missing API: no method `with_snapshot_source` or `snapshot` on `Records`, and no method `left_out` or `set_left_out` on `FakeSnapshot` (every error is `E0599`).

## S2. The snapshot

- **S2.1** Apply:

````diff
diff --git a/crates/meep-core/src/fragment.rs b/crates/meep-core/src/fragment.rs
index c8eb2ff..4feaa88 100644
--- a/crates/meep-core/src/fragment.rs
+++ b/crates/meep-core/src/fragment.rs
@@ -79,6 +79,10 @@ pub trait Snapshot {
     /// The change-log head in the same snapshot (FOUND-10); `None` only when the log is empty,
     /// which a real store never is.
     fn log_head(&self) -> Option<LogHead>;
+
+    /// How many records the snapshot could not read and so left out of `list` (owner decisions
+    /// D51-C, D54-A). The writer decides what a non-zero count means for a backup (D145).
+    fn left_out(&self) -> u64;
 }
 
 /// A problem found in imported data. The restore refusal lists every problem (FR-017). A problem
diff --git a/crates/meep-core/src/testing.rs b/crates/meep-core/src/testing.rs
index ea7e0c1..eba9226 100644
--- a/crates/meep-core/src/testing.rs
+++ b/crates/meep-core/src/testing.rs
@@ -105,6 +105,7 @@ impl FakeStore {
         FakeSnapshot {
             as_of: self.clock.now(),
             state: guard.clone(),
+            left_out: 0,
         }
     }
 
@@ -456,6 +457,15 @@ impl KeyCustody for FakeStore {
 pub struct FakeSnapshot {
     as_of: OffsetDateTime,
     state: State,
+    left_out: u64,
+}
+
+impl FakeSnapshot {
+    /// Make the snapshot report `n` records it could not read, as a real store's snapshot does
+    /// for damaged rows (D51-C), so a writer's handling of a non-zero count can be tested (D145).
+    pub fn set_left_out(&mut self, n: u64) {
+        self.left_out = n;
+    }
 }
 
 impl Snapshot for FakeSnapshot {
@@ -500,6 +510,11 @@ impl Snapshot for FakeSnapshot {
         }
         head
     }
+
+    /// Zero unless a test set a count with `set_left_out`.
+    fn left_out(&self) -> u64 {
+        self.left_out
+    }
 }
 
 /// A synthetic backup fragment (spec 002 T082, owner decision D87-A): plain-text records under one
diff --git a/crates/meep-storage/src/lib.rs b/crates/meep-storage/src/lib.rs
index 3eec6d6..e8916ec 100644
--- a/crates/meep-storage/src/lib.rs
+++ b/crates/meep-storage/src/lib.rs
@@ -12,6 +12,7 @@ pub mod records;
 pub mod recovery;
 mod shred;
 pub mod slots;
+pub mod snapshot;
 pub mod sql;
 pub mod startup;
 pub mod store;
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index 7840d02..b96cf17 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -15,6 +15,7 @@ use meep_core::change_log::{
 use meep_core::clock::{parse_rfc3339, to_rfc3339};
 use meep_core::detail::{DetailKey, DetailValue};
 use meep_core::errors::{Cause, Error};
+use meep_core::fragment::LogHead;
 use meep_core::ports::{Actor, EventKind, LogEntryView, Outcome};
 use rusqlite::types::ValueRef;
 use rusqlite::{Connection, OptionalExtension, Transaction, params};
@@ -147,14 +148,28 @@ pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error
     Ok(sealed)
 }
 
+/// The log head for a snapshot (FOUND-10; T092): the last `change_log` row's `seq` and hash,
+/// read and checked against `change_log_head` exactly as every write checks it (`chain_end`), or
+/// `None` when the log is empty. A head that does not name the last row is `ChainBroken`; one
+/// that is not what the store writes is `StoreFailed`.
+pub(crate) fn head(conn: &Connection) -> Result<Option<LogHead>, Error> {
+    let (next, hash) = chain_end_in(conn)?;
+    Ok(next.checked_sub(1).map(|seq| LogHead { seq, hash }))
+}
+
 /// The next `seq` and the last entry's hash, read inside `tx`, when the head names the last
 /// entry (or the log is empty and has no head). Otherwise the log was cut or changed outside Meep,
 /// and writing would hide that: `ChainBroken` at the position `verify` names (D66-A, D67-A). Every
 /// write checks it first: `append` before it inserts, and destroying a record key, which logs
 /// nothing, before it destroys (contracts/ports.md).
 pub fn chain_end(tx: &Transaction<'_>) -> Result<(u64, ChainHash), Error> {
+    chain_end_in(tx)
+}
+
+/// `chain_end` on any connection, so the snapshot reads the head exactly as a write does.
+fn chain_end_in(conn: &Connection) -> Result<(u64, ChainHash), Error> {
     let last: Option<(i64, String)> =
-        sql::query_row(tx, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
+        sql::query_row(conn, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
             .optional()
             .map_err(|e| store_failed(&e))?;
     let unreadable = Error::StoreFailed { cause: Cause::None };
@@ -169,7 +184,7 @@ pub fn chain_end(tx: &Transaction<'_>) -> Result<(u64, ChainHash), Error> {
             (next, hash)
         }
     };
-    match head_break(read_head(tx)?, next, last_hash) {
+    match head_break(read_head(conn)?, next, last_hash) {
         None => Ok((next, last_hash)),
         Some(first_seq) => Err(Error::ChainBroken { first_seq }),
     }
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 26bb767..eaab8dd 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -25,8 +25,9 @@ use crate::keys::{self, Subkey};
 use crate::lock::StoreLock;
 use crate::log_store::{self, NewEntry, store_failed};
 use crate::shred;
+use crate::snapshot::StoreSnapshot;
 use crate::sql;
-use crate::store::Store;
+use crate::store::{DbKey, Store};
 use chacha20poly1305::aead::{AeadInOut, KeyInit};
 use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
 use meep_core::address::Address;
@@ -44,6 +45,7 @@ use meep_core::ports::{
 use rusqlite::{Connection, OptionalExtension, Transaction, params};
 use std::fmt;
 use std::ops::Range;
+use std::path::{Path, PathBuf};
 use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
 use std::sync::{Arc, Mutex, MutexGuard};
 use subtle::ConstantTimeEq;
@@ -321,9 +323,17 @@ pub struct Records {
     left_out: AtomicU64,
     checkpoint_owed: AtomicBool,
     checkpoints_failed: AtomicU64,
+    snapshot_source: Option<SnapshotSource>,
     _lock: Option<StoreLock>,
 }
 
+/// What `Records::snapshot` needs to open its own read-only connection: the store folder and the
+/// database key (WDP-7b, 7b2a addendum). The key is already in the process for the session.
+struct SnapshotSource {
+    dir: PathBuf,
+    key: DbKey,
+}
+
 impl Records {
     /// The record store over `store`, whose records are wrapped under `wrap_subkey`.
     pub fn new(
@@ -357,12 +367,64 @@ impl Records {
             // owes a checkpoint (D56-A) and tries it as it opens, without waiting (D71-A, FR-041).
             checkpoint_owed: AtomicBool::new(access == Access::ReadWrite),
             checkpoints_failed: AtomicU64::new(0),
+            snapshot_source: None,
             _lock: lock,
         };
         records.settle(records.store()?.conn_mut());
         Ok(records)
     }
 
+    /// The same record store, able to take snapshots of the store in `dir` opened with `key`
+    /// (T092). Start-up gives every record store this; one made without it refuses `snapshot`.
+    pub fn with_snapshot_source(mut self, dir: &Path, key: DbKey) -> Records {
+        self.snapshot_source = Some(SnapshotSource {
+            dir: dir.to_path_buf(),
+            key,
+        });
+        self
+    }
+
+    /// One consistent, read-only view of the store at one moment (T092; FR-041, FOUND-10; WDP-7b
+    /// 7b2a, revision 1). Its own read-only connection is opened first, with no lock held, so
+    /// the key setup and proof reads never hold up a save (item 1). Then, under the write mutex,
+    /// the read transaction begins, the log head is its first read, which pins the transaction's
+    /// view under WAL (item 2), and the clock gives `as_of`; no commit falls between them. Every
+    /// later read uses that connection and that transaction until the snapshot is dropped. The
+    /// account ID is the record store's own, fixed for the store (item 12). `left_out` is counted
+    /// once, here, over every row (item 6). A record store made without a snapshot source refuses
+    /// with `StoreFailed`.
+    pub fn snapshot(&self) -> Result<StoreSnapshot<'_>, Error> {
+        let source = self
+            .snapshot_source
+            .as_ref()
+            .ok_or(Error::StoreFailed { cause: Cause::None })?;
+        let store = Store::open_read_only(&source.dir, &source.key)?;
+        let (head, as_of) = {
+            let _writes = self.store()?;
+            sql::execute_batch(store.conn(), "BEGIN").map_err(|e| store_failed(&e))?;
+            (log_store::head(store.conn())?, self.now())
+        };
+        let left_out = AtomicU64::new(0);
+        list_in(self.account_id, store.conn(), None, &left_out);
+        Ok(StoreSnapshot::new(
+            self,
+            &self.wrap_subkey,
+            self.account_id,
+            store,
+            as_of,
+            head,
+            left_out.into_inner(),
+        ))
+    }
+
+    /// A snapshot has closed: retry an owed checkpoint once, without waiting, as before each write
+    /// (D56-A, D101-A), so a record deleted while the snapshot held the log open is folded in now.
+    pub(crate) fn snapshot_closed(&self) {
+        if let Ok(store) = self.store() {
+            self.settle(store.conn());
+        }
+    }
+
     /// Declare an address a feature owns (FOUND-13).
     pub fn register_address(&self, address: Address) -> Result<(), Error> {
         self.registry()?.register_address(&address)
@@ -661,17 +723,7 @@ impl Records {
 
     /// The envelope of a row, or `None` when any field is not what the store writes (D51-C).
     fn envelope(&self, id: RecordId, row: &EnvelopeRow) -> Option<Envelope> {
-        if row.authority != AUTHORITY {
-            return None;
-        }
-        Some(Envelope {
-            id,
-            account_id: self.account_id,
-            address: Address::parse(&row.address).ok()?,
-            provenance: Provenance::from_stored(&row.provenance)?,
-            created_at: parse_rfc3339(&row.created_at).ok()?,
-            updated_at: parse_rfc3339(&row.updated_at).ok()?,
-        })
+        envelope_of(self.account_id, id, row)
     }
 
     /// Record `id`'s alias: `NotFound` when there is no record, `Unreadable { id }` when the stored
@@ -709,36 +761,7 @@ impl Records {
     /// Record `id`'s row as stored: `NotFound` when there is none, `Unreadable { id }` when it is
     /// not what the store writes.
     fn stored(&self, conn: &Connection, id: RecordId) -> Result<Stored, Error> {
-        let row = sql::query_row(conn, SELECT_RECORD, [id.to_string()], |r| {
-            Ok(StoredRow {
-                alias: r.get(0)?,
-                envelope: EnvelopeRow::read(r)?,
-                content_ct: r.get(6)?,
-                content_nonce: r.get(7)?,
-                wrapped_key: r.get(8)?,
-                wrap_nonce: r.get(9)?,
-            })
-        })
-        .optional()
-        .map_err(|e| store_failed(&e))?
-        .ok_or(Error::NotFound)?;
-        let unreadable = || Error::Unreadable { id };
-        let envelope = self.envelope(id, &row.envelope).ok_or_else(unreadable)?;
-        let alias = Alias::from_stored(&row.alias).ok_or_else(unreadable)?;
-        let wrapped = WrappedRecordKey {
-            wrapped_key: fixed(row.wrapped_key).ok_or_else(unreadable)?,
-            wrap_nonce: fixed(row.wrap_nonce).ok_or_else(unreadable)?,
-        };
-        let sealed = SealedContent {
-            content_ct: row.content_ct,
-            content_nonce: fixed(Some(row.content_nonce)).ok_or_else(unreadable)?,
-        };
-        Ok(Stored {
-            alias,
-            envelope,
-            wrapped,
-            sealed,
-        })
+        stored_in(self.account_id, conn, id)
     }
 }
 
@@ -792,41 +815,24 @@ impl RecordStore for Records {
     }
 
     fn read(&self, id: RecordId) -> Result<Record, Error> {
-        let mut store = self.store()?;
-        let stored = self.stored(store.conn_mut(), id)?;
-        let key = unwrap_key(&self.wrap_subkey, &id, &stored.wrapped)?;
-        let content = open_content(&key, &id, &stored.envelope.address, &stored.sealed)?;
-        Ok(Record {
-            envelope: stored.envelope,
-            content,
-        })
+        let store = self.store()?;
+        read_in(&self.wrap_subkey, self.account_id, store.conn(), id)
     }
 
     /// Envelopes ordered by `created_at`, then `id` (D49-A). A row that cannot be read as an
     /// envelope is left out, and a store that cannot be queried lists nothing; each is counted
     /// (`left_out`, D51-C, D54-A).
     fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
-        let Ok(mut store) = self.store() else {
-            self.count_left_out();
-            return Vec::new();
-        };
-        let rows = sql::query_rows(store.conn_mut(), SELECT_ENVELOPES, [], |r| {
-            Ok((r.get::<_, String>(0)?, EnvelopeRow::read(r)?))
-        });
-        let Ok(rows) = rows else {
+        let Ok(store) = self.store() else {
             self.count_left_out();
             return Vec::new();
         };
-        let mut envelopes = Vec::with_capacity(rows.len());
-        for (id, row) in &rows {
-            match id.parse().ok().and_then(|id| self.envelope(id, row)) {
-                Some(envelope) => envelopes.push(envelope),
-                None => self.count_left_out(),
-            }
-        }
-        envelopes.retain(|e| address_prefix.is_none_or(|p| e.address.has_prefix(p)));
-        envelopes.sort_by_key(|e| (e.created_at, e.id));
-        envelopes
+        list_in(
+            self.account_id,
+            store.conn(),
+            address_prefix,
+            &self.left_out,
+        )
     }
 
     /// One transaction: the record's key is zeroed and deleted, the record is deleted, and
@@ -1024,6 +1030,109 @@ struct Stored {
     sealed: SealedContent,
 }
 
+/// The envelope of a row, or `None` when any field is not what the store writes (D51-C). Shared
+/// by the record store and the snapshot (T092), so both read a row the same way.
+fn envelope_of(account_id: AccountId, id: RecordId, row: &EnvelopeRow) -> Option<Envelope> {
+    if row.authority != AUTHORITY {
+        return None;
+    }
+    Some(Envelope {
+        id,
+        account_id,
+        address: Address::parse(&row.address).ok()?,
+        provenance: Provenance::from_stored(&row.provenance)?,
+        created_at: parse_rfc3339(&row.created_at).ok()?,
+        updated_at: parse_rfc3339(&row.updated_at).ok()?,
+    })
+}
+
+/// Record `id`'s row as stored: `NotFound` when there is none, `Unreadable { id }` when it is
+/// not what the store writes. Shared by the record store and the snapshot (T092).
+fn stored_in(account_id: AccountId, conn: &Connection, id: RecordId) -> Result<Stored, Error> {
+    let row = sql::query_row(conn, SELECT_RECORD, [id.to_string()], |r| {
+        Ok(StoredRow {
+            alias: r.get(0)?,
+            envelope: EnvelopeRow::read(r)?,
+            content_ct: r.get(6)?,
+            content_nonce: r.get(7)?,
+            wrapped_key: r.get(8)?,
+            wrap_nonce: r.get(9)?,
+        })
+    })
+    .optional()
+    .map_err(|e| store_failed(&e))?
+    .ok_or(Error::NotFound)?;
+    let unreadable = || Error::Unreadable { id };
+    let envelope = envelope_of(account_id, id, &row.envelope).ok_or_else(unreadable)?;
+    let alias = Alias::from_stored(&row.alias).ok_or_else(unreadable)?;
+    let wrapped = WrappedRecordKey {
+        wrapped_key: fixed(row.wrapped_key).ok_or_else(unreadable)?,
+        wrap_nonce: fixed(row.wrap_nonce).ok_or_else(unreadable)?,
+    };
+    let sealed = SealedContent {
+        content_ct: row.content_ct,
+        content_nonce: fixed(Some(row.content_nonce)).ok_or_else(unreadable)?,
+    };
+    Ok(Stored {
+        alias,
+        envelope,
+        wrapped,
+        sealed,
+    })
+}
+
+/// Record `id` decrypted: its row read with `stored_in`, its key unwrapped under `wrap_subkey`,
+/// its content opened. Shared by the record store and the snapshot (T092).
+pub(crate) fn read_in(
+    wrap_subkey: &Subkey,
+    account_id: AccountId,
+    conn: &Connection,
+    id: RecordId,
+) -> Result<Record, Error> {
+    let stored = stored_in(account_id, conn, id)?;
+    let key = unwrap_key(wrap_subkey, &id, &stored.wrapped)?;
+    let content = open_content(&key, &id, &stored.envelope.address, &stored.sealed)?;
+    Ok(Record {
+        envelope: stored.envelope,
+        content,
+    })
+}
+
+/// Envelopes ordered by `created_at`, then `id` (D49-A). A row that cannot be read as an envelope
+/// is left out, and a query that fails lists nothing; each adds one to `left_out` (D51-C,
+/// D54-A). Shared by the record store and the snapshot (T092).
+pub(crate) fn list_in(
+    account_id: AccountId,
+    conn: &Connection,
+    address_prefix: Option<&str>,
+    left_out: &AtomicU64,
+) -> Vec<Envelope> {
+    let count = || {
+        left_out.fetch_add(1, Ordering::Relaxed);
+    };
+    let rows = sql::query_rows(conn, SELECT_ENVELOPES, [], |r| {
+        Ok((r.get::<_, String>(0)?, EnvelopeRow::read(r)?))
+    });
+    let Ok(rows) = rows else {
+        count();
+        return Vec::new();
+    };
+    let mut envelopes = Vec::with_capacity(rows.len());
+    for (id, row) in &rows {
+        match id
+            .parse()
+            .ok()
+            .and_then(|id| envelope_of(account_id, id, row))
+        {
+            Some(envelope) => envelopes.push(envelope),
+            None => count(),
+        }
+    }
+    envelopes.retain(|e| address_prefix.is_none_or(|p| e.address.has_prefix(p)));
+    envelopes.sort_by_key(|e| (e.created_at, e.id));
+    envelopes
+}
+
 /// The foundation's entry for the change, then the feature's events in the order given, all with
 /// the record's alias (FOUND-08, FR-048).
 fn append_entries(
diff --git a/crates/meep-storage/src/snapshot.rs b/crates/meep-storage/src/snapshot.rs
new file mode 100644
index 0000000..5c17a2a
--- /dev/null
+++ b/crates/meep-storage/src/snapshot.rs
@@ -0,0 +1,153 @@
+//! The store snapshot (spec 002 T092; FR-041, FOUND-10): one consistent, read-only view of the
+//! store at one moment, which the owner backup reads (WDP-7b, 7b2a addendum and revision 1).
+//!
+//! `Records::snapshot` opens it on its own read-only connection with no lock held, then fixes its
+//! moment under the record store's write mutex: the read transaction begins and its first read is
+//! the log head, so the head and `as_of` belong to one moment and no commit falls between them.
+//! Every read uses that connection and that transaction until the snapshot is dropped. Reads use
+//! the record store's own read functions (`list_in`, `read_in`), so a row reads the same way in
+//! both. Rows the snapshot cannot read are left out of `list`; `left_out` is their number, counted
+//! once when the snapshot is taken, so it is the same on every call (D51-C, D54-A). What a
+//! non-zero count means for a backup is the writer's decision (D145). On drop the read
+//! transaction ends, the connection closes, and the record store retries an owed checkpoint
+//! (D56-A, D101-A). Nothing here logs.
+
+use crate::keys::Subkey;
+use crate::records::{Records, list_in, read_in};
+use crate::sql;
+use crate::store::Store;
+use meep_core::errors::{Cause, Error};
+use meep_core::fragment::{LogHead, Snapshot};
+use meep_core::ids::{AccountId, RecordId};
+use meep_core::ports::{Envelope, Record};
+use std::sync::atomic::AtomicU64;
+use time::OffsetDateTime;
+
+/// A read transaction on a read-only connection, held open until the snapshot is dropped.
+pub struct StoreSnapshot<'a> {
+    records: &'a Records,
+    wrap_subkey: &'a Subkey,
+    account_id: AccountId,
+    /// `None` only while the snapshot is being dropped.
+    store: Option<Store>,
+    as_of: OffsetDateTime,
+    head: Option<LogHead>,
+    left_out: u64,
+}
+
+impl<'a> StoreSnapshot<'a> {
+    /// A snapshot over `store`, whose read transaction has already begun, with the head and
+    /// `as_of` read at its moment and `left_out` counted in it (`Records::snapshot`).
+    pub(crate) fn new(
+        records: &'a Records,
+        wrap_subkey: &'a Subkey,
+        account_id: AccountId,
+        store: Store,
+        as_of: OffsetDateTime,
+        head: Option<LogHead>,
+        left_out: u64,
+    ) -> StoreSnapshot<'a> {
+        StoreSnapshot {
+            records,
+            wrap_subkey,
+            account_id,
+            store: Some(store),
+            as_of,
+            head,
+            left_out,
+        }
+    }
+
+    fn store(&self) -> Result<&Store, Error> {
+        self.store
+            .as_ref()
+            .ok_or(Error::StoreFailed { cause: Cause::None })
+    }
+}
+
+impl Snapshot for StoreSnapshot<'_> {
+    fn as_of(&self) -> OffsetDateTime {
+        self.as_of
+    }
+
+    /// The snapshot's readable envelopes. Its own count is fixed when it is taken, so this call
+    /// counts into a throwaway counter.
+    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
+        let Ok(store) = self.store() else {
+            return Vec::new();
+        };
+        list_in(
+            self.account_id,
+            store.conn(),
+            address_prefix,
+            &AtomicU64::new(0),
+        )
+    }
+
+    fn read(&self, id: RecordId) -> Result<Record, Error> {
+        read_in(self.wrap_subkey, self.account_id, self.store()?.conn(), id)
+    }
+
+    fn account_id(&self) -> AccountId {
+        self.account_id
+    }
+
+    fn log_head(&self) -> Option<LogHead> {
+        self.head
+    }
+
+    fn left_out(&self) -> u64 {
+        self.left_out
+    }
+}
+
+impl Drop for StoreSnapshot<'_> {
+    /// Ends the read transaction and closes the connection, then lets the record store retry an
+    /// owed checkpoint (D101-A). Closing the connection ends the transaction too, so a failed
+    /// `ROLLBACK` changes nothing and is not reported (ERR-01: read-only, nothing to lose).
+    fn drop(&mut self) {
+        if let Some(store) = self.store.take() {
+            let _ = sql::execute_batch(store.conn(), "ROLLBACK");
+            drop(store);
+        }
+        self.records.snapshot_closed();
+    }
+}
+
+#[cfg(test)]
+mod tests {
+    // ERR-01: tests may unwrap and expect.
+    #![allow(clippy::unwrap_used, clippy::expect_used)]
+
+    use crate::keys::DataKey;
+    use crate::records::{Access, Records};
+    use crate::sql;
+    use crate::store::Store;
+    use meep_core::clock::{FixedClock, parse_rfc3339};
+    use std::sync::Arc;
+
+    /// The snapshot's own connection, opened by `Store::open_read_only`, refuses every write (T092;
+    /// 7b2a test 6, revision 1 item 10). The public API has no write at all.
+    #[test]
+    fn the_snapshot_connection_cannot_write() {
+        let dir = tempfile::tempdir().unwrap();
+        let clock = Arc::new(FixedClock::new(
+            parse_rfc3339("2026-12-07T15:00:00Z").unwrap(),
+        ));
+        let data_key = DataKey::from_bytes(rand::random());
+        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
+        let records = Records::new(
+            store,
+            data_key.record_wrap_subkey().unwrap(),
+            clock,
+            Access::ReadWrite,
+        )
+        .unwrap()
+        .with_snapshot_source(dir.path(), data_key.db_key().unwrap());
+        let snapshot = records.snapshot().unwrap();
+        let conn = snapshot.store.as_ref().unwrap().conn();
+        assert!(sql::execute_batch(conn, "DELETE FROM records").is_err());
+        assert!(sql::execute_batch(conn, "DELETE FROM change_log").is_err());
+        assert!(sql::execute_batch(conn, "CREATE TABLE planted (x INTEGER)").is_err());
+    }
+}
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index 472adbe..fda8a2f 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -35,7 +35,7 @@ use meep_core::clock::Clock;
 use meep_core::errors::{Cause, Error};
 use meep_core::ids::StoreId;
 use meep_core::messages::{MessageId, OwnerMessage};
-use std::path::Path;
+use std::path::{Path, PathBuf};
 use std::sync::Arc;
 
 /// Present only while a first run is being made (owner decision D26).
@@ -68,6 +68,8 @@ pub enum Recovery<'a> {
 pub struct OpenStore {
     store: Store,
     record_wrap: Subkey,
+    dir: PathBuf,
+    db_key: DbKey,
     lock: StoreLock,
     health: Health,
 }
@@ -84,10 +86,17 @@ enum Health {
 }
 
 impl OpenStore {
-    fn new(store: Store, data_key: &DataKey, lock: StoreLock) -> Result<OpenStore, Error> {
+    fn new(
+        store: Store,
+        dir: &Path,
+        data_key: &DataKey,
+        lock: StoreLock,
+    ) -> Result<OpenStore, Error> {
         Ok(OpenStore {
             store,
             record_wrap: data_key.record_wrap_subkey()?,
+            dir: dir.to_path_buf(),
+            db_key: data_key.db_key()?,
             lock,
             health: Health::Sound,
         })
@@ -128,6 +137,7 @@ impl OpenStore {
             Health::HistoryBroken { .. } | Health::Unreadable => Access::ReadOnly,
         };
         Records::with_lock(self.store, self.record_wrap, clock, access, Some(self.lock))
+            .map(|records| records.with_snapshot_source(&self.dir, self.db_key))
     }
 }
 
@@ -289,7 +299,7 @@ fn create(
         // treats this run as unfinished (D26).
         remove_durably(dir, &marker).map(|()| store)
     });
-    match made.and_then(|store| OpenStore::new(store, &data_key, lock)) {
+    match made.and_then(|store| OpenStore::new(store, dir, &data_key, lock)) {
         Ok(open) => Ok(Started::Created { open, recovery_key }),
         Err(e) => {
             undo(dir, key_store, entry.as_ref());
@@ -432,7 +442,7 @@ fn checked_open(
         drop(store);
         store = open_checked(dir, data_key, store_id, Store::open)?;
     }
-    let mut open = OpenStore::new(store, data_key, lock).map_err(Refusal::Failed)?;
+    let mut open = OpenStore::new(store, dir, data_key, lock).map_err(Refusal::Failed)?;
     open.health = health;
     Ok(open)
 }
diff --git a/crates/meep-storage/src/store.rs b/crates/meep-storage/src/store.rs
index cd6af70..ec6f8be 100644
--- a/crates/meep-storage/src/store.rs
+++ b/crates/meep-storage/src/store.rs
@@ -143,6 +143,11 @@ impl Store {
     }
 
     /// The store header row.
+    /// The connection, for reads only (the snapshot, T092).
+    pub(crate) fn conn(&self) -> &Connection {
+        &self.conn
+    }
+
     pub fn header(&self) -> Result<StoreHeader, Error> {
         let (store_id, account_id, version, created_at, backup) = sql::query_row(
             &self.conn,
diff --git a/specs/002-foundation/contracts/ports.md b/specs/002-foundation/contracts/ports.md
index 012983c..9e2e0a4 100644
--- a/specs/002-foundation/contracts/ports.md
+++ b/specs/002-foundation/contracts/ports.md
@@ -65,7 +65,7 @@ The record of owner backups. `meep-backup` reaches the store only through it, so
 | `validate(data)` | Checks imported data against the feature's own rules and returns every problem found (FR-017) |
 | `apply(data)` | Writes validated data through `RecordStore` during a restore |
 
-The foundation's `Snapshot`, which `export` reads, is one consistent read of the store (FR-041): `as_of()`, `list(prefix)` and `read(id)`, plus `account_id()` and `log_head()` (the last change-log entry's `seq` and hash, FOUND-10), all from the same moment (owner decision D90-A).
+The foundation's `Snapshot`, which `export` reads, is one consistent read of the store (FR-041): `as_of()`, `list(prefix)` and `read(id)`, plus `account_id()` and `log_head()` (the last change-log entry's `seq` and hash, FOUND-10), all from the same moment (owner decision D90-A). `left_out()` is how many records the snapshot could not read and so left out of `list`, counted once when it is taken and the same on every call (D51-C, D54-A); what a non-zero count means for a backup is the writer's decision (D145). The fake's is zero unless a test sets it with `FakeSnapshot::set_left_out`. The store's snapshot (`Records::snapshot`, T092) opens its own read-only connection with no lock held, then under the write mutex begins its read transaction with the log head as the first read (checked as every write checks it) and takes `as_of`; a save made while it is open commits at once and is not in it. When it closes, the record store retries an owed checkpoint (D56-A, D101-A).
 
 ## Test doubles
 
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 8d7f92f..2b2da1c 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -223,7 +223,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [ ] T089 [US5] Create the READ-ME template `crates/meep-backup/templates/READ-ME-FIRST.txt` and the renderer `crates/meep-backup/src/readme.rs` that fill placeholders and insert each feature's section, including the rescue-only sections (what could not be read, the unverified history archive); the fixed text equals `docs/format/READ-ME-FIRST.txt` (FR-037, FR-038, FR-040, PLAN-22)
 - [ ] T090 [US5] **[OWNER QUESTION]** Ask the owner to review the exact text of `crates/meep-backup/templates/READ-ME-FIRST.txt` (plain language, no jargon, what each part holds, how to restore, that the file is not encrypted) before it is treated as final (FR-037, FOUND-05, research.md open item 5)
 - [ ] T091 [US5] Implement the backup writer in `crates/meep-backup/src/writer.rs` and `verify.rs`: temporary name, full verification, flush, rename, then record data-model.md store_header.last_successful_backup_at and append `backup_made`; the `backup-not-encrypted-warning` and `backup-made` messages are produced here (FR-023, FR-043, FR-044, PLAN-21, FOUND-06)
-- [ ] T092 [US5] Implement the as-of snapshot in `crates/meep-storage/src/records.rs` (one read transaction for the whole export) and the post-backup check that returns the time for `backup-changes-after` when a change is newer than as-of (FR-018, FR-041, FR-042, FOUND-06)
+- [x] T092 [US5] Implement the as-of snapshot in `crates/meep-storage/src/records.rs` (one read transaction for the whole export) and the post-backup check that returns the time for `backup-changes-after` when a change is newer than as-of (FR-018, FR-041, FR-042, FOUND-06)
+  - **Note 2026-12-07 (orchestrator, reversible):** 7b2a (WDP-7b addendum): the snapshot is `Records::snapshot` and `StoreSnapshot` in `crates/meep-storage/src/snapshot.rs`, on its own read-only connection opened with no lock held, its moment fixed under the write mutex, closing with an owed-checkpoint retry (D101-A); reads share the record store's `list_in` and `read_in`. The port gained `Snapshot::left_out`, counted once per snapshot (D51-C, D54-A; its meaning for a backup is D145), and the fake `FakeSnapshot::set_left_out`. Executive Coordination's review (revision 1, 12 items) is folded in. The post-backup check is `BackupLedger::changed_after` (7b1, D97-A); the writer (T091) calls both in 7b2b.
 - [ ] T093 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore.rs` (5b, restore): restore into an empty store reproduces every record and re-exporting gives an equal backup; a non-empty store warns and requires "Replace everything"; "Replace everything" destroys the old keys and records and its outcome is stated in the owner-facing message (FR-017, FR-018, SC-004, NAMES-05)
 - [ ] T094 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore_refuse.rs`: a backup that breaks an address rule, a limit or a feature's own rule is refused whole with every problem listed and nothing written; a fragment for a feature that is not available is reported by name, not dropped (FR-017, FR-019, NAMES-05)
 - [ ] T095 [P] [US5] Write failing crash tests in `crates/meep-storage/tests/crash/restore.rs`: terminating the process at every failpoint during a restore, and injecting disk-full and permission-denied errors, leaves the store exactly as it was before (FR-015, SC-005)
````

- **S2.2** Commit with the subject `Backup: the store snapshot (002:T092; FR-041, FOUND-10, D51-C, D101-A)`.
- **S2.3** Second side: `snapshot` 12 passed; `snapshot_fake` 2 passed (with `--features testing`); `cargo test -p meep-storage --lib snapshot` 1 passed.

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/fragment.rs crates/meep-core/src/testing.rs crates/meep-core/tests/snapshot_fake.rs crates/meep-storage/src/lib.rs crates/meep-storage/src/log_store.rs crates/meep-storage/src/records.rs crates/meep-storage/src/snapshot.rs crates/meep-storage/src/startup.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/snapshot.rs docs/directives/Meep-Directive-ORC_2026-12-07_1335-CT.md specs/002-foundation/contracts/ports.md specs/002-foundation/tasks.md " ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 418 --workspace
run 32 -p meep-backup
run 160 -p meep-core --features testing
run 191 -p meep-storage --features plaintext-test-store
run 217 -p meep-storage --features in-memory-key-store
run 180 -p meep-storage --features failpoints
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

## S4. Finish

Push, then open a draft PR titled `Backup: the store snapshot (002:T092; FR-041, FOUND-10, D51-C, D101-A)`. The body lists both sides, the accept output, the Revision 1 items it closes (1 to 12), and what moved to 7b2b (including D145). Wait for CI. Don't mark it ready or merge.
