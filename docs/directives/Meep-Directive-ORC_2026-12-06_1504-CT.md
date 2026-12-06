# Meep-Directive-ORC_2026-12-06_1504-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-change-log-acceptance` from `origin/main`. Wave 6d2 of spec 002 (Phase 6, User Story 4): the test-only hook that edits a store outside Meep (D74-B, D80-A) and the acceptance run `change_log.feature` (closes T081). With S3, the Story 1 scenarios no feature ran yet (owner decision D117). |
| Expected base | `origin/main` with waves 6c (#111, directive `Meep-Directive-ORC_2026-12-05_2348-CT`) and 6d1 (#110, directive `Meep-Directive-ORC_2026-12-06_1149-CT`) merged, or a later `main` that contains both. The dry run used `318d371` (`main` after #112). #113 and #114 are docs only and change no file this wave reads. Check F1 to F5 first; stop if any is false. |
| Supersedes | Nothing. The 6d2 half of the draft `Meep-Directive-ORC_2026-12-06_0236-CT` (split by D82-A). |
| Not in this directive | The rescue backup and its offer, and a store that cannot be read at all (User Story 5, waves 7d and 7e); several browser tabs (spec 010); continuous detection of a whole-store rollback (FR-013, R7 v1.1). |
| Standard | STD-02 |

**Owner confirmation (2026-12-05 and 2026-12-06):**
- **D74-B:** a test-only hook under the existing `in-memory-key-store` feature lets the acceptance crate edit the encrypted store as a hand edit would, then start Meep again. No new feature flag.
- **D80-A:** the hook offers named edits only, each fixed SQL through `sql`. No raw connection, no key and no manifest or lock change.
- **D81-A:** quickstart 20 (hard-kill Meep, start again) is simulated in process: the store folder is copied as it stands while Meep runs with a pending write-ahead file, the program is dropped, and Meep starts on the copy. The real kill is 6c's `crates/meep-storage/tests/crash/unexpected_stop.rs`.
- **D82-A:** wave 6d splits; this is 6d2.
- **D86-A:** the interim text `store-damaged-readonly-interim` (D75-A) stays until wave 7e.
- **D117 (S3 only):** Story 1 scenario 9 and the read-only halves of scenarios 7 and 10 run here, in their own feature. **If the owner does not confirm D117, remove S3 and the two accept lines marked "S3" before sending; the rest of this directive stands as written** (with the T053 note gone and 31 scenarios instead of 35).
- **Earlier, unchanged:** D29 (message texts), D47-A, D52-A, D64-A (no unencrypted store in the acceptance crate), D66-A amended, D67-A, D71-A, D72-A, D75-A, D76-B, D77-A, FR-013, FR-014, FR-024, FR-028, FR-029, FR-033, FR-034, SC-003, SC-013, FOUND-01, FOUND-03, FOUND-04, FOUND-07, LOG-02, ENG-02 and principle 26.

**Settled by the orchestrator (technical, reversible):**
- **The hook, `crates/meep-storage/src/outside_edit.rs`.** Declared in `lib.rs` behind `#[cfg(feature = "in-memory-key-store")]`, the feature that is already test-only, so no new feature and no feature-unification change.
  - `OutsideEdit::open(dir, key_store)` unwraps the data key through the keychain slot and opens the store through `Store::open`, so the FOUND-07 start-up guard refuses it in any build but a debug build run with `MEEP_ALLOW_TEST_FEATURES=1`. It takes no lock: the steps use it only after "Meep stops" (FR-024). No key and no connection leaves the crate.
  - Named edits: `try_change_entry` and `try_remove_entry` run with the append-only triggers in place, so the store refuses them (FR-014); `edit_entry`, `remove_entry` and `move_entry` drop the two triggers first, as a hand edit would (`move_entry` swaps an entry with the one after it); `damage_last_page` folds the write-ahead file in, closes the store and flips one byte in the last page (the same damage 6c's `startup_check.rs` makes).
  - Every statement is a named `&'static str` constant through `sql::execute`, `sql::execute_batch` or `sql::query_row` (SEC-05, `check-sec05.sh` check 5). Every edit must change exactly one row, so an edit that missed its entry is an error, not a silent pass.
  - It embeds the existing marker `MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE` as a `#[used] static`, as `keychain.rs` does, so if the `cfg` line were ever lost, `check-release-features.sh` item 3 finds the marker in a release artifact.
  - `store.rs`'s `STORE_FILE` becomes `pub(crate)` so the hook names the store file without a second copy of the name.
- **No test that the hook is refused without the test variable.** Tests cannot remove the variable in process (edition 2024 makes `remove_var` unsafe, and unsafe code is forbidden; see `tests/test_features_guard.rs`). The accept block instead checks that the hook opens only through `Store::open` and has no other way in (no `Connection`, no `open_read_only`, no `format!`); `Store::open` is where the guard runs, and `test_features_guard.rs` tests the guard itself.
- **The feature, `tests/acceptance/features/change_log.feature`** (12 scenarios, the outline counting 3). Every scenario runs on a store a real first run made, with random keys (PL-57). Each cites its Story 4 scenario, quickstart row and requirement IDs.

  | # | Scenario | Covers |
  |---|---|---|
  | 1 | A save adds an entry at the end with the time of the save, the record's alias (never its ID) and only the address | Story 4 #1; FR-014, FOUND-01, R8 |
  | 2 | Three saves give a history of 4 entries that verifies; the start shows no warning | #2; Q10; FR-013, SC-003 |
  | 3 to 5 | Outline: entry 2 `edited` / `removed` / `moved` outside Meep. The next start warns `history-does-not-verify` naming entry 2, then `store-read-only`; a save is refused as read-only; the check fails at entry 2 | #3; Q10; SC-003, D67-A, D72-A, D76-B |
  | 6 | Changing or removing entry 1 is refused by the store's own rules, and the history still verifies at the next start | #4; Q11; FR-014 |
  | 7 | A feature that logs a detail its kind is not registered for is refused, nothing is written, and no detail key accepts key-shaped text or the record's content | #5; Q11; FOUND-01, R8 |
  | 8 | A feature's own kind (`name_edited`, a changed part) is logged right after `record_created`, for the same record at the same time, in the same format, and the history verifies | #6; FOUND-01, FOUND-08, D52-A |
  | 9 | The history warning renders as the approved D29 text with entry 2, names a software fault or editing outside Meep, and no intruder | #7; Q24; FR-033, FOUND-03 |
  | 10 | A damaged last page gives `store-damaged-readonly-interim` alone, a different text from the history one; saves are refused | #8; Q24; FR-033, D75-A |
  | 11 | After a simulated power cut (D81-A), the next start checks, opens read-write with no warning, the history verifies, a save works, and no first-run marker is left | Q20; FR-034, SC-013, D71-A |
  | 12 | With the clock set back a day between two saves, the history verifies and the newer entry follows the older in order | Q28; FR-013 |

- **S3, the Story 1 block (`tests/acceptance/features/store_checks.feature`, 4 scenarios, the outline counting 2).** Story 1 scenario 7, read-only half (a store with an edited history entry, or a damaged last page, opens read-only with a warning, refuses saves, and after Meep stops its files are unchanged apart from SQLite's index, D77-A); scenario 9 (after a simulated unexpected stop the next start opens normally and the history verifies); scenario 10, read-only half (when that check fails after an unexpected stop, the store opens read-only with the history warning). It reuses S1's steps and adds two of its own. A note under T053 says where each Story 1 scenario now runs. Scenario 8 and the backup halves of 7 and 10 come with waves 7d and 7e; scenario 13 needs the shell.
- **Start-up cost in an optimized build** (the measurement promised to the TPM when 6c was cleared; a known cost that grows with the history). A store with 10,001 log entries, median of 5 starts, `--release` with `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true`: a real release binary cannot carry the test-only key store (FOUND-07), and the start-up guard refuses any build without debug assertions, so this is the optimized code with assertions left on.

  | Start | Runs (ms) | Median |
  |---|---|---|
  | With the check (read-only check, then read-write open), as on `main` | 147.3, 151.7, 158.9, 161.6, 195.2 | **158.9 ms** |
  | Without the check (one read-write open, as before 6c) | 4.6, 4.8, 4.9, 5.4, 7.0 | **4.9 ms** |

  So the check costs about 154 ms per 10,001 entries in optimized code, against about 533 ms in the debug build 6c measured. It grows with the history, because `verify` reads every entry. Recorded as a known cost; nothing in the spec sets a start-up budget.

**How to apply the steps.** Each code step is one patch.
1. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository.
2. Run `git apply --check <file>` from the repository root.
3. If it passes, run `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Change no file the steps don't name. `Cargo.lock` and every `Cargo.toml` stay unchanged.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `origin/main` contains 6c and 6d1: `docs/directives/Meep-Directive-ORC_2026-12-05_2348-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-06_1149-CT.md` exist; `crates/meep-storage/src/startup.rs` has `pub fn warnings(&self) -> Vec<OwnerMessage> {` and `pub const CREATING_FILE: &str = "store.creating";`; `crates/meep-core/src/change_log.rs` has `pub fn verify_chain(`.
- F2. None of these exists: `crates/meep-storage/src/outside_edit.rs`, `crates/meep-storage/tests/outside_edit.rs`, `tests/acceptance/features/change_log.feature`, `tests/acceptance/features/store_checks.feature`.
- F3. `crates/meep-storage/src/store.rs` has the line `const STORE_FILE: &str = "store.db";` once, and `crates/meep-storage/src/lib.rs` has no `outside_edit`.
- F4. `specs/002-foundation/tasks.md` has the line start `- [ ] T081 [US4]` once and the line start `- [ ] T053 [US1]` once.
- F5. `crates/meep-web/locales/en/foundation.ftl` has the lines starting `history-does-not-verify = `, `store-read-only = ` and `store-damaged-readonly-interim = `.

---

## S0. Record

- **S0.1** Create branch `feat/002-change-log-acceptance` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-06_1504-CT.md`.

## S1. Tests first (T081)

- **S1.1** Apply this patch. It adds:
  - `crates/meep-storage/tests/outside_edit.rs` (4 tests of the hook);
  - `tests/acceptance/features/change_log.feature` and its steps in `tests/acceptance/tests/acceptance.rs`;
  - the hook's module in `lib.rs`, with a stub `OutsideEdit` whose edits do nothing, so the tests build.

````diff
diff --git a/crates/meep-storage/src/lib.rs b/crates/meep-storage/src/lib.rs
index 8a4e514..3eec6d6 100644
--- a/crates/meep-storage/src/lib.rs
+++ b/crates/meep-storage/src/lib.rs
@@ -5,6 +5,9 @@ pub mod keychain;
 pub mod keys;
 pub mod lock;
 pub mod log_store;
+/// Test-only: editing a store outside Meep for the acceptance tests (D74-B, FOUND-07).
+#[cfg(feature = "in-memory-key-store")]
+pub mod outside_edit;
 pub mod records;
 pub mod recovery;
 mod shred;
diff --git a/crates/meep-storage/src/outside_edit.rs b/crates/meep-storage/src/outside_edit.rs
new file mode 100644
index 0000000..255af7c
--- /dev/null
+++ b/crates/meep-storage/src/outside_edit.rs
@@ -0,0 +1,64 @@
+//! Editing a store outside Meep, for the acceptance tests only (spec 002 T081; owner decisions
+//! D74-B, D80-A). It stands in for someone who has the key and opens the encrypted store with
+//! another program, so Story 4's tampering scenarios run end to end on the real encrypted store
+//! (D64-A). It offers named edits only, each a fixed statement through `sql`, so no SQL is built at
+//! run time and no connection or key leaves the crate (SEC-05, PL-57). It is compiled only with the
+//! test-only `in-memory-key-store` feature and opens through `Store::open`, so the start-up guard
+//! refuses it in any other build or without the test variable (FOUND-07). It takes no lock: a test
+//! uses it only after Meep has stopped (FR-024).
+
+use crate::keychain::KeyStore;
+use crate::slots;
+use crate::store::Store;
+use meep_core::errors::Error;
+use std::path::Path;
+
+/// Embedded so the release check finds it if this module ever reaches a build (FOUND-07).
+#[used]
+static OUTSIDE_EDIT_MARKER: &str = "MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE";
+
+/// An encrypted store opened as another program with the right key would open it.
+pub struct OutsideEdit {
+    _store: Store,
+}
+
+impl OutsideEdit {
+    /// Open the store in `dir` with the key this computer's keychain holds for it, through
+    /// `Store::open` (so the start-up guard applies), with no lock and none of Meep's rules.
+    pub fn open(dir: &Path, key_store: &dyn KeyStore) -> Result<OutsideEdit, Error> {
+        let data_key =
+            slots::unwrap_with_keychain(dir, key_store)?.ok_or(Error::StoreKeyRejected)?;
+        let store = Store::open(dir, &data_key.db_key()?)?;
+        Ok(OutsideEdit { _store: store })
+    }
+
+    /// Stub (tests first): does nothing yet.
+    pub fn try_change_entry(&mut self, _seq: u64) -> Result<(), Error> {
+        Ok(())
+    }
+
+    /// Stub (tests first): does nothing yet.
+    pub fn try_remove_entry(&mut self, _seq: u64) -> Result<(), Error> {
+        Ok(())
+    }
+
+    /// Stub (tests first): does nothing yet.
+    pub fn edit_entry(&mut self, _seq: u64) -> Result<(), Error> {
+        Ok(())
+    }
+
+    /// Stub (tests first): does nothing yet.
+    pub fn remove_entry(&mut self, _seq: u64) -> Result<(), Error> {
+        Ok(())
+    }
+
+    /// Stub (tests first): does nothing yet.
+    pub fn move_entry(&mut self, _seq: u64) -> Result<(), Error> {
+        Ok(())
+    }
+
+    /// Stub (tests first): does nothing yet.
+    pub fn damage_last_page(self) -> Result<(), Error> {
+        Ok(())
+    }
+}
diff --git a/crates/meep-storage/tests/outside_edit.rs b/crates/meep-storage/tests/outside_edit.rs
new file mode 100644
index 0000000..86527b9
--- /dev/null
+++ b/crates/meep-storage/tests/outside_edit.rs
@@ -0,0 +1,111 @@
+//! The test-only hook that edits a store outside Meep (spec 002 T081; owner decisions D74-B,
+//! D80-A). Each named edit lands where it says, the store's own rules still refuse a change or a
+//! removal of an entry, and a damaged page reads as unreadable data at the next start. Stores are
+//! made by a real first run with random keys (PL-57); content is synthetic.
+#![cfg(feature = "in-memory-key-store")]
+#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
+
+mod support;
+
+use meep_core::address::Address;
+use meep_core::errors::Error;
+use meep_core::messages::MessageId;
+use meep_core::ports::{Provenance, RecordStore};
+use meep_storage::keychain::InMemoryKeyStore;
+use meep_storage::outside_edit::OutsideEdit;
+use meep_storage::records::Records;
+use meep_storage::startup::{self, OpenStore, Recovery};
+use std::path::Path;
+use std::sync::Arc;
+use support::startup_kit::open_store;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+
+fn start(dir: &Path, keys: &InMemoryKeyStore) -> OpenStore {
+    open_store(startup::start(dir, keys, Recovery::NotGiven, &support::clock()).unwrap())
+}
+
+fn records(dir: &Path, keys: &InMemoryKeyStore) -> Records {
+    let records = start(dir, keys)
+        .into_records(Arc::new(support::clock()))
+        .unwrap();
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    records
+}
+
+/// A store a first run made, holding three saved records: log entries 0 to 3. Meep has stopped.
+fn store_with_three_records(dir: &Path, keys: &InMemoryKeyStore) {
+    drop(start(dir, keys));
+    let records = records(dir, keys);
+    for i in 0..3 {
+        let content = format!("synthetic record {i} {}", "x".repeat(900)).into_bytes();
+        records
+            .save(NOTES, content, Provenance::Entered, vec![])
+            .unwrap();
+    }
+}
+
+fn edited(edit: fn(&mut OutsideEdit, u64) -> Result<(), Error>) -> Result<u64, Error> {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = InMemoryKeyStore::new();
+    store_with_three_records(dir.path(), &keys);
+    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
+    edit(&mut outside, 2).unwrap();
+    drop(outside);
+    records(dir.path(), &keys).verify()
+}
+
+/// FR-013, SC-003: an edited, removed or moved entry breaks the chain at that entry.
+#[test]
+fn each_hand_edit_breaks_the_chain_at_the_entry_it_names() {
+    let broken = Err(Error::ChainBroken { first_seq: 2 });
+    assert_eq!(edited(OutsideEdit::edit_entry), broken, "edited");
+    assert_eq!(edited(OutsideEdit::remove_entry), broken, "removed");
+    assert_eq!(edited(OutsideEdit::move_entry), broken, "moved");
+}
+
+/// FR-014: with the store's rules in place, changing or removing an entry is refused and the
+/// history still verifies.
+#[test]
+fn changing_or_removing_an_entry_under_the_rules_is_refused() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = InMemoryKeyStore::new();
+    store_with_three_records(dir.path(), &keys);
+    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
+    assert!(outside.try_change_entry(1).is_err());
+    assert!(outside.try_remove_entry(1).is_err());
+    drop(outside);
+    assert_eq!(records(dir.path(), &keys).verify(), Ok(4));
+}
+
+/// An edit that names no entry is an error, so a missed edit is never taken for one that landed.
+#[test]
+fn an_edit_of_an_entry_that_does_not_exist_is_an_error() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = InMemoryKeyStore::new();
+    store_with_three_records(dir.path(), &keys);
+    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
+    assert!(outside.edit_entry(99).is_err());
+    drop(outside);
+    assert_eq!(records(dir.path(), &keys).verify(), Ok(4));
+}
+
+/// FR-033, D75-A: a damaged last page is unreadable data at the next start, not a broken history.
+#[test]
+fn a_damaged_last_page_reads_as_unreadable_data() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = InMemoryKeyStore::new();
+    store_with_three_records(dir.path(), &keys);
+    OutsideEdit::open(dir.path(), &keys)
+        .unwrap()
+        .damage_last_page()
+        .unwrap();
+    let ids: Vec<MessageId> = start(dir.path(), &keys)
+        .warnings()
+        .into_iter()
+        .map(|m| m.id)
+        .collect();
+    assert_eq!(ids, vec![MessageId::StoreDamagedReadonlyInterim]);
+}
diff --git a/tests/acceptance/features/change_log.feature b/tests/acceptance/features/change_log.feature
new file mode 100644
index 0000000..6a7c478
--- /dev/null
+++ b/tests/acceptance/features/change_log.feature
@@ -0,0 +1,109 @@
+# Spec 002 Story 4: every change is recorded in a tamper-evident history (T081; Story 4 scenarios 1
+# to 8; quickstart scenarios 10, 11, 20, 24 and 28). Each scenario runs on the encrypted store a
+# first run made, with an in-memory key store standing in for the keychain. Edits "outside Meep"
+# go through the test-only hook behind the in-memory-key-store feature (owner decisions D74-B,
+# D80-A) and happen only after Meep stops (FR-024).
+Feature: Every change is recorded in a tamper-evident history
+
+  Scenario: A save adds an entry at the end with its time, the record and only its registered details
+    # Story 4 scenario 1 (FR-014, FOUND-01, R8)
+    Given a store Meep has made
+    And 1 record saved
+    Then the last entry is "record_created" at the time of the save, names the record by its alias and holds only the address
+
+  Scenario: A history of several entries verifies and says how many it checked
+    # Story 4 scenario 2, quickstart 10 (FR-013, SC-003)
+    Given a store Meep has made
+    And 3 records saved
+    When Meep starts again with its record store
+    Then the start shows no warning
+    And the history verifies with 4 entries
+
+  Scenario Outline: A history edited outside Meep opens read-only and names the first broken entry
+    # Story 4 scenario 3, quickstart 10 (FR-013, FR-028, SC-003, D67-A, D72-A, D76-B)
+    Given a store Meep has made
+    And 3 records saved
+    When Meep stops
+    And entry 2 is <edit> outside Meep
+    And Meep starts again with its record store
+    Then the start warns "history-does-not-verify" naming entry 2, then "store-read-only"
+    And saving a record is refused because the store is read-only
+    And the history check fails at entry 2
+
+    Examples:
+      | edit    |
+      | edited  |
+      | removed |
+      | moved   |
+
+  Scenario: Changing or removing an earlier entry is refused
+    # Story 4 scenario 4, quickstart 11 (FR-014): the record store has no way to change or remove
+    # an entry, and the store's own rules refuse it even from outside Meep
+    Given a store Meep has made
+    And 3 records saved
+    When Meep stops
+    Then an attempt to change entry 1 is refused
+    And an attempt to remove entry 1 is refused
+    When Meep starts again with its record store
+    Then the start shows no warning
+    And the history verifies with 4 entries
+
+  Scenario: A feature cannot put content or key material in an entry
+    # Story 4 scenario 5, quickstart 11 (FR-014, FOUND-01, R8)
+    Given a store Meep has made
+    And 1 record saved
+    When a feature saves a record with its own kind and a detail it did not register for it
+    Then the save is refused for that detail and nothing is written
+    And no detail can hold key-shaped text or the record's content
+
+  Scenario: A feature's own kind is logged in the same entry format
+    # Story 4 scenario 6 (FOUND-01, FOUND-08, D52-A)
+    Given a store Meep has made
+    And 1 record saved
+    When a feature saves a record with its own kind "name_edited" and the changed part "family" at 1
+    Then the last two entries are "record_created" then "name_edited", for the same record at the same time
+    And the history verifies with 4 entries
+
+  Scenario: The history message names the entry and the likely causes, never an intruder
+    # Story 4 scenario 7, quickstart 24 (FR-033, FOUND-03, D29)
+    Given a store Meep has made
+    And 3 records saved
+    When Meep stops
+    And entry 2 is edited outside Meep
+    And Meep starts again
+    Then the history message reads the approved text naming entry 2
+    And it names a software fault or editing outside Meep, and no intruder
+
+  Scenario: Data that cannot be read gives a different message from a broken history
+    # Story 4 scenario 8, quickstart 24 (FR-033, FOUND-03, D72-A, D75-A); the approved text with the
+    # rescue backup offer returns with User Story 5 (D86-A)
+    Given a store Meep has made
+    And 3 records saved
+    When Meep stops
+    And the last page of the store is damaged outside Meep
+    And Meep starts again with its record store
+    Then the start warns only "store-damaged-readonly-interim"
+    And saving a record is refused because the store is read-only
+    And that message is not the history message
+
+  Scenario: After a hard stop the next start checks the store and opens it normally
+    # Quickstart 20 (FR-034, SC-013, FOUND-04, D71-A). Per owner decision D81-A the power cut is
+    # simulated: the store folder is copied as it stands while Meep runs with a pending write-ahead
+    # file. The real kill is crates/meep-storage/tests/crash/unexpected_stop.rs.
+    Given a store Meep has made
+    And 3 records saved
+    When the power fails while Meep runs
+    And Meep starts again with its record store
+    Then the start shows no warning
+    And the history verifies with 4 entries
+    And a record can be saved
+    And no first-run marker is left in the store folder
+
+  Scenario: A clock set back between two saves leaves the history verifying and in order
+    # Quickstart 28 (FR-013)
+    Given a store Meep has made
+    And 1 record saved
+    When Meep starts again with its record store and the clock set back a day
+    And another record is saved
+    Then the newest entry is dated a day before the one before it, and follows it in order
+    And the history verifies with 3 entries
diff --git a/tests/acceptance/tests/acceptance.rs b/tests/acceptance/tests/acceptance.rs
index ff244b1..57c1a99 100644
--- a/tests/acceptance/tests/acceptance.rs
+++ b/tests/acceptance/tests/acceptance.rs
@@ -1,7 +1,8 @@
 //! Given/When/Then acceptance tests (spec 002 T053, T063, T070 and later; ENG-02). Each feature file in
 //! `features/` runs against synthetic stores in temporary folders, with an in-memory key store
 //! standing in for the keychain. Scenarios tagged `@needs-first-run-page` wait on the shell's
-//! first-run page (T161) and are not run yet.
+//! first-run page (T161) and are not run yet. Story 4's edits outside Meep go through the test-only
+//! hook `meep_storage::outside_edit` (owner decisions D74-B, D80-A).
 #![forbid(unsafe_code)]
 // ERR-01: this is test code. With `harness = false` it is not built with `cfg(test)`, so the
 // test-code allowances of clippy.toml do not reach it on their own.
@@ -9,18 +10,21 @@
 
 use cucumber::{World, given, then, when};
 use meep_core::address::Address;
-use meep_core::clock::{FixedClock, parse_rfc3339};
-use meep_core::detail::DetailValue;
+use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
+use meep_core::detail::{DetailKey, DetailValue, PartRole};
 use meep_core::envelope::{AUTHORITY, Envelope};
 use meep_core::errors::Error;
 use meep_core::ids::{AccountId, RecordId, StoreId};
 use meep_core::messages::{MessageId, OwnerMessage};
-use meep_core::ports::{Actor, KeyCustody, Outcome as EntryOutcome, Provenance, RecordStore};
+use meep_core::ports::{
+    Actor, Event, EventKind, KeyCustody, Outcome as EntryOutcome, Provenance, RecordStore,
+};
 use meep_storage::keychain::{InMemoryKeyStore, KeyStore};
 use meep_storage::lock::LOCK_FILE;
+use meep_storage::outside_edit::OutsideEdit;
 use meep_storage::records::Records;
 use meep_storage::recovery::RecoveryKey;
-use meep_storage::startup::{self, OpenStore, Recovery, Refusal, Started};
+use meep_storage::startup::{self, CREATING_FILE, OpenStore, Recovery, Refusal, Started};
 use std::fmt;
 use std::future::Future;
 use std::path::{Path, PathBuf};
@@ -48,6 +52,16 @@ const ADDRESS_FIXTURES: &str = concat!(
     env!("CARGO_MANIFEST_DIR"),
     "/../../tests/fixtures/addresses.json"
 );
+/// The foundation's message catalogue, to compare a rendered warning with its approved text (D29).
+const FOUNDATION_CATALOG: &str = concat!(
+    env!("CARGO_MANIFEST_DIR"),
+    "/../../crates/meep-web/locales/en/foundation.ftl"
+);
+/// The clock a day before `clock()`, for the scenario with the clock set back (quickstart 28).
+const A_DAY_EARLIER: &str = "2026-11-29T09:00:00Z";
+/// The marks Fluent puts around a value it places in a message.
+const FSI: &str = "\u{2068}";
+const PDI: &str = "\u{2069}";
 /// Synthetic content for the records a step saves after the first.
 const OTHER_CONTENT: &[u8] = b"synthetic second record content";
 
@@ -87,6 +101,11 @@ struct Computer {
     envelopes: Vec<Envelope>,
     /// The shared address fixtures (tests/fixtures/addresses.json).
     fixtures: Option<serde_json::Value>,
+    /// The warnings the last start gave with its open store (T080).
+    warnings: Vec<OwnerMessage>,
+    /// The number of log entries before a step's attempt, and the attempt's refusal.
+    log_before: usize,
+    refusal: Option<Error>,
 }
 
 impl fmt::Debug for Computer {
@@ -112,6 +131,9 @@ impl Computer {
             account_id: None,
             envelopes: Vec::new(),
             fixtures: None,
+            warnings: Vec::new(),
+            log_before: 0,
+            refusal: None,
         }
     }
 
@@ -130,6 +152,7 @@ impl Computer {
     fn start_beside_the_running_one(&mut self, recovery: Recovery<'_>) {
         let result = startup::start(&self.dir(), &self.keys, recovery, &clock());
         let (outcome, message, open, key) = take_apart(result);
+        self.warnings = open.as_ref().map(OpenStore::warnings).unwrap_or_default();
         if open.is_some() {
             self.running = open;
         }
@@ -143,11 +166,16 @@ impl Computer {
     /// A new run of Meep that opens the store and hands it to its record store, with the sample
     /// address registered (registration is per run, D47-A).
     fn start_with_records(&mut self) {
+        self.start_with_records_at(clock());
+    }
+
+    /// As `start_with_records`, with the record store's clock at `now`.
+    fn start_with_records_at(&mut self, now: FixedClock) {
         self.start(Recovery::NotGiven);
         assert!(matches!(self.outcome, Some(Outcome::Opened)));
         let open = self.running.take().expect("an open store");
         self.account_id = Some(open.store().header().unwrap().account_id);
-        let records = open.into_records(Arc::new(clock())).unwrap();
+        let records = open.into_records(Arc::new(now)).unwrap();
         records
             .register_address(Address::parse(NOTES).unwrap())
             .unwrap();
@@ -808,6 +836,356 @@ fn another_store_differs(computer: &mut Computer) {
     assert_ne!(other, computer.account_id());
 }
 
+// The change log (Story 4, T081)
+
+/// Synthetic content for a change-log scenario's records. It fills most of a page, so the store's
+/// last page holds record data that a damaged-page step can reach.
+fn change_log_content() -> Vec<u8> {
+    [b"synthetic change-log record ".as_slice(), &[b'x'; 900]].concat()
+}
+
+fn save_a_record(computer: &mut Computer) -> Result<Envelope, Error> {
+    computer
+        .records()
+        .save(NOTES, change_log_content(), Provenance::Entered, vec![])
+}
+
+fn log(computer: &Computer) -> Vec<meep_core::ports::LogEntryView> {
+    computer.records().read_log(0..u64::MAX)
+}
+
+/// The rendered text of the approved message `id`, with `args` placed as Fluent places them.
+fn approved_text(id: &str, args: &[(&str, &str)]) -> String {
+    let catalog = std::fs::read_to_string(FOUNDATION_CATALOG).expect("foundation.ftl");
+    let prefix = [id, " = "].concat();
+    let mut text = catalog
+        .lines()
+        .find_map(|line| line.strip_prefix(prefix.as_str()))
+        .unwrap_or_else(|| panic!("no catalogue line for {id}"))
+        .to_string();
+    for (name, value) in args {
+        text = text.replace(&["{ $", name, " }"].concat(), &[FSI, value, PDI].concat());
+    }
+    text
+}
+
+fn history_message(seq: u64) -> OwnerMessage {
+    OwnerMessage {
+        id: MessageId::HistoryDoesNotVerify,
+        args: vec![("seq", seq.to_string())],
+    }
+}
+
+/// An edit made outside Meep: only after Meep has stopped, so no running program holds the store
+/// (FR-024). The folder is recorded as the edit left it.
+fn outside_meep(computer: &mut Computer, edit: impl FnOnce(OutsideEdit)) {
+    assert!(
+        computer.records.is_none() && computer.running.is_none(),
+        "Meep has stopped"
+    );
+    edit(OutsideEdit::open(&computer.dir(), &computer.keys).unwrap());
+    computer.snapshot();
+}
+
+#[given(expr = "{int} record(s) saved")]
+fn records_saved(computer: &mut Computer, count: usize) {
+    computer.start_with_records();
+    for _ in 0..count {
+        let envelope = save_a_record(computer).unwrap();
+        computer.envelopes.push(envelope);
+    }
+}
+
+#[when(expr = "entry {int} is {word} outside Meep")]
+fn entry_changed_outside_meep(computer: &mut Computer, seq: u64, edit: String) {
+    outside_meep(computer, |mut outside| {
+        match edit.as_str() {
+            "edited" => outside.edit_entry(seq),
+            "removed" => outside.remove_entry(seq),
+            "moved" => outside.move_entry(seq),
+            other => panic!("no edit {other}"),
+        }
+        .unwrap();
+    });
+}
+
+#[when("the last page of the store is damaged outside Meep")]
+fn last_page_damaged(computer: &mut Computer) {
+    outside_meep(computer, |outside| outside.damage_last_page().unwrap());
+}
+
+#[when("the power fails while Meep runs")]
+fn power_fails(computer: &mut Computer) {
+    // The disk as a power cut leaves it: every file as it stands while Meep runs, with the changes
+    // still in the write-ahead file (D81-A). The lock file stays; its operating-system lock goes
+    // with the process (FR-024).
+    let dir = computer.dir();
+    let on_disk = files_but_the_lock(&dir);
+    assert!(
+        on_disk
+            .iter()
+            .any(|(path, bytes)| path.ends_with("store.db-wal") && !bytes.is_empty()),
+        "Meep runs with a pending write-ahead file"
+    );
+    computer.records = None;
+    computer.running = None;
+    for (path, _) in files_but_the_lock(&dir) {
+        std::fs::remove_file(path).unwrap();
+    }
+    for (path, bytes) in on_disk {
+        std::fs::write(path, bytes).unwrap();
+    }
+    computer.snapshot();
+}
+
+#[when("a feature saves a record with its own kind and a detail it did not register for it")]
+fn feature_logs_unregistered_detail(computer: &mut Computer) {
+    let kind = EventKind::new("name_edited");
+    let records = computer.records();
+    records
+        .register_kind(kind.clone(), &[DetailKey::ChangedParts])
+        .unwrap();
+    let event = Event {
+        kind,
+        details: vec![DetailValue::Address(Address::parse(NOTES).unwrap())],
+    };
+    let before = records.read_log(0..u64::MAX).len();
+    let result = records.save(
+        NOTES,
+        OTHER_CONTENT.to_vec(),
+        Provenance::Entered,
+        vec![event],
+    );
+    computer.log_before = before;
+    computer.refusal = result.err();
+}
+
+#[when(
+    expr = "a feature saves a record with its own kind {string} and the changed part {string} at {int}"
+)]
+fn feature_logs_own_kind(computer: &mut Computer, kind: String, role: String, position: u16) {
+    let kind = EventKind::new(kind);
+    let records = computer.records();
+    records
+        .register_kind(kind.clone(), &[DetailKey::ChangedParts])
+        .unwrap();
+    let part = PartRole::from_code(&role).unwrap();
+    let event = Event {
+        kind,
+        details: vec![DetailValue::ChangedParts(vec![(part, position)])],
+    };
+    let envelope = records
+        .save(
+            NOTES,
+            OTHER_CONTENT.to_vec(),
+            Provenance::Entered,
+            vec![event],
+        )
+        .unwrap();
+    computer.envelopes.push(envelope);
+}
+
+#[when("Meep starts again with its record store and the clock set back a day")]
+fn starts_with_clock_back(computer: &mut Computer) {
+    computer.start_with_records_at(FixedClock::new(parse_rfc3339(A_DAY_EARLIER).unwrap()));
+}
+
+#[when("another record is saved")]
+fn another_record_saved(computer: &mut Computer) {
+    let envelope = save_a_record(computer).unwrap();
+    computer.envelopes.push(envelope);
+}
+
+#[then(
+    expr = "the last entry is {string} at the time of the save, names the record by its alias and holds only the address"
+)]
+fn last_entry_is_the_save(computer: &mut Computer, kind: String) {
+    let entry = log(computer).pop().expect("an entry");
+    let envelope = computer.envelopes.last().expect("a saved record");
+    assert_eq!(entry.kind.as_str(), kind);
+    assert_eq!(entry.ts, clock().now());
+    assert_eq!(entry.actor, Actor::Owner);
+    assert_eq!(entry.outcome, EntryOutcome::Ok);
+    // R8, FR-048: the entry names the record by its alias, never by its ID.
+    let alias = entry.record_alias.expect("the record's alias");
+    assert_ne!(alias, envelope.id.to_string());
+    assert_eq!(
+        entry.details,
+        vec![DetailValue::Address(Address::parse(NOTES).unwrap())]
+    );
+}
+
+#[then("the start shows no warning")]
+fn no_warning(computer: &mut Computer) {
+    assert!(computer.warnings.is_empty(), "{:?}", computer.warnings);
+}
+
+#[then(expr = "the start warns {string} naming entry {int}, then {string}")]
+fn warns_history_then(computer: &mut Computer, first: String, seq: u64, then: String) {
+    assert_eq!(message_id(&first), MessageId::HistoryDoesNotVerify);
+    let expected = vec![
+        history_message(seq),
+        OwnerMessage {
+            id: message_id(&then),
+            args: Vec::new(),
+        },
+    ];
+    assert_eq!(computer.warnings, expected);
+}
+
+#[then(expr = "the start warns only {string}")]
+fn warns_only(computer: &mut Computer, id: String) {
+    let expected = vec![OwnerMessage {
+        id: message_id(&id),
+        args: Vec::new(),
+    }];
+    assert_eq!(computer.warnings, expected);
+}
+
+#[then("saving a record is refused because the store is read-only")]
+fn save_refused_read_only(computer: &mut Computer) {
+    assert_eq!(
+        save_a_record(computer).map(|_| ()),
+        Err(Error::StoreReadOnly)
+    );
+}
+
+#[then("a record can be saved")]
+fn a_record_can_be_saved(computer: &mut Computer) {
+    assert!(save_a_record(computer).is_ok());
+}
+
+#[then(expr = "the history check fails at entry {int}")]
+fn check_fails_at(computer: &mut Computer, seq: u64) {
+    assert_eq!(
+        computer.records().verify(),
+        Err(Error::ChainBroken { first_seq: seq })
+    );
+}
+
+#[then(expr = "the history verifies with {int} entries")]
+fn history_verifies(computer: &mut Computer, count: u64) {
+    assert_eq!(computer.records().verify(), Ok(count));
+}
+
+#[then(expr = "an attempt to {word} entry {int} is refused")]
+fn attempt_refused(computer: &mut Computer, action: String, seq: u64) {
+    outside_meep(computer, |mut outside| {
+        let attempt = match action.as_str() {
+            "change" => outside.try_change_entry(seq),
+            "remove" => outside.try_remove_entry(seq),
+            other => panic!("no attempt {other}"),
+        };
+        assert!(attempt.is_err(), "the store's rules refuse it");
+    });
+}
+
+#[then("the save is refused for that detail and nothing is written")]
+fn detail_refused(computer: &mut Computer) {
+    assert_eq!(
+        computer.refusal,
+        Some(Error::DetailRefused {
+            key: DetailKey::Address
+        })
+    );
+    assert_eq!(log(computer).len(), computer.log_before);
+    assert_eq!(
+        computer.records().list(None).len(),
+        computer.envelopes.len()
+    );
+}
+
+#[then("no detail can hold key-shaped text or the record's content")]
+fn no_detail_holds_secrets(_computer: &mut Computer) {
+    let content = String::from_utf8(change_log_content()).unwrap();
+    let key_shaped = [
+        "a".repeat(64),
+        "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo0MTIz".to_string(),
+    ];
+    for key in DetailKey::ALL {
+        for text in key_shaped.iter().chain([&content]) {
+            assert!(!key.accepts(text), "{key} accepted {text:?}");
+        }
+    }
+}
+
+#[then(
+    expr = "the last two entries are {string} then {string}, for the same record at the same time"
+)]
+fn last_two_entries(computer: &mut Computer, first: String, second: String) {
+    let entries = log(computer);
+    let [.., before, last] = entries.as_slice() else {
+        panic!("two entries");
+    };
+    assert_eq!(before.kind.as_str(), first);
+    assert_eq!(last.kind.as_str(), second);
+    assert_eq!(last.seq, before.seq + 1);
+    assert_eq!(last.ts, before.ts);
+    assert_eq!(last.record_alias, before.record_alias);
+    assert_eq!((last.actor, last.outcome), (before.actor, before.outcome));
+    assert_eq!(
+        last.details
+            .iter()
+            .map(DetailValue::key)
+            .collect::<Vec<_>>(),
+        vec![DetailKey::ChangedParts]
+    );
+}
+
+#[then(expr = "the history message reads the approved text naming entry {int}")]
+fn history_message_reads(computer: &mut Computer, seq: u64) {
+    let message = computer.warnings.first().expect("a warning");
+    assert_eq!(*message, history_message(seq));
+    let seq = seq.to_string();
+    assert_eq!(
+        meep_web::i18n::render(message),
+        Some(approved_text("history-does-not-verify", &[("seq", &seq)]))
+    );
+}
+
+#[then("it names a software fault or editing outside Meep, and no intruder")]
+fn names_causes_not_intruder(computer: &mut Computer) {
+    let text = meep_web::i18n::render(computer.warnings.first().expect("a warning")).unwrap();
+    assert!(text.contains("a software fault"), "{text}");
+    assert!(text.contains("edited outside Meep"), "{text}");
+    let lower = text.to_lowercase();
+    for word in [
+        "intrud",
+        "attack",
+        "breach",
+        "hack",
+        "compromis",
+        "malicious",
+    ] {
+        assert!(!lower.contains(word), "{text}");
+    }
+}
+
+#[then("that message is not the history message")]
+fn not_the_history_message(computer: &mut Computer) {
+    let shown = meep_web::i18n::render(computer.warnings.first().expect("a warning")).unwrap();
+    assert_eq!(shown, approved_text("store-damaged-readonly-interim", &[]));
+    let history = meep_web::i18n::render(&history_message(1)).unwrap();
+    assert_ne!(shown, history);
+    assert!(!shown.to_lowercase().contains("history"), "{shown}");
+}
+
+#[then("no first-run marker is left in the store folder")]
+fn no_marker(computer: &mut Computer) {
+    assert!(!computer.dir().join(CREATING_FILE).exists());
+}
+
+#[then("the newest entry is dated a day before the one before it, and follows it in order")]
+fn clock_set_back(computer: &mut Computer) {
+    let entries = log(computer);
+    let [.., before, last] = entries.as_slice() else {
+        panic!("two entries");
+    };
+    assert_eq!(last.seq, before.seq + 1);
+    assert_eq!(before.ts, clock().now());
+    assert_eq!(last.ts, parse_rfc3339(A_DAY_EARLIER).unwrap());
+}
+
 /// Runs a future to completion on this thread. Every step is synchronous, so no async runtime is
 /// needed and none is added (no new crate).
 fn block_on<F: Future>(future: F) -> F::Output {
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Log: outside-edit hook tests and change_log.feature first (002:T081; D74-B, D80-A, D81-A)`. No trailers.
- **S1.3** First side. Use `--no-fail-fast` so every target runs. Report each result line.
  - `cargo test --no-fail-fast -p meep-storage --features in-memory-key-store --test outside_edit`: 0 passed, 4 failed (every edit is a stub, so nothing breaks, nothing is refused, and nothing is damaged).
  - `cargo test -p meep-acceptance --test acceptance`: `31 scenarios (25 passed, 6 failed)`. The six that fail are scenarios 3 to 5 (no warning after the edit), 6 (the attempt is not refused), 9 (no warning to render) and 10 (no warning after the damage). Scenarios 1, 2, 7, 8, 11 and 12 pass already: they need no outside edit, and 6c and 6d1 built what they check.

## S2. The hook (D74-B, D80-A; FOUND-07)

- **S2.1** Apply this patch. It replaces the stub with the named edits, and makes `store.rs`'s `STORE_FILE` `pub(crate)`.

````diff
diff --git a/crates/meep-storage/src/outside_edit.rs b/crates/meep-storage/src/outside_edit.rs
index 255af7c..5233a2b 100644
--- a/crates/meep-storage/src/outside_edit.rs
+++ b/crates/meep-storage/src/outside_edit.rs
@@ -8,18 +8,39 @@
 //! uses it only after Meep has stopped (FR-024).
 
 use crate::keychain::KeyStore;
+use crate::log_store::store_failed;
 use crate::slots;
-use crate::store::Store;
-use meep_core::errors::Error;
-use std::path::Path;
+use crate::sql;
+use crate::store::{STORE_FILE, Store};
+use meep_core::errors::{Cause, Error};
+use std::path::{Path, PathBuf};
 
 /// Embedded so the release check finds it if this module ever reaches a build (FOUND-07).
 #[used]
 static OUTSIDE_EDIT_MARKER: &str = "MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE";
 
+/// A hand edit removes the append-only triggers first, as anyone with the key could.
+const DROP_TRIGGERS: &str = "DROP TRIGGER IF EXISTS change_log_no_update;
+    DROP TRIGGER IF EXISTS change_log_no_delete;";
+const CHANGE_ENTRY: &str = "UPDATE change_log SET kind = 'record_updated' WHERE seq = ?1";
+const REMOVE_ENTRY: &str = "DELETE FROM change_log WHERE seq = ?1";
+/// Swapping an entry with the one after it, in three steps through a free position past the end.
+const MOVE_PAST_END: &str =
+    "UPDATE change_log SET seq = (SELECT max(seq) FROM change_log) + 1 WHERE seq = ?1";
+const MOVE_NEXT_DOWN: &str = "UPDATE change_log SET seq = ?1 WHERE seq = ?1 + 1";
+const MOVE_BACK_UP: &str =
+    "UPDATE change_log SET seq = ?1 + 1 WHERE seq = (SELECT max(seq) FROM change_log)";
+/// Folds the write-ahead log into the store file, so the file holds every page.
+const FOLD_IN: &str = "PRAGMA wal_checkpoint(TRUNCATE)";
+/// One SQLCipher page (PLAN-14), and where in the last page a byte is flipped: inside its
+/// encrypted payload, before its authentication tag.
+const PAGE_BYTES: usize = 4096;
+const DAMAGE_AT_IN_PAGE: usize = 200;
+
 /// An encrypted store opened as another program with the right key would open it.
 pub struct OutsideEdit {
-    _store: Store,
+    dir: PathBuf,
+    store: Store,
 }
 
 impl OutsideEdit {
@@ -29,36 +50,83 @@ impl OutsideEdit {
         let data_key =
             slots::unwrap_with_keychain(dir, key_store)?.ok_or(Error::StoreKeyRejected)?;
         let store = Store::open(dir, &data_key.db_key()?)?;
-        Ok(OutsideEdit { _store: store })
+        Ok(OutsideEdit {
+            dir: dir.to_path_buf(),
+            store,
+        })
+    }
+
+    /// Change entry `seq` with the store's rules in place. The store refuses it (FR-014).
+    pub fn try_change_entry(&mut self, seq: u64) -> Result<(), Error> {
+        let seq = param(seq)?;
+        one_row(sql::execute(self.store.conn_mut(), CHANGE_ENTRY, [seq]))
+    }
+
+    /// Remove entry `seq` with the store's rules in place. The store refuses it (FR-014).
+    pub fn try_remove_entry(&mut self, seq: u64) -> Result<(), Error> {
+        let seq = param(seq)?;
+        one_row(sql::execute(self.store.conn_mut(), REMOVE_ENTRY, [seq]))
     }
 
-    /// Stub (tests first): does nothing yet.
-    pub fn try_change_entry(&mut self, _seq: u64) -> Result<(), Error> {
-        Ok(())
+    /// Change one member of entry `seq`, as a hand edit would.
+    pub fn edit_entry(&mut self, seq: u64) -> Result<(), Error> {
+        self.drop_triggers()?;
+        self.try_change_entry(seq)
     }
 
-    /// Stub (tests first): does nothing yet.
-    pub fn try_remove_entry(&mut self, _seq: u64) -> Result<(), Error> {
-        Ok(())
+    /// Remove entry `seq`, as a hand edit would.
+    pub fn remove_entry(&mut self, seq: u64) -> Result<(), Error> {
+        self.drop_triggers()?;
+        self.try_remove_entry(seq)
     }
 
-    /// Stub (tests first): does nothing yet.
-    pub fn edit_entry(&mut self, _seq: u64) -> Result<(), Error> {
-        Ok(())
+    /// Swap entry `seq` with the entry after it, as a hand edit would.
+    pub fn move_entry(&mut self, seq: u64) -> Result<(), Error> {
+        self.drop_triggers()?;
+        let seq = param(seq)?;
+        let conn = self.store.conn_mut();
+        one_row(sql::execute(conn, MOVE_PAST_END, [seq]))?;
+        one_row(sql::execute(conn, MOVE_NEXT_DOWN, [seq]))?;
+        one_row(sql::execute(conn, MOVE_BACK_UP, [seq]))
     }
 
-    /// Stub (tests first): does nothing yet.
-    pub fn remove_entry(&mut self, _seq: u64) -> Result<(), Error> {
-        Ok(())
+    /// Fold every pending change into the store file, close it, then flip one byte in its last
+    /// page, as damage on disk would.
+    pub fn damage_last_page(mut self) -> Result<(), Error> {
+        sql::query_row(self.store.conn_mut(), FOLD_IN, [], |_| Ok(()))
+            .map_err(|e| store_failed(&e))?;
+        let path = self.dir.join(STORE_FILE);
+        drop(self.store);
+        let mut bytes = std::fs::read(&path).map_err(|_| damage_failed())?;
+        let at = bytes
+            .len()
+            .checked_sub(PAGE_BYTES - DAMAGE_AT_IN_PAGE)
+            .ok_or_else(damage_failed)?;
+        let byte = bytes.get_mut(at).ok_or_else(damage_failed)?;
+        *byte ^= 0xff;
+        std::fs::write(&path, bytes).map_err(|_| damage_failed())
     }
 
-    /// Stub (tests first): does nothing yet.
-    pub fn move_entry(&mut self, _seq: u64) -> Result<(), Error> {
-        Ok(())
+    fn drop_triggers(&mut self) -> Result<(), Error> {
+        sql::execute_batch(self.store.conn_mut(), DROP_TRIGGERS).map_err(|e| store_failed(&e))
     }
+}
+
+/// A log position as SQLite takes it.
+fn param(seq: u64) -> Result<i64, Error> {
+    i64::try_from(seq).map_err(|_| damage_failed())
+}
 
-    /// Stub (tests first): does nothing yet.
-    pub fn damage_last_page(self) -> Result<(), Error> {
-        Ok(())
+/// Anything but exactly one changed row is an error, so an edit that missed its entry is never
+/// taken for one that landed.
+fn one_row(changed: rusqlite::Result<usize>) -> Result<(), Error> {
+    match changed {
+        Ok(1) => Ok(()),
+        Ok(_) => Err(damage_failed()),
+        Err(e) => Err(store_failed(&e)),
     }
 }
+
+fn damage_failed() -> Error {
+    Error::StoreFailed { cause: Cause::None }
+}
diff --git a/crates/meep-storage/src/store.rs b/crates/meep-storage/src/store.rs
index b8a8a8b..cd6af70 100644
--- a/crates/meep-storage/src/store.rs
+++ b/crates/meep-storage/src/store.rs
@@ -18,7 +18,7 @@ use std::time::Duration;
 use zeroize::Zeroizing;
 
 /// File names (data-model.md).
-const STORE_FILE: &str = "store.db";
+pub(crate) const STORE_FILE: &str = "store.db";
 const STORE_WAL_FILE: &str = "store.db-wal";
 const STORE_SHM_FILE: &str = "store.db-shm";
 
````

- **S2.2** Commit S2.1 with the subject `Log: the test-only hook edits a store outside Meep by name (002:T081; D74-B, D80-A)`. No trailers.
- **S2.3** Second side: `outside_edit` 4 passed, 0 failed; `31 scenarios (31 passed)`.

## S3. Story 1 scenarios 7, 9 and 10, read-only halves (owner decision D117; remove this step if D117 is not confirmed)

- **S3.1** Apply this patch. It adds `tests/acceptance/features/store_checks.feature`, its two steps in `tests/acceptance/tests/acceptance.rs`, and a note under T053 in `specs/002-foundation/tasks.md` saying where each Story 1 scenario now runs.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 6edc629..f1efc82 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -114,6 +114,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-11-30 (orchestrator, reversible):** done for storage (owner decision D28-C). `Started::message` maps a first run to `store-created-recovery-key`, a recovery open to `store-recovered-new-key` or `store-recovered-key-not-stored`, and a normal open to no message (`crates/meep-storage/tests/started_messages.rs`); T051 mapped the refusals. A recovery open now stores the fresh key before it rewraps the keychain slot, so a keychain that cannot take the key leaves the slot as it was (`tests/recovery_keeps_slot.rs`, D27-A). The one-time display element for the recovery key moves to the shell's first-run page (D28-C); no task builds that page yet (owner question D33).
 - [ ] T053 [US1] Run the acceptance feature `tests/acceptance/features/store_and_keys.feature` (Given/When/Then for Story 1 scenarios 1 to 6 and 11 to 12) and quickstart scenarios 1 to 4 and 19; fix until green (ENG-02)
   - **Note 2026-11-30 (orchestrator, reversible):** `tests/acceptance/features/store_and_keys.feature` runs Story 1 scenarios 1 to 6, 11 and 12 and quickstart scenarios 1 to 4 and 19 against `startup::start`, with the test-only in-memory key store standing in for the keychain; all pass, and the CI `acceptance-domain` job runs them. The scenario where the first-run page shows the recovery key is tagged `@needs-first-run-page` and is not run until T161 builds that page, so T053 stays open until then (D28-C, D34-A).
+  - **Note 2026-12-06 (orchestrator, reversible):** Story 1 scenarios that no feature ran before now run as follows (directive `Meep-Directive-ORC_2026-12-06_1504-CT`). `tests/acceptance/features/store_checks.feature` runs scenario 9 (a start after an unexpected stop checks the store, then opens it normally; the stop is simulated per D81-A, and `crates/meep-storage/tests/crash/unexpected_stop.rs` has the real kill) and the read-only halves of scenarios 7 and 10 (a partly damaged store, or one whose check fails after an unexpected stop, opens read-only with a warning and its files stay as they were, D72-A, D76-B, D77-A). The offer of a backup in scenarios 7 and 10 comes with User Story 5 (waves 7d and 7e), scenario 8 (a store that cannot be read at all) with wave 7d, and scenario 13 (several browser tabs) needs the shell (spec 010).
 - [ ] T161 [US1] Show `store-created-recovery-key` with the printed recovery key and its key ID in a separate element, once, on the shell's first-run page; only then does `meep-web`'s `main` start the store in `store_dir::store_dir()` with `OsKeyStore`, writing a refusal through `refusal::report_refusal` and exiting with its code (FR-002, FR-035, PLAN-29, D28-C, D33-A, D34-A) **[DEP-010]**
 - [ ] T162 [US1] Show the recovery prompt on the shell: the messages from `startup::recovery_prompt` (the lead, then every key ID), a box for the recovery key and a way to say it is lost; on a typed key show `FormatError::messages` or the refusal through `recovery_prompt` again, else call `startup::start` with `Recovery::Key` or `Recovery::Lost`; T152 is ticked when this lands (FR-004, FR-056, PLAN-29, D37-A, D38-B, D39-A, D40-A) **[DEP-010]**
 
diff --git a/tests/acceptance/features/store_checks.feature b/tests/acceptance/features/store_checks.feature
new file mode 100644
index 0000000..4d30eda
--- /dev/null
+++ b/tests/acceptance/features/store_checks.feature
@@ -0,0 +1,43 @@
+# Spec 002 Story 1 scenarios 7, 9 and 10: the start-up check as the owner meets it (T053, T081;
+# FOUND-03, FOUND-04). Only the parts that need no rescue backup run here: the offer of a backup
+# in scenarios 7 and 10 comes with User Story 5 (waves 7d and 7e), scenario 8 with wave 7d, and
+# scenario 13 needs the shell. Edits outside Meep go through the test-only hook (D74-B, D80-A).
+Feature: Meep checks the store each time it starts
+
+  Scenario Outline: A partly damaged store opens read-only with a warning and is not changed
+    # Story 1 scenario 7, read-only half (FOUND-03, FR-028, FR-029, D72-A, D76-B, D77-A)
+    Given a store Meep has made
+    And 3 records saved
+    When Meep stops
+    And <damage> outside Meep
+    And Meep starts again with its record store
+    Then the start warns that changes cannot be made
+    And saving a record is refused because the store is read-only
+    When Meep stops
+    Then the store's files are unchanged apart from SQLite's index
+
+    Examples:
+      | damage                        |
+      | entry 2 is edited             |
+      | the last page of the store is damaged |
+
+  Scenario: After Meep stops unexpectedly the next start checks the store and opens it normally
+    # Story 1 scenario 9 (FOUND-04, FR-024, FR-034). The stop is simulated per D81-A; the real
+    # kill is crates/meep-storage/tests/crash/unexpected_stop.rs.
+    Given a store Meep has made
+    And 3 records saved
+    When the power fails while Meep runs
+    And Meep starts again with its record store
+    Then the start shows no warning
+    And the history verifies with 4 entries
+
+  Scenario: When that check fails after an unexpected stop the store opens read-only with a warning
+    # Story 1 scenario 10, read-only half (FOUND-04, FOUND-03, D72-A); the rescue backup comes
+    # with User Story 5 (wave 7e)
+    Given a store Meep has made
+    And 3 records saved
+    When the power fails while Meep runs
+    And entry 2 is edited outside Meep
+    And Meep starts again with its record store
+    Then the start warns "history-does-not-verify" naming entry 2, then "store-read-only"
+    And saving a record is refused because the store is read-only
diff --git a/tests/acceptance/tests/acceptance.rs b/tests/acceptance/tests/acceptance.rs
index 57c1a99..7c92248 100644
--- a/tests/acceptance/tests/acceptance.rs
+++ b/tests/acceptance/tests/acceptance.rs
@@ -1186,6 +1186,34 @@ fn clock_set_back(computer: &mut Computer) {
     assert_eq!(last.ts, parse_rfc3339(A_DAY_EARLIER).unwrap());
 }
 
+// The start-up check as the owner meets it (Story 1 scenarios 7, 9 and 10, T053)
+
+#[then("the start warns that changes cannot be made")]
+fn warns_no_changes(computer: &mut Computer) {
+    let texts: Vec<String> = computer
+        .warnings
+        .iter()
+        .map(|m| meep_web::i18n::render(m).unwrap())
+        .collect();
+    assert!(texts.iter().any(|t| t.contains("cannot")), "{texts:?}");
+}
+
+#[then("the store's files are unchanged apart from SQLite's index")]
+fn files_unchanged_but_the_index(computer: &mut Computer) {
+    // D77-A: SQLite's index of the write-ahead file holds no data and may be rewritten in place;
+    // it keeps its length. Every other file stays byte for byte as it was.
+    let split = |files: Vec<(PathBuf, Vec<u8>)>| {
+        let (index, data): (Vec<_>, Vec<_>) = files
+            .into_iter()
+            .partition(|(path, _)| path.ends_with("store.db-shm"));
+        let index_len: Vec<usize> = index.iter().map(|(_, bytes)| bytes.len()).collect();
+        (data, index_len)
+    };
+    let before = split(computer.files_before.clone());
+    let after = split(files_but_the_lock(&computer.dir()));
+    assert_eq!(after, before);
+}
+
 /// Runs a future to completion on this thread. Every step is synchronous, so no async runtime is
 /// needed and none is added (no new crate).
 fn block_on<F: Future>(future: F) -> F::Output {
````

- **S3.2** Commit S3.1 with the subject `Start-up: Story 1's start-up check scenarios run as acceptance (002:T053, T081; FOUND-03, FOUND-04)`. No trailers.
- **S3.3** `35 scenarios (35 passed)`. These scenarios reuse S1's steps on the finished hook, so they pass when added; they have no first side of their own.

## S4. Tasks (T081 ticked and noted)

- **S4.1** Apply this patch. It applies with or without S3.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index f1efc82..1a070bc 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -199,7 +199,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-06 (orchestrator, reversible):** done in `startup.rs` (directive `Meep-Directive-ORC_2026-12-05_2348-CT`). After the lock, every later run opens the store on a read-only connection (`Store::open_read_only`) and runs `cipher_integrity_check` and `quick_check`, then `log_store::verify`, before anything can write or checkpoint. A store that passes is opened again read-write, and only then does D71-A's checkpoint retry run. One that does not stays on the read-only connection (FR-029, owner decision D76-B) and opens read-only with its warning (D72-A); the rescue backup of User Story 5 is offered there later. Its store file, write-ahead file, key slots and lock stay byte for byte as they were; SQLite rewrites only its index of the write-ahead file, `store.db-shm`, which holds no data and keeps its length, so it is left out of that comparison (owner decision D77-A). Opened with the recovery key, such a store keeps its key slots as they were and no fresh keychain key is stored (owner decision D78-A; FR-029 takes precedence over FR-004). A first run has nothing to check. The lock is the operating system's, so a hard stop leaves nothing to clear (FR-034).
 - [x] T080 [US4] Map `ChainBroken` to `history-does-not-verify` (naming the first broken entry and the likely causes without implying an intruder) and unreadable data to `store-damaged-readonly` in `crates/meep-storage/src/startup.rs` (FR-033, FOUND-03, PLAN-26) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
   - **Note 2026-12-06 (orchestrator, reversible):** done (directive `Meep-Directive-ORC_2026-12-05_2348-CT`): `OpenStore::warnings` gives `history-does-not-verify` with the first broken `seq`, then `store-read-only`, for a history that does not verify, and `store-damaged-readonly-interim` for data that cannot be read. SQLite's checks run first, so unreadable data is never reported as a broken history (FR-033). **Amendment (owner decision D75-A), reverted by User Story 5:** until the rescue backup exists, unreadable data shows `store-damaged-readonly-interim`, the approved text (D29) without its last sentence, which offers that backup; User Story 5 shows `store-damaged-readonly` again and removes the interim ID (contracts/owner-messages.md).
-- [ ] T081 [US4] Run the acceptance feature `tests/acceptance/features/change_log.feature` (Story 4 scenarios 1 to 8) and quickstart scenarios 10, 11, 20, 24 and 28; fix until green (ENG-02)
+- [x] T081 [US4] Run the acceptance feature `tests/acceptance/features/change_log.feature` (Story 4 scenarios 1 to 8) and quickstart scenarios 10, 11, 20, 24 and 28; fix until green (ENG-02)
+  - **Note 2026-12-06 (orchestrator, reversible):** done (directive `Meep-Directive-ORC_2026-12-06_1504-CT`): `tests/acceptance/features/change_log.feature` runs Story 4 scenarios 1 to 8 and quickstart scenarios 10, 11, 20, 24 and 28 on the encrypted store a first run made. Edits outside Meep go through the test-only hook `meep_storage::outside_edit`, compiled only with the test-only `in-memory-key-store` feature and opened through `Store::open`, so the start-up guard applies (D74-B, D80-A, FOUND-07). It offers named edits only, as fixed SQL through `sql`. Quickstart 20 simulates the power cut by copying the folder while Meep runs with a pending write-ahead file (D81-A); the real kill is `crates/meep-storage/tests/crash/unexpected_stop.rs`. The unreadable-data scenario checks `store-damaged-readonly-interim` (D75-A) until User Story 5 brings back the approved text (D86-A).
 
 ---
 
````

- **S4.2** Commit S4.1 with the subject `Docs: T081 done (002:T081)`. No trailers.

## S5. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed. Absence is asserted with `if ...; then exit 1; fi`, never with `!` (PL-65). The two lines marked `S3` go if S3 goes.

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
BASE=origin/main
SCENARIOS=31
SCENARIOS=35  # S3 (owner decision D117): remove this line with S3
if git diff --name-only "$BASE"...HEAD | grep -qx 'tests/acceptance/features/store_checks.feature'; then :; else echo 'Story 1 feature missing'; exit 1; fi  # S3: remove this line with S3
[ "$(git diff --name-only "$BASE"...HEAD | grep -vx 'tests/acceptance/features/store_checks.feature' | sort | tr '\n' ' ')" = "crates/meep-storage/src/lib.rs crates/meep-storage/src/outside_edit.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/outside_edit.rs docs/directives/Meep-Directive-ORC_2026-12-06_1504-CT.md specs/002-foundation/tasks.md tests/acceptance/features/change_log.feature tests/acceptance/tests/acceptance.rs " ]
if [ -n "$(git diff --name-only "$BASE"...HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if [ "$(grep -B1 -xF 'pub mod outside_edit;' crates/meep-storage/src/lib.rs | head -1)" = '#[cfg(feature = "in-memory-key-store")]' ]; then :; else echo 'the hook is not behind the test-only feature'; exit 1; fi
if grep -qF 'static OUTSIDE_EDIT_MARKER: &str = "MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE";' crates/meep-storage/src/outside_edit.rs; then :; else echo 'release marker missing'; exit 1; fi
if grep -qF 'let store = Store::open(dir, &data_key.db_key()?)?;' crates/meep-storage/src/outside_edit.rs; then :; else echo 'the hook does not open through Store::open'; exit 1; fi
if grep -qE 'Connection|open_read_only|format!' crates/meep-storage/src/outside_edit.rs; then echo 'the hook opens or builds SQL some other way'; exit 1; fi
if grep -q '^- \[x\] T081 \[US4\]' specs/002-foundation/tasks.md; then :; else echo 'T081 not ticked'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 351 --workspace
run 169 -p meep-storage --features plaintext-test-store
run 194 -p meep-storage --features in-memory-key-store
run 157 -p meep-storage --features failpoints
scenarios "$SCENARIOS"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
if [ -n "$(git status --porcelain)" ]; then echo 'the runs left files behind'; git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

The four test runs must print `passed=351`, `passed=169`, `passed=194` and `passed=157`, each with `failed=0`. On the base they are 347, 169, 190 and 157: the 4 hook tests run in the `in-memory-key-store` run, and in the workspace run too, because the acceptance crate turns that feature on for the workspace build. The acceptance run prints `35 scenarios (35 passed)` with S3 and `31 scenarios (31 passed)` without it, against 19 on the base. Clippy may print the existing `unused dependency` manifest warnings; they are not errors. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it), and `check-release-features.sh` is the check that would find the hook's marker in a release build.

## S6. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the owner decisions this directive cites, and the task ticked, and these lines, as written:
   - "Story 4's acceptance runs on the encrypted store through a test-only hook behind `in-memory-key-store` (D74-B, D80-A); the hook opens only through `Store::open`, so it is never usable outside a debug test run (FOUND-07)."
   - "Quickstart 20 simulates the power cut by copying the store folder while Meep runs with a pending write-ahead file (D81-A); the real kill is `crates/meep-storage/tests/crash/unexpected_stop.rs`."
   - With S3: "Story 1 scenario 9 and the read-only halves of scenarios 7 and 10 now run in `store_checks.feature` (D117); the rest wait for User Story 5 and the shell, as the T053 note says."
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, the GraphQL `reviewThreads` total and unresolved counts, and the `ai-security-review` Gate step's summary line from the job log.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.

## Fail side (run by the orchestrator in the dry run; one break at a time, same environment as accept)

| Break | Result |
|---|---|
| N1: workspace count changed to 352 | exit 1 at the first count line (`passed=351`) |
| N2: a stray file committed | exit 1 at the file-list line |
| M1: the step "entry 2 is edited outside Meep" does nothing (`"edited" => Ok(())`) | `35 scenarios (31 passed, 4 failed)`; exit 1 |
| M2: the last scenario (quickstart 28) deleted | exit 1 at the scenario count (34, not 35) |
| M3: the `#[cfg(feature = "in-memory-key-store")]` line above `pub mod outside_edit;` deleted | exit 1: `the hook is not behind the test-only feature` (in CI, `check-release-features.sh` item 3 would also find the marker in a release build) |
| M4: the hook opens through `Store::open_read_only` instead of `Store::open` | exit 1: `the hook does not open through Store::open`; `outside_edit` also gives 3 passed, 1 failed |

## Files and sizes

| File | Change | Lines |
|---|---|---|
| `crates/meep-storage/src/outside_edit.rs` | new (S1 stub, S2 hook) | +132 |
| `crates/meep-storage/src/lib.rs` | gated `pub mod outside_edit;` | +3 |
| `crates/meep-storage/src/store.rs` | `STORE_FILE` `pub(crate)` | ±1 |
| `crates/meep-storage/tests/outside_edit.rs` | new | +111 |
| `tests/acceptance/features/change_log.feature` | new (T081) | +109 |
| `tests/acceptance/tests/acceptance.rs` | world fields, clock-aware start, Story 4 steps; S3 adds two steps | +412 −6 in all, about +29 of it in S3 |
| `tests/acceptance/features/store_checks.feature` | new (S3) | +43 |
| `specs/002-foundation/tasks.md` | T081 ticked and noted; S3 adds the T053 note | +2 −1, +1 with S3 |

About 820 lines in all with S3, about 750 without, plus this file.

Shared with work in flight: `specs/002-foundation/tasks.md` with R1 and 7a (different lines; whichever merges later is brought up to date under the patch-id rule, D114-A). No file is shared with R1's `startup.rs`, `slots.rs`, `guard.sh` or spec 001, or with 7a's message catalogue, `messages.rs` or `owner-messages.md`.
