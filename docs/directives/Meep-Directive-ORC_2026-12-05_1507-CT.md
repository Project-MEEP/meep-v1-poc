# Meep-Directive-ORC_2026-12-05_1507-CT

| Field | Value |
|---|---|
| Targets | PR #93, its head branch `feat/002-delete`. Addendum to `Meep-Directive-ORC_2026-12-05_0555-CT`. |
| Expected head | `07e3634`. Stop if the PR head differs. |
| Supersedes | Nothing in 0555-CT is replaced; this changes when a checkpoint is owed, moves one failpoint, and adds one test. The plaintext-store accept count rises by one (128 to 129); the others are unchanged. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 0555-CT directive found by the Codex review on PR #93 (P1, `records.rs`): a record store always started with no checkpoint owed. When a process ended after a delete's commit and before its checkpoint, or a record store closed while another connection held the log, the next record store opened on the same store never retried that checkpoint, so the old pages holding the deleted record's sealed content and wrapped key stayed in the store file until some later checkpoint. Confirmed decision D56-A (a failed checkpoint is retried) and FR-010 (nothing left after a delete) require the retry to survive a reopen.

The fix:
- A writable record store starts owing a checkpoint, so it folds the log in before its first write. A read-only one never writes, so it owes nothing.
- The `delete.checkpoint` failpoint moves from `shred::checkpoint` to the record store's after-commit checkpoint, so the crash tests still stop after the commit and not in the retry before the delete. The retry itself has no failpoint.
- A new plaintext-store test closes a record store with its checkpoint owed (a reader holds the log), reopens, writes once, and finds none of the deleted record's bytes anywhere.

## Standing rules

The 0555-CT standing rules apply unchanged (PL-57 included). Don't dismiss, close or comment on any code-scanning alert, and don't resolve or answer the review thread; the orchestrator answers it. Change no other file.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_1507-CT.md`.

## S1. The fix and the test

- **S1.1** Save the patch below, exactly, to a file outside the repository (for example `$TMPDIR/s1.patch`), then from the repository root run `git apply --check` on it and, if that passes, `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 05a6123..6e0e75c 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -347,7 +347,9 @@ impl Records {
             registry: Mutex::new(Registry::new()),
             access,
             left_out: AtomicU64::new(0),
-            checkpoint_owed: AtomicBool::new(false),
+            // A store opened again may hold a log whose delete was never folded in (a crash after
+            // the commit), so a writable store owes a checkpoint before its first write (D56-A).
+            checkpoint_owed: AtomicBool::new(access == Access::ReadWrite),
             checkpoints_failed: AtomicU64::new(0),
             _lock: lock,
         })
@@ -383,20 +385,25 @@ impl Records {
     }
 
     /// Fold and truncate the write-ahead log after a delete. One that cannot finish is owed and
-    /// counted, never a failure of the committed change (D56-A).
+    /// counted, never a failure of the committed change (D56-A). The crash tests stop or fail
+    /// here, after the commit (T067).
     fn checkpoint(&self, conn: &Connection) {
-        let done = shred::checkpoint(conn).is_ok();
-        self.checkpoint_owed.store(!done, Ordering::Relaxed);
-        if !done {
-            self.checkpoints_failed.fetch_add(1, Ordering::Relaxed);
-        }
+        let done = shred::failpoint("delete.checkpoint").is_ok() && shred::checkpoint(conn).is_ok();
+        self.owe_checkpoint(!done);
     }
 
     /// Before each write, retry a checkpoint that is owed (D56-A). When the store closes, SQLite's
     /// own checkpoint folds the log in.
     fn settle(&self, conn: &Connection) {
         if self.checkpoint_owed.load(Ordering::Relaxed) {
-            self.checkpoint(conn);
+            self.owe_checkpoint(shred::checkpoint(conn).is_err());
+        }
+    }
+
+    fn owe_checkpoint(&self, owed: bool) {
+        self.checkpoint_owed.store(owed, Ordering::Relaxed);
+        if owed {
+            self.checkpoints_failed.fetch_add(1, Ordering::Relaxed);
         }
     }
 
diff --git a/crates/meep-storage/src/shred.rs b/crates/meep-storage/src/shred.rs
index bb6c8ec..1cb0d77 100644
--- a/crates/meep-storage/src/shred.rs
+++ b/crates/meep-storage/src/shred.rs
@@ -49,7 +49,6 @@ pub(crate) fn shred(tx: &Transaction<'_>, id: &RecordId) -> Result<(), Error> {
 /// Fold the write-ahead log into the store file and truncate it, without waiting for readers.
 /// `Err` when it could not finish; the busy timeout is put back either way.
 pub(crate) fn checkpoint(conn: &Connection) -> Result<(), Error> {
-    failpoint("delete.checkpoint")?;
     conn.busy_timeout(Duration::ZERO)
         .map_err(|e| store_failed(&e))?;
     let blocked = sql::query_row(conn, CHECKPOINT, [], |r| r.get::<_, i64>(0));
diff --git a/crates/meep-storage/tests/destruction_scan.rs b/crates/meep-storage/tests/destruction_scan.rs
index 43f6a58..feea736 100644
--- a/crates/meep-storage/tests/destruction_scan.rs
+++ b/crates/meep-storage/tests/destruction_scan.rs
@@ -171,4 +171,47 @@ mod plaintext {
             assert!(!found.anywhere(), "{found:?}");
         }
     }
+
+    /// D56-A, FR-010: a checkpoint still owed when the record store goes away (a crash after the
+    /// commit, or a close while another connection holds the log) is owed again by the next record
+    /// store opened on the same store, and is done before its first write.
+    #[test]
+    fn a_checkpoint_owed_when_the_store_closed_is_done_before_the_first_write_after_reopening() {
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
+        assert_eq!(records.checkpoints_failed(), 1);
+        // Another connection is still open, so closing the record store folds nothing in.
+        drop(records);
+        reader.execute_batch("COMMIT;").unwrap();
+        assert!(needles.iter().any(|n| scan(dir.path(), n).anywhere()));
+        let reopened = super::records(
+            Store::open_plaintext(dir.path()).unwrap(),
+            Subkey::from_bytes(wrap),
+        );
+        reopened
+            .save(
+                NOTES,
+                b"after reopening".to_vec(),
+                Provenance::Entered,
+                vec![],
+            )
+            .unwrap();
+        assert_eq!(reopened.checkpoints_failed(), 0);
+        for needle in &needles {
+            let found = scan(dir.path(), needle);
+            assert!(!found.anywhere(), "{found:?}");
+        }
+    }
 }
````

- **S1.2** Two-sided check: run `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features plaintext-test-store --test destruction_scan a_checkpoint_owed_when` and confirm `1 passed`. Then, in `crates/meep-storage/src/records.rs`, change `AtomicBool::new(access == Access::ReadWrite)` to `AtomicBool::new(false)`, run the same command and confirm `0 passed; 1 failed`; then put the line back exactly and confirm `git diff --stat` matches S1.1 again. Put both result lines in the PR comment (S3).

## S2. Accept when

Run this block as one script in Git Bash from the repository root, after the S3 commit. It must print `ACCEPT-OK`.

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-core/src/testing.rs crates/meep-core/tests/fakes.rs crates/meep-storage/Cargo.toml crates/meep-storage/src/bin/crash_child.rs crates/meep-storage/src/keys.rs crates/meep-storage/src/lib.rs crates/meep-storage/src/records.rs crates/meep-storage/src/shred.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/crash/delete.rs crates/meep-storage/tests/crash/main.rs crates/meep-storage/tests/delete.rs crates/meep-storage/tests/destruction_scan.rs crates/meep-storage/tests/purpose_value.rs crates/meep-storage/tests/record_ops.rs crates/meep-storage/tests/support/mod.rs docs/directives/Meep-Directive-ORC_2026-12-05_0555-CT.md docs/directives/Meep-Directive-ORC_2026-12-05_1507-CT.md specs/002-foundation/tasks.md " ]
[ "$(git diff --numstat origin/main...HEAD -- Cargo.lock)" = "$(printf '1\t0\tCargo.lock')" ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 285 --workspace
run 129 -p meep-storage --features plaintext-test-store
run 151 -p meep-storage --features in-memory-key-store
run 117 -p meep-storage --features failpoints
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

## S3. Commit and finish

Commit S0 and S1 as one commit, subject `Delete: owe a checkpoint on reopen (002:T065, T067; D56-A, FR-010)`, citing this directive in the body. No trailers. Run S2. Push to the PR's branch.

Wait for `all-green` and CodeQL on the new head. Add one PR comment with the S1.2 lines and the accept output. Report the head, the checks and the CodeQL result to the orchestrator. Don't mark ready, don't merge, don't touch the review thread.
