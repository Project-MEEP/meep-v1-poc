# Meep-Directive-ORC_2026-12-05_2116-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-envelope-acceptance` from `origin/main`. Wave 4f of spec 002 (Phase 4, User Story 2): the envelope acceptance run (closes T063). |
| Expected base | `origin/main` with #96 (T070, directive `Meep-Directive-ORC_2026-12-05_2028-CT`) merged, or a later `main` that contains it. Dry-run on `17ca0ce` (the #96 head, on `9945540`); `a0cae4d` (#95) adds only `docs/architecture/uml/` and does not interact. Check F1 to F5 first; stop if any is false. |
| Supersedes | The draft `Meep-Directive-ORC_2026-12-05_2104-CT` (scope; no owner questions). |
| Not in this directive | Any production change (none is needed: every scenario runs on code that exists). T053 (Story 1's first-run page scenario, T161). User Story 4 (T071 onward). |
| Standard | STD-02 |

**Owner confirmation (2026-12-05):** "prototype T063", on the draft with no owner questions. **Earlier, unchanged:** R6, R9, R16, FR-006, FR-007, FR-008, D47-A (registration is per run and matches an address ignoring case), D49-A (a list is ordered by `created_at`, then id), D50-A, D51-C, `contracts/owner-messages.md` (the two address messages' English text), `contracts/diagnostic-codes.md`.

**Settled by the orchestrator (technical, reversible):**
- **Fixtures at run time.** The addresses come from `tests/fixtures/addresses.json`, read when the scenario runs, the same file `crates/meep-core/tests/address.rs` reads; nothing is copied into the feature. Reading it needs JSON, so the acceptance crate gains `serde_json = "1"` as a dev-dependency (the requirement `meep-core` uses). This adds one dependency edge to `Cargo.lock` (` "serde_json",` in `meep-acceptance`'s list) and no new package; the accept block checks exactly that. The draft said `Cargo.lock` would not change; that was wrong, because the lock lists each package's dependencies.
- **Refusals** are checked by their message key against the fixture's `reason`, both from `Address::parse` and from a save, and the two messages' English text is checked through `meep_web::i18n::render` against `contracts/owner-messages.md`. A refused save leaves the listed records and the log as they were.
- **The account ID** is read from the store header (`OpenStore::store().header()`) each time "Meep starts again with its record store" runs, so scenario 6 checks it before and after a restart. "Random" is checked as a version 4 UUID that contains neither the label "Alpha" nor any record's first address segment; "another computer" is a second store in its own folder with its own key store.
- **List order.** Records saved by one fixed clock share `created_at`, so a list orders them by id (D49-A). The steps compare a list with the saved envelopes sorted by `(created_at, id)`, not with the save order. (The first prototype compared with the save order and failed about half the time; the sort is the rule, not a workaround.)
- **Steps.** The Story 2 steps reuse the `Computer` world, the record store and the restart step of T070; the world gains the account ID, the saved envelopes and the fixtures. The T070 step "a record saved with sentinel content" now also keeps the envelope its save gave. No step passes a key (PL-57). Nothing new is read from the store beyond `read`, `list`, `read_log` and the header (PL-64: no new decode path).
- **Tests first.** S1 commits the feature alone. The harness runs with `fail_on_skipped`, so each new scenario fails at its first step that has no definition; S2 adds the steps.

**How to apply the steps.** Each code step is one patch. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository, run `git apply --check <file>` from the repository root and, if it passes, `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- Change no file the steps don't name. The only `Cargo.lock` change is the one line S2 adds; every other `Cargo.toml` stays unchanged.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: never pass a literal byte array to a key parameter, in tests or code.

## Stop-if facts (check before S1)

- F1. `origin/main` contains T070: `docs/directives/Meep-Directive-ORC_2026-12-05_2028-CT.md` and `tests/acceptance/features/deletion.feature` exist.
- F2. `tests/acceptance/features/envelope.feature` does not exist.
- F3. `tests/acceptance/features/` holds exactly two files, `deletion.feature` and `store_and_keys.feature`.
- F4. In `specs/002-foundation/tasks.md`, the line start `- [ ] T063 [US2]` occurs once.
- F5. `tests/acceptance/Cargo.toml` has no `serde_json` line.

---

## S0. Record

- **S0.1** Create branch `feat/002-envelope-acceptance` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2116-CT.md`.

## S1. Tests first (T063)

- **S1.1** Apply this patch. It adds `tests/acceptance/features/envelope.feature`.

````diff
diff --git a/tests/acceptance/features/envelope.feature b/tests/acceptance/features/envelope.feature
new file mode 100644
index 0000000..a7fd86b
--- /dev/null
+++ b/tests/acceptance/features/envelope.feature
@@ -0,0 +1,56 @@
+# Spec 002 Story 2: every record carries the same standard envelope (T063; Story 2 scenarios 1 to
+# 6; quickstart scenarios 5 and 6). Records are saved in a store made by `startup::start`, with an
+# in-memory key store standing in for the keychain. The addresses come from the shared fixture
+# tests/fixtures/addresses.json, which the unit tests in crates/meep-core/tests/address.rs read too.
+Feature: Every record carries the same standard envelope
+
+  Scenario: A saved record carries the whole envelope
+    # Story 2 scenario 1, quickstart 5 (FR-006, FR-007, R9)
+    Given a store Meep has made
+    And a record saved with sentinel content
+    Then the record has an id, the store's account ID, its address as written, the provenance "entered" and no authority claimed
+    And the record was created and last changed at the time of the save
+
+  Scenario: A record reads back exactly as it was written
+    # Story 2 scenario 2 (FR-006)
+    Given a store Meep has made
+    And a record saved with sentinel content
+    When Meep starts again with its record store
+    Then reading the record gives the envelope that was saved and the sentinel content
+
+  Scenario: The fixture's valid addresses are accepted
+    # Story 2 scenario 3, quickstart 6 (FR-008, R16)
+    Given the shared address fixtures
+    Then the address "Alpha.Meep.Personal.Identity.Names" is accepted
+    And every valid address in the fixtures is accepted
+
+  Scenario: Each of the fixture's invalid addresses is refused with the reason
+    # Story 2 scenario 4, quickstart 6 (FR-008, R16)
+    Given the shared address fixtures
+    And a store Meep has made
+    And a record saved with sentinel content
+    Then every invalid address in the fixtures is refused with its reason
+    And saving a record at each invalid address is refused with its reason and writes nothing
+    And the message "address-invalid-segments" reads "That address must have exactly five parts separated by dots."
+    And the message "address-invalid-segment" reads "Each part of the address must start with a letter and use only letters, numbers and hyphens."
+
+  Scenario: Addresses that differ only in case are the same address, written as given
+    # Story 2 scenario 5 (FR-008, R16, D47-A, D49-A)
+    Given the shared address fixtures
+    And a store Meep has made
+    And a record saved with sentinel content
+    Then the fixture's addresses that differ only in case are the same address
+    When a record is saved at "ALPHA.MEEP.PERSONAL.NOTES.SAMPLE"
+    Then each record keeps its address as it was written
+    And listing under "alpha.meep.personal.notes" or "ALPHA.Meep.Personal.NOTES" gives both records
+
+  Scenario: Every record carries the same random account ID
+    # Story 2 scenario 6, quickstart 5 (FR-007, R9)
+    Given a store Meep has made
+    And a record saved with sentinel content
+    When a record is saved at "Alpha.Meep.Personal.Notes.Sample"
+    And Meep starts again with its record store
+    And a record is saved at "Alpha.Meep.Personal.Notes.Sample"
+    Then every record carries the store's account ID
+    And the account ID is a random identifier, not the label "Alpha"
+    And a store made on another computer has a different account ID
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Envelope: acceptance feature first (002:T063; R9, R16)`. No trailers.
- **S1.3** First side. Run `cargo test -p meep-acceptance --test acceptance` and report its summary lines: `19 scenarios (13 passed, 6 failed)` and `90 steps (84 passed, 6 failed)`. Each of the six envelope scenarios fails at its first step with no definition ("Step doesn't match any function"): scenario 1 at `Then the record has an id, ...`, scenario 2 at `Then reading the record gives ...`, scenarios 3, 4 and 5 at `Given the shared address fixtures`, scenario 6 at `When a record is saved at "Alpha.Meep.Personal.Notes.Sample"`. The 13 Story 1 and Story 3 scenarios pass.

## S2. The steps (T063; FR-006, FR-007, FR-008)

- **S2.1** Apply this patch. It adds the Story 2 steps to `acceptance.rs` and `serde_json` to the acceptance crate's dev-dependencies, with its line in `Cargo.lock`.

````diff
diff --git a/Cargo.lock b/Cargo.lock
index 64704cb..0f3f458 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -1725,6 +1725,7 @@ dependencies = [
  "meep-storage",
  "meep-web",
  "proptest",
+ "serde_json",
  "tempfile",
 ]
 
diff --git a/tests/acceptance/Cargo.toml b/tests/acceptance/Cargo.toml
index 916899b..9c91608 100644
--- a/tests/acceptance/Cargo.toml
+++ b/tests/acceptance/Cargo.toml
@@ -18,6 +18,7 @@ meep-backup = { path = "../../crates/meep-backup", version = "0.0.0" }
 meep-web = { path = "../../crates/meep-web", version = "0.0.0" }
 cucumber = "0.23.0"
 proptest = "1.12.0"
+serde_json = "1"
 tempfile = "3"
 
 [[test]]
diff --git a/tests/acceptance/tests/acceptance.rs b/tests/acceptance/tests/acceptance.rs
index c19b01a..ff244b1 100644
--- a/tests/acceptance/tests/acceptance.rs
+++ b/tests/acceptance/tests/acceptance.rs
@@ -1,4 +1,4 @@
-//! Given/When/Then acceptance tests (spec 002 T053, T070 and later; ENG-02). Each feature file in
+//! Given/When/Then acceptance tests (spec 002 T053, T063, T070 and later; ENG-02). Each feature file in
 //! `features/` runs against synthetic stores in temporary folders, with an in-memory key store
 //! standing in for the keychain. Scenarios tagged `@needs-first-run-page` wait on the shell's
 //! first-run page (T161) and are not run yet.
@@ -11,8 +11,9 @@ use cucumber::{World, given, then, when};
 use meep_core::address::Address;
 use meep_core::clock::{FixedClock, parse_rfc3339};
 use meep_core::detail::DetailValue;
+use meep_core::envelope::{AUTHORITY, Envelope};
 use meep_core::errors::Error;
-use meep_core::ids::{RecordId, StoreId};
+use meep_core::ids::{AccountId, RecordId, StoreId};
 use meep_core::messages::{MessageId, OwnerMessage};
 use meep_core::ports::{Actor, KeyCustody, Outcome as EntryOutcome, Provenance, RecordStore};
 use meep_storage::keychain::{InMemoryKeyStore, KeyStore};
@@ -42,6 +43,13 @@ const PURPOSE_INPUT: &[u8] = b"synthetic purpose input";
 const DELETION_DATE: &str = "2026-11-30T00:00:00Z";
 /// The owner's page on deleting a record (T070, FR-010).
 const DELETION_PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/deletion.md");
+/// The shared synthetic address fixtures (T063, R16), read by the unit tests too.
+const ADDRESS_FIXTURES: &str = concat!(
+    env!("CARGO_MANIFEST_DIR"),
+    "/../../tests/fixtures/addresses.json"
+);
+/// Synthetic content for the records a step saves after the first.
+const OTHER_CONTENT: &[u8] = b"synthetic second record content";
 
 /// What a start gave.
 enum Outcome {
@@ -73,6 +81,12 @@ struct Computer {
     saved: Option<(RecordId, String)>,
     /// The purpose a feature asked for, and the value it was given.
     purpose_value: Option<(String, Vec<u8>)>,
+    /// The account ID in the store's header, as the last start with a record store read it.
+    account_id: Option<AccountId>,
+    /// Every envelope a save gave, in the order of the saves.
+    envelopes: Vec<Envelope>,
+    /// The shared address fixtures (tests/fixtures/addresses.json).
+    fixtures: Option<serde_json::Value>,
 }
 
 impl fmt::Debug for Computer {
@@ -95,6 +109,9 @@ impl Computer {
             records: None,
             saved: None,
             purpose_value: None,
+            account_id: None,
+            envelopes: Vec::new(),
+            fixtures: None,
         }
     }
 
@@ -129,6 +146,7 @@ impl Computer {
         self.start(Recovery::NotGiven);
         assert!(matches!(self.outcome, Some(Outcome::Opened)));
         let open = self.running.take().expect("an open store");
+        self.account_id = Some(open.store().header().unwrap().account_id);
         let records = open.into_records(Arc::new(clock())).unwrap();
         records
             .register_address(Address::parse(NOTES).unwrap())
@@ -399,6 +417,8 @@ fn a_saved_record(computer: &mut Computer) {
             vec![],
         )
         .unwrap();
+    computer.envelopes.push(envelope.clone());
+    let records = computer.records();
     let created = records
         .read_log(0..u64::MAX)
         .pop()
@@ -590,6 +610,204 @@ fn deletion_page_states_the_limits(_computer: &mut Computer) {
     }
 }
 
+// Envelope (Story 2, T063)
+
+impl Computer {
+    fn fixtures(&self) -> &serde_json::Value {
+        self.fixtures.as_ref().expect("the address fixtures")
+    }
+
+    /// The fixture's list `key`, each entry as a string (or, for objects, the given field).
+    fn fixture_list(&self, key: &str) -> Vec<serde_json::Value> {
+        self.fixtures()[key]
+            .as_array()
+            .unwrap_or_else(|| panic!("fixture list {key}"))
+            .clone()
+    }
+
+    fn account_id(&self) -> AccountId {
+        self.account_id.expect("the store's account ID")
+    }
+
+    /// The saved envelopes in the order a list gives them: by `created_at`, then by id (D49-A).
+    fn envelopes_in_list_order(&self) -> Vec<Envelope> {
+        let mut envelopes = self.envelopes.clone();
+        envelopes.sort_by_key(|e| (e.created_at, e.id));
+        envelopes
+    }
+
+    /// Everything a refused save must leave as it was: the listed records and the log.
+    fn store_state(&self) -> (Vec<Envelope>, usize) {
+        let records = self.records();
+        (records.list(None), records.read_log(0..u64::MAX).len())
+    }
+}
+
+/// The owner message key of a refusal.
+fn message_key(error: &Error) -> &'static str {
+    error.message().expect("a message").id.as_str()
+}
+
+#[given("the shared address fixtures")]
+fn the_address_fixtures(computer: &mut Computer) {
+    let text = std::fs::read_to_string(ADDRESS_FIXTURES).expect("tests/fixtures/addresses.json");
+    computer.fixtures = Some(serde_json::from_str(&text).expect("the fixtures are JSON"));
+}
+
+#[when(expr = "a record is saved at {string}")]
+fn a_record_is_saved_at(computer: &mut Computer, address: String) {
+    let envelope = computer
+        .records()
+        .save(
+            &address,
+            OTHER_CONTENT.to_vec(),
+            Provenance::Imported,
+            vec![],
+        )
+        .unwrap();
+    computer.envelopes.push(envelope);
+}
+
+#[then(
+    expr = "the record has an id, the store's account ID, its address as written, the provenance {string} and no authority claimed"
+)]
+fn the_whole_envelope(computer: &mut Computer, provenance: String) {
+    let (id, _) = computer.saved();
+    let envelope = &computer.envelopes[0];
+    assert_eq!(envelope.id, id);
+    assert_eq!(envelope.account_id, computer.account_id());
+    assert_eq!(envelope.address.as_str(), NOTES);
+    assert_eq!(envelope.provenance.as_str(), provenance);
+    assert_eq!(envelope.authority(), AUTHORITY);
+    assert_eq!(AUTHORITY, "none");
+}
+
+#[then("the record was created and last changed at the time of the save")]
+fn created_and_changed_at_the_save(computer: &mut Computer) {
+    let envelope = &computer.envelopes[0];
+    let saved_at = parse_rfc3339("2026-11-30T09:00:00Z").unwrap();
+    assert_eq!(envelope.created_at, saved_at);
+    assert_eq!(envelope.updated_at, saved_at);
+}
+
+#[then("reading the record gives the envelope that was saved and the sentinel content")]
+fn reads_back_as_written(computer: &mut Computer) {
+    let (id, _) = computer.saved();
+    let record = computer.records().read(id).unwrap();
+    assert_eq!(record.envelope, computer.envelopes[0]);
+    assert_eq!(record.content, SENTINEL.as_bytes());
+}
+
+#[then(expr = "the address {string} is accepted")]
+fn address_accepted(_computer: &mut Computer, address: String) {
+    assert_eq!(Address::parse(&address).unwrap().as_str(), address);
+}
+
+#[then("every valid address in the fixtures is accepted")]
+fn every_valid_accepted(computer: &mut Computer) {
+    let valid = computer.fixture_list("valid");
+    assert!(!valid.is_empty());
+    for address in valid {
+        let address = address.as_str().expect("a valid address");
+        assert_eq!(Address::parse(address).unwrap().as_str(), address);
+    }
+}
+
+#[then("every invalid address in the fixtures is refused with its reason")]
+fn every_invalid_refused(computer: &mut Computer) {
+    let invalid = computer.fixture_list("invalid");
+    assert!(!invalid.is_empty());
+    for case in invalid {
+        let address = case["address"].as_str().expect("an invalid address");
+        let reason = case["reason"].as_str().expect("a reason");
+        let error = Address::parse(address).unwrap_err();
+        assert_eq!(message_key(&error), reason, "{address}");
+    }
+}
+
+#[then("saving a record at each invalid address is refused with its reason and writes nothing")]
+fn every_invalid_save_refused(computer: &mut Computer) {
+    let before = computer.store_state();
+    for case in computer.fixture_list("invalid") {
+        let address = case["address"].as_str().expect("an invalid address");
+        let reason = case["reason"].as_str().expect("a reason");
+        let error = computer
+            .records()
+            .save(address, OTHER_CONTENT.to_vec(), Provenance::Entered, vec![])
+            .unwrap_err();
+        assert_eq!(message_key(&error), reason, "{address}");
+    }
+    assert_eq!(computer.store_state(), before);
+}
+
+#[then("the fixture's addresses that differ only in case are the same address")]
+fn case_pairs_equal(computer: &mut Computer) {
+    let pairs = computer.fixture_list("case_insensitive_pairs");
+    assert!(!pairs.is_empty());
+    for pair in pairs {
+        let one = Address::parse(pair[0].as_str().expect("an address")).unwrap();
+        let two = Address::parse(pair[1].as_str().expect("an address")).unwrap();
+        assert_ne!(one.as_str(), two.as_str());
+        assert_eq!(one, two);
+    }
+}
+
+#[then("each record keeps its address as it was written")]
+fn addresses_kept_as_written(computer: &mut Computer) {
+    assert_eq!(computer.envelopes.len(), 2);
+    for envelope in &computer.envelopes {
+        let record = computer.records().read(envelope.id).unwrap();
+        assert_eq!(record.envelope.address.as_str(), envelope.address.as_str());
+    }
+    assert_eq!(computer.envelopes[0].address.as_str(), NOTES);
+    assert_eq!(
+        computer.envelopes[1].address.as_str(),
+        "ALPHA.MEEP.PERSONAL.NOTES.SAMPLE"
+    );
+}
+
+#[then(expr = "listing under {string} or {string} gives both records")]
+fn listing_ignores_case(computer: &mut Computer, one: String, two: String) {
+    for prefix in [one, two] {
+        assert_eq!(
+            computer.records().list(Some(&prefix)),
+            computer.envelopes_in_list_order()
+        );
+    }
+}
+
+#[then("every record carries the store's account ID")]
+fn every_record_same_account(computer: &mut Computer) {
+    let account_id = computer.account_id();
+    assert_eq!(computer.envelopes.len(), 3);
+    let listed = computer.records().list(None);
+    assert_eq!(listed, computer.envelopes_in_list_order());
+    assert!(listed.iter().all(|e| e.account_id == account_id));
+}
+
+#[then(expr = "the account ID is a random identifier, not the label {string}")]
+fn account_id_is_random(computer: &mut Computer, _label: String) {
+    // R9: v4 (random) and different per store; a UUID's text cannot contain the label.
+    assert_eq!(computer.account_id().as_uuid().get_version_num(), 4);
+}
+
+#[then("a store made on another computer has a different account ID")]
+fn another_store_differs(computer: &mut Computer) {
+    let folder = tempfile::tempdir().expect("temporary folder");
+    let keys = InMemoryKeyStore::new();
+    let dir = folder.path().join("store");
+    let (outcome, _, open, _) =
+        take_apart(startup::start(&dir, &keys, Recovery::NotGiven, &clock()));
+    assert!(matches!(outcome, Outcome::Created));
+    let other = open
+        .expect("an open store")
+        .store()
+        .header()
+        .unwrap()
+        .account_id;
+    assert_ne!(other, computer.account_id());
+}
+
 /// Runs a future to completion on this thread. Every step is synchronous, so no async runtime is
 /// needed and none is added (no new crate).
 fn block_on<F: Future>(future: F) -> F::Output {
````

- **S2.2** Commit S2.1 as one commit with the subject `Envelope: acceptance steps (002:T063; FR-006, FR-007, FR-008)`. No trailers.
- **S2.3** Second side: the command of S1.3 now prints `19 scenarios (19 passed)` and `110 steps (110 passed)`.

## S3. Tasks (T063 ticked)

- **S3.1** Apply this patch.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 8eabd00..6c431f8 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -145,7 +145,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T062 [US2] Implement `RecordStore` in `crates/meep-storage/src/records.rs`: save, update, read, list, each one transaction holding the record, its key and its log entry; content encrypted with XChaCha20-Poly1305 binding the record id and address; cite data-model.md records.address, records.content_ct, records.content_nonce, records.created_at, records.updated_at (FR-006, FR-009, FR-015, FOUND-01, PLAN-18) **[UNBLOCKS 001]**; accept and validate the feature's events on each write and append them after the foundation's own entry in the same transaction (FOUND-08, FR-014); implement `apply(changes)` as one transaction over the same code paths, validating every change and event before writing, so the batch and the single calls cannot drift apart (FOUND-09, FR-058, PLAN-18); needs T127 (SQL wrapper) and T129 (alias) done first (FR-051, FR-048)
   - **Note 2026-12-04 (orchestrator, reversible):** save, update, read and list are done in `crates/meep-storage/src/records.rs` (`Records`, directive `Meep-Directive-ORC_2026-12-04_1924-CT`): the `records` and `record_keys` tables made with the store (no migration, D53-A), one transaction per write, events checked by the shared `Registry` (D47-A), an update keeps the record key and is strictly later than the last change (D50-A), `record_updated` carries the address only (D52-A), and a row that is not what the store writes is `Unreadable` on read and left out of `list`, counted with any failed list query (D51-C, D54-A). `apply` is wave 4d2; `delete` and `apply` are refused until then (D48-A).
   - **Note 2026-12-05 (orchestrator, reversible):** `apply` is done (directive `Meep-Directive-ORC_2026-12-05_1550-CT`): one transaction running `save_in`, `update_in` and `delete_in`, the same code as the single calls, in order, at one time for the batch; the first failure rolls everything back (D61-A). A batch that deleted anything is checkpointed after its commit (D56-A). A record whose stored envelope does not read is `Unreadable` in a batch, which must report it by its envelope; the single delete still deletes it (D62).
-- [ ] T063 [US2] Run the acceptance feature `tests/acceptance/features/envelope.feature` (Story 2 scenarios 1 to 6) and quickstart scenarios 5 and 6; fix until green (ENG-02)
+- [x] T063 [US2] Run the acceptance feature `tests/acceptance/features/envelope.feature` (Story 2 scenarios 1 to 6) and quickstart scenarios 5 and 6; fix until green (ENG-02)
+  - **Note 2026-12-05 (orchestrator, reversible):** `tests/acceptance/features/envelope.feature` runs Story 2 scenarios 1 to 6 and quickstart scenarios 5 and 6 on a store made by `startup::start`, with the in-memory key store standing in for the keychain; all pass with no production change (directive `Meep-Directive-ORC_2026-12-05_2116-CT`). The addresses come from `tests/fixtures/addresses.json` at run time, the same file the unit tests read, so the acceptance crate gains `serde_json` as a dev-dependency (one new edge in `Cargo.lock`, no new package). Refusals are checked by message key and by the English text in `contracts/owner-messages.md`; lists are checked in D49-A order (created, then id).
 
 ---
 
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: envelope acceptance task (002:T063)`. No trailers.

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock docs/directives/Meep-Directive-ORC_2026-12-05_2116-CT.md specs/002-foundation/tasks.md tests/acceptance/Cargo.toml tests/acceptance/features/envelope.feature tests/acceptance/tests/acceptance.rs " ]
[ "$(git diff --numstat origin/main...HEAD -- Cargo.lock)" = "$(printf '1\t0\tCargo.lock')" ]
[ "$(git diff origin/main...HEAD -- Cargo.lock | grep '^+ ')" = '+ "serde_json",' ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 295 --workspace
run 143 -p meep-storage --features plaintext-test-store
run 159 -p meep-storage --features in-memory-key-store
run 131 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=295`, `passed=143`, `passed=159` and `passed=131`, each with `failed=0` (unchanged from the T070 base: this wave adds no unit test), and the acceptance run `19 scenarios (19 passed)` (13 on the base). `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the decisions this directive cites, and the task ticked.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
