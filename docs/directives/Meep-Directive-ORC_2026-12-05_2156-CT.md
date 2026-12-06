# Meep-Directive-ORC_2026-12-05_2156-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-log-verify` from `origin/main`. Wave 6a of spec 002 (Phase 6, User Story 4): verifying the change log (closes T071, T075 and T077). |
| Expected base | `origin/main` with wave 5a merged (directive `Meep-Directive-ORC_2026-12-05_2028-CT` and its addendum `Meep-Directive-ORC_2026-12-05_2114-CT`; dry-run on `61cebec`, `main` after PRs #96 to #98 merged), or a later `main` that contains it. Check F1 to F5 first; stop if any is false. |
| Supersedes | The draft `Meep-Directive-ORC_2026-12-05_2110-CT` (scope and owner questions D66 to D68). |
| Not in this directive | T072 (the property test), T073, T074, T076, T078 to T081 (the rest of User Story 4), calling `verify` at start-up (T079) and its owner message (T080). |
| Standard | STD-02 |

**Owner confirmation (2026-12-05):**
- **D66-A:** an anchor that every append moves in the same transaction, so verification catches a removed last entry (SC-003). See "the anchor" below for where it lives. Owner, 2026-12-05: "D66-A amended". The anchor is a one-row `change_log_head` table in the log, moved in the same transaction, not two columns in the store header as D66-A first said.
- **D67-A:** `ChainBroken` names the first position where the chain deviates: a deleted entry names its own `seq`, a gap names the first missing `seq`, an edited entry names itself, two swapped entries name the first of them.
- **D68-A:** T075 (the clock goes backwards) comes into this wave.
- **Earlier, unchanged:** D17-A (each detail is stored as its canonical text, inside the hashed body), D52-A, D63-A (the read half of T077, done in #96), LOG-02 items A and B, FR-013, FR-033, SC-003, FOUND-03, PLAN-17; T077 and T080 (verification checks integrity only and must not fail on an unknown kind, detail key or NoticeId).

**Settled by the orchestrator (technical, reversible):**
- **One hashing path.** `meep_core::change_log` gains `StoredBody` (an entry's hashed members as stored: `seq`, the `ts` text, the alias, the actor and outcome codes, the kind, the `details` JSON object, D17-A) with `stored_body_bytes` and `stored_body_hash`. `canonical_body`, which `append` seals with, now converts the typed entry to that form and calls the same builder, so append and verify cannot hash differently. The existing chain tests (`log_store.rs`, the core tests) are unchanged and pass.
- **The anchor.** A one-row table `change_log_head` (`seq`, `hash`), created by `log_store::create` beside `change_log` and moved by every `append` in the caller's transaction (an upsert). It sits in the same database file and the same transaction as the store header would, so it gives D66-A's guarantee: a lost or cut tail from a software fault, a partial copy or a hand edit is caught; someone who edits both is not stopped, which the spec does not ask for (FR-013, FR-033). It is a table of the log, not columns of `store_header`, because `log_store` is created and tested on its own (`tests/log_store.rs`, `tests/record_alias.rs` build a log with no header), and the log should not depend on the store module. data-model.md gains the table. No `format_version` change: no store has been made outside tests (PoC).
- **verify.** `log_store::verify(conn)` reads every row in `seq` order. A row breaks the chain at the expected position when its `seq` is not the next one, a member is not text (or `seq` not an integer), `details` is not a JSON object, `prev_hash` is not the previous entry's hash (as 64 lowercase hex), the stored `hash` does not parse, or the recomputed hash differs. After the last row the chain must end where `change_log_head` says: a head one past the last entry checks the hash (a differing hash names the head's `seq`); a head before the last entry names the entry after the head; a missing or unreadable head, or one past the end, names the position after the last entry. An empty log with no head verifies as 0. Only an error from a query itself is `StoreFailed`. Kinds, detail keys and values are hashed as stored and never decoded, so an entry from a newer Meep verifies (T077, T080), even though `read` leaves it out (D63-A).
- **Where it is reached.** `Records::verify()`, beside `read_log`, and `impl ChangeLog for Records`, whose four methods are the record store's own (`register_address`, `register_kind`, `verify`, `read_log`). T077 closes.
- **Tests.** `log_verify.rs` and `log_clock.rs` run on bare SQLite connections with the log created by `log_store::create`, as `log_store.rs` does; a change outside Meep drops the append-only triggers first, as a hand edit of the file could. One test verifies a started, encrypted store through `Records`.
- **Tests first with a stub.** S1 adds the tests, the shared builder (a behaviour-preserving refactor; the existing chain tests pass on it), `Records::verify` and a stub `log_store::verify` that fails with `StoreFailed`, so the new tests build and fail for the right reason. S2 adds the anchor, the real `verify`, the port and the data-model entry.

**How to apply the steps.** Each code step is one patch. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository, run `git apply --check <file>` from the repository root and, if it passes, `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name. `Cargo.lock` and every `Cargo.toml` stay unchanged.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: never pass a literal byte array to a key parameter, in tests or code.
- Nothing in `log_store.rs` or `records.rs` logs.

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 5a: `docs/directives/Meep-Directive-ORC_2026-12-05_2028-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-05_2114-CT.md` exist, and `crates/meep-storage/src/log_store.rs` has the line `pub fn read(conn: &Connection, range: Range<u64>) -> Result<Vec<Option<LogEntryView>>, Error> {` once.
- F2. Neither `crates/meep-storage/tests/log_verify.rs` nor `crates/meep-storage/tests/log_clock.rs` exists.
- F3. `crates/meep-storage/src/log_store.rs` has no `pub fn verify(` and no `change_log_head`; `crates/meep-storage/src/records.rs` has no `impl ChangeLog for Records`.
- F4. `crates/meep-core/src/change_log.rs` has the line `pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {` once and no `StoredBody`.
- F5. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T071 [P] [US4]`, `- [ ] T075 [P] [US4]`, `- [ ] T077 [US4]`.

---

## S0. Record

- **S0.1** Create branch `feat/002-log-verify` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2156-CT.md`.

## S1. Tests first (T071, T075; the shared hashing builder)

- **S1.1** Apply this patch. It adds `crates/meep-storage/tests/log_verify.rs` and `log_clock.rs`, the shared builder in `meep-core/src/change_log.rs`, `Records::verify`, and a stub `log_store::verify` that fails with `StoreFailed`.

````diff
diff --git a/crates/meep-core/src/change_log.rs b/crates/meep-core/src/change_log.rs
index ed18491..b483f0e 100644
--- a/crates/meep-core/src/change_log.rs
+++ b/crates/meep-core/src/change_log.rs
@@ -107,15 +107,59 @@ fn store_failed() -> Error {
     Error::StoreFailed { cause: Cause::None }
 }
 
-/// The RFC 8785 canonical bytes of the entry's body, with `prev_hash` inside it.
-pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {
+/// An entry's hashed members in the form they are stored in (D17-A): the one form both sealing
+/// and verification hash, so the two cannot drift apart (T077). `details` is the JSON object of
+/// each key's stored text; nothing here is checked against the registry, so an entry written by a
+/// newer Meep still hashes (T077, T080: integrity only).
+#[derive(Debug, Clone, Copy)]
+pub struct StoredBody<'a> {
+    pub seq: u64,
+    pub ts: &'a str,
+    pub record_alias: Option<&'a str>,
+    pub actor: &'a str,
+    pub outcome: &'a str,
+    pub kind: &'a str,
+    pub details: &'a Map<String, Value>,
+}
+
+/// The RFC 8785 canonical bytes of a stored body, with `prev_hash` inside it. Only `seq` 0 links
+/// to `ChainHash::GENESIS`; any other pairing is `ChainBroken` at that `seq`.
+pub fn stored_body_bytes(body: &StoredBody<'_>, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {
     let is_genesis_link = prev_hash == ChainHash::GENESIS;
-    if (entry.seq == 0) != is_genesis_link {
+    if (body.seq == 0) != is_genesis_link {
         return Err(Error::ChainBroken {
-            first_seq: entry.seq,
+            first_seq: body.seq,
         });
     }
+    let alias = match body.record_alias {
+        Some(alias) => Value::String(alias.to_string()),
+        None => Value::Null,
+    };
+    let mut map = Map::new();
+    map.insert("seq".to_string(), Value::from(body.seq));
+    map.insert("ts".to_string(), Value::String(body.ts.to_string()));
+    map.insert("record_alias".to_string(), alias);
+    map.insert("actor".to_string(), Value::String(body.actor.to_string()));
+    map.insert(
+        "outcome".to_string(),
+        Value::String(body.outcome.to_string()),
+    );
+    map.insert("kind".to_string(), Value::String(body.kind.to_string()));
+    map.insert("details".to_string(), Value::Object(body.details.clone()));
+    map.insert("prev_hash".to_string(), Value::String(prev_hash.to_hex()));
+    serde_json_canonicalizer::to_vec(&Value::Object(map)).map_err(|_| store_failed())
+}
+
+/// The chain hash of a stored body: SHA-256 of `stored_body_bytes`.
+pub fn stored_body_hash(body: &StoredBody<'_>, prev_hash: ChainHash) -> Result<ChainHash, Error> {
+    Ok(ChainHash(
+        Sha256::digest(stored_body_bytes(body, prev_hash)?).into(),
+    ))
+}
 
+/// The RFC 8785 canonical bytes of the entry's body, with `prev_hash` inside it: the entry in its
+/// stored form, hashed by `stored_body_bytes`.
+pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {
     let mut details = Map::new();
     let mut seen: Vec<DetailKey> = Vec::new();
     for value in &entry.details {
@@ -126,33 +170,19 @@ pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<
         seen.push(key);
         details.insert(key.as_str().to_string(), Value::String(value.to_stored()));
     }
-
     let ts = to_rfc3339(entry.ts).map_err(|_| store_failed())?;
-    let alias = match &entry.record_alias {
-        Some(alias) => Value::String(alias.clone()),
-        None => Value::Null,
-    };
-
-    let mut body = Map::new();
-    body.insert("seq".to_string(), Value::from(entry.seq));
-    body.insert("ts".to_string(), Value::String(ts));
-    body.insert("record_alias".to_string(), alias);
-    body.insert(
-        "actor".to_string(),
-        Value::String(actor_text(&entry.actor).to_string()),
-    );
-    body.insert(
-        "outcome".to_string(),
-        Value::String(outcome_text(&entry.outcome).to_string()),
-    );
-    body.insert(
-        "kind".to_string(),
-        Value::String(entry.kind.as_str().to_string()),
-    );
-    body.insert("details".to_string(), Value::Object(details));
-    body.insert("prev_hash".to_string(), Value::String(prev_hash.to_hex()));
-
-    serde_json_canonicalizer::to_vec(&Value::Object(body)).map_err(|_| store_failed())
+    stored_body_bytes(
+        &StoredBody {
+            seq: entry.seq,
+            ts: &ts,
+            record_alias: entry.record_alias.as_deref(),
+            actor: actor_text(&entry.actor),
+            outcome: outcome_text(&entry.outcome),
+            kind: entry.kind.as_str(),
+            details: &details,
+        },
+        prev_hash,
+    )
 }
 
 /// The foundation's own kinds and the detail keys each may carry (contracts/change-log-entry.md).
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index 0743a29..eb6a707 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -138,6 +138,11 @@ pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error
     Ok(sealed)
 }
 
+/// Not yet: verifying the chain is the rest of T077, in this change's next commit.
+pub fn verify(_conn: &Connection) -> Result<u64, Error> {
+    Err(Error::StoreFailed { cause: Cause::None })
+}
+
 /// The entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md `read`; T077's
 /// read half, D63-A). An entry whose row is not what `append` writes is `None` in its place, so the
 /// caller can leave it out and count it (D51-C, D54-A); only an error from the query itself fails.
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index d756df8..78cc937 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -379,9 +379,9 @@ impl Records {
     }
 
     /// The change log's entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md
-    /// `read`; T077's read half, D63-A). An entry that cannot be read is left out, and a log that
-    /// cannot be queried reads as nothing; each is counted (`left_out`, D51-C, D54-A). `verify`
-    /// and the `ChangeLog` port come with T077.
+    /// `read`; T077, D63-A). An entry that cannot be read is left out, and a log that cannot be
+    /// queried reads as nothing; each is counted (`left_out`, D51-C, D54-A). An entry left out
+    /// here is still checked by `verify`.
     pub fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView> {
         let rows = match self.store() {
             Ok(mut store) => log_store::read(store.conn_mut(), range),
@@ -401,6 +401,13 @@ impl Records {
             .collect()
     }
 
+    /// Recompute the change log's chain from its genesis entry (contracts/ports.md `verify`; T077,
+    /// FR-013): the number of entries checked, or `ChainBroken { first_seq }` at the first
+    /// position where it deviates (D66-A, D67-A). Integrity only (T080).
+    pub fn verify(&self) -> Result<u64, Error> {
+        log_store::verify(self.store()?.conn_mut())
+    }
+
     fn count_left_out(&self) {
         self.left_out.fetch_add(1, Ordering::Relaxed);
     }
diff --git a/crates/meep-storage/tests/log_clock.rs b/crates/meep-storage/tests/log_clock.rs
new file mode 100644
index 0000000..5bf084b
--- /dev/null
+++ b/crates/meep-storage/tests/log_clock.rs
@@ -0,0 +1,67 @@
+//! The change log when the clock goes backwards (spec 002 T075; FR-013, quickstart scenario 28,
+//! spec edge cases): entries stay in `seq` order and the chain still verifies, because `ts` is
+//! informational only and the order is `seq` (data-model.md change_log.ts, change_log.seq).
+//! Synthetic values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_core::clock::parse_rfc3339;
+use meep_core::ports::{Actor, EventKind, Outcome};
+use meep_storage::log_store::{self, NewEntry};
+use rusqlite::Connection;
+
+/// Times that go backwards after the first, then forwards again.
+const TIMES: [&str; 5] = [
+    "2026-11-29T16:00:00Z",
+    "2026-11-29T15:00:00Z",
+    "2026-11-28T09:30:00Z",
+    "2026-11-29T15:00:00Z",
+    "2026-11-30T08:00:00Z",
+];
+
+fn at(ts: &str) -> NewEntry {
+    NewEntry {
+        ts: parse_rfc3339(ts).unwrap(),
+        record_alias: Some("alias-0001".to_string()),
+        actor: Actor::Owner,
+        outcome: Outcome::Ok,
+        kind: EventKind::new("record_updated"),
+        details: vec![],
+    }
+}
+
+fn log_going_backwards() -> Connection {
+    let mut conn = Connection::open_in_memory().unwrap();
+    let tx = conn.transaction().unwrap();
+    log_store::create(&tx).unwrap();
+    tx.commit().unwrap();
+    for ts in TIMES {
+        let tx = conn.transaction().unwrap();
+        log_store::append(&tx, at(ts)).unwrap();
+        tx.commit().unwrap();
+    }
+    conn
+}
+
+// FR-013, quickstart 28: a clock that goes backwards does not break the chain.
+#[test]
+fn a_clock_going_backwards_still_verifies() {
+    let conn = log_going_backwards();
+    assert_eq!(
+        log_store::verify(&conn),
+        Ok(u64::try_from(TIMES.len()).unwrap())
+    );
+}
+
+// data-model.md change_log.seq: entries stay in the order they were appended, whatever their ts.
+#[test]
+fn entries_stay_in_seq_order_with_their_own_times() {
+    let conn = log_going_backwards();
+    let read = log_store::read(&conn, 0..u64::MAX).unwrap();
+    let seqs: Vec<u64> = read.iter().map(|e| e.as_ref().unwrap().seq).collect();
+    assert_eq!(seqs, (0..5).collect::<Vec<u64>>());
+    for (entry, ts) in read.iter().zip(TIMES) {
+        assert_eq!(entry.as_ref().unwrap().ts, parse_rfc3339(ts).unwrap());
+    }
+}
diff --git a/crates/meep-storage/tests/log_verify.rs b/crates/meep-storage/tests/log_verify.rs
new file mode 100644
index 0000000..699b4f6
--- /dev/null
+++ b/crates/meep-storage/tests/log_verify.rs
@@ -0,0 +1,410 @@
+//! Verifying the stored change log (spec 002 T071, T077; FR-013, SC-003, PLAN-17): an untouched
+//! chain verifies and reports how many entries it checked; editing a member of an entry, deleting
+//! an entry (in the middle or at the end), swapping two entries, leaving a gap in `seq` or breaking
+//! the genesis link each fail, naming the first position where the chain deviates (D66-A, D67-A);
+//! and an entry written by a newer Meep still verifies (integrity only, T077, T080). Cites
+//! data-model.md change_log.seq, change_log.prev_hash, change_log.hash. A change made outside Meep
+//! is simulated by dropping the append-only triggers first, as a hand edit of the file could.
+//! Synthetic values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_core::address::Address;
+use meep_core::change_log::{ChainHash, StoredBody, stored_body_hash};
+use meep_core::clock::parse_rfc3339;
+use meep_core::detail::{DetailValue, NoticeId, PartRole};
+use meep_core::errors::Error;
+use meep_core::ports::{Actor, EventKind, Outcome};
+use meep_storage::log_store::{self, NewEntry};
+use rusqlite::Connection;
+use serde_json::{Map, Value};
+
+const TS: &str = "2026-11-29T16:00:00Z";
+const ADDRESS: &str = "Alpha.Meep.Personal.Notes.Sample";
+
+fn entry(kind: &str, alias: Option<&str>, details: Vec<DetailValue>) -> NewEntry {
+    NewEntry {
+        ts: parse_rfc3339(TS).unwrap(),
+        record_alias: alias.map(str::to_string),
+        actor: Actor::Owner,
+        outcome: Outcome::Ok,
+        kind: EventKind::new(kind),
+        details,
+    }
+}
+
+fn address() -> DetailValue {
+    DetailValue::Address(Address::parse(ADDRESS).unwrap())
+}
+
+/// The genesis entry and three record entries.
+fn four_entries() -> Vec<NewEntry> {
+    vec![
+        log_store::genesis(parse_rfc3339(TS).unwrap(), 1),
+        entry("record_created", Some("alias-0001"), vec![address()]),
+        entry("record_updated", Some("alias-0001"), vec![address()]),
+        entry("record_deleted", Some("alias-0001"), vec![]),
+    ]
+}
+
+/// A database with the change log, holding `entries`, each appended in its own transaction.
+fn log_with(conn: &mut Connection, entries: Vec<NewEntry>) {
+    let tx = conn.transaction().unwrap();
+    log_store::create(&tx).unwrap();
+    tx.commit().unwrap();
+    for new in entries {
+        let tx = conn.transaction().unwrap();
+        log_store::append(&tx, new).unwrap();
+        tx.commit().unwrap();
+    }
+}
+
+fn four() -> Connection {
+    let mut conn = Connection::open_in_memory().unwrap();
+    log_with(&mut conn, four_entries());
+    conn
+}
+
+/// What a hand edit outside Meep could do first: drop the append-only triggers.
+fn drop_triggers(conn: &Connection) {
+    conn.execute_batch(
+        "DROP TRIGGER change_log_no_update;
+         DROP TRIGGER change_log_no_delete;
+         DROP TRIGGER change_log_next_seq_only;",
+    )
+    .unwrap();
+}
+
+fn broken(first_seq: u64) -> Result<u64, Error> {
+    Err(Error::ChainBroken { first_seq })
+}
+
+/// The stored hash of entry `seq`.
+fn stored_hash(conn: &Connection, seq: i64) -> String {
+    conn.query_row("SELECT hash FROM change_log WHERE seq = ?1", [seq], |r| {
+        r.get(0)
+    })
+    .unwrap()
+}
+
+/// The hash `append` would give entry `seq` as it is stored now, linked to `prev`.
+fn rehash(conn: &Connection, seq: i64, prev: ChainHash) -> ChainHash {
+    conn.query_row(
+        "SELECT ts, record_alias, actor, outcome, kind, details FROM change_log WHERE seq = ?1",
+        [seq],
+        |r| {
+            let ts: String = r.get(0)?;
+            let alias: Option<String> = r.get(1)?;
+            let actor: String = r.get(2)?;
+            let outcome: String = r.get(3)?;
+            let kind: String = r.get(4)?;
+            let details: String = r.get(5)?;
+            let details: Map<String, Value> = serde_json::from_str(&details).unwrap();
+            Ok(stored_body_hash(
+                &StoredBody {
+                    seq: u64::try_from(seq).unwrap(),
+                    ts: &ts,
+                    record_alias: alias.as_deref(),
+                    actor: &actor,
+                    outcome: &outcome,
+                    kind: &kind,
+                    details: &details,
+                },
+                prev,
+            )
+            .unwrap())
+        },
+    )
+    .unwrap()
+}
+
+// FR-013: an untouched chain verifies and reports the number of entries checked.
+#[test]
+fn an_untouched_chain_verifies_and_reports_its_count() {
+    assert_eq!(log_store::verify(&four()), Ok(4));
+}
+
+// PLAN-17: a log with no entries verifies with a count of none.
+#[test]
+fn an_empty_log_verifies_with_no_entries() {
+    let mut conn = Connection::open_in_memory().unwrap();
+    log_with(&mut conn, vec![]);
+    assert_eq!(log_store::verify(&conn), Ok(0));
+}
+
+// T077: append and verify hash the same bytes, for every kind of detail value.
+#[test]
+fn every_detail_value_append_writes_verifies() {
+    let mut conn = Connection::open_in_memory().unwrap();
+    let details = vec![
+        vec![DetailValue::FormatVersion(1)],
+        vec![address()],
+        vec![DetailValue::ChangedParts(vec![
+            (PartRole::Family, 2),
+            (PartRole::Particle, 1),
+        ])],
+        vec![
+            DetailValue::AsOf(parse_rfc3339(TS).unwrap()),
+            DetailValue::RecordCount(3),
+        ],
+        vec![DetailValue::Date(parse_rfc3339(TS).unwrap().date())],
+        vec![DetailValue::NoticeId(NoticeId::ALL[0])],
+    ];
+    let count = u64::try_from(details.len()).unwrap();
+    log_with(
+        &mut conn,
+        details
+            .into_iter()
+            .map(|d| entry("an_event", Some("alias-0001"), d))
+            .collect(),
+    );
+    assert_eq!(log_store::verify(&conn), Ok(count));
+}
+
+// SC-003, D67-A: editing any member of one entry's body breaks the chain at that entry.
+#[test]
+fn editing_any_member_of_an_entry_breaks_the_chain_there() {
+    let edits = [
+        "UPDATE change_log SET ts = '2026-11-29T16:00:01Z' WHERE seq = 2",
+        "UPDATE change_log SET record_alias = 'alias-0002' WHERE seq = 2",
+        "UPDATE change_log SET record_alias = NULL WHERE seq = 2",
+        "UPDATE change_log SET actor = 'system' WHERE seq = 2",
+        "UPDATE change_log SET outcome = 'refused' WHERE seq = 2",
+        "UPDATE change_log SET kind = 'record_created' WHERE seq = 2",
+        "UPDATE change_log SET details = '{}' WHERE seq = 2",
+        "UPDATE change_log SET prev_hash = hash WHERE seq = 2",
+        "UPDATE change_log SET hash = prev_hash WHERE seq = 2",
+    ];
+    for edit in edits {
+        let conn = four();
+        drop_triggers(&conn);
+        conn.execute(edit, []).unwrap();
+        assert_eq!(log_store::verify(&conn), broken(2), "{edit}");
+    }
+}
+
+// PL-64: a member that cannot be read as stored breaks the chain at its entry, never a panic.
+#[test]
+fn a_member_that_does_not_read_breaks_the_chain_there() {
+    let edits = [
+        "UPDATE change_log SET ts = CAST(x'80' AS TEXT) WHERE seq = 1",
+        "UPDATE change_log SET record_alias = CAST(x'80' AS TEXT) WHERE seq = 1",
+        "UPDATE change_log SET kind = CAST(x'80' AS TEXT) WHERE seq = 1",
+        "UPDATE change_log SET details = 'not json' WHERE seq = 1",
+        "UPDATE change_log SET details = '[]' WHERE seq = 1",
+        "UPDATE change_log SET details = CAST(x'80' AS TEXT) WHERE seq = 1",
+        "UPDATE change_log SET prev_hash = upper(prev_hash) WHERE seq = 1",
+        "UPDATE change_log SET hash = replace(hash, substr(hash, 1, 1), 'z') WHERE seq = 1",
+    ];
+    for edit in edits {
+        let conn = four();
+        drop_triggers(&conn);
+        conn.execute(edit, []).unwrap();
+        assert_eq!(log_store::verify(&conn), broken(1), "{edit}");
+    }
+}
+
+// SC-003, D67-A: a deleted entry in the middle is named by its own seq.
+#[test]
+fn a_deleted_middle_entry_is_named_by_its_own_seq() {
+    let conn = four();
+    drop_triggers(&conn);
+    conn.execute("DELETE FROM change_log WHERE seq = 1", [])
+        .unwrap();
+    assert_eq!(log_store::verify(&conn), broken(1));
+}
+
+// SC-003, D66-A: a deleted last entry leaves a shorter valid chain; the head still catches it.
+#[test]
+fn a_deleted_last_entry_is_caught_by_the_head() {
+    let conn = four();
+    drop_triggers(&conn);
+    conn.execute("DELETE FROM change_log WHERE seq = 3", [])
+        .unwrap();
+    assert_eq!(log_store::verify(&conn), broken(3));
+}
+
+// D66-A: a last entry rewritten with a consistent hash is caught by the head's hash.
+#[test]
+fn a_rewritten_last_entry_is_caught_by_the_heads_hash() {
+    let conn = four();
+    drop_triggers(&conn);
+    conn.execute(
+        "UPDATE change_log SET kind = 'record_created' WHERE seq = 3",
+        [],
+    )
+    .unwrap();
+    let prev = ChainHash::from_hex(&stored_hash(&conn, 2)).unwrap();
+    let hash = rehash(&conn, 3, prev);
+    conn.execute(
+        "UPDATE change_log SET hash = ?1 WHERE seq = 3",
+        [hash.to_hex()],
+    )
+    .unwrap();
+    assert_eq!(log_store::verify(&conn), broken(3));
+}
+
+// D66-A: an entry added after the head outside Meep is named by its seq.
+#[test]
+fn an_entry_added_after_the_head_is_named() {
+    let conn = four();
+    drop_triggers(&conn);
+    let prev = stored_hash(&conn, 3);
+    conn.execute(
+        "INSERT INTO change_log SELECT 4, ts, record_alias, actor, outcome, kind, details, ?1, hash
+         FROM change_log WHERE seq = 3",
+        [&prev],
+    )
+    .unwrap();
+    let hash = rehash(&conn, 4, ChainHash::from_hex(&prev).unwrap());
+    conn.execute(
+        "UPDATE change_log SET hash = ?1 WHERE seq = 4",
+        [hash.to_hex()],
+    )
+    .unwrap();
+    assert_eq!(log_store::verify(&conn), broken(4));
+}
+
+// D66-A: a missing head on a log with entries is named at the end of the chain.
+#[test]
+fn a_missing_head_is_named_at_the_end_of_the_chain() {
+    let conn = four();
+    conn.execute("DELETE FROM change_log_head", []).unwrap();
+    assert_eq!(log_store::verify(&conn), broken(4));
+}
+
+// SC-003, D67-A: two swapped entries are named by the first of them.
+#[test]
+fn two_swapped_entries_are_named_by_the_first() {
+    let conn = four();
+    drop_triggers(&conn);
+    conn.execute_batch(
+        "UPDATE change_log SET seq = 100 WHERE seq = 1;
+         UPDATE change_log SET seq = 1 WHERE seq = 2;
+         UPDATE change_log SET seq = 2 WHERE seq = 100;",
+    )
+    .unwrap();
+    assert_eq!(log_store::verify(&conn), broken(1));
+}
+
+// SC-003, D67-A: a gap in seq is named by the first missing seq.
+#[test]
+fn a_gap_in_seq_is_named_by_the_first_missing_seq() {
+    let conn = four();
+    drop_triggers(&conn);
+    conn.execute("UPDATE change_log SET seq = 5 WHERE seq = 3", [])
+        .unwrap();
+    assert_eq!(log_store::verify(&conn), broken(3));
+}
+
+// PLAN-17: the genesis entry must link to the zero hash.
+#[test]
+fn a_genesis_entry_that_does_not_link_to_zero_breaks_at_zero() {
+    let conn = four();
+    drop_triggers(&conn);
+    conn.execute("UPDATE change_log SET prev_hash = hash WHERE seq = 0", [])
+        .unwrap();
+    assert_eq!(log_store::verify(&conn), broken(0));
+}
+
+// T077, T080, LOG-02 item B: an entry with a detail key or notice this version does not know
+// still verifies when its hash is right; reading it leaves it out, verifying does not.
+#[test]
+fn an_entry_from_a_newer_meep_still_verifies() {
+    let conn = four();
+    drop_triggers(&conn);
+    let prev = stored_hash(&conn, 3);
+    conn.execute(
+        "INSERT INTO change_log SELECT 4, ts, record_alias, actor, outcome, 'a_future_kind',
+         '{\"a_future_key\":\"a-future-value\",\"notice_id\":\"a-future-notice\"}', ?1, hash
+         FROM change_log WHERE seq = 3",
+        [&prev],
+    )
+    .unwrap();
+    let hash = rehash(&conn, 4, ChainHash::from_hex(&prev).unwrap());
+    conn.execute(
+        "UPDATE change_log SET hash = ?1 WHERE seq = 4",
+        [hash.to_hex()],
+    )
+    .unwrap();
+    conn.execute(
+        "UPDATE change_log_head SET seq = 4, hash = ?1",
+        [hash.to_hex()],
+    )
+    .unwrap();
+    assert_eq!(log_store::verify(&conn), Ok(5));
+    assert_eq!(log_store::read(&conn, 4..5).unwrap(), vec![None]);
+}
+
+// FR-015, PL-63: an append that is rolled back moves neither the log nor its head.
+#[test]
+fn a_rolled_back_append_moves_neither_the_log_nor_its_head() {
+    let mut conn = four();
+    {
+        let tx = conn.transaction().unwrap();
+        log_store::append(
+            &tx,
+            entry("record_created", Some("alias-0002"), vec![address()]),
+        )
+        .unwrap();
+        // Dropped without commit: rolled back.
+    }
+    assert_eq!(log_store::verify(&conn), Ok(4));
+}
+
+// PL-63: the head is stored, so a chain still verifies after the database is closed and reopened.
+#[test]
+fn a_chain_verifies_after_a_close_and_a_reopen() {
+    let dir = tempfile::tempdir().unwrap();
+    let path = dir.path().join("log.db");
+    {
+        let mut conn = Connection::open(&path).unwrap();
+        log_with(&mut conn, four_entries());
+    }
+    let mut conn = Connection::open(&path).unwrap();
+    assert_eq!(log_store::verify(&conn), Ok(4));
+    let tx = conn.transaction().unwrap();
+    log_store::append(
+        &tx,
+        entry("record_created", Some("alias-0002"), vec![address()]),
+    )
+    .unwrap();
+    tx.commit().unwrap();
+    assert_eq!(log_store::verify(&conn), Ok(5));
+}
+
+// Only an error from the query itself is a store failure.
+#[test]
+fn a_log_that_cannot_be_queried_is_a_store_failure() {
+    let conn = Connection::open_in_memory().unwrap();
+    assert!(matches!(
+        log_store::verify(&conn),
+        Err(Error::StoreFailed { .. })
+    ));
+}
+
+// FR-013: the record store's own log verifies through the started, encrypted store.
+#[cfg(feature = "in-memory-key-store")]
+#[test]
+fn a_started_stores_log_verifies() {
+    use meep_core::ports::{Provenance, RecordStore};
+    use meep_storage::startup::Recovery;
+    use std::sync::Arc;
+    use support::startup_kit::{Keys, open_store, start};
+
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
+    let records = open.into_records(Arc::new(support::clock())).unwrap();
+    records
+        .register_address(Address::parse(ADDRESS).unwrap())
+        .unwrap();
+    let saved = records
+        .save(ADDRESS, b"sentinel".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    records.delete(saved.id, vec![]).unwrap();
+    assert_eq!(records.verify(), Ok(3));
+}
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Log: verification tests first (002:T071, T075; D66-A, D67-A, D68-A)`. No trailers.
- **S1.3** First side. Use `cargo test --no-fail-fast` so every target runs. Report each result line.
  - `-p meep-storage --test log_verify --test log_clock --test log_store`: `log_clock` 1 passed, 1 failed (`a_clock_going_backwards_still_verifies`); `log_store` 12 passed; `log_verify` 1 passed, 16 failed (every test but `a_log_that_cannot_be_queried_is_a_store_failure`).
  - `-p meep-storage --features in-memory-key-store --test log_verify`: 1 passed, 17 failed (the 16 above and `a_started_stores_log_verifies`).
  - `-p meep-core`: 127 passed, 0 failed (the shared builder changes nothing that is there).

## S2. The anchor and verify (T077; FR-013, SC-003, D66-A, D67-A)

- **S2.1** Apply this patch. It adds `change_log_head` and its upsert in `append`, the real `log_store::verify`, `impl ChangeLog for Records`, the `change_log_head` table in data-model.md, and a closing paragraph in the Verification section of `specs/002-foundation/contracts/change-log-entry.md`.

````diff
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index eb6a707..7ca481b 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -4,10 +4,12 @@
 //! update or delete of a row and any insert that is not the next `seq`. An append runs inside the
 //! caller's transaction and reads the previous hash in that same transaction, so the entry lands
 //! with the change it records or not at all. `read` gives entries back by `seq` (T077's read half,
-//! D63-A); `verify()` comes with T077.
+//! D63-A). Every append also moves the one-row `change_log_head` to the new last entry in the same
+//! transaction, so `verify` can tell a chain cut short from a whole one (D66-A); `verify`
+//! recomputes the chain from its genesis entry and checks it against that head (T077, D67-A).
 
 use crate::sql;
-use meep_core::change_log::{ChainHash, ChainedEntry};
+use meep_core::change_log::{ChainHash, ChainedEntry, StoredBody, stored_body_hash};
 use meep_core::clock::{parse_rfc3339, to_rfc3339};
 use meep_core::detail::{DetailKey, DetailValue};
 use meep_core::errors::{Cause, Error};
@@ -45,13 +47,27 @@ CREATE TRIGGER change_log_next_seq_only BEFORE INSERT ON change_log
 WHEN NEW.seq IS NOT (SELECT coalesce(max(seq) + 1, 0) FROM change_log)
 BEGIN
     SELECT RAISE(ABORT, 'change_log is append-only');
-END;";
+END;
+CREATE TABLE change_log_head (
+    id INTEGER PRIMARY KEY CHECK (id = 1),
+    seq INTEGER NOT NULL CHECK (seq >= 0),
+    hash TEXT NOT NULL CHECK (length(hash) = 64)
+) STRICT;";
 
 const SELECT_LAST: &str = "SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1";
 
 const SELECT_RANGE: &str = "SELECT seq, ts, record_alias, actor, outcome, kind, details
     FROM change_log WHERE seq >= ?1 AND seq < ?2 ORDER BY seq";
 
+const SELECT_CHAIN: &str =
+    "SELECT seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash
+    FROM change_log ORDER BY seq";
+
+const SELECT_HEAD: &str = "SELECT seq, hash FROM change_log_head WHERE id = 1";
+
+const SET_HEAD: &str = "INSERT INTO change_log_head (id, seq, hash) VALUES (1, ?1, ?2)
+    ON CONFLICT (id) DO UPDATE SET seq = excluded.seq, hash = excluded.hash";
+
 const INSERT_ENTRY: &str = "INSERT INTO change_log
     (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
@@ -80,13 +96,14 @@ pub fn genesis(ts: OffsetDateTime, format_version: u32) -> NewEntry {
     }
 }
 
-/// Create the `change_log` table and its triggers inside `tx`.
+/// Create the `change_log` table, its triggers and its one-row head inside `tx`.
 pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
     sql::execute_batch(tx, CREATE_CHANGE_LOG).map_err(|e| store_failed(&e))
 }
 
 /// Append `new` as the next entry inside `tx`: the previous entry's `seq` and hash are read in
-/// `tx`, the entry is sealed, and its row is inserted. Nothing is kept unless the caller commits.
+/// `tx`, the entry is sealed, its row is inserted and the head moves to it (D66-A). Nothing is kept
+/// unless the caller commits.
 pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error> {
     let last: Option<(i64, String)> =
         sql::query_row(tx, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
@@ -119,11 +136,12 @@ pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error
     let entry = sealed.entry();
     let ts = to_rfc3339(entry.ts).map_err(|_| unreadable.clone())?;
     let details = details_text(&entry.details).ok_or_else(|| unreadable.clone())?;
+    let stored_seq = i64::try_from(entry.seq).map_err(|_| unreadable)?;
     sql::execute(
         tx,
         INSERT_ENTRY,
         params![
-            i64::try_from(entry.seq).map_err(|_| unreadable)?,
+            stored_seq,
             ts,
             entry.record_alias,
             actor_text(entry.actor),
@@ -135,12 +153,113 @@ pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error
         ],
     )
     .map_err(|e| store_failed(&e))?;
+    sql::execute(tx, SET_HEAD, params![stored_seq, sealed.hash().to_hex()])
+        .map_err(|e| store_failed(&e))?;
     Ok(sealed)
 }
 
-/// Not yet: verifying the chain is the rest of T077, in this change's next commit.
-pub fn verify(_conn: &Connection) -> Result<u64, Error> {
-    Err(Error::StoreFailed { cause: Cause::None })
+/// Recompute the chain from its genesis entry (contracts/ports.md `verify`; T077, FR-013, PLAN-17):
+/// the number of entries checked, or `ChainBroken { first_seq }` naming the first position where
+/// the chain deviates (D67-A). Each entry must be the next `seq`, hold readable members, link to
+/// the hash before it and hash to its own stored `hash`; the last must be the one `change_log_head`
+/// names, so a chain cut short is caught too (D66-A, SC-003). Integrity only: the kind, detail keys
+/// and values are hashed as stored and never checked against this version's registry, so an entry
+/// written by a newer Meep still verifies (T077, T080, LOG-02 item B). Only an error from a query
+/// itself is `StoreFailed`.
+pub fn verify(conn: &Connection) -> Result<u64, Error> {
+    let rows =
+        sql::query_rows(conn, SELECT_CHAIN, [], ChainRow::read).map_err(|e| store_failed(&e))?;
+    let mut next: u64 = 0;
+    let mut prev = ChainHash::GENESIS;
+    for row in rows {
+        prev = row
+            .check(next, prev)
+            .ok_or(Error::ChainBroken { first_seq: next })?;
+        next += 1;
+    }
+    let head = sql::query_row(conn, SELECT_HEAD, [], |r| {
+        Ok((
+            r.get_ref(0)?
+                .as_i64()
+                .ok()
+                .and_then(|s| u64::try_from(s).ok()),
+            r.get_ref(1)?.as_str().ok().and_then(ChainHash::from_hex),
+        ))
+    })
+    .optional()
+    .map_err(|e| store_failed(&e))?;
+    match head {
+        None if next == 0 => Ok(0),
+        Some((Some(seq), Some(hash))) if seq.checked_add(1) == Some(next) => {
+            if hash == prev {
+                Ok(next)
+            } else {
+                Err(Error::ChainBroken { first_seq: seq })
+            }
+        }
+        Some((Some(seq), _)) if seq < next => Err(Error::ChainBroken { first_seq: seq + 1 }),
+        _ => Err(Error::ChainBroken { first_seq: next }),
+    }
+}
+
+/// One `change_log` row as stored, for `verify`. A member that is not text (or, for `seq`, not an
+/// integer) reads as `None`; `record_alias` is `Some(None)` when it is SQL NULL.
+struct ChainRow {
+    seq: Option<i64>,
+    ts: Option<String>,
+    record_alias: Option<Option<String>>,
+    actor: Option<String>,
+    outcome: Option<String>,
+    kind: Option<String>,
+    details: Option<String>,
+    prev_hash: Option<String>,
+    hash: Option<String>,
+}
+
+impl ChainRow {
+    fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChainRow> {
+        let text = |i| -> rusqlite::Result<Option<String>> {
+            Ok(r.get_ref(i)?.as_str().ok().map(str::to_owned))
+        };
+        let record_alias = match r.get_ref(2)? {
+            ValueRef::Null => Some(None),
+            value => value.as_str().ok().map(|alias| Some(alias.to_owned())),
+        };
+        Ok(ChainRow {
+            seq: r.get_ref(0)?.as_i64().ok(),
+            ts: text(1)?,
+            record_alias,
+            actor: text(3)?,
+            outcome: text(4)?,
+            kind: text(5)?,
+            details: text(6)?,
+            prev_hash: text(7)?,
+            hash: text(8)?,
+        })
+    }
+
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
 
 /// The entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md `read`; T077's
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 78cc937..c104a14 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -38,8 +38,8 @@ use meep_core::envelope::AUTHORITY;
 use meep_core::errors::{Cause, Error};
 use meep_core::ids::{AccountId, RecordId};
 use meep_core::ports::{
-    Actor, ApplyError, Change, Envelope, Event, EventKind, KeyCustody, LogEntryView, Outcome,
-    Provenance, Record, RecordStore,
+    Actor, ApplyError, Change, ChangeLog, Envelope, Event, EventKind, KeyCustody, LogEntryView,
+    Outcome, Provenance, Record, RecordStore,
 };
 use rusqlite::{Connection, OptionalExtension, Transaction, params};
 use std::fmt;
@@ -739,6 +739,26 @@ impl Records {
     }
 }
 
+/// The change-log port over the same store (contracts/ports.md `ChangeLog`; T077): each call is
+/// the record store's own method of that name.
+impl ChangeLog for Records {
+    fn register_address(&self, address: Address) -> Result<(), Error> {
+        Records::register_address(self, address)
+    }
+
+    fn register_kind(&self, kind: EventKind, allowed_details: &[DetailKey]) -> Result<(), Error> {
+        Records::register_kind(self, kind, allowed_details)
+    }
+
+    fn verify(&self) -> Result<u64, Error> {
+        Records::verify(self)
+    }
+
+    fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView> {
+        Records::read_log(self, range)
+    }
+}
+
 impl RecordStore for Records {
     fn save(
         &self,
diff --git a/specs/002-foundation/contracts/change-log-entry.md b/specs/002-foundation/contracts/change-log-entry.md
index 31a3abb..4071478 100644
--- a/specs/002-foundation/contracts/change-log-entry.md
+++ b/specs/002-foundation/contracts/change-log-entry.md
@@ -52,6 +52,8 @@ Features add their own kinds through `register_kind` and append entries by passi
 
 `verify()` reads entries in `seq` order and recomputes each hash from the canonical body and the previous hash. It returns the count checked, or `ChainBroken{first_seq}` naming the first entry whose stored hash or `prev_hash` does not match, or whose `seq` leaves a gap. The owner-facing message for a break is in contracts/owner-messages.md (FR-033).
 
+The chain must also end where the one-row `change_log_head` says (D66-A): every append moves it in the same transaction. A head one past the last entry whose hash differs names the head's `seq`; a head behind the last entry names the entry after it; a missing or unreadable head, or one beyond the end, names the position after the last entry. An empty log with no head verifies as 0. Kinds, detail keys and values are hashed as stored and never decoded, so an entry from a newer Meep verifies (T077, T080).
+
 ## Append-only enforcement
 
 - Triggers inside the database refuse any update or delete of a `change_log` row.
diff --git a/specs/002-foundation/data-model.md b/specs/002-foundation/data-model.md
index df41bd1..466376f 100644
--- a/specs/002-foundation/data-model.md
+++ b/specs/002-foundation/data-model.md
@@ -79,6 +79,17 @@ The account ID is carried by every record through the header, not repeated as un
 
 Triggers inside the store refuse any update or delete of a row (FR-013, FR-014).
 
+### `change_log_head` (one row)
+
+Where the chain ends, so verification can tell a chain cut short from a whole one (D66-A, SC-003). Every append moves it in the same transaction as the new entry. A chain whose last entry is not the one named here does not verify (T077).
+
+| Field | Meaning | Rule |
+|---|---|---|
+| `seq` | The last entry's number | Equals the highest `change_log.seq` |
+| `hash` | The last entry's hash | Equals that entry's `change_log.hash` |
+
+**Layout (D66-A):** `STRICT`, exactly one row (`id INTEGER PRIMARY KEY CHECK (id = 1)`), `seq INTEGER NOT NULL CHECK (seq >= 0)`, `hash TEXT NOT NULL CHECK (length(hash) = 64)`. It sits in the same database file as the log: it catches a lost or cut tail from a software fault, a partial copy or a hand edit, and is not meant to stop someone who edits both (FR-013, FR-033).
+
 ### `unverified_log_archive`
 
 Holds the old change log carried inside a rescue backup. It is read-only (triggers refuse updates and deletes), never part of the live chain, and any place that shows it says it is unverified (FR-031, FOUND-03). Absent unless a rescue restore happened.
````

- **S2.2** Commit S2.1 as one commit with the subject `Log: verify the chain against its head (002:T077; D66-A, D67-A)`. No trailers.
- **S2.3** Second side: the commands of S1.3 now pass with no failures (`log_clock` 2, `log_store` 12, `log_verify` 17; with the in-memory key store, `log_verify` 18; `meep-core` 127).

## S3. Tasks (T071, T075 and T077 ticked and noted)

- **S3.1** Apply this patch.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 8eabd00..2249314 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -174,14 +174,17 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 
 **Independent Test**: append entries, verify, then alter, remove or reorder one and confirm verification fails and names the first broken entry (quickstart scenarios 10, 11, 20).
 
-- [ ] T071 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_verify.rs`: verification passes and reports the count; editing a body, deleting an entry, reordering entries or leaving a gap in `seq` each fail naming the first broken `seq`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, SC-003)
+- [x] T071 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_verify.rs`: verification passes and reports the count; editing a body, deleting an entry, reordering entries or leaving a gap in `seq` each fail naming the first broken `seq`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, SC-003)
+  - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_verify.rs` (directive `Meep-Directive-ORC_2026-12-05_2156-CT`), on bare SQLite connections with the append-only triggers dropped first, as a hand edit could: an untouched chain gives its count; an edit to any member, a member that does not read, a deleted middle or last entry, two swapped entries, a gap in `seq` and a broken genesis link each give `ChainBroken` at the first position where the chain deviates (D66-A, D67-A); an entry with an unknown kind, detail key or notice still verifies (T080). One test verifies a started, encrypted store.
 - [ ] T072 [P] [US4] Write property tests in `tests/acceptance/tests/chain_property.rs` (`proptest`): any generated sequence verifies, and any single mutation is caught at the first affected entry (FR-013, PLAN-27)
 - [ ] T073 [P] [US4] Write failing tests in `crates/meep-core/tests/log_registry.rs`: a feature registers a kind with its allowed detail keys; an unknown kind or an unregistered detail key is refused; values that look like content or key material are refused with `DetailRefused`; a later change or deletion of an entry is refused (FR-014, FOUND-01, R8)
 - [ ] T074 [P] [US4] Write failing concurrency tests in `crates/meep-storage/tests/log_order.rs`: simultaneous appends from two threads give one consistent `seq` order and a valid chain (FR-013, spec edge cases)
-- [ ] T075 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_clock.rs`: when the clock goes backwards between entries the chain still verifies and entries stay ordered by `seq`, with `ts` informational only; cite data-model.md change_log.ts, change_log.seq (FR-013, spec edge cases)
+- [x] T075 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_clock.rs`: when the clock goes backwards between entries the chain still verifies and entries stay ordered by `seq`, with `ts` informational only; cite data-model.md change_log.ts, change_log.seq (FR-013, spec edge cases)
+  - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_clock.rs` (directive `Meep-Directive-ORC_2026-12-05_2156-CT`): with times that go backwards and forwards again, the chain verifies and the entries read back in `seq` order with their own times.
 - [ ] T076 [US4] Write failing crash-and-restart tests in `crates/meep-storage/tests/crash/unexpected_stop.rs`: a process killed while the store is open leaves no marker to clear, and the next start checks that the store is intact and the chain verifies before opening normally; if either fails the damaged path in User Story 5 applies (FR-034, SC-013, FOUND-04) **[needs log verification]**
-- [ ] T077 [US4] Implement `ChangeLog::verify` and `read` in `crates/meep-storage/src/log_store.rs`, returning the count or `ChainBroken{first_seq}`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, PLAN-17) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
+- [x] T077 [US4] Implement `ChangeLog::verify` and `read` in `crates/meep-storage/src/log_store.rs`, returning the count or `ChainBroken{first_seq}`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, PLAN-17) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
   - **Note 2026-12-05 (orchestrator, reversible):** the read half is done, ahead of the rest of User Story 4 (D63-A, directive `Meep-Directive-ORC_2026-12-05_2028-CT`): `log_store::read(conn, range)` gives the entries whose `seq` lies in the range, in `seq` order, with `None` in place of a row that is not what `append` writes; `Records::read_log` leaves those out and counts them in `left_out` (D51-C, D54-A). An entry with a detail key or NoticeId this version does not know (newer data, LOG-02 item B) is one of them. `verify` and the `ChangeLog` port on `Records` remain.
+  - **Note 2026-12-05 (orchestrator, reversible):** `verify` is done (directive `Meep-Directive-ORC_2026-12-05_2156-CT`; D66-A, D67-A): `log_store::verify` recomputes the chain from its genesis entry over the members as stored, through the same builder `append` seals with (`change_log::stored_body_bytes`), so the two cannot drift; it checks `seq`, the link, each hash, and that the chain ends at the one-row `change_log_head` that every append moves in the same transaction, so a chain cut short is caught. It names the first position where the chain deviates. Integrity only: kinds, detail keys and notices are never checked against the registry (T080). `Records` implements the `ChangeLog` port with `verify` and `read_log`.
 - [ ] T078 [US4] Implement the kind registry and detail validation in `crates/meep-core/src/change_log.rs` with the v1.0 foundation kinds from contracts/change-log-entry.md; cite data-model.md change_log.kind, change_log.details (FR-014, FOUND-01) **[UNBLOCKS 001]**; the same validation is applied to events passed through the record operations (FOUND-08)
   - **Note 2026-12-04 (orchestrator, reversible):** the registry the record store needs is `meep_core::change_log::Registry` (D47-A, directive `Meep-Directive-ORC_2026-12-04_1923-CT`): the foundation kinds, `register_kind`, `register_address` and the detail checks, shared by the fakes and the real store. Registration is per process and not stored. The rest of T078 stays here.
 - [ ] T079 [US4] Implement the start-up sequence in `crates/meep-storage/src/startup.rs`: take the lock, open, run the integrity check and chain verification, then open normally or hand over to damaged-store handling (FR-034, FR-024, FOUND-04, FOUND-03)
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: log verification tasks (002:T071, T075, T077)`. No trailers.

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/change_log.rs crates/meep-storage/src/log_store.rs crates/meep-storage/src/records.rs crates/meep-storage/tests/log_clock.rs crates/meep-storage/tests/log_verify.rs docs/directives/Meep-Directive-ORC_2026-12-05_2156-CT.md specs/002-foundation/contracts/change-log-entry.md specs/002-foundation/data-model.md specs/002-foundation/tasks.md " ]
if [ -n "$(git diff --name-only origin/main...HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if grep -qF 'where the one-row `change_log_head` says' specs/002-foundation/contracts/change-log-entry.md; then :; else echo 'contract paragraph missing'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 315 --workspace
run 162 -p meep-storage --features plaintext-test-store
run 179 -p meep-storage --features in-memory-key-store
run 150 -p meep-storage --features failpoints
if [ -f tests/acceptance/features/envelope.feature ]; then scenarios 19; else scenarios 13; fi
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=315`, `passed=162`, `passed=179` and `passed=150`, each with `failed=0`. On the 5a base they are 295, 143, 159 and 131. The acceptance run is 13 scenarios, or 19 if wave 4f (T063, directive `Meep-Directive-ORC_2026-12-05_2116-CT`) merged first; this wave adds none. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the owner decisions this directive cites, and the tasks ticked. It also carries this line, as written: "Stores made before this change have no `change_log_head`; no migration, as D53-A says for development stores, and no store exists outside tests."
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
