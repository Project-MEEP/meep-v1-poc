# Meep-Directive-ORC_2026-12-05_2323-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-checkpoint-open-close` from `origin/main`. Wave 5b: owner decision D71-A, a follow-up to spec 002 User Story 3 (delete). |
| Expected base | `origin/main` with #104 merged (wave 6a, directive `Meep-Directive-ORC_2026-12-05_2156-CT`). Dry-run on PR #104's head `78a1231` merged with `main` at `d04c894`. A later `main` that contains #104 is fine. Check F1 to F5 first; stop if any is false. |
| Supersedes | The draft `Meep-Directive-ORC_2026-12-05_2258-CT` (scope). |
| Standard | STD-02 |

**Owner confirmation.** The owner answered "D70-A D71-A" on 2026-12-05, then "prototype D71". Sending this confirms S1 to S3.

**Drafted by:** the ORC. The TPM runs the A5 pre-send check (STD-02 section 2).

## What this wave does

After a delete, the record store checkpoints at once. If a reader, such as a backup, holds the log, the checkpoint does not wait (FR-041). It is owed, and retried before each later write (D56-A).

The gap D71-A closes: if nothing is saved afterwards, the old pages can stay in the store file indefinitely. That holds for the rest of that run and after a restart, because a store opened again also folds the log in only before its first write.

**Measured first (Fact).** The draft asked whether closing the store already removes the bytes. The prototype measured it before changing any code, with the new scan test `a_checkpoint_owed_when_the_store_closes_is_done_by_the_close`:

- the steps: a delete blocked by a reader; then the reader is released; then the record store is dropped;
- the result: on the unencrypted test store, the scan finds no record bytes;
- the reason: SQLite folds the log in when the store's last connection closes;
- the decision: **no close hook is added**, and the test pins this behaviour, so it fails if a SQLite update changes it;
- the limit: if a backup is still reading when Meep closes, the close folds nothing in, and the next open does it (below).

**Added.**
- **On open:** a writable record store tries the owed checkpoint as it opens (`Records::with_lock`), through the existing `settle`, without waiting. If it fails, it stays owed and is counted, exactly as before.
- **Read-only stores:** they owe nothing and do not checkpoint.
- **On a reopen after a crash past the commit:** the log is folded in with no write at all.

**Docs.**
- `docs/deletion.md` and spec 002 FR-010 now name the three retry points: before each later change, at close once no backup is reading, and at the next start (D56-A, D71-A).
- Checked against D56-A, D69-A, D71-A and FR-041 (L6).
- `deletion.feature` scenario 5's sentences are untouched.

## Standing rules

- CLAUDE.md and AGENTS.md as of the base.
- Open the PR as a draft; mark it ready only after `all-green` passes.
- No trailers. No local paths or account names.
- PL-57: no literal key bytes.
- Change no file other than those in the S4 file list. `Cargo.lock` and every `Cargo.toml` stay unchanged.

## Stop-if facts (check before S1)

- F1. `docs/directives/Meep-Directive-ORC_2026-12-05_2156-CT.md` exists, and `crates/meep-storage/src/log_store.rs` contains `change_log_head` (6a merged).
- F2. `crates/meep-storage/src/records.rs` has the line `            checkpoint_owed: AtomicBool::new(access == Access::ReadWrite),` once, and no line containing `records.settle(records.store()?.conn_mut());`.
- F3. `docs/deletion.md` has the line `  is saved until it succeeds, and also when Meep next starts and saves a change (D56-A). Until it` once.
- F4. `crates/meep-storage/tests/destruction_scan.rs` has no `fn a_checkpoint_owed_when_the_store_closes_is_done_by_the_close`.
- F5. `specs/002-foundation/tasks.md` does not contain `D71-A`.

## S0. Record

- **S0.1** Create branch `feat/002-checkpoint-open-close` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2323-CT.md`.

## S1. Tests first

- **S1.1** Save the patch below, exactly, to a file outside the repository. From the repository root run `git apply --check` on it; if that passes, run `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/crates/meep-storage/tests/crash/delete.rs b/crates/meep-storage/tests/crash/delete.rs
index 24d52df..6fe06b8 100644
--- a/crates/meep-storage/tests/crash/delete.rs
+++ b/crates/meep-storage/tests/crash/delete.rs
@@ -142,15 +142,26 @@ fn a_delete_terminated_before_its_commit_leaves_the_whole_record() {
 }
 
 /// FR-015: terminated after the commit and before the checkpoint, the record is gone and the log
-/// has its one deletion entry.
+/// has its one deletion entry. D71-A: the log the delete left is folded in when a writable record
+/// store opens again, before any write.
 #[test]
 fn a_delete_terminated_after_its_commit_leaves_nothing() {
     let (dir, fill, id) = saved_store();
     let code = run_delete(dir.path(), fill, id, &format!("{AFTER_COMMIT}=terminate"));
     assert_eq!(code, child_exit::TERMINATED);
+    assert!(wal_len(dir.path()) > 0);
+    let reopened = open(dir.path(), fill, false);
+    assert_eq!(wal_len(dir.path()), 0);
+    assert_eq!(reopened.checkpoints_failed(), 0);
+    drop(reopened);
     assert_eq!(held(dir.path(), fill, id), gone());
 }
 
+/// The length of the store's write-ahead log, 0 when there is none.
+fn wal_len(dir: &Path) -> u64 {
+    std::fs::metadata(dir.join(support::WAL_FILE)).map_or(0, |m| m.len())
+}
+
 /// FR-015, SC-005: a disk-full or permission-denied error inside the transaction fails the delete
 /// and leaves the whole record.
 #[test]
diff --git a/crates/meep-storage/tests/destruction_scan.rs b/crates/meep-storage/tests/destruction_scan.rs
index fa856c5..40dd9f7 100644
--- a/crates/meep-storage/tests/destruction_scan.rs
+++ b/crates/meep-storage/tests/destruction_scan.rs
@@ -217,6 +217,71 @@ mod plaintext {
         }
     }
 
+    /// D71-A, D56-A, FR-041: a checkpoint still owed when the record store closes, once no other
+    /// connection holds the log, is done by the close: no write is needed and nothing is left.
+    #[test]
+    fn a_checkpoint_owed_when_the_store_closes_is_done_by_the_close() {
+        let dir = tempfile::tempdir().unwrap();
+        let (records, wrap) = plaintext(dir.path());
+        let saved = records
+            .save(NOTES, content(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
+        let needles = needles(&conn, &wrap, saved.id);
+        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
+            .unwrap();
+        drop(conn);
+        let reader = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
+        reader
+            .execute_batch("BEGIN; SELECT count(*) FROM records;")
+            .unwrap();
+        records.delete(saved.id, vec![]).unwrap();
+        assert_eq!(records.checkpoints_failed(), 1);
+        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
+        reader.execute_batch("COMMIT;").unwrap();
+        drop(reader);
+        drop(records);
+        for needle in &needles {
+            let found = scan(dir.path(), needle);
+            assert!(!found.anywhere(), "{found:?}");
+        }
+    }
+
+    /// D71-A, D56-A: a checkpoint still owed when the record store closed (another connection held
+    /// the log) is done when a writable record store opens again, before any write.
+    #[test]
+    fn a_checkpoint_owed_when_the_store_closed_is_done_when_it_opens_again() {
+        let dir = tempfile::tempdir().unwrap();
+        let (records, wrap) = plaintext(dir.path());
+        let saved = records
+            .save(NOTES, content(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
+        let needles = needles(&conn, &wrap, saved.id);
+        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
+            .unwrap();
+        let reader = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
+        reader
+            .execute_batch("BEGIN; SELECT count(*) FROM records;")
+            .unwrap();
+        records.delete(saved.id, vec![]).unwrap();
+        // Another connection is still open, so closing the record store folds nothing in.
+        drop(records);
+        reader.execute_batch("COMMIT;").unwrap();
+        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
+        let reopened = super::records(
+            Store::open_plaintext(dir.path()).unwrap(),
+            Subkey::from_bytes(wrap),
+        );
+        assert_eq!(reopened.checkpoints_failed(), 0);
+        for needle in &needles {
+            let found = scan(dir.path(), needle);
+            assert!(!found.anywhere(), "{found:?}");
+        }
+        drop(reader);
+        drop(conn);
+    }
+
     /// FOUND-09, SC-002, D56-A: a delete inside a batch leaves no bytes either; the batch is
     /// checkpointed after its commit, and the log is truncated.
     #[test]
````

- **S1.2** Commit S0.1 and S1.1 as one commit, subject `Delete: an owed checkpoint at open and close, tests first (002:T069; D71-A)`. No trailers.
- **S1.3** First side: run these, with `MEEP_ALLOW_TEST_FEATURES=1`, and report each result line in the PR body.
  - `cargo test -p meep-storage --features plaintext-test-store --test destruction_scan`: `6 passed; 1 failed`. The failing test is `plaintext::a_checkpoint_owed_when_the_store_closed_is_done_when_it_opens_again`. The close test passes on both sides, because it pins a fact rather than new code.
  - `cargo test -p meep-storage --features failpoints --test crash`: `14 passed; 1 failed`. The failing test is `delete::a_delete_terminated_after_its_commit_leaves_nothing`, at the assertion that the log is empty after a reopen.

## S2. The open retry, and the docs

- **S2.1** Apply this patch the same way as S1.1.

````diff
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index c104a14..597c9e2 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -344,7 +344,7 @@ impl Records {
         lock: Option<StoreLock>,
     ) -> Result<Records, Error> {
         let account_id = store.header()?.account_id;
-        Ok(Records {
+        let records = Records {
             store: Mutex::new(store),
             wrap_subkey,
             account_id,
@@ -353,11 +353,14 @@ impl Records {
             access,
             left_out: AtomicU64::new(0),
             // A store opened again may hold a log whose delete was never folded in (a crash after
-            // the commit), so a writable store owes a checkpoint before its first write (D56-A).
+            // the commit, or a close while another connection held the log), so a writable store
+            // owes a checkpoint (D56-A) and tries it as it opens, without waiting (D71-A, FR-041).
             checkpoint_owed: AtomicBool::new(access == Access::ReadWrite),
             checkpoints_failed: AtomicU64::new(0),
             _lock: lock,
-        })
+        };
+        records.settle(records.store()?.conn_mut());
+        Ok(records)
     }
 
     /// Declare an address a feature owns (FOUND-13).
diff --git a/docs/deletion.md b/docs/deletion.md
index 72dd51c..3b21cc9 100644
--- a/docs/deletion.md
+++ b/docs/deletion.md
@@ -11,9 +11,10 @@ What deleting a record in Meep does, what it cannot do, and what the change log
   files (the write-ahead log) and its freed space (FR-010, SC-002). Meep does this straight after
   the deletion. If a backup or another reader is using the store at that moment, Meep does not
   wait for it (FR-041). Then, or if the erasure fails, it is tried again before each later change
-  is saved until it succeeds, and also when Meep next starts and saves a change (D56-A). Until it
-  has succeeded, the old bytes are still in the store file, so someone who held both that file and
-  the store's key could recover the record. Once it has succeeded, not even they can.
+  is saved, when Meep closes the store once no backup is reading it, and when Meep next starts,
+  until it succeeds (D56-A, D71-A). Until it has succeeded, the old bytes are still in the store
+  file, so someone who held both that file and the store's key could recover the record. Once it
+  has succeeded, not even they can.
 - Values a feature made from the record's key for a purpose (for example a fingerprint of an
   earlier value) become meaningless, because the key they came from is gone (FR-012, NAMES-02).
 - The change log gains one entry: that a record was deleted, and the date (FR-011).
diff --git a/specs/002-foundation/spec.md b/specs/002-foundation/spec.md
index 70e495d..2ada6a3 100644
--- a/specs/002-foundation/spec.md
+++ b/specs/002-foundation/spec.md
@@ -204,7 +204,7 @@ In v1.0 there is no sign-in. Meep is therefore reachable only from the owner's o
 - **FR-007**: The account ID MUST be a cryptographically secure random value, the same for every record of the owner, and the display label "Alpha" MUST NOT be used as an identifier (R9).
 - **FR-008**: The system MUST provide one address checker shared by all features that accepts exactly five dot-separated segments, each starting with an ASCII letter and containing only ASCII letters, digits and hyphens (R16 clarification 2026-11-22), compares addresses without regard to letter case, keeps the case as written for display, and refuses anything else with a message saying why (R6, R16). A save, an update or an address detail is accepted only for an address a feature has registered (`register_address`); an address that is well formed but not registered is refused and nothing is written (FOUND-13).
 - **FR-009**: The system MUST protect each record's content with a key that belongs to that record alone, so one record can be destroyed without touching any other (R8).
-- **FR-010**: When a record is deleted, the system MUST destroy its content and its key so neither can be read, and MUST ensure no copy of either remains anywhere Meep manages, including the store, its history working files and freed space, once the post-delete checkpoint completes (R8, spec Risks table, D69-A). That checkpoint runs straight after the deletion; it never waits for a reader such as a backup (FR-041), and one that cannot finish is retried before each later change and when Meep next starts and saves a change (D56-A). Until it completes, the old pages still hold the record's sealed content and its wrapped key. "Cannot be read" means by features and by the owner from the moment of deletion, and by anyone who later holds the store key once the checkpoint completes. Backups made before the deletion still contain the record and its key until those backups are deleted, and the delete confirmation MUST say so.
+- **FR-010**: When a record is deleted, the system MUST destroy its content and its key so neither can be read, and MUST ensure no copy of either remains anywhere Meep manages, including the store, its history working files and freed space, once the post-delete checkpoint completes (R8, spec Risks table, D69-A). That checkpoint runs straight after the deletion; it never waits for a reader such as a backup (FR-041), and one that cannot finish is retried before each later change, when Meep closes the store once no backup is reading it, and when Meep next starts (D56-A, D71-A). Until it completes, the old pages still hold the record's sealed content and its wrapped key. "Cannot be read" means by features and by the owner from the moment of deletion, and by anyone who later holds the store key once the checkpoint completes. Backups made before the deletion still contain the record and its key until those backups are deleted, and the delete confirmation MUST say so.
 - **FR-011**: When a record is deleted, the change log MUST show only that a record was deleted and the date, never its content or key (R8).
 - **FR-012**: The system MUST let a feature ask for a protected value tied to one record's own key and a named purpose (for example a tamper-evident fingerprint of a prior value for corrections); the value MUST be non-reversible and MUST become meaningless when the record's key is destroyed (NAMES-02, FOUND-01).
 - **FR-013**: The system MUST keep an append-only change log in which each entry is cryptographically linked to the one before it, so alteration, removal or reordering of any entry is detectable; verification MUST report the first entry that breaks the chain (spec v1.0 foundation, principle 16). The log grows with use, is never shortened and has no size limit in v1.0. Replacement of the whole store with an older copy is made visible at backup and restore time and on the History view (FOUND-10); continuous detection is deferred to the R7 v1.1 review.
````

- **S2.2** Commit, subject `Delete: an owed checkpoint is tried when the store opens (002:T069; D71-A, D56-A, FR-041)`. No trailers.

## S3. Tasks

- **S3.1** Apply this patch the same way.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 900e84d..def309c 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -164,6 +164,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-05 (orchestrator, reversible):** the derivation is `keys::purpose_value` (HMAC-SHA-256 of the input under the HKDF purpose subkey); `Records` implements `KeyCustody` in `records.rs` because it holds the store and the record-wrapping subkey (directive `Meep-Directive-ORC_2026-12-05_0555-CT`). After a delete nothing is kept about the record, so the call is `NotFound`; `RecordKeyDestroyed` is only for a record whose key alone was destroyed (D55-A). The fake follows.
 - [x] T069 [US3] Implement delete with crypto-shredding in `crates/meep-storage/src/shred.rs`: one transaction that overwrites the wrapped-key row with zeros, deletes it, deletes the record and appends `record_deleted`, then checkpoints and truncates the write-ahead log, with `secure_delete` on; cite data-model.md record_keys.wrapped_key, record_keys.wrap_nonce, records.content_ct, change_log.kind (FR-009, FR-010, FR-011, R8, PLAN-16) **[UNBLOCKS 001]**
   - **Note 2026-12-05 (orchestrator, reversible):** done in `shred.rs`, called by `Records::delete` (directive `Meep-Directive-ORC_2026-12-05_0555-CT`). The deletion entry and the feature's events carry the date only. The stored address is not checked on delete (FOUND-13 item 4 names save and update). The checkpoint never waits for a reader (FR-041); one that cannot finish is owed, retried before the next write and counted in `Records::checkpoints_failed` (D56-A).
+  - **Note 2026-12-05 (orchestrator, reversible):** D71-A (directive `Meep-Directive-ORC_2026-12-05_2323-CT`): an owed post-delete checkpoint is also tried when a writable record store opens (`Records::with_lock`, without waiting), and SQLite folds the log in when the store's last connection closes, which `destruction_scan.rs` pins as a fact; no close hook is added. Read-only stores owe nothing.
 - [x] T070 [US3] Run the acceptance feature `tests/acceptance/features/deletion.feature` (Story 3 scenarios 1 to 5) and quickstart scenarios 7 to 9; document in `docs/` the limits stated in FR-010 (copies outside Meep and earlier backups cannot be recalled); fix until green (SC-002) Also list what survives in the change log after a deletion: the earlier entries for that record keep its alias, address, event kinds, changed part roles and positions, and dates; the deletion entry holds only the fact and the date; part roles such as `particle` can hint at a naming tradition (LOG-02, FR-011).
   - **Note 2026-12-05 (orchestrator, reversible):** `tests/acceptance/features/deletion.feature` runs Story 3 scenarios 1 to 5 and quickstart scenarios 7 to 9 against `startup::start` and the record store, and each check is repeated after a restart; `docs/deletion.md` states the FR-010 limits and what the change log keeps (LOG-02 item A) (directive `Meep-Directive-ORC_2026-12-05_2028-CT`). The byte scan runs on the unencrypted test store in `destruction_scan.rs`, not in the acceptance crate (D64-A). Scenario 5 checks the approved message `record-delete-backups-note` and the docs page; showing it in the delete confirmation is spec 001 T111 and spec 010 (D65-A). The log is read through `Records::read_log` (D63-A).
 
````

- **S3.2** Commit, subject `Docs: D71-A noted under T069 (002:T069)`. No trailers.

## S4. Accept when (the final tree)

Run this as one script in Git Bash (`bash accept.sh`). It stops at the first failure and prints `ACCEPT-OK` only when every step has passed.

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
must() { grep -qF -- "$1" "$2" || { echo "missing in $2: $1"; exit 1; }; }
mustnot() { if grep -qF -- "$1" "$2"; then echo "still in $2: $1"; exit 1; fi; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-storage/src/records.rs crates/meep-storage/tests/crash/delete.rs crates/meep-storage/tests/destruction_scan.rs docs/deletion.md docs/directives/Meep-Directive-ORC_2026-12-05_2323-CT.md specs/002-foundation/spec.md specs/002-foundation/tasks.md " ]
if [ -n "$(git diff --name-only origin/main...HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
must 'records.settle(records.store()?.conn_mut());' crates/meep-storage/src/records.rs
must 'when Meep closes the store once no backup is reading it' docs/deletion.md
must 'when Meep closes the store once no backup is reading it' specs/002-foundation/spec.md
mustnot 'and also when Meep next starts and saves a change' docs/deletion.md
mustnot 'when Meep next starts and saves a change (D56-A)' specs/002-foundation/spec.md
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 317 --workspace
run 167 -p meep-storage --features plaintext-test-store
run 181 -p meep-storage --features in-memory-key-store
run 152 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=317`, `passed=167`, `passed=181` and `passed=152`, each with `failed=0`. On the base (`main` with #104, including its fix round, directive `Meep-Directive-ORC_2026-12-05_2357-CT`) they are 317, 165, 181 and 152 (amended 2026-12-06: the first text used the base before that fix round, which added 2 tests to each run): the two new scan tests are in the plaintext run only, and the crash test is extended, not added. The acceptance crate prints `19 scenarios (19 passed)`. Clippy may print the existing `unused dependency` manifest warnings; they are not errors. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it).

## S5. Finish

1. Open the PR as a draft. The body lists the S1.3 result lines, the S4 output and the close Fact, in one line: "Closing the store's last connection folds an owed log in (SQLite); pinned by `a_checkpoint_owed_when_the_store_closes_is_done_by_the_close`, so no close hook is added."
2. Wait for `all-green` and the separate `CodeQL` check.
   - Keep your turn going and poll every 60 seconds.
   - If `build-macos` is cancelled with no steps run, report it.
   - If CodeQL raises any alert, stop and report it.
3. Report the head SHA, the PR number, the check results and reviewThreads total/unresolved to the orchestrator.
4. Do not mark the PR ready, merge it, or dismiss or comment on any alert.
