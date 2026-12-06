# Meep-Directive-ORC_2026-12-05_2357-CT

| Field | Value |
|---|---|
| Targets | PR #104, its head branch `feat/002-log-verify`. Addendum to `Meep-Directive-ORC_2026-12-05_2156-CT`. Fix round 1 of 2 (two-round cap). |
| Expected head | `697e3a6` (a GitHub update-branch merge over `78a1231`). Stop if the PR head differs. |
| Supersedes | Nothing in 2156-CT is replaced. `append` and `destroy_record_key` gain a check before they write; the end-of-chain rule moves into one function that `append`, `destroy_record_key` and `verify` share; `apply` reports this refusal with no position; two contract sentences and three tests are added. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 2156-CT, found by the Codex review on PR #104 (P1, `crates/meep-storage/src/log_store.rs`). It applies Confirmed D66-A and D67-A to the write path; it changes no decision.

**The defect.** `append` took its `seq` and `prev_hash` from the last row of `change_log` and then overwrote `change_log_head` unconditionally. If the last entry was deleted outside Meep and the head left as it was, the next append inserted a replacement entry at the cut position and moved the head onto it, so `verify` passed again and the lost history could no longer be detected (four-entry fixture: delete `seq` 3, append, and `verify` returned `Ok(4)`).

**The fix.**
- **One end-of-chain rule.** `head_break(head, next, last)` judges whether the head names the last entry, with the same naming `verify` already used (D67-A). A head on the last entry with another hash names that entry. A head behind it names the entry after the head. A missing or unreadable head, or one beyond the end, names the position after the last entry. No entries and no head is fine. `verify` and `append` both call it, so they cannot judge the end of the chain differently.
- **append refuses.** `log_store::chain_end(tx)` reads the last entry and the head inside the caller's transaction and returns the next `seq` and the last hash, or `ChainBroken` through `head_break`. `append` calls it before inserting anything. When `head_break` names a position, it fails with `ChainBroken { first_seq }` and writes nothing; the caller's transaction then drops.
  - For the defect's example that is `first_seq` 3, which `verify` also names.
  - A log with entries but no head is refused too. Stores made before 2156-CT fail on their first write, consistent with the D53-A line in the PR body.
- **Record operations.** `save`, `update`, `delete` and `apply` reach the log through `append_entries`, which passes the error on unchanged. Each is refused and nothing lands.
- **Destroying a record key.** `KeyCustody::destroy_record_key` (PLAN-04, contracts/ports.md) writes in its own transaction and logs nothing, so it calls `log_store::chain_end` itself before `shred::destroy_key`. The ports rule says a broken store refuses every write operation, and this makes that true for it too. The wrapped key stays.
  - In `apply` the refusal concerns the whole store, not a change, so it carries no position, like `StoreFailed` (contracts/ports.md, D61-A).
  - Refusing a write here is a data-integrity block, which principle 26 allows.
- **Contracts.**
  - `contracts/change-log-entry.md` adds one sentence to the D66-A paragraph: an append whose head does not name the last entry is refused and writes nothing.
  - `contracts/ports.md` adds the refusal to the record-store rules, citing principle 26, FR-028, FR-029 and FOUND-03.
  - Owner-facing text was checked against D66-A, D67-A, D53-A, D61-A, FR-015 and principle 26 (lesson L6).
- **Tests.**
  - `log_verify.rs` gains the defect's exact example (cut the last entry, append: refused, still 3 entries, `verify` names 3), and a refusal for each way the head can disagree (missing, behind, wrong hash, beyond), each leaving 4 entries and named as `verify` names it.
  - `record_ops.rs` (unencrypted test store) cuts the last entry and shows `save`, `update`, `delete`, `apply` and `destroy_record_key` all refused with `ChainBroken { first_seq: 2 }`, the wrapped key row still present, the log and the list unchanged, the record still readable, and `verify` naming the cut.

## Standing rules

The 2156-CT standing rules apply unchanged (PL-57 included; `Cargo.lock` and every `Cargo.toml` unchanged). Don't dismiss, close or comment on any code-scanning alert, and don't resolve or answer the review thread; the orchestrator answers it. Change no other file.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2357-CT.md`.

## S1. The fix and its tests

- **S1.1** Save the patch below, exactly, to a file outside the repository, then from the repository root run `git apply --check` on it and, if that passes, `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index 7ca481b..3095fa0 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -102,25 +102,12 @@ pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
 }
 
 /// Append `new` as the next entry inside `tx`: the previous entry's `seq` and hash are read in
-/// `tx`, the entry is sealed, its row is inserted and the head moves to it (D66-A). Nothing is kept
-/// unless the caller commits.
+/// `tx`, the entry is sealed, its row is inserted and the head moves to it (D66-A). When the head
+/// does not name the last entry, nothing is written and the append fails with `ChainBroken` where
+/// `verify` would (D67-A). Nothing is kept unless the caller commits.
 pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error> {
-    let last: Option<(i64, String)> =
-        sql::query_row(tx, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
-            .optional()
-            .map_err(|e| store_failed(&e))?;
+    let (seq, prev_hash) = chain_end(tx)?;
     let unreadable = Error::StoreFailed { cause: Cause::None };
-    let (seq, prev_hash) = match last {
-        None => (0, ChainHash::GENESIS),
-        Some((last_seq, last_hash)) => {
-            let next = u64::try_from(last_seq)
-                .ok()
-                .and_then(|s| s.checked_add(1))
-                .ok_or_else(|| unreadable.clone())?;
-            let prev = ChainHash::from_hex(&last_hash).ok_or_else(|| unreadable.clone())?;
-            (next, prev)
-        }
-    };
     let sealed = ChainedEntry::seal(
         LogEntryView {
             seq,
@@ -158,6 +145,34 @@ pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error
     Ok(sealed)
 }
 
+/// The next `seq` and the last entry's hash, read inside `tx`, when the head names the last
+/// entry (or the log is empty and has no head). Otherwise the log was cut or changed outside Meep,
+/// and writing would hide that: `ChainBroken` at the position `verify` names (D66-A, D67-A). Every
+/// write checks it first: `append` before it inserts, and destroying a record key, which logs
+/// nothing, before it destroys (contracts/ports.md).
+pub fn chain_end(tx: &Transaction<'_>) -> Result<(u64, ChainHash), Error> {
+    let last: Option<(i64, String)> =
+        sql::query_row(tx, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
+            .optional()
+            .map_err(|e| store_failed(&e))?;
+    let unreadable = Error::StoreFailed { cause: Cause::None };
+    let (next, last_hash) = match last {
+        None => (0, ChainHash::GENESIS),
+        Some((last_seq, last_hash)) => {
+            let next = u64::try_from(last_seq)
+                .ok()
+                .and_then(|s| s.checked_add(1))
+                .ok_or_else(|| unreadable.clone())?;
+            let hash = ChainHash::from_hex(&last_hash).ok_or(unreadable)?;
+            (next, hash)
+        }
+    };
+    match head_break(read_head(tx)?, next, last_hash) {
+        None => Ok((next, last_hash)),
+        Some(first_seq) => Err(Error::ChainBroken { first_seq }),
+    }
+}
+
 /// Recompute the chain from its genesis entry (contracts/ports.md `verify`; T077, FR-013, PLAN-17):
 /// the number of entries checked, or `ChainBroken { first_seq }` naming the first position where
 /// the chain deviates (D67-A). Each entry must be the next `seq`, hold readable members, link to
@@ -177,7 +192,18 @@ pub fn verify(conn: &Connection) -> Result<u64, Error> {
             .ok_or(Error::ChainBroken { first_seq: next })?;
         next += 1;
     }
-    let head = sql::query_row(conn, SELECT_HEAD, [], |r| {
+    match head_break(read_head(conn)?, next, prev) {
+        None => Ok(next),
+        Some(first_seq) => Err(Error::ChainBroken { first_seq }),
+    }
+}
+
+/// The one `change_log_head` row: its `seq` and `hash`, each `None` when it does not read; `None`
+/// when there is no row.
+type Head = Option<(Option<u64>, Option<ChainHash>)>;
+
+fn read_head(conn: &Connection) -> Result<Head, Error> {
+    sql::query_row(conn, SELECT_HEAD, [], |r| {
         Ok((
             r.get_ref(0)?
                 .as_i64()
@@ -187,18 +213,22 @@ pub fn verify(conn: &Connection) -> Result<u64, Error> {
         ))
     })
     .optional()
-    .map_err(|e| store_failed(&e))?;
+    .map_err(|e| store_failed(&e))
+}
+
+/// Where a log of `next` entries, the last with hash `last`, and its head disagree (D66-A,
+/// D67-A): `None` when the head names exactly the last entry, or there are no entries and no head.
+/// A head on the last entry with another hash names that entry; a head behind it names the entry
+/// after the head; a missing or unreadable head, or one beyond the end, names the position after
+/// the last entry. `verify` and `append` both use it, so they judge the end of the chain alike.
+fn head_break(head: Head, next: u64, last: ChainHash) -> Option<u64> {
     match head {
-        None if next == 0 => Ok(0),
+        None if next == 0 => None,
         Some((Some(seq), Some(hash))) if seq.checked_add(1) == Some(next) => {
-            if hash == prev {
-                Ok(next)
-            } else {
-                Err(Error::ChainBroken { first_seq: seq })
-            }
+            (hash != last).then_some(seq)
         }
-        Some((Some(seq), _)) if seq < next => Err(Error::ChainBroken { first_seq: seq + 1 }),
-        _ => Err(Error::ChainBroken { first_seq: next }),
+        Some((Some(seq), _)) if seq < next => Some(seq + 1),
+        _ => Some(next),
     }
 }
 
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index c104a14..da67fd6 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -838,9 +838,9 @@ impl RecordStore for Records {
 
     /// One transaction for the whole batch (T062; FOUND-09, FR-058). Each change runs the same
     /// code as its single call, in order, at one time for the batch; the first failure rolls
-    /// everything back (D61-A). A change's own refusal carries its position; a read-only store
-    /// and a store failure (`StoreFailed`, a failed commit included) concern the whole batch and
-    /// carry none. A batch that deleted anything is checkpointed after its commit (D56-A).
+    /// everything back (D61-A). A change's own refusal carries its position; a read-only store,
+    /// a store failure (`StoreFailed`, a failed commit included) and a log whose head does not
+    /// name its last entry (`ChainBroken`, D66-A) concern the whole batch and carry none. A batch that deleted anything is checkpointed after its commit (D56-A).
     fn apply(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
         self.writable()
             .map_err(|error| ApplyError { index: None, error })?;
@@ -861,7 +861,7 @@ impl RecordStore for Records {
         })
         .map_err(|error| ApplyError {
             index: match error {
-                Error::StoreFailed { .. } => None,
+                Error::StoreFailed { .. } | Error::ChainBroken { .. } => None,
                 _ => failed,
             },
             error,
@@ -895,6 +895,9 @@ impl KeyCustody for Records {
             .transaction()
             .map_err(|e| store_failed(&e))?;
         self.alias(&tx, record)?;
+        // It logs nothing, so it checks the log's end itself: a broken store refuses every write
+        // (contracts/ports.md, D66-A).
+        log_store::chain_end(&tx)?;
         shred::destroy_key(&tx, &record)?;
         tx.commit().map_err(|e| store_failed(&e))?;
         self.checkpoint(store.conn_mut());
diff --git a/crates/meep-storage/tests/log_verify.rs b/crates/meep-storage/tests/log_verify.rs
index 699b4f6..27753f8 100644
--- a/crates/meep-storage/tests/log_verify.rs
+++ b/crates/meep-storage/tests/log_verify.rs
@@ -276,6 +276,67 @@ fn a_missing_head_is_named_at_the_end_of_the_chain() {
     assert_eq!(log_store::verify(&conn), broken(4));
 }
 
+/// Append one `record_created` entry in its own transaction, committing only when it lands.
+fn append_one(conn: &mut Connection) -> Result<(), Error> {
+    let tx = conn.transaction().unwrap();
+    log_store::append(
+        &tx,
+        entry("record_created", Some("alias-0002"), vec![address()]),
+    )?;
+    tx.commit().unwrap();
+    Ok(())
+}
+
+fn entries(conn: &Connection) -> i64 {
+    conn.query_row("SELECT count(*) FROM change_log", [], |r| r.get(0))
+        .unwrap()
+}
+
+// D66-A, FR-015 (Codex P1 on #104): after the last entry is cut outside Meep, an append is
+// refused, writes nothing, and the cut stays named by verify.
+#[test]
+fn appending_after_a_cut_last_entry_is_refused_and_writes_nothing() {
+    let mut conn = four();
+    drop_triggers(&conn);
+    conn.execute("DELETE FROM change_log WHERE seq = 3", [])
+        .unwrap();
+    assert_eq!(
+        append_one(&mut conn),
+        Err(Error::ChainBroken { first_seq: 3 })
+    );
+    assert_eq!(entries(&conn), 3);
+    assert_eq!(log_store::verify(&conn), broken(3));
+}
+
+// D66-A, D67-A: an append is refused wherever the head does not name the last entry, named as
+// verify names it.
+#[test]
+fn appending_when_the_head_does_not_name_the_last_entry_is_refused() {
+    let edits = [
+        ("DELETE FROM change_log_head", 4),
+        (
+            "UPDATE change_log_head SET seq = 2, hash = (SELECT hash FROM change_log WHERE seq = 2)",
+            3,
+        ),
+        (
+            "UPDATE change_log_head SET hash = (SELECT hash FROM change_log WHERE seq = 2)",
+            3,
+        ),
+        ("UPDATE change_log_head SET seq = 9", 4),
+    ];
+    for (edit, first_seq) in edits {
+        let mut conn = four();
+        conn.execute(edit, []).unwrap();
+        assert_eq!(
+            append_one(&mut conn),
+            Err(Error::ChainBroken { first_seq }),
+            "{edit}"
+        );
+        assert_eq!(entries(&conn), 4, "{edit}");
+        assert_eq!(log_store::verify(&conn), broken(first_seq), "{edit}");
+    }
+}
+
 // SC-003, D67-A: two swapped entries are named by the first of them.
 #[test]
 fn two_swapped_entries_are_named_by_the_first() {
diff --git a/crates/meep-storage/tests/record_ops.rs b/crates/meep-storage/tests/record_ops.rs
index 523b98c..eedf304 100644
--- a/crates/meep-storage/tests/record_ops.rs
+++ b/crates/meep-storage/tests/record_ops.rs
@@ -1058,6 +1058,63 @@ mod stored {
         assert_eq!(records.left_out(), 1);
     }
 
+    // D66-A, FR-015 (Codex P1 on #104): once the log's last entry is cut outside Meep, every
+    // write is refused with the cut named, nothing lands, and verify still names it.
+    #[test]
+    fn every_write_is_refused_after_the_logs_last_entry_was_cut() {
+        use meep_core::ports::KeyCustody;
+        let dir = tempfile::tempdir().unwrap();
+        let clock = clock();
+        let records = plaintext_records(dir.path(), &clock);
+        let a = records
+            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        records
+            .save(NOTES, b"second".to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = raw(dir.path());
+        conn.execute_batch(
+            "DROP TRIGGER change_log_no_delete;
+             DELETE FROM change_log WHERE seq = (SELECT max(seq) FROM change_log);",
+        )
+        .unwrap();
+        let before = log(&conn);
+        let listed = records.list(None);
+        let cut = Error::ChainBroken { first_seq: 2 };
+        assert_eq!(
+            records.save(NOTES, b"third".to_vec(), Provenance::Entered, vec![]),
+            Err(cut.clone())
+        );
+        assert_eq!(
+            records.update(a.id, a.updated_at, b"changed".to_vec(), vec![]),
+            Err(cut.clone())
+        );
+        assert_eq!(records.delete(a.id, vec![]), Err(cut.clone()));
+        assert_eq!(
+            records.apply(vec![Change::Delete {
+                id: a.id,
+                events: vec![]
+            }]),
+            Err(ApplyError {
+                index: None,
+                error: cut.clone()
+            })
+        );
+        assert_eq!(records.destroy_record_key(a.id), Err(cut.clone()));
+        let key_rows: i64 = conn
+            .query_row(
+                "SELECT count(*) FROM record_keys WHERE record_id = ?1",
+                params![a.id.to_string()],
+                |r| r.get(0),
+            )
+            .unwrap();
+        assert_eq!(key_rows, 1);
+        assert_eq!(log(&conn), before);
+        assert_eq!(records.list(None), listed);
+        assert_eq!(records.read(a.id).unwrap().content, CONTENT);
+        assert_eq!(records.verify(), Err(cut));
+    }
+
     #[test]
     fn moved_content_or_a_missing_key_is_unreadable() {
         let dir = tempfile::tempdir().unwrap();
diff --git a/specs/002-foundation/contracts/change-log-entry.md b/specs/002-foundation/contracts/change-log-entry.md
index 4071478..b815dfe 100644
--- a/specs/002-foundation/contracts/change-log-entry.md
+++ b/specs/002-foundation/contracts/change-log-entry.md
@@ -52,7 +52,7 @@ Features add their own kinds through `register_kind` and append entries by passi
 
 `verify()` reads entries in `seq` order and recomputes each hash from the canonical body and the previous hash. It returns the count checked, or `ChainBroken{first_seq}` naming the first entry whose stored hash or `prev_hash` does not match, or whose `seq` leaves a gap. The owner-facing message for a break is in contracts/owner-messages.md (FR-033).
 
-The chain must also end where the one-row `change_log_head` says (D66-A): every append moves it in the same transaction. A head one past the last entry whose hash differs names the head's `seq`; a head behind the last entry names the entry after it; a missing or unreadable head, or one beyond the end, names the position after the last entry. An empty log with no head verifies as 0. Kinds, detail keys and values are hashed as stored and never decoded, so an entry from a newer Meep verifies (T077, T080).
+The chain must also end where the one-row `change_log_head` says (D66-A): every append moves it in the same transaction. A head one past the last entry whose hash differs names the head's `seq`; a head behind the last entry names the entry after it; a missing or unreadable head, or one beyond the end, names the position after the last entry. An empty log with no head verifies as 0. Kinds, detail keys and values are hashed as stored and never decoded, so an entry from a newer Meep verifies (T077, T080). An append whose head does not name the last entry is refused with `ChainBroken{first_seq}`, named the same way, and writes nothing, so appending cannot hide a chain cut short (D66-A, FR-015).
 
 ## Append-only enforcement
 
diff --git a/specs/002-foundation/contracts/ports.md b/specs/002-foundation/contracts/ports.md
index febfea9..fe0182c 100644
--- a/specs/002-foundation/contracts/ports.md
+++ b/specs/002-foundation/contracts/ports.md
@@ -17,7 +17,7 @@ The three capabilities from FOUND-01 and FR-025, described as behavior with the
 
 **Multi-record changes (FOUND-09).** A feature operation that must change more than one record at once (for example names' "Make this my legal name", which retires the old Legal name and promotes another so that exactly one Legal name exists, R12) MUST use `apply`, never two separate calls. A single-record operation keeps using `save`, `update` or `delete`. A batch of one change behaves like the matching single call. The earlier "one record per call" limit of FOUND-08 is superseded.
 
-Rules: addresses go through the shared checker on every save and update (FR-008); a failure leaves nothing changed (FR-015); a read-only store refuses every write operation with `StoreReadOnly` (FR-028).
+Rules: addresses go through the shared checker on every save and update (FR-008); a failure leaves nothing changed (FR-015); a read-only store refuses every write operation with `StoreReadOnly` (FR-028); a store whose change-log head does not name its last entry refuses every write operation with `ChainBroken{first_seq}`, a data-integrity block (principle 26; FR-028, FR-029, FOUND-03), which in `apply` carries no position (D66-A, D67-A).
 
 ## ChangeLog
 
````

- **S1.2** Both sides (checked by the orchestrator on `697e3a6`). With only the patch's tests applied, the `log_verify` run fails on the two new tests (`appending_after_a_cut_last_entry_is_refused_and_writes_nothing`, `appending_when_the_head_does_not_name_the_last_entry_is_refused`), and the `record_ops` run with `--features plaintext-test-store` fails on `stored::every_write_is_refused_after_the_logs_last_entry_was_cut`. With the code of the patch except the `chain_end` call in `destroy_record_key`, only `stored::every_write_is_refused_after_the_logs_last_entry_was_cut` fails, at the `destroy_record_key` refusal. With the whole patch, all three pass.

## S2. Accept when

Run this block as one script in Git Bash from the repository root, after the S3 commit. It must print `ACCEPT-OK`. Absence is never asserted with `!` (PL-65).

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
[ "$(git diff --name-only HEAD~1 HEAD | sort | tr '\n' ' ')" = "crates/meep-storage/src/log_store.rs crates/meep-storage/src/records.rs crates/meep-storage/tests/log_verify.rs crates/meep-storage/tests/record_ops.rs docs/directives/Meep-Directive-ORC_2026-12-05_2357-CT.md specs/002-foundation/contracts/change-log-entry.md specs/002-foundation/contracts/ports.md " ]
if [ -n "$(git diff --name-only HEAD~1 HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if grep -qF 'An append whose head does not name the last entry is refused' specs/002-foundation/contracts/change-log-entry.md; then :; else echo 'contract sentence missing'; exit 1; fi
if grep -qF 'refuses every write operation with `ChainBroken{first_seq}`' specs/002-foundation/contracts/ports.md; then :; else echo 'ports rule missing'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 317 --workspace
run 165 -p meep-storage --features plaintext-test-store
run 181 -p meep-storage --features in-memory-key-store
run 152 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=317`, `passed=165`, `passed=181` and `passed=152`, each with `failed=0`. On `697e3a6` they are 315, 162, 179 and 150. The acceptance run is `19 scenarios (19 passed)`; this addendum adds none.

## S3. Commit and finish

Commit S0 and S1 as one commit, subject `Log: refuse writes when the head does not name the last entry (002:T077; D66-A, D67-A)`, citing this directive in the body. No trailers. Run S2. Push to `feat/002-log-verify`.

Wait for `all-green` and CodeQL on the new head. Add one PR comment with the accept output. Report the head, the checks and the CodeQL result to the orchestrator. Don't mark ready, don't merge, don't touch the review thread.
