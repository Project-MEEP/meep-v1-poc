# Meep-Directive-ORC_2026-12-05_2028-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-deletion-acceptance` from `origin/main`. Wave 5a of spec 002 (Phase 5, User Story 3): the deletion acceptance run (closes T070), with the read half of T077 that it needs (D63-A). |
| Expected base | `origin/main` with wave 4d2 merged (directive `Meep-Directive-ORC_2026-12-05_1550-CT` and its addendum `Meep-Directive-ORC_2026-12-05_1950-CT`; dry-run on `9945540`, `main` after PR #94 merged), or a later `main` that contains it. Check F1 to F5 first; stop if any is false. |
| Supersedes | The draft `Meep-Directive-ORC_2026-12-05_2007-CT` (scope and owner questions D63 to D65). |
| Not in this directive | `verify` and the `ChangeLog` port on `Records` (the rest of T077), T053 and T063 (the other acceptance runs), and the delete confirmation dialog (spec 001 T111, spec 010). |
| Standard | STD-02 |

**Owner confirmation (2026-12-05):**
- **D63-A:** the read half of T077 comes forward into this wave, exactly as T077 and the ports contract (`read(range)`, fails with nothing) specify it; `verify` stays with T077. T070 closes.
- **D64-A:** the acceptance feature checks what the encrypted store can show (the record and its key are gone after a restart, the purpose value is gone, the folder holds only the store's own files and none holds the sentinel) and cites `destruction_scan.rs` for the raw-byte scan. The acceptance crate does not gain `plaintext-test-store`.
- **D65-A:** scenario 5 checks the approved message `record-delete-backups-note` (D29) and the `docs/` page; showing the message in the delete confirmation is spec 001 T111 and spec 010.
- **Earlier, unchanged:** D29 (the message's wording), D47-A (registration is per run), D51-C and D54-A (a row that does not read is left out and counted), D55-A (after a delete every call is `NotFound`), D56-A, D62-A, LOG-02 item A, FR-010, FR-011, FR-012, FR-048, SC-002, R8.

**Settled by the orchestrator (technical, reversible):**
- **The reader.** `log_store::read(conn, range)` returns the entries whose `seq` lies in `range`, in `seq` order, as `Vec<Option<LogEntryView>>`. A row that is not what `append` writes is `None` in its place; only an error from the query itself fails. The hash columns are not read: checking the chain is `verify` (T077). Each column that does not decode lands on `None` (PL-64): `seq` not an integer or negative; `ts` not text, not RFC 3339, or not in the canonical form `append` writes; `record_alias` neither NULL nor text; `actor` or `outcome` not one of the stored codes; `kind` not text; `details` not text, not a JSON object, a key that is not a known detail key, a value that is not a string, or a value that is not the canonical text of its key's type. Details come back in key order (the stored object is canonical JSON).
- **How the steps reach it.** `Records::read_log(range) -> Vec<LogEntryView>`, an inherent method beside `register_address` and `register_kind`, with the port's signature for `read`, so T077 can move it behind `ChangeLog` unchanged. It leaves out each `None` and counts it in `left_out`, and a read whose query fails reads as nothing and is counted once, the same rule as `list` (D51-C, D54-A). No new public type. Reason: `Records` already owns the store connection and the `left_out` count, and the acceptance crate reaches the store only through `OpenStore::into_records`.
- **Newer data.** An entry with a detail key or NoticeId this version does not know (LOG-02 item B) is left out of a read and counted, because `LogEntryView` holds typed details only. `verify` (T077) must still check such an entry; the T077 note says so.
- **The page.** `docs/deletion.md`, in plain words for the owner: what deleting does, what it cannot recall (FR-010), and what the change log keeps (LOG-02 item A), with the approved message on a line of its own so scenario 5 can find it.
- **Steps.** The deletion steps reuse the Story 1 `Computer`: it gains the running record store, the saved record's id and alias, and a purpose value. "Meep starts again with its record store" ends the program before it, starts a new one, hands the store to a new record store and registers the fixture address (D47-A), so every check after it runs on a reopened store with a fresh `checkpoint_owed` and `left_out` (PL-63). The sentinel is synthetic text; no step passes a key (PL-57).
- **Tests first with a stub.** S1 adds `log_store::read` returning nothing and the real `Records::read_log` around it, so the new tests build and fail for the right reason. S2 replaces the stub and adds the page.

**How to apply the steps.** Each code step is one patch. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository, run `git apply --check <file>` from the repository root and, if it passes, `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name. `Cargo.lock` and every `Cargo.toml` stay unchanged.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: never pass a literal byte array to a key parameter, in tests or code.
- Nothing in `records.rs` or `log_store.rs` logs. The change log carries the record's alias, never its id or content (FR-048).

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 4d2: `docs/directives/Meep-Directive-ORC_2026-12-05_1550-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-05_1950-CT.md` exist, and `crates/meep-storage/src/records.rs` has the line `impl EnvelopeRow {` once.
- F2. Neither `tests/acceptance/features/deletion.feature` nor `docs/deletion.md` exists.
- F3. `crates/meep-storage/src/log_store.rs` has no `pub fn read(`, and `crates/meep-storage/src/records.rs` has no `fn read_log(`.
- F4. `tests/acceptance/features/` holds exactly one file, `store_and_keys.feature`.
- F5. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T070 [US3]`, `- [ ] T077 [US4]`.

---

## S0. Record

- **S0.1** Create branch `feat/002-deletion-acceptance` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2028-CT.md`.

## S1. Tests first (T070; T077's read half)

- **S1.1** Apply this patch. It adds `tests/acceptance/features/deletion.feature` and its steps in `acceptance.rs`, the reader tests in `crates/meep-storage/tests/log_store.rs` and `record_ops.rs`, `Records::read_log`, and a stub `log_store::read` that returns nothing.

````diff
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index 9b61fbc..1aedb81 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -12,8 +12,9 @@ use meep_core::clock::to_rfc3339;
 use meep_core::detail::DetailValue;
 use meep_core::errors::{Cause, Error};
 use meep_core::ports::{Actor, EventKind, LogEntryView, Outcome};
-use rusqlite::{OptionalExtension, Transaction, params};
+use rusqlite::{Connection, OptionalExtension, Transaction, params};
 use serde_json::{Map, Value};
+use std::ops::Range;
 use time::OffsetDateTime;
 
 /// The kind of the genesis entry (contracts/change-log-entry.md).
@@ -133,6 +134,11 @@ pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error
     Ok(sealed)
 }
 
+/// The entries whose `seq` lies in `range` (T077's read half, D63-A). Not yet: wave 5a, S2.
+pub fn read(_conn: &Connection, _range: Range<u64>) -> Result<Vec<Option<LogEntryView>>, Error> {
+    Ok(Vec::new())
+}
+
 /// The `details` member as stored: the canonical JSON object of each key's stored text, the same
 /// object that is inside the hashed body (D17-A).
 fn details_text(details: &[DetailValue]) -> Option<String> {
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index bc8a21b..d756df8 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -38,11 +38,12 @@ use meep_core::envelope::AUTHORITY;
 use meep_core::errors::{Cause, Error};
 use meep_core::ids::{AccountId, RecordId};
 use meep_core::ports::{
-    Actor, ApplyError, Change, Envelope, Event, EventKind, KeyCustody, Outcome, Provenance, Record,
-    RecordStore,
+    Actor, ApplyError, Change, Envelope, Event, EventKind, KeyCustody, LogEntryView, Outcome,
+    Provenance, Record, RecordStore,
 };
 use rusqlite::{Connection, OptionalExtension, Transaction, params};
 use std::fmt;
+use std::ops::Range;
 use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
 use std::sync::{Arc, Mutex, MutexGuard};
 use subtle::ConstantTimeEq;
@@ -369,14 +370,37 @@ impl Records {
         self.registry()?.register_kind(&kind, allowed)
     }
 
-    /// How many times `list` has left something out since this record store was made: one for
-    /// each stored row it could not read as an envelope, and one for each list whose query failed
-    /// (D51-C, D54-A). A count only, with nothing about the rows. The Diagnostic log reports it
-    /// once it exists (T133).
+    /// How many times `list` or `read_log` has left something out since this record store was
+    /// made: one for each stored row it could not read as an envelope or a log entry, and one for
+    /// each list or log read whose query failed (D51-C, D54-A). A count only, with nothing about
+    /// the rows. The Diagnostic log reports it once it exists (T133).
     pub fn left_out(&self) -> u64 {
         self.left_out.load(Ordering::Relaxed)
     }
 
+    /// The change log's entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md
+    /// `read`; T077's read half, D63-A). An entry that cannot be read is left out, and a log that
+    /// cannot be queried reads as nothing; each is counted (`left_out`, D51-C, D54-A). `verify`
+    /// and the `ChangeLog` port come with T077.
+    pub fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView> {
+        let rows = match self.store() {
+            Ok(mut store) => log_store::read(store.conn_mut(), range),
+            Err(e) => Err(e),
+        };
+        let Ok(rows) = rows else {
+            self.count_left_out();
+            return Vec::new();
+        };
+        rows.into_iter()
+            .filter_map(|entry| {
+                if entry.is_none() {
+                    self.count_left_out();
+                }
+                entry
+            })
+            .collect()
+    }
+
     fn count_left_out(&self) {
         self.left_out.fetch_add(1, Ordering::Relaxed);
     }
diff --git a/crates/meep-storage/tests/log_store.rs b/crates/meep-storage/tests/log_store.rs
index 232bdc6..f86da3d 100644
--- a/crates/meep-storage/tests/log_store.rs
+++ b/crates/meep-storage/tests/log_store.rs
@@ -1,7 +1,8 @@
 //! The stored change log (spec 002 T033; FR-013, FR-014, FR-015, PLAN-17, PLAN-18): the rows of
 //! `change_log` hold exactly the entry body (data-model.md change_log.seq, change_log.prev_hash,
 //! change_log.hash), triggers refuse any update or delete of a row, and an append is part of the
-//! caller's transaction. Synthetic values only.
+//! caller's transaction; and `read` gives the entries back by `seq`, with `None` in place of a row
+//! that is not what `append` writes (T077's read half, D63-A). Synthetic values only.
 
 // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
 #![allow(clippy::unwrap_used, clippy::expect_used)]
@@ -303,6 +304,67 @@ fn the_first_entry_gets_seq_zero_and_the_zero_link() {
     assert_eq!(first.prev_hash(), ChainHash::GENESIS);
 }
 
+/// An in-memory log whose rows can be edited: the update trigger is dropped, as only a damaged or
+/// hand-edited store could be.
+fn editable(conn: &Connection) {
+    conn.execute_batch("DROP TRIGGER change_log_no_update")
+        .unwrap();
+}
+
+/// T077 (read half, D63-A): `read` gives back exactly what `append` wrote, in `seq` order.
+#[test]
+fn read_gives_back_the_appended_entries_in_seq_order() {
+    let (conn, sealed) = two_entries();
+    let expected: Vec<_> = sealed.iter().map(|s| Some(s.entry().clone())).collect();
+    assert_eq!(log_store::read(&conn, 0..u64::MAX).unwrap(), expected);
+}
+
+/// contracts/ports.md `read(range)`: only the entries whose `seq` lies in the range.
+#[test]
+fn read_gives_only_the_entries_in_the_range() {
+    let (conn, sealed) = two_entries();
+    assert_eq!(
+        log_store::read(&conn, 1..2).unwrap(),
+        [Some(sealed[1].entry().clone())]
+    );
+    assert_eq!(
+        log_store::read(&conn, 0..1).unwrap(),
+        [Some(sealed[0].entry().clone())]
+    );
+    assert!(log_store::read(&conn, 1..1).unwrap().is_empty());
+    assert!(log_store::read(&conn, 2..u64::MAX).unwrap().is_empty());
+}
+
+/// PL-64, D51-C, D54-A: a row that is not what `append` writes reads as `None` in its place, the
+/// other entries still read, and nothing fails. One damage per column the reader decodes.
+#[test]
+fn a_row_append_did_not_write_reads_as_none_in_its_place() {
+    let damages = [
+        "UPDATE change_log SET ts = 'not a time' WHERE seq = 1",
+        "UPDATE change_log SET ts = '2026-11-29T16:00:00+00:00' WHERE seq = 1",
+        "UPDATE change_log SET ts = CAST(x'80' AS TEXT) WHERE seq = 1",
+        "UPDATE change_log SET record_alias = CAST(x'80' AS TEXT) WHERE seq = 1",
+        "UPDATE change_log SET kind = CAST(x'80' AS TEXT) WHERE seq = 1",
+        "UPDATE change_log SET details = 'not json' WHERE seq = 1",
+        "UPDATE change_log SET details = '[]' WHERE seq = 1",
+        "UPDATE change_log SET details = '{\"address\":\"not an address\"}' WHERE seq = 1",
+        "UPDATE change_log SET details = '{\"address\":1}' WHERE seq = 1",
+        "UPDATE change_log SET details = '{\"never_a_key\":\"1\"}' WHERE seq = 1",
+        "UPDATE change_log SET details = '{\"notice_id\":\"newer-notice\"}' WHERE seq = 1",
+        "UPDATE change_log SET details = CAST(x'80' AS TEXT) WHERE seq = 1",
+    ];
+    for damage in damages {
+        let (conn, sealed) = two_entries();
+        editable(&conn);
+        assert_eq!(conn.execute(damage, []).unwrap(), 1, "{damage}");
+        assert_eq!(
+            log_store::read(&conn, 0..u64::MAX).unwrap(),
+            [Some(sealed[0].entry().clone()), None],
+            "{damage}"
+        );
+    }
+}
+
 /// data-model.md state transitions: creating a store writes the genesis entry in the same
 /// transaction as the header, and the created store's log refuses a delete.
 #[cfg(feature = "plaintext-test-store")]
diff --git a/crates/meep-storage/tests/record_ops.rs b/crates/meep-storage/tests/record_ops.rs
index 1794885..523b98c 100644
--- a/crates/meep-storage/tests/record_ops.rs
+++ b/crates/meep-storage/tests/record_ops.rs
@@ -636,6 +636,52 @@ fn a_feature_kind_or_address_is_registered_once() {
 }
 
 /// The stored log and rows, read through a second connection to the plaintext test store.
+/// T077's read half (D63-A): the record store reads its log back by `seq`, with the alias and the
+/// details each change logged; a deletion logs the date only (R8, FR-011).
+#[test]
+fn the_record_store_reads_its_log_back_by_seq() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = clock();
+    let (records, _) = records_in(dir.path(), &clock);
+    let saved = records
+        .save(
+            NOTES,
+            CONTENT.to_vec(),
+            Provenance::Entered,
+            vec![name_added()],
+        )
+        .unwrap();
+    records.delete(saved.id, vec![]).unwrap();
+    let log = records.read_log(0..u64::MAX);
+    let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
+    assert_eq!(
+        kinds,
+        [
+            "store_created",
+            "record_created",
+            "name_added",
+            "record_deleted"
+        ]
+    );
+    assert_eq!(log.iter().map(|e| e.seq).collect::<Vec<_>>(), [0, 1, 2, 3]);
+    let alias = log[1].record_alias.clone().unwrap();
+    assert!(
+        log[1..]
+            .iter()
+            .all(|e| e.record_alias.as_ref() == Some(&alias))
+    );
+    assert_eq!(log[0].record_alias, None);
+    assert_eq!(
+        log[1].details,
+        [DetailValue::Address(Address::parse(NOTES).unwrap())]
+    );
+    assert_eq!(log[2].details, name_added().details);
+    assert!(log[3].details.is_empty());
+    assert_eq!(log[3].ts, clock.now().replace_time(time::Time::MIDNIGHT));
+    assert_eq!(records.read_log(2..3), log[2..3]);
+    assert_eq!(records.left_out(), 0);
+}
+
 #[cfg(feature = "plaintext-test-store")]
 mod stored {
     use super::*;
@@ -991,6 +1037,27 @@ mod stored {
         assert_eq!(records.list(None), [b]);
     }
 
+    /// PL-64, D51-C, D54-A: a log entry the store did not write is left out of a log read and
+    /// counted; the other entries still read.
+    #[test]
+    fn a_log_entry_that_does_not_read_is_left_out_and_counted() {
+        let dir = tempfile::tempdir().unwrap();
+        let clock = clock();
+        let records = plaintext_records(dir.path(), &clock);
+        records
+            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = raw(dir.path());
+        conn.execute_batch(
+            "DROP TRIGGER change_log_no_update;
+             UPDATE change_log SET ts = 'not a time' WHERE seq = 1;",
+        )
+        .unwrap();
+        let log = records.read_log(0..u64::MAX);
+        assert_eq!(log.iter().map(|e| e.seq).collect::<Vec<_>>(), [0]);
+        assert_eq!(records.left_out(), 1);
+    }
+
     #[test]
     fn moved_content_or_a_missing_key_is_unreadable() {
         let dir = tempfile::tempdir().unwrap();
diff --git a/tests/acceptance/features/deletion.feature b/tests/acceptance/features/deletion.feature
new file mode 100644
index 0000000..a586a74
--- /dev/null
+++ b/tests/acceptance/features/deletion.feature
@@ -0,0 +1,59 @@
+# Spec 002 Story 3: deleting a record destroys it for good (T070; Story 3 scenarios 1 to 5;
+# quickstart scenarios 7 to 9). Each scenario saves a record with sentinel content in a store made
+# by `startup::start`, with an in-memory key store standing in for the keychain. "Meep starts
+# again" ends the program before it and starts a new one, so each check also runs after a reopen.
+Feature: Deleting a record destroys it for good
+
+  Scenario: A deleted record cannot be read by any feature
+    # Story 3 scenario 1, quickstart 7 (FR-010, R8, D55-A)
+    Given a store Meep has made
+    And a record saved with sentinel content
+    When the owner deletes the record
+    Then nothing can read, list, delete or key the record again
+    When Meep starts again with its record store
+    Then nothing can read, list, delete or key the record again
+
+  Scenario: Nothing of a deleted record is left in what Meep manages
+    # Story 3 scenario 2, quickstart 8 (FR-010, SC-002, D56-A, D64-A); the byte scan of the store
+    # file, its write-ahead log and its free pages runs on the unencrypted test store in
+    # crates/meep-storage/tests/destruction_scan.rs
+    Given a store Meep has made
+    And a record saved with sentinel content
+    When the owner deletes the record
+    And Meep stops
+    Then the store folder holds only the store, its key slots and its lock
+    And no file in the store folder holds the sentinel content
+    When Meep starts again with its record store
+    Then nothing can read, list, delete or key the record again
+
+  Scenario: The change log shows only that a record was deleted and the date
+    # Story 3 scenario 3, quickstart 7 (FR-011, R8, LOG-02 item A, D63-A)
+    Given a store Meep has made
+    And a record saved with sentinel content
+    When the owner deletes the record
+    And Meep starts again with its record store
+    Then the last log entry is "record_deleted" by the owner for the record's alias, with no details and the date only
+    And the earlier entries for the record keep its alias, its address and their kinds
+    And no log entry holds the sentinel content
+    And every log entry was read
+
+  Scenario: A purpose value works before the deletion and is meaningless after it
+    # Story 3 scenario 4, quickstart 9 (FR-012, NAMES-02, D55-A)
+    Given a store Meep has made
+    And a record saved with sentinel content
+    When a feature asks for the record's purpose value for "edit_fingerprint"
+    Then asking again gives the same value
+    And another purpose gives a different value
+    When the owner deletes the record
+    Then the purpose value for "edit_fingerprint" is refused as not found
+    When Meep starts again with its record store
+    Then the purpose value for "edit_fingerprint" is refused as not found
+
+  Scenario: Deleting does not claim to change earlier backups, and Meep says so
+    # Story 3 scenario 5 (FR-010, R8, spec 001 FR-033, D29, D65-A); showing this message in the
+    # delete confirmation is the names feature's (spec 001 T111) and the shared UI's (spec 010)
+    Given a store Meep has made
+    And a record saved with sentinel content
+    When the owner deletes the record
+    Then the message "record-delete-backups-note" reads "Backups you made before this deletion still contain this item until you delete those backups."
+    And the deletion page in docs says that earlier backups and copies outside Meep cannot be recalled
diff --git a/tests/acceptance/tests/acceptance.rs b/tests/acceptance/tests/acceptance.rs
index 7ca80a9..c19b01a 100644
--- a/tests/acceptance/tests/acceptance.rs
+++ b/tests/acceptance/tests/acceptance.rs
@@ -1,4 +1,4 @@
-//! Given/When/Then acceptance tests (spec 002 T053 and later; ENG-02). Each feature file in
+//! Given/When/Then acceptance tests (spec 002 T053, T070 and later; ENG-02). Each feature file in
 //! `features/` runs against synthetic stores in temporary folders, with an in-memory key store
 //! standing in for the keychain. Scenarios tagged `@needs-first-run-page` wait on the shell's
 //! first-run page (T161) and are not run yet.
@@ -8,11 +8,16 @@
 #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
 
 use cucumber::{World, given, then, when};
+use meep_core::address::Address;
 use meep_core::clock::{FixedClock, parse_rfc3339};
-use meep_core::ids::StoreId;
+use meep_core::detail::DetailValue;
+use meep_core::errors::Error;
+use meep_core::ids::{RecordId, StoreId};
 use meep_core::messages::{MessageId, OwnerMessage};
+use meep_core::ports::{Actor, KeyCustody, Outcome as EntryOutcome, Provenance, RecordStore};
 use meep_storage::keychain::{InMemoryKeyStore, KeyStore};
 use meep_storage::lock::LOCK_FILE;
+use meep_storage::records::Records;
 use meep_storage::recovery::RecoveryKey;
 use meep_storage::startup::{self, OpenStore, Recovery, Refusal, Started};
 use std::fmt;
@@ -27,6 +32,16 @@ use tempfile::TempDir;
 const NEEDS_FIRST_RUN_PAGE: &str = "needs-first-run-page";
 /// The first 16 bytes of every unencrypted SQLite file.
 const PLAIN_SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";
+/// The address the deletion scenarios save at (a fixture address).
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+/// Synthetic content that must not survive a deletion anywhere a step can look.
+const SENTINEL: &str = "SENTINEL-T070-synthetic-record-content";
+/// The input a feature keys for a purpose value.
+const PURPOSE_INPUT: &[u8] = b"synthetic purpose input";
+/// The date a deletion logs: the clock's day, with no time of day (R8).
+const DELETION_DATE: &str = "2026-11-30T00:00:00Z";
+/// The owner's page on deleting a record (T070, FR-010).
+const DELETION_PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/deletion.md");
 
 /// What a start gave.
 enum Outcome {
@@ -52,6 +67,12 @@ struct Computer {
     message: Option<OwnerMessage>,
     /// The other computer a copy of the store was taken to.
     other: Option<(TempDir, InMemoryKeyStore)>,
+    /// The running program's record store, once a step asked for it. It holds the store's lock.
+    records: Option<Records>,
+    /// The record a step saved, and the alias the change log names it by.
+    saved: Option<(RecordId, String)>,
+    /// The purpose a feature asked for, and the value it was given.
+    purpose_value: Option<(String, Vec<u8>)>,
 }
 
 impl fmt::Debug for Computer {
@@ -71,6 +92,9 @@ impl Computer {
             outcome: None,
             message: None,
             other: None,
+            records: None,
+            saved: None,
+            purpose_value: None,
         }
     }
 
@@ -80,6 +104,7 @@ impl Computer {
 
     /// A new run of Meep: the program before it, if any, has ended.
     fn start(&mut self, recovery: Recovery<'_>) {
+        self.records = None;
         self.running = None;
         self.start_beside_the_running_one(recovery);
     }
@@ -98,6 +123,27 @@ impl Computer {
         self.message = message;
     }
 
+    /// A new run of Meep that opens the store and hands it to its record store, with the sample
+    /// address registered (registration is per run, D47-A).
+    fn start_with_records(&mut self) {
+        self.start(Recovery::NotGiven);
+        assert!(matches!(self.outcome, Some(Outcome::Opened)));
+        let open = self.running.take().expect("an open store");
+        let records = open.into_records(Arc::new(clock())).unwrap();
+        records
+            .register_address(Address::parse(NOTES).unwrap())
+            .unwrap();
+        self.records = Some(records);
+    }
+
+    fn records(&self) -> &Records {
+        self.records.as_ref().expect("a running record store")
+    }
+
+    fn saved(&self) -> (RecordId, String) {
+        self.saved.clone().expect("a saved record")
+    }
+
     fn snapshot(&mut self) {
         self.files_before = files_but_the_lock(&self.dir());
     }
@@ -339,6 +385,211 @@ fn other_computer_refuses(computer: &mut Computer, id: String) {
     refused_with(computer, id);
 }
 
+// Deletion (Story 3, T070)
+
+#[given("a record saved with sentinel content")]
+fn a_saved_record(computer: &mut Computer) {
+    computer.start_with_records();
+    let records = computer.records();
+    let envelope = records
+        .save(
+            NOTES,
+            SENTINEL.as_bytes().to_vec(),
+            Provenance::Entered,
+            vec![],
+        )
+        .unwrap();
+    let created = records
+        .read_log(0..u64::MAX)
+        .pop()
+        .expect("the record's entry");
+    assert_eq!(created.kind.as_str(), "record_created");
+    let alias = created.record_alias.expect("the record's alias");
+    computer.saved = Some((envelope.id, alias));
+}
+
+#[when("the owner deletes the record")]
+fn owner_deletes(computer: &mut Computer) {
+    let (id, _) = computer.saved();
+    computer.records().delete(id, vec![]).unwrap();
+}
+
+#[when("Meep starts again with its record store")]
+fn starts_again_with_records(computer: &mut Computer) {
+    computer.start_with_records();
+}
+
+#[when("Meep stops")]
+fn meep_stops(computer: &mut Computer) {
+    computer.records = None;
+    computer.running = None;
+}
+
+#[when(expr = "a feature asks for the record's purpose value for {string}")]
+fn asks_for_purpose_value(computer: &mut Computer, purpose: String) {
+    let (id, _) = computer.saved();
+    let value = computer
+        .records()
+        .purpose_value(id, &purpose, PURPOSE_INPUT)
+        .unwrap();
+    computer.purpose_value = Some((purpose, value));
+}
+
+#[then("nothing can read, list, delete or key the record again")]
+fn record_is_gone(computer: &mut Computer) {
+    let (id, _) = computer.saved();
+    let records = computer.records();
+    assert!(matches!(records.read(id), Err(Error::NotFound)));
+    assert!(records.list(None).iter().all(|envelope| envelope.id != id));
+    assert_eq!(records.delete(id, vec![]), Err(Error::NotFound));
+    assert_eq!(
+        records.purpose_value(id, "edit_fingerprint", PURPOSE_INPUT),
+        Err(Error::NotFound)
+    );
+    assert_eq!(records.left_out(), 0);
+}
+
+#[then("the store folder holds only the store, its key slots and its lock")]
+fn only_the_store_files(computer: &mut Computer) {
+    let mut names: Vec<String> = std::fs::read_dir(computer.dir())
+        .expect("store folder")
+        .map(|entry| {
+            entry
+                .expect("folder entry")
+                .file_name()
+                .into_string()
+                .unwrap()
+        })
+        .collect();
+    names.sort();
+    assert_eq!(names, ["store.db", "store.keys", LOCK_FILE]);
+}
+
+#[then("no file in the store folder holds the sentinel content")]
+fn no_file_holds_the_sentinel(computer: &mut Computer) {
+    let sentinel = SENTINEL.as_bytes();
+    for (path, bytes) in files_but_the_lock(&computer.dir()) {
+        assert!(
+            bytes.windows(sentinel.len()).all(|w| w != sentinel),
+            "{} holds the sentinel",
+            path.display()
+        );
+    }
+}
+
+#[then(
+    expr = "the last log entry is {string} by the owner for the record's alias, with no details and the date only"
+)]
+fn last_entry_is(computer: &mut Computer, kind: String) {
+    let (_, alias) = computer.saved();
+    let log = computer.records().read_log(0..u64::MAX);
+    let last = log.last().expect("a log entry");
+    assert_eq!(last.kind.as_str(), kind);
+    assert_eq!(last.actor, Actor::Owner);
+    assert_eq!(last.outcome, EntryOutcome::Ok);
+    assert_eq!(last.record_alias.as_deref(), Some(alias.as_str()));
+    assert!(last.details.is_empty());
+    assert_eq!(last.ts, parse_rfc3339(DELETION_DATE).unwrap());
+}
+
+#[then("the earlier entries for the record keep its alias, its address and their kinds")]
+fn earlier_entries_kept(computer: &mut Computer) {
+    let (_, alias) = computer.saved();
+    let log = computer.records().read_log(0..u64::MAX);
+    let entries: Vec<_> = log
+        .iter()
+        .filter(|entry| entry.record_alias.as_deref() == Some(alias.as_str()))
+        .collect();
+    let kinds: Vec<&str> = entries.iter().map(|entry| entry.kind.as_str()).collect();
+    assert_eq!(kinds, ["record_created", "record_deleted"]);
+    assert_eq!(
+        entries[0].details,
+        [DetailValue::Address(Address::parse(NOTES).unwrap())]
+    );
+}
+
+#[then("no log entry holds the sentinel content")]
+fn no_entry_holds_the_sentinel(computer: &mut Computer) {
+    let log = computer.records().read_log(0..u64::MAX);
+    assert!(!format!("{log:?}").contains(SENTINEL));
+}
+
+#[then("every log entry was read")]
+fn every_entry_read(computer: &mut Computer) {
+    let records = computer.records();
+    let seqs: Vec<u64> = records
+        .read_log(0..u64::MAX)
+        .iter()
+        .map(|entry| entry.seq)
+        .collect();
+    assert_eq!(seqs, (0..seqs.len() as u64).collect::<Vec<_>>());
+    assert_eq!(records.left_out(), 0);
+}
+
+#[then("asking again gives the same value")]
+fn same_value_again(computer: &mut Computer) {
+    let (id, _) = computer.saved();
+    let (purpose, value) = computer.purpose_value.clone().expect("a purpose value");
+    assert_eq!(
+        computer
+            .records()
+            .purpose_value(id, &purpose, PURPOSE_INPUT)
+            .unwrap(),
+        value
+    );
+}
+
+#[then("another purpose gives a different value")]
+fn other_purpose_differs(computer: &mut Computer) {
+    let (id, _) = computer.saved();
+    let (_, value) = computer.purpose_value.clone().expect("a purpose value");
+    let other = computer
+        .records()
+        .purpose_value(id, "another_purpose", PURPOSE_INPUT)
+        .unwrap();
+    assert_ne!(other, value);
+}
+
+#[then(expr = "the purpose value for {string} is refused as not found")]
+fn purpose_value_refused(computer: &mut Computer, purpose: String) {
+    let (id, _) = computer.saved();
+    assert_eq!(
+        computer
+            .records()
+            .purpose_value(id, &purpose, PURPOSE_INPUT),
+        Err(Error::NotFound)
+    );
+}
+
+#[then(expr = "the message {string} reads {string}")]
+fn message_reads(_computer: &mut Computer, id: String, text: String) {
+    let message = OwnerMessage {
+        id: message_id(&id),
+        args: Vec::new(),
+    };
+    assert_eq!(
+        meep_web::i18n::render(&message).as_deref(),
+        Some(text.as_str())
+    );
+}
+
+#[then(
+    "the deletion page in docs says that earlier backups and copies outside Meep cannot be recalled"
+)]
+fn deletion_page_states_the_limits(_computer: &mut Computer) {
+    let page = std::fs::read_to_string(DELETION_PAGE).expect("docs/deletion.md");
+    for statement in [
+        "**Backups and exports made before the deletion still contain the record and its key**",
+        "**Copies outside Meep cannot be recalled.**",
+        "Backups you made before this deletion still contain this item until you delete those backups.",
+    ] {
+        assert!(
+            page.contains(statement),
+            "docs/deletion.md lacks: {statement}"
+        );
+    }
+}
+
 /// Runs a future to completion on this thread. Every step is synchronous, so no async runtime is
 /// needed and none is added (no new crate).
 fn block_on<F: Future>(future: F) -> F::Output {
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Deletion: tests first (002:T070, T077 read; D63-A, D64-A, D65-A)`. No trailers.
- **S1.3** First side. Use `cargo test --no-fail-fast` so every target runs. Report each result line.
  - `-p meep-storage --test log_store --test record_ops`: `log_store` 9 passed, 3 failed (`read_gives_back_the_appended_entries_in_seq_order`, `read_gives_only_the_entries_in_the_range`, `a_row_append_did_not_write_reads_as_none_in_its_place`); `record_ops` 15 passed, 1 failed (`the_record_store_reads_its_log_back_by_seq`).
  - `-p meep-storage --features plaintext-test-store --test log_store --test record_ops`: `log_store` 10 passed, 3 failed (the three above); `record_ops` 23 passed, 2 failed (the one above and `stored::a_log_entry_that_does_not_read_is_left_out_and_counted`).
  - `-p meep-acceptance --test acceptance`: `13 scenarios (8 passed, 5 failed)`; each of the five deletion scenarios fails at `And a record saved with sentinel content` (the stub log has no entry). The eight Story 1 scenarios pass.

## S2. The reader and the page (T077's read half; T070; FR-010, FR-011, LOG-02 item A)

- **S2.1** Apply this patch. It replaces the stub with `log_store::read` and adds `docs/deletion.md`.

````diff
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index 1aedb81..0743a29 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -3,15 +3,16 @@
 //! change_log.kind, change_log.prev_hash) plus its hash (change_log.hash). Triggers refuse any
 //! update or delete of a row and any insert that is not the next `seq`. An append runs inside the
 //! caller's transaction and reads the previous hash in that same transaction, so the entry lands
-//! with the change it records or not at all. Kind registration, allowed-detail checks and
-//! `verify()` come with the ports (T077 and on).
+//! with the change it records or not at all. `read` gives entries back by `seq` (T077's read half,
+//! D63-A); `verify()` comes with T077.
 
 use crate::sql;
 use meep_core::change_log::{ChainHash, ChainedEntry};
-use meep_core::clock::to_rfc3339;
-use meep_core::detail::DetailValue;
+use meep_core::clock::{parse_rfc3339, to_rfc3339};
+use meep_core::detail::{DetailKey, DetailValue};
 use meep_core::errors::{Cause, Error};
 use meep_core::ports::{Actor, EventKind, LogEntryView, Outcome};
+use rusqlite::types::ValueRef;
 use rusqlite::{Connection, OptionalExtension, Transaction, params};
 use serde_json::{Map, Value};
 use std::ops::Range;
@@ -48,6 +49,9 @@ END;";
 
 const SELECT_LAST: &str = "SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1";
 
+const SELECT_RANGE: &str = "SELECT seq, ts, record_alias, actor, outcome, kind, details
+    FROM change_log WHERE seq >= ?1 AND seq < ?2 ORDER BY seq";
+
 const INSERT_ENTRY: &str = "INSERT INTO change_log
     (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
@@ -134,9 +138,85 @@ pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error
     Ok(sealed)
 }
 
-/// The entries whose `seq` lies in `range` (T077's read half, D63-A). Not yet: wave 5a, S2.
-pub fn read(_conn: &Connection, _range: Range<u64>) -> Result<Vec<Option<LogEntryView>>, Error> {
-    Ok(Vec::new())
+/// The entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md `read`; T077's
+/// read half, D63-A). An entry whose row is not what `append` writes is `None` in its place, so the
+/// caller can leave it out and count it (D51-C, D54-A); only an error from the query itself fails.
+/// The hash columns are not read: checking the chain is `verify` (T077).
+pub fn read(conn: &Connection, range: Range<u64>) -> Result<Vec<Option<LogEntryView>>, Error> {
+    let bound = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
+    sql::query_rows(
+        conn,
+        SELECT_RANGE,
+        params![bound(range.start), bound(range.end)],
+        StoredEntry::read,
+    )
+    .map(|rows| rows.into_iter().map(StoredEntry::view).collect())
+    .map_err(|e| store_failed(&e))
+}
+
+/// One `change_log` row's body columns as stored. A column that is not what `append` writes is
+/// `None`; `record_alias` is `Some(None)` when it is SQL NULL (a store-level entry).
+struct StoredEntry {
+    seq: Option<i64>,
+    ts: Option<String>,
+    record_alias: Option<Option<String>>,
+    actor: Option<String>,
+    outcome: Option<String>,
+    kind: Option<String>,
+    details: Option<String>,
+}
+
+impl StoredEntry {
+    /// Columns 0 to 6 of `r`. Text that is not valid UTF-8, or a value of another type, reads as
+    /// `None`, so the entry is left out instead of failing the read (PL-64).
+    fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredEntry> {
+        let text = |i| -> rusqlite::Result<Option<String>> {
+            Ok(r.get_ref(i)?.as_str().ok().map(str::to_owned))
+        };
+        let record_alias = match r.get_ref(2)? {
+            ValueRef::Null => Some(None),
+            value => value.as_str().ok().map(|alias| Some(alias.to_owned())),
+        };
+        Ok(StoredEntry {
+            seq: r.get_ref(0)?.as_i64().ok(),
+            ts: text(1)?,
+            record_alias,
+            actor: text(3)?,
+            outcome: text(4)?,
+            kind: text(5)?,
+            details: text(6)?,
+        })
+    }
+
+    /// The entry, or `None` when any column is not what `append` writes.
+    fn view(self) -> Option<LogEntryView> {
+        let ts_text = self.ts?;
+        let ts = parse_rfc3339(&ts_text).ok()?;
+        if to_rfc3339(ts).ok()? != ts_text {
+            return None;
+        }
+        Some(LogEntryView {
+            seq: u64::try_from(self.seq?).ok()?,
+            ts,
+            record_alias: self.record_alias?,
+            actor: actor_from(&self.actor?)?,
+            outcome: outcome_from(&self.outcome?)?,
+            kind: EventKind::new(self.kind?),
+            details: details_from(&self.details?)?,
+        })
+    }
+}
+
+/// The details of a stored `details` member, in key order, or `None` when it is not a JSON object
+/// of known keys, each holding the canonical text of a value of its key's type.
+fn details_from(text: &str) -> Option<Vec<DetailValue>> {
+    let map: Map<String, Value> = serde_json::from_str(text).ok()?;
+    map.iter()
+        .map(|(key, value)| {
+            let key = DetailKey::from_code(key).ok()?;
+            DetailValue::from_stored(key, value.as_str()?).ok()
+        })
+        .collect()
 }
 
 /// The `details` member as stored: the canonical JSON object of each key's stored text, the same
@@ -159,6 +239,23 @@ fn actor_text(actor: Actor) -> &'static str {
     }
 }
 
+fn actor_from(text: &str) -> Option<Actor> {
+    match text {
+        "owner" => Some(Actor::Owner),
+        "system" => Some(Actor::System),
+        _ => None,
+    }
+}
+
+fn outcome_from(text: &str) -> Option<Outcome> {
+    match text {
+        "ok" => Some(Outcome::Ok),
+        "refused" => Some(Outcome::Refused),
+        "failed" => Some(Outcome::Failed),
+        _ => None,
+    }
+}
+
 fn outcome_text(outcome: Outcome) -> &'static str {
     match outcome {
         Outcome::Ok => "ok",
diff --git a/docs/deletion.md b/docs/deletion.md
new file mode 100644
index 0000000..78e0cbf
--- /dev/null
+++ b/docs/deletion.md
@@ -0,0 +1,53 @@
+# Deleting a record
+
+What deleting a record in Meep does, what it cannot do, and what the change log keeps
+(spec 002 User Story 3; FR-010, FR-011, FR-012, R8, LOG-02 item A; task T070).
+
+## What deleting does
+
+- The record's content and its own key are destroyed. Nothing in Meep can read the record again:
+  not a feature, not you, and not anyone who later holds the store's key (FR-010, R8).
+- No copy of either is left anywhere Meep manages: the store file, its history working files
+  (the write-ahead log) and its freed space (FR-010, SC-002).
+- Values a feature made from the record's key for a purpose (for example a fingerprint of an
+  earlier value) become meaningless, because the key they came from is gone (FR-012, NAMES-02).
+- The change log gains one entry: that a record was deleted, and the date (FR-011).
+
+## What deleting cannot do
+
+Meep cannot recall copies it does not manage (FR-010, R8, spec 001 FR-033):
+
+- **Backups and exports made before the deletion still contain the record and its key**, until
+  you delete those backups or exports yourself. Meep does not change them, and does not claim to.
+- **Copies outside Meep cannot be recalled.** Anything copied, printed, exported or shared before
+  the deletion stays wherever it went.
+
+When you delete, Meep tells you so (`record-delete-backups-note`, wording approved by the owner,
+D29):
+
+> Backups you made before this deletion still contain this item until you delete those backups.
+
+## What the change log keeps after a deletion
+
+The change log is append-only, so a deletion adds an entry and changes none (FR-013, FR-014).
+After a record is deleted (LOG-02, FR-011):
+
+- **The deletion entry** holds only the fact that a record was deleted (`record_deleted`), the
+  record's alias, and the date, with no time of day. It holds no content, no key and no address.
+- **The earlier entries for that record** stay as they were. They keep:
+  - the record's alias;
+  - its address (for example `Alpha.Meep.Personal.Notes.Sample`);
+  - the kinds of the events (for example `record_created`, `record_updated`, `name_added`);
+  - the roles and positions of the parts that changed (for example `family[2]`);
+  - their dates and times.
+- A feature may log its own event with the deletion (for example a name's deletion); it carries
+  the same date only, and only the details the feature registered.
+- The log names a record by its alias, never by its id (FR-048), and none of these entries holds
+  the record's content or its key (FR-014).
+
+These earlier entries survive by design: the log is a hash chain, so it cannot be rewritten
+without breaking it. A tamper-evident log cannot also forget, which is why content never goes into
+it (LOG-01, LOG-02 item A).
+
+Part roles can say something on their own: a role such as `particle` can hint at a naming
+tradition, even though the name itself is gone (LOG-02).
````

- **S2.2** Commit S2.1 as one commit with the subject `Deletion: read the log back, and the owner's page (002:T070, T077 read; D63-A)`. No trailers.
- **S2.3** Second side: the three commands of S1.3 now pass with no failures (`log_store` 12, then 13 with the plaintext store; `record_ops` 16, then 25; `13 scenarios (13 passed)` and `77 steps (77 passed)`).

## S3. Tasks (T070 ticked; T077 noted)

- **S3.1** Apply this patch.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index f49df96..8eabd00 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -163,7 +163,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-05 (orchestrator, reversible):** the derivation is `keys::purpose_value` (HMAC-SHA-256 of the input under the HKDF purpose subkey); `Records` implements `KeyCustody` in `records.rs` because it holds the store and the record-wrapping subkey (directive `Meep-Directive-ORC_2026-12-05_0555-CT`). After a delete nothing is kept about the record, so the call is `NotFound`; `RecordKeyDestroyed` is only for a record whose key alone was destroyed (D55-A). The fake follows.
 - [x] T069 [US3] Implement delete with crypto-shredding in `crates/meep-storage/src/shred.rs`: one transaction that overwrites the wrapped-key row with zeros, deletes it, deletes the record and appends `record_deleted`, then checkpoints and truncates the write-ahead log, with `secure_delete` on; cite data-model.md record_keys.wrapped_key, record_keys.wrap_nonce, records.content_ct, change_log.kind (FR-009, FR-010, FR-011, R8, PLAN-16) **[UNBLOCKS 001]**
   - **Note 2026-12-05 (orchestrator, reversible):** done in `shred.rs`, called by `Records::delete` (directive `Meep-Directive-ORC_2026-12-05_0555-CT`). The deletion entry and the feature's events carry the date only. The stored address is not checked on delete (FOUND-13 item 4 names save and update). The checkpoint never waits for a reader (FR-041); one that cannot finish is owed, retried before the next write and counted in `Records::checkpoints_failed` (D56-A).
-- [ ] T070 [US3] Run the acceptance feature `tests/acceptance/features/deletion.feature` (Story 3 scenarios 1 to 5) and quickstart scenarios 7 to 9; document in `docs/` the limits stated in FR-010 (copies outside Meep and earlier backups cannot be recalled); fix until green (SC-002) Also list what survives in the change log after a deletion: the earlier entries for that record keep its alias, address, event kinds, changed part roles and positions, and dates; the deletion entry holds only the fact and the date; part roles such as `particle` can hint at a naming tradition (LOG-02, FR-011).
+- [x] T070 [US3] Run the acceptance feature `tests/acceptance/features/deletion.feature` (Story 3 scenarios 1 to 5) and quickstart scenarios 7 to 9; document in `docs/` the limits stated in FR-010 (copies outside Meep and earlier backups cannot be recalled); fix until green (SC-002) Also list what survives in the change log after a deletion: the earlier entries for that record keep its alias, address, event kinds, changed part roles and positions, and dates; the deletion entry holds only the fact and the date; part roles such as `particle` can hint at a naming tradition (LOG-02, FR-011).
+  - **Note 2026-12-05 (orchestrator, reversible):** `tests/acceptance/features/deletion.feature` runs Story 3 scenarios 1 to 5 and quickstart scenarios 7 to 9 against `startup::start` and the record store, and each check is repeated after a restart; `docs/deletion.md` states the FR-010 limits and what the change log keeps (LOG-02 item A) (directive `Meep-Directive-ORC_2026-12-05_2028-CT`). The byte scan runs on the unencrypted test store in `destruction_scan.rs`, not in the acceptance crate (D64-A). Scenario 5 checks the approved message `record-delete-backups-note` and the docs page; showing it in the delete confirmation is spec 001 T111 and spec 010 (D65-A). The log is read through `Records::read_log` (D63-A).
 
 ---
 
@@ -180,6 +181,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [ ] T075 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_clock.rs`: when the clock goes backwards between entries the chain still verifies and entries stay ordered by `seq`, with `ts` informational only; cite data-model.md change_log.ts, change_log.seq (FR-013, spec edge cases)
 - [ ] T076 [US4] Write failing crash-and-restart tests in `crates/meep-storage/tests/crash/unexpected_stop.rs`: a process killed while the store is open leaves no marker to clear, and the next start checks that the store is intact and the chain verifies before opening normally; if either fails the damaged path in User Story 5 applies (FR-034, SC-013, FOUND-04) **[needs log verification]**
 - [ ] T077 [US4] Implement `ChangeLog::verify` and `read` in `crates/meep-storage/src/log_store.rs`, returning the count or `ChainBroken{first_seq}`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, PLAN-17) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
+  - **Note 2026-12-05 (orchestrator, reversible):** the read half is done, ahead of the rest of User Story 4 (D63-A, directive `Meep-Directive-ORC_2026-12-05_2028-CT`): `log_store::read(conn, range)` gives the entries whose `seq` lies in the range, in `seq` order, with `None` in place of a row that is not what `append` writes; `Records::read_log` leaves those out and counts them in `left_out` (D51-C, D54-A). An entry with a detail key or NoticeId this version does not know (newer data, LOG-02 item B) is one of them. `verify` and the `ChangeLog` port on `Records` remain.
 - [ ] T078 [US4] Implement the kind registry and detail validation in `crates/meep-core/src/change_log.rs` with the v1.0 foundation kinds from contracts/change-log-entry.md; cite data-model.md change_log.kind, change_log.details (FR-014, FOUND-01) **[UNBLOCKS 001]**; the same validation is applied to events passed through the record operations (FOUND-08)
   - **Note 2026-12-04 (orchestrator, reversible):** the registry the record store needs is `meep_core::change_log::Registry` (D47-A, directive `Meep-Directive-ORC_2026-12-04_1923-CT`): the foundation kinds, `register_kind`, `register_address` and the detail checks, shared by the fakes and the real store. Registration is per process and not stored. The rest of T078 stays here.
 - [ ] T079 [US4] Implement the start-up sequence in `crates/meep-storage/src/startup.rs`: take the lock, open, run the integrity check and chain verification, then open normally or hand over to damaged-store handling (FR-034, FR-024, FOUND-04, FOUND-03)
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: deletion acceptance task (002:T070, T077)`. No trailers.

## S4. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed.

```bash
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
scenarios() { # $1 = expected scenarios, all passed
  local out; out="$(mktemp)"
  MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
  grep -x "$1 scenarios ($1 passed)" "$out"
}
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-storage/src/log_store.rs crates/meep-storage/src/records.rs crates/meep-storage/tests/log_store.rs crates/meep-storage/tests/record_ops.rs docs/deletion.md docs/directives/Meep-Directive-ORC_2026-12-05_2028-CT.md specs/002-foundation/tasks.md tests/acceptance/features/deletion.feature tests/acceptance/tests/acceptance.rs " ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 295 --workspace
run 143 -p meep-storage --features plaintext-test-store
run 159 -p meep-storage --features in-memory-key-store
run 131 -p meep-storage --features failpoints
scenarios 13
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=295`, `passed=143`, `passed=159` and `passed=131`, each with `failed=0`, and the acceptance run `13 scenarios (13 passed)`. On the 4d2 base they are 291, 138, 155 and 127, and 8 scenarios. `Cargo.lock` and every `Cargo.toml` are unchanged (the file list says so). `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the owner decisions this directive cites, and the tasks ticked.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
