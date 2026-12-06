# Meep-Directive-ORC_2026-12-05_2349-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-log-registry` from `origin/main`. Wave 6b of spec 002 (Phase 6, User Story 4): the registry tests and the rest of the registry (closes T073 and T078), and appends from more than one thread (closes T074). |
| Expected base | `origin/main` with #104 (6a, directive `Meep-Directive-ORC_2026-12-05_2156-CT` and addendum `Meep-Directive-ORC_2026-12-05_2357-CT`) merged, or a later `main` that contains it. Dry-run on `origin/main` `b37b859` merged with #104's head `697e3a6` plus the 2357-CT patch. Check F1 to F4 first; stop if any is false. |
| Supersedes | Nothing. Wave 6b of the Story 4 plan `Meep-Directive-ORC_2026-12-05_2329-CT`. |
| Not in this directive | T072 (the property test, wave 6d), T076, T079, T080 (start-up, wave 6c), T081 (the acceptance run, wave 6d). |
| Standard | STD-02 |

**Owner confirmation (2026-12-05):** the owner said "prototype 6b" and answered the Story 4 plan's questions D72-A, D73-A and D74-B. None of those three is used in this wave. The wave also relies on these, unchanged: D47-A (one registry shared by the fakes and the real store), D52-A, D66-A (amended) and D67-A (6a); FR-013, FR-014, FR-024, FR-041, FOUND-01, FOUND-08, R8 and LOG-02.

**Settled by the orchestrator (technical, reversible):**
- **What T073 adds, and what it cites instead of repeating.**
  - `crates/meep-core/tests/log_registry.rs` tests the `Registry` directly: a kind carries only its registered keys; an unknown kind is refused; a kind is registered only once, and a foundation kind cannot be redefined; a repeated detail key is refused; and the foundation kinds equal the list in contracts/change-log-entry.md, which the test reads from the contract itself. With the `testing` feature it also checks that the fakes refuse a repeated key and store nothing.
  - "Values that look like content or key material are refused" is a property of the typed detail values, already tested in `detail_key.rs` and `detail_props.rs`.
  - "A later change or deletion of an entry is refused" is the store's triggers, tested in `crates/meep-storage/tests/log_store.rs`, and the `ChangeLog` port has no operation to do it.
  - The file's header cites all three rather than repeating them.
- **The rest of T078 (the gaps the tests found).**
  - The registry accepted the same detail key twice. The real store refused it only when sealing the entry, after the record's rows were written, while the fakes kept both values: a drift between the fakes and the store, against D47-A. `check_details` now refuses a repeated key before anything is written.
  - There was no way to list the registered kinds, so nothing pinned the foundation kinds to the contract. `Registry::kinds()` now lists them in name order.
- **T074 in the shape Meep has.**
  - One running program holds the store (FR-024), and inside it one record store owns the only writing connection behind a mutex, so appends from several threads are serialized and each takes the next `seq` in its own transaction. The test runs two threads saving through one shared record store; the result is one gap-free order and a chain that verifies.
  - The other connection that can touch the store while Meep runs is a reader, such as a backup (FR-041). The second test has a reader on its own connection checking the chain while a thread saves.
- **A defect found by T074, fixed here.**
  - 6a's `log_store::verify` read the rows and the `change_log_head` row in two statements. A save committed by the writer between the two reads made a whole chain look broken, as `ChainBroken` at the reader's last row.
  - `verify` now runs both reads in one read snapshot: a savepoint, which works whether or not the caller is already inside a transaction. Read-only, so it changes nothing else.
  - T079 will call `verify` at start-up, and a backup reads while Meep runs. Without this fix, both could report a false break.
- **Tests first with a stub.** S1 adds both test files and a stub `Registry::kinds()` that lists nothing, so the new tests build and fail for the right reason. S2 adds the real `kinds()`, the repeated-key check and the snapshot in `verify`.

**How to apply the steps.** Each code step is one patch. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository. From the repository root, run `git apply --check <file>`; if it passes, run `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name. `Cargo.lock` and every `Cargo.toml` stay unchanged.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: never pass a literal byte array to a key parameter, in tests or code.
- Nothing in `log_store.rs` logs.

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 6a and its addendum: `docs/directives/Meep-Directive-ORC_2026-12-05_2156-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-05_2357-CT.md` exist, and `crates/meep-storage/src/log_store.rs` has the lines `pub fn verify(conn: &Connection) -> Result<u64, Error> {` and `pub fn chain_end(tx: &Transaction<'_>) -> Result<(u64, ChainHash), Error> {` once each.
- F2. Neither `crates/meep-core/tests/log_registry.rs` nor `crates/meep-storage/tests/log_order.rs` exists.
- F3. `crates/meep-core/src/change_log.rs` has no `pub fn kinds(`, and `crates/meep-storage/src/log_store.rs` has no `SAVEPOINT verify_chain`.
- F4. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T073 [P] [US4]`, `- [ ] T074 [P] [US4]`, `- [ ] T078 [US4]`.

---

## S0. Record

- **S0.1** Create branch `feat/002-log-registry` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2349-CT.md`.

## S1. Tests first (T073, T074)

- **S1.1** Apply this patch. It adds `crates/meep-core/tests/log_registry.rs` and `crates/meep-storage/tests/log_order.rs`, and a stub `Registry::kinds()` that lists nothing.

````diff
diff --git a/crates/meep-core/src/change_log.rs b/crates/meep-core/src/change_log.rs
index b483f0e..a9b5c65 100644
--- a/crates/meep-core/src/change_log.rs
+++ b/crates/meep-core/src/change_log.rs
@@ -250,6 +250,11 @@ impl Registry {
         Ok(())
     }
 
+    /// Every registered kind with the detail keys it may carry, in name order.
+    pub fn kinds(&self) -> impl Iterator<Item = (&str, &BTreeSet<DetailKey>)> {
+        std::iter::empty()
+    }
+
     /// `Ok` when a feature registered `address`, compared ignoring ASCII case (FOUND-13).
     pub fn check_address(&self, address: &Address) -> Result<(), Error> {
         if self
diff --git a/crates/meep-core/tests/log_registry.rs b/crates/meep-core/tests/log_registry.rs
new file mode 100644
index 0000000..4c032a4
--- /dev/null
+++ b/crates/meep-core/tests/log_registry.rs
@@ -0,0 +1,210 @@
+//! The registry of event kinds and their detail keys (spec 002 T073, T078; FR-014, FOUND-01,
+//! FOUND-08, R8, D47-A): a feature registers a kind with the only detail keys it may carry; an
+//! unknown kind, an unregistered key or a repeated key is refused; and the foundation's own kinds
+//! are exactly the list in contracts/change-log-entry.md.
+//!
+//! Covered elsewhere, not repeated here:
+//! - Detail values cannot hold free text, content or key material: every value is typed, and
+//!   stored text is accepted back only in its canonical form (`detail_key.rs`:
+//!   `a_key_shaped_value_is_refused_for_every_key`, `synthetic_surnames_are_refused_under_every_detail_key`,
+//!   `each_key_accepts_only_canonical_text_of_its_own_type`; `detail_props.rs`).
+//! - An address detail must be a registered address (`registered_addresses.rs`).
+//! - A value that fails its own stored round trip, such as 21 changed parts, is refused
+//!   (`fakes.rs`: `changed_parts_outside_one_to_twenty_pairs_are_refused`).
+//! - A later change or deletion of an entry is refused: the `ChangeLog` port has no operation to
+//!   change or remove one, and the store's triggers refuse every UPDATE and DELETE of a
+//!   `change_log` row (`crates/meep-storage/tests/log_store.rs`: `triggers_refuse_any_update_or_delete`).
+//!
+//! Synthetic values only.
+
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_core::address::Address;
+use meep_core::change_log::Registry;
+use meep_core::detail::{DetailKey, DetailValue, PartRole};
+use meep_core::errors::Error;
+use meep_core::ports::EventKind;
+use std::collections::{BTreeMap, BTreeSet};
+
+const NAMES: &str = "Alpha.Meep.Personal.Identity.Names";
+const CONTRACT: &str = concat!(
+    env!("CARGO_MANIFEST_DIR"),
+    "/../../specs/002-foundation/contracts/change-log-entry.md"
+);
+
+fn kind(name: &str) -> EventKind {
+    EventKind::new(name)
+}
+
+/// A registry with the fixture address and a feature kind `name_edited` that may carry only
+/// `changed_parts`.
+fn registry() -> Registry {
+    let mut registry = Registry::new();
+    registry
+        .register_address(&Address::parse(NAMES).unwrap())
+        .unwrap();
+    registry
+        .register_kind(&kind("name_edited"), &[DetailKey::ChangedParts])
+        .unwrap();
+    registry
+}
+
+fn parts(pairs: &[(PartRole, u16)]) -> DetailValue {
+    DetailValue::ChangedParts(pairs.to_vec())
+}
+
+// FR-014, FOUND-01: a feature's kind carries only the detail keys it registered.
+#[test]
+fn a_registered_kind_takes_only_its_own_detail_keys() {
+    let registry = registry();
+    assert_eq!(
+        registry.check_details(&kind("name_edited"), &[parts(&[(PartRole::Family, 2)])]),
+        Ok(())
+    );
+    assert_eq!(registry.check_details(&kind("name_edited"), &[]), Ok(()));
+    assert_eq!(
+        registry.check_details(
+            &kind("name_edited"),
+            &[DetailValue::Address(Address::parse(NAMES).unwrap())]
+        ),
+        Err(Error::DetailRefused {
+            key: DetailKey::Address
+        })
+    );
+}
+
+// FR-014: a kind nobody registered is refused, whatever its details.
+#[test]
+fn an_unknown_kind_is_refused() {
+    let registry = registry();
+    assert_eq!(
+        registry.check_details(&kind("name_retired"), &[]),
+        Err(Error::UnknownKind)
+    );
+    assert_eq!(
+        registry.check_details(&kind("Record_Created"), &[]),
+        Err(Error::UnknownKind)
+    );
+}
+
+// FR-014: a kind is registered once; a feature cannot redefine a foundation kind.
+#[test]
+fn a_kind_is_registered_only_once() {
+    let mut registry = registry();
+    assert_eq!(
+        registry.register_kind(&kind("name_edited"), &[DetailKey::Date]),
+        Err(Error::KindExists)
+    );
+    assert_eq!(
+        registry.register_kind(&kind("record_created"), &[DetailKey::ChangedParts]),
+        Err(Error::KindExists)
+    );
+}
+
+// FR-014, contracts/change-log-entry.md ("Only keys registered for that kind"): the details are one
+// value per key, so a repeated key is refused before anything is written, by the same check the
+// fakes and the real store share (D47-A, FOUND-08).
+#[test]
+fn a_repeated_detail_key_is_refused() {
+    let registry = registry();
+    assert_eq!(
+        registry.check_details(
+            &kind("name_edited"),
+            &[
+                parts(&[(PartRole::Family, 2)]),
+                parts(&[(PartRole::Given, 1)])
+            ]
+        ),
+        Err(Error::DetailRefused {
+            key: DetailKey::ChangedParts
+        })
+    );
+}
+
+/// The kinds and their detail keys in contracts/change-log-entry.md, "Registered kinds in v1.0".
+/// The allowed keys are the backticked codes before the first full stop of the third column, so
+/// explanatory text after it (such as `record_updated`'s note on D52-A) is not read as a key.
+fn contract_kinds() -> BTreeMap<String, BTreeSet<DetailKey>> {
+    let text = std::fs::read_to_string(CONTRACT).unwrap();
+    let section = text
+        .split("## Registered kinds in v1.0")
+        .nth(1)
+        .unwrap()
+        .split("\n## ")
+        .next()
+        .unwrap();
+    let mut kinds = BTreeMap::new();
+    for line in section.lines().filter(|l| l.starts_with("| `")) {
+        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
+        let name = cells[1].trim_matches('`').to_string();
+        let allowed = cells[3].split(". ").next().unwrap();
+        let keys = allowed
+            .split('`')
+            .skip(1)
+            .step_by(2)
+            .map(|code| DetailKey::from_code(code).unwrap())
+            .collect();
+        kinds.insert(name, keys);
+    }
+    kinds
+}
+
+// T078: the foundation registers exactly the v1.0 kinds of the contract, each with exactly the
+// detail keys the contract allows.
+#[test]
+fn the_foundation_kinds_are_the_contracts() {
+    let contract = contract_kinds();
+    assert_eq!(
+        contract.len(),
+        8,
+        "the contract lists eight foundation kinds"
+    );
+    let registered: BTreeMap<String, BTreeSet<DetailKey>> = Registry::new()
+        .kinds()
+        .map(|(name, keys)| (name.to_string(), keys.clone()))
+        .collect();
+    assert_eq!(registered, contract);
+}
+
+// FOUND-08, D47-A: the fakes share the registry, so they refuse a repeated key as the real store
+// does, and nothing is stored.
+#[cfg(feature = "testing")]
+#[test]
+fn the_fakes_refuse_a_repeated_detail_key_too() {
+    use meep_core::clock::FixedClock;
+    use meep_core::ports::{ChangeLog, Event, Provenance, RecordStore};
+    use meep_core::testing::FakeStore;
+    use std::sync::Arc;
+    use time::macros::datetime;
+
+    let store = FakeStore::new(Arc::new(FixedClock::new(
+        datetime!(2026-11-29 15:00:00 UTC),
+    )));
+    store
+        .register_address(Address::parse(NAMES).unwrap())
+        .unwrap();
+    store
+        .register_kind(kind("name_edited"), &[DetailKey::ChangedParts])
+        .unwrap();
+    let before = store.read_log(0..u64::MAX).len();
+    let event = Event {
+        kind: kind("name_edited"),
+        details: vec![
+            parts(&[(PartRole::Family, 2)]),
+            parts(&[(PartRole::Given, 1)]),
+        ],
+    };
+    assert_eq!(
+        store.save(
+            NAMES,
+            b"synthetic".to_vec(),
+            Provenance::Entered,
+            vec![event]
+        ),
+        Err(Error::DetailRefused {
+            key: DetailKey::ChangedParts
+        })
+    );
+    assert!(store.list(None).is_empty());
+    assert_eq!(store.read_log(0..u64::MAX).len(), before);
+}
diff --git a/crates/meep-storage/tests/log_order.rs b/crates/meep-storage/tests/log_order.rs
new file mode 100644
index 0000000..ecd7499
--- /dev/null
+++ b/crates/meep-storage/tests/log_order.rs
@@ -0,0 +1,108 @@
+//! Appends from more than one thread (spec 002 T074; FR-013, spec edge cases): one consistent
+//! `seq` order and a chain that verifies.
+//!
+//! The shape tested is the one Meep has. One running program holds the store (FR-024, the lock),
+//! and inside it one record store owns the only writing connection behind a mutex, so appends from
+//! several threads are serialized there and each takes the next `seq` inside its own transaction.
+//! The other connection that can touch the store while Meep runs is a reader, such as a backup
+//! (FR-041); it must always see a log that verifies. Synthetic values only; every key is drawn at
+//! random (PL-57).
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_core::address::Address;
+use meep_core::ports::{Provenance, RecordStore};
+use meep_storage::keys::DataKey;
+use meep_storage::log_store;
+use meep_storage::records::{Access, Records};
+use meep_storage::store::Store;
+use std::path::Path;
+use std::sync::Arc;
+use std::thread;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+/// Saves per thread.
+const SAVES: u64 = 20;
+
+/// A new encrypted store in `dir` and its record store, with the fixture address registered, and
+/// the random data key's bytes so a test can open a second connection.
+fn records_in(dir: &Path) -> (Arc<Records>, [u8; 32]) {
+    let clock = Arc::new(support::clock());
+    let key_bytes: [u8; 32] = rand::random();
+    let data_key = DataKey::from_bytes(key_bytes);
+    let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock,
+        Access::ReadWrite,
+    )
+    .unwrap();
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    (Arc::new(records), key_bytes)
+}
+
+fn save_many(records: &Arc<Records>, tag: &'static [u8]) -> thread::JoinHandle<()> {
+    let records = Arc::clone(records);
+    thread::spawn(move || {
+        for _ in 0..SAVES {
+            records
+                .save(NOTES, tag.to_vec(), Provenance::Entered, vec![])
+                .unwrap();
+        }
+    })
+}
+
+// FR-013: two threads saving through one record store give one gap-free `seq` order and a chain
+// that verifies, with one `record_created` entry per save after the genesis entry.
+#[test]
+fn two_threads_saving_at_once_give_one_chain() {
+    let dir = tempfile::tempdir().unwrap();
+    let (records, _key) = records_in(dir.path());
+    let first = save_many(&records, b"synthetic one");
+    let second = save_many(&records, b"synthetic two");
+    first.join().unwrap();
+    second.join().unwrap();
+
+    let total = 1 + 2 * SAVES;
+    assert_eq!(records.verify(), Ok(total));
+    let log = records.read_log(0..u64::MAX);
+    let seqs: Vec<u64> = log.iter().map(|e| e.seq).collect();
+    assert_eq!(seqs, (0..total).collect::<Vec<u64>>());
+    assert_eq!(
+        log.iter()
+            .filter(|e| e.kind.as_str() == "record_created")
+            .count(),
+        usize::try_from(2 * SAVES).unwrap()
+    );
+}
+
+// FR-013, FR-041: a reader on its own connection, checking the chain while a thread saves, always
+// finds a log that verifies, and never fewer entries than before.
+#[test]
+fn a_reader_checking_while_a_thread_saves_always_finds_a_whole_chain() {
+    let dir = tempfile::tempdir().unwrap();
+    let (records, key) = records_in(dir.path());
+    // The reader is open before the writer starts, so its first check overlaps the saves.
+    let reader = support::keyed(dir.path(), &key);
+    let writer = save_many(&records, b"synthetic content");
+    let mut last = 0;
+    let mut checks = 0;
+    while !writer.is_finished() {
+        let count = log_store::verify(&reader).unwrap();
+        assert!(count >= last, "the log went from {last} to {count} entries");
+        last = count;
+        checks += 1;
+    }
+    writer.join().unwrap();
+    assert!(
+        checks >= 2,
+        "the reader checked only {checks} times while the writer ran"
+    );
+    assert_eq!(log_store::verify(&reader), Ok(1 + SAVES));
+}
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Log: registry and ordering tests first (002:T073, T074; FR-014, D47-A)`. No trailers.
- **S1.3** First side. Use `cargo test --no-fail-fast` so every target runs. Report each result line.
  - `-p meep-core --test log_registry`: 3 passed, 3 failed (`the_foundation_kinds_are_the_contracts`, `a_repeated_detail_key_is_refused`, `the_fakes_refuse_a_repeated_detail_key_too`).
  - `-p meep-storage --test log_order`: 1 passed, 1 failed (`a_reader_checking_while_a_thread_saves_always_finds_a_whole_chain`, `ChainBroken`). This one is a race between two threads. It failed in 6 of 6 dry runs; if it happens to pass, run it again, and report every run.
  - `-p meep-storage --test log_verify --test log_store`: 19 and 12 passed (6a's and 2357-CT's tests are unchanged).

## S2. The registry and the snapshot (T078; T074's finding)

- **S2.1** Apply this patch. It adds the real `Registry::kinds()`, makes `check_details` refuse a repeated key, and runs `log_store::verify` inside one read snapshot.

````diff
diff --git a/crates/meep-core/src/change_log.rs b/crates/meep-core/src/change_log.rs
index a9b5c65..ee5a216 100644
--- a/crates/meep-core/src/change_log.rs
+++ b/crates/meep-core/src/change_log.rs
@@ -252,7 +252,7 @@ impl Registry {
 
     /// Every registered kind with the detail keys it may carry, in name order.
     pub fn kinds(&self) -> impl Iterator<Item = (&str, &BTreeSet<DetailKey>)> {
-        std::iter::empty()
+        self.kinds.iter().map(|(name, keys)| (name.as_str(), keys))
     }
 
     /// `Ok` when a feature registered `address`, compared ignoring ASCII case (FOUND-13).
@@ -269,16 +269,19 @@ impl Registry {
         }
     }
 
-    /// `Ok` when `kind` is registered and every detail is allowed for it, at a registered address
-    /// where it is one, and survives its own stored round trip.
+    /// `Ok` when `kind` is registered and every detail is allowed for it, appears once, is at a
+    /// registered address where it is one, and survives its own stored round trip.
     pub fn check_details(&self, kind: &EventKind, details: &[DetailValue]) -> Result<(), Error> {
         let allowed = self.kinds.get(kind.as_str()).ok_or(Error::UnknownKind)?;
+        let mut seen = BTreeSet::new();
         for value in details {
             if let DetailValue::Address(address) = value {
                 self.check_address(address)?;
             }
             let key = value.key();
-            if !allowed.contains(&key) {
+            // One value per key: the details are a JSON object, so a repeated key is refused here,
+            // before anything is written, as the chain itself would refuse it (T073, FOUND-08).
+            if !allowed.contains(&key) || !seen.insert(key) {
                 return Err(Error::DetailRefused { key });
             }
             // A value that would not survive its own stored round trip is refused (for example an
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index 3095fa0..afa3c5a 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -182,6 +182,17 @@ pub fn chain_end(tx: &Transaction<'_>) -> Result<(u64, ChainHash), Error> {
 /// written by a newer Meep still verifies (T077, T080, LOG-02 item B). Only an error from a query
 /// itself is `StoreFailed`.
 pub fn verify(conn: &Connection) -> Result<u64, Error> {
+    // The rows and the head are read in one snapshot, so a save committed by another connection
+    // between the two reads cannot make a whole chain look broken (T074, FR-041). A savepoint
+    // works whether or not the caller is already inside a transaction.
+    sql::execute_batch(conn, "SAVEPOINT verify_chain").map_err(|e| store_failed(&e))?;
+    let checked = check_chain(conn);
+    sql::execute_batch(conn, "RELEASE verify_chain").map_err(|e| store_failed(&e))?;
+    checked
+}
+
+/// The chain check itself, for `verify`, which runs it inside one read snapshot.
+fn check_chain(conn: &Connection) -> Result<u64, Error> {
     let rows =
         sql::query_rows(conn, SELECT_CHAIN, [], ChainRow::read).map_err(|e| store_failed(&e))?;
     let mut next: u64 = 0;
````

- **S2.2** Commit S2.1 as one commit with the subject `Log: one value per detail key, kinds listed, verify in one snapshot (002:T078, T074; FR-014, FR-041, D47-A)`. No trailers.
- **S2.3** Second side: the commands of S1.3 now pass with no failures (`log_registry` 6; `log_order` 2; `log_verify` 19; `log_store` 12).

## S3. Tasks (T073, T074 and T078 ticked and noted)

- **S3.1** Apply this patch.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 900e84d..9697db9 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -178,16 +178,19 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T071 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_verify.rs`: verification passes and reports the count; editing a body, deleting an entry, reordering entries or leaving a gap in `seq` each fail naming the first broken `seq`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, SC-003)
   - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_verify.rs` (directive `Meep-Directive-ORC_2026-12-05_2156-CT`), on bare SQLite connections with the append-only triggers dropped first, as a hand edit could: an untouched chain gives its count; an edit to any member, a member that does not read, a deleted middle or last entry, two swapped entries, a gap in `seq` and a broken genesis link each give `ChainBroken` at the first position where the chain deviates (D66-A, D67-A); an entry with an unknown kind, detail key or notice still verifies (T080). One test verifies a started, encrypted store.
 - [ ] T072 [P] [US4] Write property tests in `tests/acceptance/tests/chain_property.rs` (`proptest`): any generated sequence verifies, and any single mutation is caught at the first affected entry (FR-013, PLAN-27)
-- [ ] T073 [P] [US4] Write failing tests in `crates/meep-core/tests/log_registry.rs`: a feature registers a kind with its allowed detail keys; an unknown kind or an unregistered detail key is refused; values that look like content or key material are refused with `DetailRefused`; a later change or deletion of an entry is refused (FR-014, FOUND-01, R8)
-- [ ] T074 [P] [US4] Write failing concurrency tests in `crates/meep-storage/tests/log_order.rs`: simultaneous appends from two threads give one consistent `seq` order and a valid chain (FR-013, spec edge cases)
+- [x] T073 [P] [US4] Write failing tests in `crates/meep-core/tests/log_registry.rs`: a feature registers a kind with its allowed detail keys; an unknown kind or an unregistered detail key is refused; values that look like content or key material are refused with `DetailRefused`; a later change or deletion of an entry is refused (FR-014, FOUND-01, R8)
+  - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-core/tests/log_registry.rs` (directive `Meep-Directive-ORC_2026-12-05_2349-CT`): a kind carries only its registered keys; an unknown kind, a second registration and a repeated key are refused; the foundation kinds equal the contract's list, read from contracts/change-log-entry.md. Values that look like content or key material cannot be represented, because every detail is a typed value (covered in `detail_key.rs` and `detail_props.rs`), and a later change or deletion of an entry is refused by the store's triggers (`crates/meep-storage/tests/log_store.rs`), so neither is repeated here.
+- [x] T074 [P] [US4] Write failing concurrency tests in `crates/meep-storage/tests/log_order.rs`: simultaneous appends from two threads give one consistent `seq` order and a valid chain (FR-013, spec edge cases)
+  - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_order.rs` (directive `Meep-Directive-ORC_2026-12-05_2349-CT`), in the shape Meep has: one running program (FR-024) and one record store whose connection sits behind a mutex, so two threads saving at once are serialized and give one gap-free chain; and a reader on its own connection, as a backup is (FR-041), always finds a whole chain. The reader test found that `verify` read the rows and the head in two statements, so a save between them made a whole chain look broken; `verify` now reads both in one snapshot (a savepoint).
 - [x] T075 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_clock.rs`: when the clock goes backwards between entries the chain still verifies and entries stay ordered by `seq`, with `ts` informational only; cite data-model.md change_log.ts, change_log.seq (FR-013, spec edge cases)
   - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_clock.rs` (directive `Meep-Directive-ORC_2026-12-05_2156-CT`): with times that go backwards and forwards again, the chain verifies and the entries read back in `seq` order with their own times.
 - [ ] T076 [US4] Write failing crash-and-restart tests in `crates/meep-storage/tests/crash/unexpected_stop.rs`: a process killed while the store is open leaves no marker to clear, and the next start checks that the store is intact and the chain verifies before opening normally; if either fails the damaged path in User Story 5 applies (FR-034, SC-013, FOUND-04) **[needs log verification]**
 - [x] T077 [US4] Implement `ChangeLog::verify` and `read` in `crates/meep-storage/src/log_store.rs`, returning the count or `ChainBroken{first_seq}`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, PLAN-17) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
   - **Note 2026-12-05 (orchestrator, reversible):** the read half is done, ahead of the rest of User Story 4 (D63-A, directive `Meep-Directive-ORC_2026-12-05_2028-CT`): `log_store::read(conn, range)` gives the entries whose `seq` lies in the range, in `seq` order, with `None` in place of a row that is not what `append` writes; `Records::read_log` leaves those out and counts them in `left_out` (D51-C, D54-A). An entry with a detail key or NoticeId this version does not know (newer data, LOG-02 item B) is one of them. `verify` and the `ChangeLog` port on `Records` remain.
   - **Note 2026-12-05 (orchestrator, reversible):** `verify` is done (directive `Meep-Directive-ORC_2026-12-05_2156-CT`; D66-A, D67-A): `log_store::verify` recomputes the chain from its genesis entry over the members as stored, through the same builder `append` seals with (`change_log::stored_body_bytes`), so the two cannot drift; it checks `seq`, the link, each hash, and that the chain ends at the one-row `change_log_head` that every append moves in the same transaction, so a chain cut short is caught. It names the first position where the chain deviates. Integrity only: kinds, detail keys and notices are never checked against the registry (T080). `Records` implements the `ChangeLog` port with `verify` and `read_log`.
-- [ ] T078 [US4] Implement the kind registry and detail validation in `crates/meep-core/src/change_log.rs` with the v1.0 foundation kinds from contracts/change-log-entry.md; cite data-model.md change_log.kind, change_log.details (FR-014, FOUND-01) **[UNBLOCKS 001]**; the same validation is applied to events passed through the record operations (FOUND-08)
+- [x] T078 [US4] Implement the kind registry and detail validation in `crates/meep-core/src/change_log.rs` with the v1.0 foundation kinds from contracts/change-log-entry.md; cite data-model.md change_log.kind, change_log.details (FR-014, FOUND-01) **[UNBLOCKS 001]**; the same validation is applied to events passed through the record operations (FOUND-08)
   - **Note 2026-12-04 (orchestrator, reversible):** the registry the record store needs is `meep_core::change_log::Registry` (D47-A, directive `Meep-Directive-ORC_2026-12-04_1923-CT`): the foundation kinds, `register_kind`, `register_address` and the detail checks, shared by the fakes and the real store. Registration is per process and not stored. The rest of T078 stays here.
+  - **Note 2026-12-05 (orchestrator, reversible):** done (directive `Meep-Directive-ORC_2026-12-05_2349-CT`): `Registry::kinds` lists the registered kinds, so a test pins the foundation kinds to the contract; `check_details` refuses a repeated detail key before anything is written, so the fakes refuse it as the real store's chain does (FOUND-08, D47-A). Known limit (technical decision, reversible): `EventKind` accepts any text, empty included, because kinds come only from feature code through `register_kind`, never from data; revisit only if a kind ever comes from data.
 - [ ] T079 [US4] Implement the start-up sequence in `crates/meep-storage/src/startup.rs`: take the lock, open, run the integrity check and chain verification, then open normally or hand over to damaged-store handling (FR-034, FR-024, FOUND-04, FOUND-03)
 - [ ] T080 [US4] Map `ChainBroken` to `history-does-not-verify` (naming the first broken entry and the likely causes without implying an intruder) and unreadable data to `store-damaged-readonly` in `crates/meep-storage/src/startup.rs` (FR-033, FOUND-03, PLAN-26) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
 - [ ] T081 [US4] Run the acceptance feature `tests/acceptance/features/change_log.feature` (Story 4 scenarios 1 to 8) and quickstart scenarios 10, 11, 20, 24 and 28; fix until green (ENG-02)
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: registry and ordering tasks (002:T073, T074, T078)`. No trailers.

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/change_log.rs crates/meep-core/tests/log_registry.rs crates/meep-storage/src/log_store.rs crates/meep-storage/tests/log_order.rs docs/directives/Meep-Directive-ORC_2026-12-05_2349-CT.md specs/002-foundation/tasks.md " ]
if [ -n "$(git diff --name-only origin/main...HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if grep -qF 'SAVEPOINT verify_chain' crates/meep-storage/src/log_store.rs; then :; else echo 'verify snapshot missing'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 325 --workspace
run 167 -p meep-storage --features plaintext-test-store
run 183 -p meep-storage --features in-memory-key-store
run 154 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=325`, `passed=167`, `passed=183` and `passed=154`, each with `failed=0`. On the base (6a with 2357-CT) they are 317, 165, 181 and 152; this wave adds 6 registry tests (all in the workspace run) and 2 ordering tests (in every run). `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push, and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the decisions this directive cites, and the tasks ticked. It also says plainly that S2 fixes a defect in 6a's `verify`: a false `ChainBroken` when a save commits between its two reads, found by T074.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
