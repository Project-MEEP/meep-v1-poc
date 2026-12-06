# Meep-Directive-ORC_2026-12-05_1950-CT

| Field | Value |
|---|---|
| Targets | PR #94, its head branch `feat/002-batch`. Addendum to `Meep-Directive-ORC_2026-12-05_1550-CT`. |
| Expected head | `619ee2f`. Stop if the PR head differs. |
| Supersedes | Nothing in 1550-CT is replaced; this changes how the record store reads a row's envelope columns and adds one test. The plaintext-store accept count rises by one (137 to 138); the others are unchanged. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 1550-CT directive found by the Codex review on PR #94 (P2, `records.rs`). 1550-CT made `delete_in` read the record's envelope columns as text so a batch can report the deleted record by its last envelope. A column holding bytes that are not valid UTF-8 (SQLite accepts `CAST(x'80' AS TEXT)` in a STRICT table) then failed the whole call with `StoreFailed`: the single `delete` left the record and its key in place, where before 4d2 it read only the alias and deleted the record, and a batch reported a store failure with no position instead of `Unreadable` at its index. Both break the owner's answer D62-A (a damaged record is `Unreadable` in a batch, and the single delete still deletes it) and D51-C (a row that is not what the store writes is `Unreadable`, not a store failure).

The fix:
- One reader, `EnvelopeRow::read`, for the envelope columns, used by `delete_in`, `stored` (read and update) and `list`. A column that is not valid text reads as empty, which no envelope accepts, so the row is `Unreadable`, left out of a list and counted (D51-C, D54-A), and still deletable alone. An error from the query itself still fails the store.
- A new plaintext-store test stores a non-text address and checks the read, the list, the batch, the log and the single delete.

## Standing rules

The 1550-CT standing rules apply unchanged (PL-57 included). Don't dismiss, close or comment on any code-scanning alert, and don't resolve or answer the review thread; the orchestrator answers it. Change no other file.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_1950-CT.md`.

## S1. The fix and the test

- **S1.1** Save the patch below, exactly, to a file outside the repository (for example `$TMPDIR/s1.patch`), then from the repository root run `git apply --check` on it and, if that passes, `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 7ea2884..bc8a21b 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -593,16 +593,7 @@ impl Records {
         events: Vec<Event>,
     ) -> Result<Option<Envelope>, Error> {
         let (alias, row) = sql::query_row(tx, SELECT_DELETING, [id.to_string()], |r| {
-            Ok((
-                r.get::<_, String>(0)?,
-                EnvelopeRow {
-                    address: r.get(1)?,
-                    provenance: r.get(2)?,
-                    authority: r.get(3)?,
-                    created_at: r.get(4)?,
-                    updated_at: r.get(5)?,
-                },
-            ))
+            Ok((r.get::<_, String>(0)?, EnvelopeRow::read(r)?))
         })
         .optional()
         .map_err(|e| store_failed(&e))?
@@ -687,13 +678,7 @@ impl Records {
         let row = sql::query_row(conn, SELECT_RECORD, [id.to_string()], |r| {
             Ok(StoredRow {
                 alias: r.get(0)?,
-                envelope: EnvelopeRow {
-                    address: r.get(1)?,
-                    provenance: r.get(2)?,
-                    authority: r.get(3)?,
-                    created_at: r.get(4)?,
-                    updated_at: r.get(5)?,
-                },
+                envelope: EnvelopeRow::read(r)?,
                 content_ct: r.get(6)?,
                 content_nonce: r.get(7)?,
                 wrapped_key: r.get(8)?,
@@ -772,16 +757,7 @@ impl RecordStore for Records {
             return Vec::new();
         };
         let rows = sql::query_rows(store.conn_mut(), SELECT_ENVELOPES, [], |r| {
-            Ok((
-                r.get::<_, String>(0)?,
-                EnvelopeRow {
-                    address: r.get(1)?,
-                    provenance: r.get(2)?,
-                    authority: r.get(3)?,
-                    created_at: r.get(4)?,
-                    updated_at: r.get(5)?,
-                },
-            ))
+            Ok((r.get::<_, String>(0)?, EnvelopeRow::read(r)?))
         });
         let Ok(rows) = rows else {
             self.count_left_out();
@@ -884,6 +860,26 @@ struct EnvelopeRow {
     updated_at: String,
 }
 
+impl EnvelopeRow {
+    /// Columns 1 to 5 of `r`. A column that is not valid text reads as empty, so the row is
+    /// `Unreadable` and stays deletable instead of failing the store (D51-C); an error from the
+    /// query itself still fails.
+    fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
+        let text = |i| -> rusqlite::Result<String> {
+            Ok(r.get_ref(i)?
+                .as_str()
+                .map_or_else(|_| String::new(), str::to_owned))
+        };
+        Ok(Self {
+            address: text(1)?,
+            provenance: text(2)?,
+            authority: text(3)?,
+            created_at: text(4)?,
+            updated_at: text(5)?,
+        })
+    }
+}
+
 /// A record's row and its key row as stored; the key columns are `None` when the key row is
 /// missing.
 struct StoredRow {
diff --git a/crates/meep-storage/tests/record_ops.rs b/crates/meep-storage/tests/record_ops.rs
index 23f25b3..1794885 100644
--- a/crates/meep-storage/tests/record_ops.rs
+++ b/crates/meep-storage/tests/record_ops.rs
@@ -954,6 +954,43 @@ mod stored {
         assert_eq!(records.read(a.id), Err(Error::NotFound));
     }
 
+    #[test]
+    fn an_envelope_that_is_not_text_is_unreadable_and_still_deletes_alone() {
+        let dir = tempfile::tempdir().unwrap();
+        let clock = clock();
+        let records = plaintext_records(dir.path(), &clock);
+        let a = records
+            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let b = records
+            .save(NOTES, b"second".to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = raw(dir.path());
+        conn.execute(
+            "UPDATE records SET address = CAST(x'80' AS TEXT) WHERE id = ?1",
+            params![a.id.to_string()],
+        )
+        .unwrap();
+        let before = log(&conn);
+        assert_eq!(records.read(a.id), Err(Error::Unreadable { id: a.id }));
+        assert_eq!(records.list(None), std::slice::from_ref(&b));
+        assert_eq!(records.left_out(), 1);
+        assert_eq!(
+            records.apply(vec![Change::Delete {
+                id: a.id,
+                events: vec![]
+            }]),
+            Err(ApplyError {
+                index: Some(0),
+                error: Error::Unreadable { id: a.id }
+            })
+        );
+        assert_eq!(log(&conn), before);
+        assert_eq!(records.delete(a.id, vec![]), Ok(()));
+        assert_eq!(records.read(a.id), Err(Error::NotFound));
+        assert_eq!(records.list(None), [b]);
+    }
+
     #[test]
     fn moved_content_or_a_missing_key_is_unreadable() {
         let dir = tempfile::tempdir().unwrap();
````

- **S1.2** Both sides (checked by the orchestrator on `619ee2f`): with only the test applied, `cargo test -p meep-storage --features plaintext-test-store --test record_ops` prints `22 passed; 1 failed` (`stored::an_envelope_that_is_not_text_is_unreadable_and_still_deletes_alone`); with the whole patch, `23 passed; 0 failed`.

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/ports.rs crates/meep-core/tests/fakes.rs crates/meep-storage/src/bin/crash_child.rs crates/meep-storage/src/records.rs crates/meep-storage/tests/crash/apply.rs crates/meep-storage/tests/crash/main.rs crates/meep-storage/tests/crash/save.rs crates/meep-storage/tests/destruction_scan.rs crates/meep-storage/tests/record_ops.rs crates/meep-storage/tests/support/mod.rs docs/directives/Meep-Directive-ORC_2026-12-05_1550-CT.md docs/directives/Meep-Directive-ORC_2026-12-05_1950-CT.md specs/002-foundation/contracts/ports.md specs/002-foundation/tasks.md " ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 291 --workspace
run 138 -p meep-storage --features plaintext-test-store
run 155 -p meep-storage --features in-memory-key-store
run 127 -p meep-storage --features failpoints
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

## S3. Commit and finish

Commit S0 and S1 as one commit, subject `Records: an envelope that is not text is unreadable (002:T062; D51-C, D62-A)`, citing this directive in the body. No trailers. Run S2. Push to the PR's branch.

Wait for `all-green` and CodeQL on the new head. Add one PR comment with the S1.2 lines and the accept output. Report the head, the checks and the CodeQL result to the orchestrator. Don't mark ready, don't merge, don't touch the review thread.
