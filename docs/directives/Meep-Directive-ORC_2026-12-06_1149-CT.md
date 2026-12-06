# Meep-Directive-ORC_2026-12-06_1149-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-chain-property` from `origin/main`. Wave 6d1 of spec 002 (Phase 6, User Story 4): the chain walk moves into `meep-core` (D79-A), and the property test over it (closes T072, at the path D73-A gives). |
| Expected base | `origin/main` with wave 6b (directive `Meep-Directive-ORC_2026-12-05_2349-CT`) and D71 (directive `Meep-Directive-ORC_2026-12-05_2323-CT`) merged, or a later `main` that contains both. The dry run used `0336b5b` (`main` after #105, so it contains #104) with D71's patches and then 6b's patches applied. **Start only after 6b has merged:** 6b's `SAVEPOINT verify_chain` is the place this wave's walk is called from. 6d1 touches no file D71 touches (its patches also apply on `main` with 6b alone), but D71 adds two tests to the `plaintext-test-store` run, and the accept counts below include them, so D71 must be merged too. Check F1 to F4 first; stop if any is false. |
| Supersedes | Nothing. The 6d1 half of the draft `Meep-Directive-ORC_2026-12-06_0236-CT` (split by D82-A). |
| Not in this directive | Wave 6d2: the D74-B test-only hook as named edits (D80-A), the quickstart 20 copy-and-start (D81-A) and `change_log.feature` (T081). The start-up check (wave 6c). |
| Standard | STD-02 |

**Owner confirmation (2026-12-05 and 2026-12-06):**
- **D73-A:** the property test lives in `meep-core`, at `crates/meep-core/tests/chain_property.rs`, over in-memory sequences built with 6a's `StoredBody` builder. Any generated sequence verifies, and any single mutation is caught at the first affected position. The path in `tasks.md` is amended.
- **D79-A:** the chain walk moves from `meep-storage` into `meep-core` as a pure function, so the property test runs over the walk Meep actually runs. `log_store::verify` calls it inside 6b's savepoint. Behaviour does not change, and 6a's `log_verify.rs` and 6b's `log_order.rs` and `log_registry.rs` passing unchanged is the proof.
- **D82-A:** wave 6d splits into 6d1 (this directive) and 6d2.
- **Earlier, unchanged:** D47-A, D66-A (amended), D67-A, FR-013, PLAN-17, PLAN-27, SC-003, T080 and LOG-02 item B (integrity only).

**Settled by the orchestrator (technical, reversible):**
- **What moves, and what stays.**
  - Into `crates/meep-core/src/change_log.rs`: the stored-row type (`ChainRow`, now public with public fields), the head (`ChainHead`, a struct in place of the old `Head` tuple alias), the walk (`verify_chain`, 6a's `check_chain` loop), the row check (`ChainRow::check`, unchanged, still private) and `head_break` (public, because `log_store::chain_end` uses it too, so `append` and `verify` still judge the end of the chain alike).
  - Stays in `crates/meep-storage/src/log_store.rs`: the SQL and the reading. `check_chain` now reads the rows (`chain_row`, 6a's `ChainRow::read` as a free function) and the head (`read_head`) and calls `verify_chain`. `verify` and its `SAVEPOINT verify_chain` are unchanged.
  - The core walk takes the rows as stored text, so the rules about what "does not read" means (a member that is not text, bad JSON, a hash that is not 64 lowercase hex characters) move into core with it. No new dependency: `serde_json` is already a `meep-core` dependency and `proptest` already a `meep-core` dev-dependency.
- **What the property test covers** (`chain_property.rs`, 12 properties and 2 plain tests). Logs of 1 to 40 entries with any kind, alias or none, either actor, any outcome, 0 to 3 detail keys of any name, and times in any order, sealed with `stored_body_hash` as `append` seals them.
  - P1: every such log verifies, with its length as the count.
  - P2: at a generated position `k`, an edited member (time, alias, actor, outcome, kind, a detail, `seq`), an unreadable member (each of the nine), a changed `prev_hash` (the genesis link included), a changed stored `hash`, or a removed entry (the last included) gives `ChainBroken { first_seq: k }`; two swapped entries give `k`; a repeated entry gives the position of the copy, `k + 1`.
  - P3, the head (D66-A, D67-A): a cut tail gives the first missing position; a head behind the end gives the entry after it; a head on the last entry with another hash gives the last entry; a missing, unreadable or beyond-the-end head gives the position after the last entry.
  - Plain tests: an empty log with no head verifies with 0; an empty log with a head is broken at 0.
- **No regression file.** proptest saves failing cases to a `.proptest-regressions` file beside the test by default. The test turns that off (`failure_persistence: None`), so a failing run never leaves a file in the tree; the accept block checks that the tree is clean after the test runs.
- **Tests first with a stub.** S1 adds the test, `ChainRow`, `ChainHead`, and a stub `verify_chain` that counts the rows and checks nothing, so the test builds and the mutation properties fail for the right reason. S2 replaces the stub with the walk and moves `log_store` onto it.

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
- Nothing in `log_store.rs` or `change_log.rs` logs.

## Stop-if facts (check before S1)

- F1. `origin/main` contains 6b and D71: `docs/directives/Meep-Directive-ORC_2026-12-05_2349-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-05_2323-CT.md` exist, and `crates/meep-storage/src/log_store.rs` has `SAVEPOINT verify_chain` and each of these lines once: `fn check_chain(conn: &Connection) -> Result<u64, Error> {`, `fn head_break(head: Head, next: u64, last: ChainHash) -> Option<u64> {` and `impl ChainRow {`.
- F2. `crates/meep-core/tests/chain_property.rs` does not exist.
- F3. `crates/meep-core/src/change_log.rs` has no `pub fn verify_chain(`, no `pub struct ChainRow` and no `pub struct ChainHead`.
- F4. `specs/002-foundation/tasks.md` has the line start ``- [ ] T072 [P] [US4] Write property tests in `tests/acceptance/tests/chain_property.rs` `` once.

---

## S0. Record

- **S0.1** Create branch `feat/002-chain-property` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-06_1149-CT.md`.

## S1. Tests first (T072)

- **S1.1** Apply this patch. It adds `crates/meep-core/tests/chain_property.rs`, and in `crates/meep-core/src/change_log.rs` the types `ChainRow` and `ChainHead` and a stub `verify_chain` that counts the rows and checks nothing.

````diff
diff --git a/crates/meep-core/src/change_log.rs b/crates/meep-core/src/change_log.rs
index ee5a216..6770e45 100644
--- a/crates/meep-core/src/change_log.rs
+++ b/crates/meep-core/src/change_log.rs
@@ -157,6 +157,35 @@ pub fn stored_body_hash(body: &StoredBody<'_>, prev_hash: ChainHash) -> Result<C
     ))
 }
 
+/// One `change_log` row as stored, for `verify_chain`: each member as the store holds it, `None`
+/// when it does not read as `append` writes it (a value of another type, or text that is not valid
+/// UTF-8); `record_alias` is `Some(None)` when it is SQL NULL. The store reads the rows; the rules
+/// that judge them live here, so the property tests run over Meep's own walk (T072, D79-A).
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct ChainRow {
+    pub seq: Option<i64>,
+    pub ts: Option<String>,
+    pub record_alias: Option<Option<String>>,
+    pub actor: Option<String>,
+    pub outcome: Option<String>,
+    pub kind: Option<String>,
+    pub details: Option<String>,
+    pub prev_hash: Option<String>,
+    pub hash: Option<String>,
+}
+
+/// The one `change_log_head` row (D66-A): its `seq` and `hash`, each `None` when it does not read.
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+pub struct ChainHead {
+    pub seq: Option<u64>,
+    pub hash: Option<ChainHash>,
+}
+
+/// Stub until S2 moves the walk here (D79-A): it counts the rows and checks nothing.
+pub fn verify_chain(rows: &[ChainRow], _head: Option<ChainHead>) -> Result<u64, Error> {
+    Ok(u64::try_from(rows.len()).unwrap_or(u64::MAX))
+}
+
 /// The RFC 8785 canonical bytes of the entry's body, with `prev_hash` inside it: the entry in its
 /// stored form, hashed by `stored_body_bytes`.
 pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {
diff --git a/crates/meep-core/tests/chain_property.rs b/crates/meep-core/tests/chain_property.rs
new file mode 100644
index 0000000..a0a943a
--- /dev/null
+++ b/crates/meep-core/tests/chain_property.rs
@@ -0,0 +1,289 @@
+//! Property tests over Meep's own chain walk (T072, D73-A, D79-A; FR-013, PLAN-27). Each
+//! generated log is sealed with `stored_body_hash`, the hash `append` seals with, and checked with
+//! `change_log::verify_chain`, the walk `log_store::verify` runs. A whole log verifies with its
+//! length as the count; one change anywhere gives `ChainBroken` at the first position where the
+//! chain deviates, never an earlier one (D66-A, D67-A).
+
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_core::change_log::{
+    ChainHash, ChainHead, ChainRow, StoredBody, stored_body_hash, verify_chain,
+};
+use meep_core::errors::Error;
+use proptest::prelude::*;
+use proptest::sample::{Index, select};
+use serde_json::{Map, Value};
+
+/// One entry's hashed members, before it is sealed. Nothing here is checked against a registry,
+/// so any kind and any detail key may appear (T080: integrity only).
+#[derive(Debug, Clone)]
+struct Body {
+    ts: String,
+    alias: Option<String>,
+    actor: &'static str,
+    outcome: &'static str,
+    kind: String,
+    details: Map<String, Value>,
+}
+
+fn body() -> impl Strategy<Value = Body> {
+    (
+        // Times in any order, so they often go backwards: `ts` is informational only (T075).
+        "2026-1[0-2]-[0-2][1-9]T[01][0-9]:[0-5][0-9]:[0-5][0-9](\\.[0-9]{1,3})?Z",
+        proptest::option::of("[a-z0-9]{4}-[a-z0-9]{4}"),
+        select(vec!["owner", "system"]),
+        select(vec!["ok", "refused", "failed"]),
+        "[a-z][a-z_]{0,15}",
+        proptest::collection::btree_map("[a-z][a-z_]{0,7}", "[ -~]{0,12}", 0..4),
+    )
+        .prop_map(|(ts, alias, actor, outcome, kind, details)| Body {
+            ts,
+            alias,
+            actor,
+            outcome,
+            kind,
+            details: details
+                .into_iter()
+                .map(|(k, v)| (k, Value::String(v)))
+                .collect(),
+        })
+}
+
+/// A log of 1 to 40 entries.
+fn log() -> impl Strategy<Value = Vec<Body>> {
+    proptest::collection::vec(body(), 1..=40)
+}
+
+/// The rows as `append` stores them, and the head it leaves on the last entry.
+fn seal(bodies: &[Body]) -> (Vec<ChainRow>, Option<ChainHead>) {
+    let mut rows = Vec::new();
+    let mut prev = ChainHash::GENESIS;
+    for (seq, b) in bodies.iter().enumerate() {
+        let stored = StoredBody {
+            seq: seq as u64,
+            ts: &b.ts,
+            record_alias: b.alias.as_deref(),
+            actor: b.actor,
+            outcome: b.outcome,
+            kind: &b.kind,
+            details: &b.details,
+        };
+        let hash = stored_body_hash(&stored, prev).unwrap();
+        rows.push(ChainRow {
+            seq: Some(seq as i64),
+            ts: Some(b.ts.clone()),
+            record_alias: Some(b.alias.clone()),
+            actor: Some(b.actor.to_string()),
+            outcome: Some(b.outcome.to_string()),
+            kind: Some(b.kind.clone()),
+            details: Some(serde_json::to_string(&b.details).unwrap()),
+            prev_hash: Some(prev.to_hex()),
+            hash: Some(hash.to_hex()),
+        });
+        prev = hash;
+    }
+    let head = ChainHead {
+        seq: Some(bodies.len() as u64 - 1),
+        hash: Some(prev),
+    };
+    (rows, Some(head))
+}
+
+fn broken_at(seq: usize) -> Result<u64, Error> {
+    Err(Error::ChainBroken {
+        first_seq: seq as u64,
+    })
+}
+
+/// A valid hash that is not `other`.
+fn another_hash(other: Option<&str>) -> String {
+    let a = "ab".repeat(32);
+    if other == Some(a.as_str()) {
+        "cd".repeat(32)
+    } else {
+        a
+    }
+}
+
+/// Change member `member` of `row` so that it still reads but holds something else.
+fn edit_member(row: &mut ChainRow, member: usize) {
+    match member {
+        0 => row.ts.as_mut().unwrap().push('0'),
+        1 => {
+            let alias = row.record_alias.as_mut().unwrap();
+            *alias = match alias {
+                Some(_) => None,
+                None => Some("zzzz-zzzz".to_string()),
+            };
+        }
+        2 => {
+            let actor = row.actor.as_mut().unwrap();
+            *actor = if actor == "owner" { "system" } else { "owner" }.to_string();
+        }
+        3 => {
+            let outcome = row.outcome.as_mut().unwrap();
+            *outcome = if outcome == "ok" { "failed" } else { "ok" }.to_string();
+        }
+        4 => row.kind.as_mut().unwrap().push('x'),
+        5 => {
+            // A key the generator never makes (it has a digit), so this is always a change.
+            let mut details: Map<String, Value> =
+                serde_json::from_str(row.details.as_deref().unwrap()).unwrap();
+            details.insert("edit0".to_string(), Value::String("x".to_string()));
+            row.details = Some(serde_json::to_string(&details).unwrap());
+        }
+        _ => *row.seq.as_mut().unwrap() += 1,
+    }
+}
+
+/// Make member `member` of `row` unreadable, as a value of the wrong type or bad text reads.
+fn blank_member(row: &mut ChainRow, member: usize) {
+    match member {
+        0 => row.seq = None,
+        1 => row.ts = None,
+        2 => row.record_alias = None,
+        3 => row.actor = None,
+        4 => row.outcome = None,
+        5 => row.kind = None,
+        6 => row.details = Some("{not json".to_string()),
+        7 => row.prev_hash = Some("not a hash".to_string()),
+        _ => row.hash = None,
+    }
+}
+
+#[test]
+fn an_empty_log_with_no_head_verifies_with_no_entries() {
+    assert_eq!(verify_chain(&[], None), Ok(0));
+}
+
+#[test]
+fn an_empty_log_with_a_head_is_broken_at_its_start() {
+    let head = ChainHead {
+        seq: Some(0),
+        hash: Some(ChainHash::GENESIS),
+    };
+    assert_eq!(verify_chain(&[], Some(head)), broken_at(0));
+}
+
+proptest! {
+    // No regression file beside the test: a failure is reported, not saved into the tree.
+    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]
+
+    /// P1: a log as `append` leaves it verifies, and the count is its length.
+    #[test]
+    fn prop_every_sealed_log_verifies(bodies in log()) {
+        let (rows, head) = seal(&bodies);
+        prop_assert_eq!(verify_chain(&rows, head), Ok(bodies.len() as u64));
+    }
+
+    /// P2: one member changed at `k` breaks the chain at `k`.
+    #[test]
+    fn prop_an_edited_member_breaks_at_that_entry(bodies in log(), k in any::<Index>(), member in 0usize..7) {
+        let (mut rows, head) = seal(&bodies);
+        let k = k.index(rows.len());
+        edit_member(&mut rows[k], member);
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
+    }
+
+    /// P2: a member at `k` that does not read breaks the chain at `k`.
+    #[test]
+    fn prop_an_unreadable_member_breaks_at_that_entry(bodies in log(), k in any::<Index>(), member in 0usize..9) {
+        let (mut rows, head) = seal(&bodies);
+        let k = k.index(rows.len());
+        blank_member(&mut rows[k], member);
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
+    }
+
+    /// P2: a changed `prev_hash` at `k` breaks the chain at `k`, the genesis link included.
+    #[test]
+    fn prop_a_changed_link_breaks_at_that_entry(bodies in log(), k in any::<Index>()) {
+        let (mut rows, head) = seal(&bodies);
+        let k = k.index(rows.len());
+        rows[k].prev_hash = Some(another_hash(rows[k].prev_hash.as_deref()));
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
+    }
+
+    /// P2: a changed stored `hash` at `k` breaks the chain at `k`.
+    #[test]
+    fn prop_a_changed_hash_breaks_at_that_entry(bodies in log(), k in any::<Index>()) {
+        let (mut rows, head) = seal(&bodies);
+        let k = k.index(rows.len());
+        rows[k].hash = Some(another_hash(rows[k].hash.as_deref()));
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
+    }
+
+    /// P2: removing the entry at `k`, the last one included, breaks the chain at `k`.
+    #[test]
+    fn prop_a_removed_entry_breaks_at_its_position(bodies in log(), k in any::<Index>()) {
+        let (mut rows, head) = seal(&bodies);
+        let k = k.index(rows.len());
+        rows.remove(k);
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
+    }
+
+    /// P2: swapping the entries at `k` and `k + 1` breaks the chain at `k`.
+    #[test]
+    fn prop_two_swapped_entries_break_at_the_first(bodies in log(), k in any::<Index>()) {
+        prop_assume!(bodies.len() >= 2);
+        let (mut rows, head) = seal(&bodies);
+        let k = k.index(rows.len() - 1);
+        rows.swap(k, k + 1);
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
+    }
+
+    /// P2: a copy of the entry at `k` placed after it breaks the chain at the copy.
+    #[test]
+    fn prop_a_repeated_entry_breaks_at_the_copy(bodies in log(), k in any::<Index>()) {
+        let (mut rows, head) = seal(&bodies);
+        let k = k.index(rows.len());
+        let copy = rows[k].clone();
+        rows.insert(k + 1, copy);
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(k + 1));
+    }
+
+    /// P3: a tail cut off with the head left in place breaks at the first missing entry
+    /// (D66-A), the whole log included.
+    #[test]
+    fn prop_a_cut_tail_breaks_at_the_first_missing_entry(bodies in log(), cut in any::<Index>()) {
+        let (mut rows, head) = seal(&bodies);
+        let keep = cut.index(rows.len());
+        rows.truncate(keep);
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(keep));
+    }
+
+    /// P3: a head behind the end names the entry after the one it names (D67-A).
+    #[test]
+    fn prop_a_head_behind_the_end_breaks_after_it(bodies in log(), j in any::<Index>()) {
+        prop_assume!(bodies.len() >= 2);
+        let (rows, _) = seal(&bodies);
+        let j = j.index(rows.len() - 1);
+        let head = ChainHead {
+            seq: Some(j as u64),
+            hash: ChainHash::from_hex(rows[j].hash.as_deref().unwrap()),
+        };
+        prop_assert_eq!(verify_chain(&rows, Some(head)), broken_at(j + 1));
+    }
+
+    /// P3: a head on the last entry with another hash names the last entry.
+    #[test]
+    fn prop_a_head_with_another_hash_breaks_at_the_last_entry(bodies in log()) {
+        let (rows, head) = seal(&bodies);
+        let head = head.unwrap();
+        let other = another_hash(head.hash.map(|h| h.to_hex()).as_deref());
+        let head = ChainHead { hash: ChainHash::from_hex(&other), ..head };
+        prop_assert_eq!(verify_chain(&rows, Some(head)), broken_at(rows.len() - 1));
+    }
+
+    /// P3: a missing head, an unreadable one or one beyond the end names the position after the
+    /// last entry.
+    #[test]
+    fn prop_a_missing_or_wrong_head_breaks_after_the_last_entry(bodies in log(), which in 0usize..3) {
+        let (rows, head) = seal(&bodies);
+        let head = match which {
+            0 => None,
+            1 => Some(ChainHead { seq: None, hash: None }),
+            _ => Some(ChainHead { seq: Some(rows.len() as u64), ..head.unwrap() }),
+        };
+        prop_assert_eq!(verify_chain(&rows, head), broken_at(rows.len()));
+    }
+}
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Log: chain property test first (002:T072; D73-A, D79-A)`. No trailers.
- **S1.3** First side. Use `cargo test --no-fail-fast` so every target runs. Report each result line.
  - `-p meep-core --test chain_property`: 2 passed, 12 failed. Only `an_empty_log_with_no_head_verifies_with_no_entries` and `prop_every_sealed_log_verifies` pass; each other test fails at its `ChainBroken` assertion, because the stub returns `Ok` with the row count.
  - `-p meep-storage --test log_verify --test log_order`: 2 passed (`log_order`, 6b) and 19 passed (`log_verify`, 6a), unchanged. Cargo runs them in that order.

## S2. The walk in core (D79-A; T077 unchanged)

- **S2.1** Apply this patch. It replaces the stub with the walk (`verify_chain`, `head_break`, `ChainRow::check`) and moves `log_store` onto it: `check_chain` reads the rows and the head and calls `verify_chain`, and `chain_end` calls the core `head_break`.

````diff
diff --git a/crates/meep-core/src/change_log.rs b/crates/meep-core/src/change_log.rs
index 6770e45..05a2466 100644
--- a/crates/meep-core/src/change_log.rs
+++ b/crates/meep-core/src/change_log.rs
@@ -4,8 +4,10 @@
 //! and registered detail values, never record content.
 //!
 //! Each `details` value is a JSON string of the detail's canonical stored text (D17-A), so
-//! `format_version` 1 is `"1"`, not `1`. The stored table is T034 and `verify()` is T077. The
-//! kind and address registry (`Registry`) is the part of T078 the record store needs (D47-A).
+//! `format_version` 1 is `"1"`, not `1`. The stored table is T034 and `verify()` is T077; the
+//! walk it runs over the stored rows, `verify_chain`, is here, so the store and the property tests
+//! run the same rules (T072, D79-A). The kind and address registry (`Registry`) is the part of
+//! T078 the record store needs (D47-A).
 
 use crate::address::Address;
 use crate::clock::to_rfc3339;
@@ -181,9 +183,69 @@ pub struct ChainHead {
     pub hash: Option<ChainHash>,
 }
 
-/// Stub until S2 moves the walk here (D79-A): it counts the rows and checks nothing.
-pub fn verify_chain(rows: &[ChainRow], _head: Option<ChainHead>) -> Result<u64, Error> {
-    Ok(u64::try_from(rows.len()).unwrap_or(u64::MAX))
+/// Recompute the chain from its genesis entry (T077, D79-A; FR-013, PLAN-17): the number of
+/// entries checked, or `ChainBroken { first_seq }` naming the first position where the chain
+/// deviates (D67-A). `rows` are in `seq` order as stored. Each must be the next `seq`, hold
+/// readable members, link to the hash before it and hash to its own stored `hash`; the last must be
+/// the one `head` names, so a chain cut short is caught too (D66-A, SC-003). Integrity only: the
+/// kind, detail keys and values are hashed as stored and never checked against this version's
+/// registry, so an entry written by a newer Meep still verifies (T077, T080, LOG-02 item B).
+pub fn verify_chain(rows: &[ChainRow], head: Option<ChainHead>) -> Result<u64, Error> {
+    let mut next: u64 = 0;
+    let mut prev = ChainHash::GENESIS;
+    for row in rows {
+        prev = row
+            .check(next, prev)
+            .ok_or(Error::ChainBroken { first_seq: next })?;
+        next += 1;
+    }
+    match head_break(head, next, prev) {
+        None => Ok(next),
+        Some(first_seq) => Err(Error::ChainBroken { first_seq }),
+    }
+}
+
+/// Where a log of `next` entries, the last with hash `last`, and its head disagree (D66-A,
+/// D67-A): `None` when the head names exactly the last entry, or there are no entries and no head.
+/// A head on the last entry with another hash names that entry; a head behind it names the entry
+/// after the head; a missing or unreadable head, or one beyond the end, names the position after
+/// the last entry. `verify_chain` and the store's `append` both use it, so they judge the end of
+/// the chain alike.
+pub fn head_break(head: Option<ChainHead>, next: u64, last: ChainHash) -> Option<u64> {
+    match head {
+        None if next == 0 => None,
+        Some(ChainHead {
+            seq: Some(seq),
+            hash: Some(hash),
+        }) if seq.checked_add(1) == Some(next) => (hash != last).then_some(seq),
+        Some(ChainHead { seq: Some(seq), .. }) if seq < next => Some(seq + 1),
+        _ => Some(next),
+    }
+}
+
+impl ChainRow {
+    /// This row's own hash, when it is entry `expected`, links to `prev` and hashes to its stored
+    /// `hash`; otherwise `None`, and the chain breaks here (D67-A).
+    fn check(&self, expected: u64, prev: ChainHash) -> Option<ChainHash> {
+        if u64::try_from(self.seq?).ok()? != expected {
+            return None;
+        }
+        if ChainHash::from_hex(self.prev_hash.as_deref()?)? != prev {
+            return None;
+        }
+        let details: Map<String, Value> = serde_json::from_str(self.details.as_deref()?).ok()?;
+        let body = StoredBody {
+            seq: expected,
+            ts: self.ts.as_deref()?,
+            record_alias: self.record_alias.as_ref()?.as_deref(),
+            actor: self.actor.as_deref()?,
+            outcome: self.outcome.as_deref()?,
+            kind: self.kind.as_deref()?,
+            details: &details,
+        };
+        let stored = ChainHash::from_hex(self.hash.as_deref()?)?;
+        (stored_body_hash(&body, prev).ok()? == stored).then_some(stored)
+    }
 }
 
 /// The RFC 8785 canonical bytes of the entry's body, with `prev_hash` inside it: the entry in its
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index afa3c5a..7840d02 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -9,7 +9,9 @@
 //! recomputes the chain from its genesis entry and checks it against that head (T077, D67-A).
 
 use crate::sql;
-use meep_core::change_log::{ChainHash, ChainedEntry, StoredBody, stored_body_hash};
+use meep_core::change_log::{
+    ChainHash, ChainHead, ChainRow, ChainedEntry, head_break, verify_chain,
+};
 use meep_core::clock::{parse_rfc3339, to_rfc3339};
 use meep_core::detail::{DetailKey, DetailValue};
 use meep_core::errors::{Cause, Error};
@@ -191,116 +193,50 @@ pub fn verify(conn: &Connection) -> Result<u64, Error> {
     checked
 }
 
-/// The chain check itself, for `verify`, which runs it inside one read snapshot.
+/// The chain check itself, for `verify`, which runs it inside one read snapshot: the store reads
+/// the rows and the head, and `change_log::verify_chain` judges them (D79-A).
 fn check_chain(conn: &Connection) -> Result<u64, Error> {
-    let rows =
-        sql::query_rows(conn, SELECT_CHAIN, [], ChainRow::read).map_err(|e| store_failed(&e))?;
-    let mut next: u64 = 0;
-    let mut prev = ChainHash::GENESIS;
-    for row in rows {
-        prev = row
-            .check(next, prev)
-            .ok_or(Error::ChainBroken { first_seq: next })?;
-        next += 1;
-    }
-    match head_break(read_head(conn)?, next, prev) {
-        None => Ok(next),
-        Some(first_seq) => Err(Error::ChainBroken { first_seq }),
-    }
+    let rows = sql::query_rows(conn, SELECT_CHAIN, [], chain_row).map_err(|e| store_failed(&e))?;
+    verify_chain(&rows, read_head(conn)?)
 }
 
-/// The one `change_log_head` row: its `seq` and `hash`, each `None` when it does not read; `None`
-/// when there is no row.
-type Head = Option<(Option<u64>, Option<ChainHash>)>;
-
-fn read_head(conn: &Connection) -> Result<Head, Error> {
+/// The one `change_log_head` row, `None` when there is no row.
+fn read_head(conn: &Connection) -> Result<Option<ChainHead>, Error> {
     sql::query_row(conn, SELECT_HEAD, [], |r| {
-        Ok((
-            r.get_ref(0)?
+        Ok(ChainHead {
+            seq: r
+                .get_ref(0)?
                 .as_i64()
                 .ok()
                 .and_then(|s| u64::try_from(s).ok()),
-            r.get_ref(1)?.as_str().ok().and_then(ChainHash::from_hex),
-        ))
+            hash: r.get_ref(1)?.as_str().ok().and_then(ChainHash::from_hex),
+        })
     })
     .optional()
     .map_err(|e| store_failed(&e))
 }
 
-/// Where a log of `next` entries, the last with hash `last`, and its head disagree (D66-A,
-/// D67-A): `None` when the head names exactly the last entry, or there are no entries and no head.
-/// A head on the last entry with another hash names that entry; a head behind it names the entry
-/// after the head; a missing or unreadable head, or one beyond the end, names the position after
-/// the last entry. `verify` and `append` both use it, so they judge the end of the chain alike.
-fn head_break(head: Head, next: u64, last: ChainHash) -> Option<u64> {
-    match head {
-        None if next == 0 => None,
-        Some((Some(seq), Some(hash))) if seq.checked_add(1) == Some(next) => {
-            (hash != last).then_some(seq)
-        }
-        Some((Some(seq), _)) if seq < next => Some(seq + 1),
-        _ => Some(next),
-    }
-}
-
-/// One `change_log` row as stored, for `verify`. A member that is not text (or, for `seq`, not an
-/// integer) reads as `None`; `record_alias` is `Some(None)` when it is SQL NULL.
-struct ChainRow {
-    seq: Option<i64>,
-    ts: Option<String>,
-    record_alias: Option<Option<String>>,
-    actor: Option<String>,
-    outcome: Option<String>,
-    kind: Option<String>,
-    details: Option<String>,
-    prev_hash: Option<String>,
-    hash: Option<String>,
-}
-
-impl ChainRow {
-    fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChainRow> {
-        let text = |i| -> rusqlite::Result<Option<String>> {
-            Ok(r.get_ref(i)?.as_str().ok().map(str::to_owned))
-        };
-        let record_alias = match r.get_ref(2)? {
-            ValueRef::Null => Some(None),
-            value => value.as_str().ok().map(|alias| Some(alias.to_owned())),
-        };
-        Ok(ChainRow {
-            seq: r.get_ref(0)?.as_i64().ok(),
-            ts: text(1)?,
-            record_alias,
-            actor: text(3)?,
-            outcome: text(4)?,
-            kind: text(5)?,
-            details: text(6)?,
-            prev_hash: text(7)?,
-            hash: text(8)?,
-        })
-    }
-
-    /// This row's own hash, when it is entry `expected`, links to `prev` and hashes to its stored
-    /// `hash`; otherwise `None`, and the chain breaks here (D67-A).
-    fn check(&self, expected: u64, prev: ChainHash) -> Option<ChainHash> {
-        if u64::try_from(self.seq?).ok()? != expected {
-            return None;
-        }
-        if ChainHash::from_hex(self.prev_hash.as_deref()?)? != prev {
-            return None;
-        }
-        let details: Map<String, Value> = serde_json::from_str(self.details.as_deref()?).ok()?;
-        let body = StoredBody {
-            seq: expected,
-            ts: self.ts.as_deref()?,
-            record_alias: self.record_alias.as_ref()?.as_deref(),
-            actor: self.actor.as_deref()?,
-            outcome: self.outcome.as_deref()?,
-            kind: self.kind.as_deref()?,
-            details: &details,
-        };
-        let stored = ChainHash::from_hex(self.hash.as_deref()?)?;
-        (stored_body_hash(&body, prev).ok()? == stored).then_some(stored)
-    }
+/// One `change_log` row as stored. A member that is not text (or, for `seq`, not an integer)
+/// reads as `None`; `record_alias` is `Some(None)` when it is SQL NULL.
+fn chain_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChainRow> {
+    let text = |i| -> rusqlite::Result<Option<String>> {
+        Ok(r.get_ref(i)?.as_str().ok().map(str::to_owned))
+    };
+    let record_alias = match r.get_ref(2)? {
+        ValueRef::Null => Some(None),
+        value => value.as_str().ok().map(|alias| Some(alias.to_owned())),
+    };
+    Ok(ChainRow {
+        seq: r.get_ref(0)?.as_i64().ok(),
+        ts: text(1)?,
+        record_alias,
+        actor: text(3)?,
+        outcome: text(4)?,
+        kind: text(5)?,
+        details: text(6)?,
+        prev_hash: text(7)?,
+        hash: text(8)?,
+    })
 }
 
 /// The entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md `read`; T077's
````

- **S2.2** Commit S2.1 as one commit with the subject `Log: the chain walk moves into core, unchanged (002:T072, T077; D79-A)`. No trailers.
- **S2.3** Second side, with no failures:
  - `-p meep-core --test chain_property`: 14 passed.
  - `-p meep-storage --test log_verify --test log_order`: 2 and 19 passed, unchanged.
  - `-p meep-core --test log_registry`: 6 passed, unchanged.
  - `-p meep-storage --features in-memory-key-store --test log_verify`: 20 passed, unchanged.
  The unchanged `log_verify`, `log_order` and `log_registry` results are D79-A's proof that behaviour did not change; none of their files is in this change.

## S3. Tasks (T072 ticked, its path amended and noted)

- **S3.1** Apply this patch.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 9697db9..034e093 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -177,7 +177,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 
 - [x] T071 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_verify.rs`: verification passes and reports the count; editing a body, deleting an entry, reordering entries or leaving a gap in `seq` each fail naming the first broken `seq`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, SC-003)
   - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_verify.rs` (directive `Meep-Directive-ORC_2026-12-05_2156-CT`), on bare SQLite connections with the append-only triggers dropped first, as a hand edit could: an untouched chain gives its count; an edit to any member, a member that does not read, a deleted middle or last entry, two swapped entries, a gap in `seq` and a broken genesis link each give `ChainBroken` at the first position where the chain deviates (D66-A, D67-A); an entry with an unknown kind, detail key or notice still verifies (T080). One test verifies a started, encrypted store.
-- [ ] T072 [P] [US4] Write property tests in `tests/acceptance/tests/chain_property.rs` (`proptest`): any generated sequence verifies, and any single mutation is caught at the first affected entry (FR-013, PLAN-27)
+- [x] T072 [P] [US4] Write property tests in `crates/meep-core/tests/chain_property.rs` (`proptest`): any generated sequence verifies, and any single mutation is caught at the first affected entry (FR-013, PLAN-27)
+  - **Note 2026-12-06 (owner, D73-A, D79-A):** the path moved from the acceptance crate to `meep-core` (D73-A). The chain walk moved with it from `log_store` into `change_log::verify_chain`, with `head_break` and the stored-row type `ChainRow`, so the property tests run over the walk `log_store::verify` runs (D79-A); `verify` still reads the rows and the head inside one savepoint and calls it. Behaviour is unchanged: `log_verify.rs`, `log_order.rs` and `log_registry.rs` pass unchanged. Done in directive `Meep-Directive-ORC_2026-12-06_1149-CT`: logs of 1 to 40 generated entries, with times in any order, verify with their length as the count; one edited or unreadable member, a changed link or hash, a removed, swapped or repeated entry, a cut tail and a head that is missing, unreadable, behind, beyond or on another hash each give `ChainBroken` at the first position where the chain deviates (D66-A, D67-A).
 - [x] T073 [P] [US4] Write failing tests in `crates/meep-core/tests/log_registry.rs`: a feature registers a kind with its allowed detail keys; an unknown kind or an unregistered detail key is refused; values that look like content or key material are refused with `DetailRefused`; a later change or deletion of an entry is refused (FR-014, FOUND-01, R8)
   - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-core/tests/log_registry.rs` (directive `Meep-Directive-ORC_2026-12-05_2349-CT`): a kind carries only its registered keys; an unknown kind, a second registration and a repeated key are refused; the foundation kinds equal the contract's list, read from contracts/change-log-entry.md. Values that look like content or key material cannot be represented, because every detail is a typed value (covered in `detail_key.rs` and `detail_props.rs`), and a later change or deletion of an entry is refused by the store's triggers (`crates/meep-storage/tests/log_store.rs`), so neither is repeated here.
 - [x] T074 [P] [US4] Write failing concurrency tests in `crates/meep-storage/tests/log_order.rs`: simultaneous appends from two threads give one consistent `seq` order and a valid chain (FR-013, spec edge cases)
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: chain property task (002:T072; D73-A, D79-A)`. No trailers.

## S4. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed. Absence is asserted with `if ...; then exit 1; fi`, never with `!` (PL-65).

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/change_log.rs crates/meep-core/tests/chain_property.rs crates/meep-storage/src/log_store.rs docs/directives/Meep-Directive-ORC_2026-12-06_1149-CT.md specs/002-foundation/tasks.md " ]
if [ -n "$(git diff --name-only origin/main...HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if grep -qF 'pub fn verify_chain(rows: &[ChainRow], head: Option<ChainHead>) -> Result<u64, Error> {' crates/meep-core/src/change_log.rs; then :; else echo 'core walk missing'; exit 1; fi
if grep -qE 'fn head_break\(|impl ChainRow|fn check\(' crates/meep-storage/src/log_store.rs; then echo 'a second walk is left in log_store'; exit 1; fi
if grep -qF 'verify_chain(&rows, read_head(conn)?)' crates/meep-storage/src/log_store.rs && grep -qF 'SAVEPOINT verify_chain' crates/meep-storage/src/log_store.rs; then :; else echo 'verify does not run the core walk in its snapshot'; exit 1; fi
if grep -qF 'failure_persistence: None' crates/meep-core/tests/chain_property.rs; then :; else echo 'proptest would save regression files'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 339 --workspace
run 169 -p meep-storage --features plaintext-test-store
run 183 -p meep-storage --features in-memory-key-store
run 154 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; echo 'the runs left files in the tree'; exit 1; fi
echo ACCEPT-OK
```

The four test runs must print `passed=339`, `passed=169`, `passed=183` and `passed=154`, each with `failed=0`. On the base (with 6b and D71) they are 325, 169, 183 and 154; this wave adds the 14 tests of `chain_property.rs`, all in the workspace run. The acceptance run stays at 19 scenarios. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the first-side and second-side lines;
   - the accept-block output;
   - the owner decisions this directive cites;
   - the task ticked;
   - these two lines, as written:
     - "The chain walk moved from `log_store` into `change_log::verify_chain` in `meep-core`, unchanged in behaviour: 6a's `log_verify.rs` and 6b's `log_order.rs` and `log_registry.rs` pass unchanged (D79-A)."
     - "T072's property test is at `crates/meep-core/tests/chain_property.rs` (D73-A) and runs over the walk `verify` runs."
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
