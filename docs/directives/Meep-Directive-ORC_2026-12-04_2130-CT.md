# Meep-Directive-ORC_2026-12-04_2130-CT

| Field | Value |
|---|---|
| Targets | PR #92, its head branch `feat/002-record-store`. Addendum to `Meep-Directive-ORC_2026-12-04_1924-CT`. |
| Expected head | `f48205e`. Stop if the PR head differs. |
| Supersedes | Nothing in 1924-CT is replaced; this adds one check, its twin in the fake, and one test. The 1924-CT accept counts each rise by one. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 1924-CT directive found by the Codex review on PR #92 (P1, `records.rs` `update`): `update` checked only the caller's events, not the record's stored address, so after the store is opened again and before the feature registers its address, an update still wrote. Confirmed decision FOUND-13 items 4 and 6 require every `update` to refuse an unregistered address with nothing written. The fake (`testing.rs`) had the same gap and gets the same check, so the two do not drift (D47-A).

## Standing rules

The 1924-CT standing rules apply unchanged (PL-57 included). Don't dismiss, close or comment on any code-scanning alert, and don't resolve or answer the review thread; the orchestrator answers it. Change no other file.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_2130-CT.md`.

## S1. The check, its twin and the test

- **S1.1** Save the patch below, exactly, to a file outside the repository (for example `$TMPDIR/s1.patch`), then from the repository root run `git apply --check` on it and, if that passes, `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/crates/meep-core/src/testing.rs b/crates/meep-core/src/testing.rs
index 8ed31cc..5210c07 100644
--- a/crates/meep-core/src/testing.rs
+++ b/crates/meep-core/src/testing.rs
@@ -216,6 +216,8 @@ impl State {
                 if stored.envelope.updated_at != expected_updated_at {
                     return Err(Error::Stale);
                 }
+                // Every update checks the stored address, as the record store does (FOUND-13).
+                self.registry.check_address(&stored.envelope.address)?;
                 self.registry.check_events(&events)?;
                 let alias = stored.alias.clone();
                 let address = stored.envelope.address.clone();
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 6a36bb9..47b44f6 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -514,7 +514,13 @@ impl RecordStore for Records {
         if stored.envelope.updated_at != expected_updated_at {
             return Err(Error::Stale);
         }
-        self.registry()?.check_events(&events)?;
+        {
+            // The stored address is checked on every update, not only at save, so a store opened
+            // again before its feature registered the address writes nothing (FOUND-13 items 4, 6).
+            let registry = self.registry()?;
+            registry.check_address(&stored.envelope.address)?;
+            registry.check_events(&events)?;
+        }
         let key = unwrap_key(&self.wrap_subkey, &id, &stored.wrapped)?;
         let now = self.now();
         // Strictly later than before, so a clock that went back never puts it before
diff --git a/crates/meep-storage/tests/record_ops.rs b/crates/meep-storage/tests/record_ops.rs
index 465e0d2..2b7eb52 100644
--- a/crates/meep-storage/tests/record_ops.rs
+++ b/crates/meep-storage/tests/record_ops.rs
@@ -277,6 +277,46 @@ fn a_refused_save_or_update_changes_nothing() {
     assert_eq!((read.envelope, read.content), (saved, CONTENT.to_vec()));
 }
 
+#[test]
+fn an_update_at_an_address_not_registered_since_reopening_changes_nothing() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = clock();
+    let (records, data_key) = records_in(dir.path(), &clock);
+    let saved = records
+        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    drop(records);
+    // Opened again with nothing registered: the stored address is checked too (FOUND-13).
+    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
+    let bare = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock.clone(),
+        Access::ReadWrite,
+    )
+    .unwrap();
+    assert_eq!(
+        bare.update(saved.id, saved.updated_at, b"changed".to_vec(), vec![]),
+        Err(Error::AddressInvalid {
+            reason: AddressReason::Unregistered
+        })
+    );
+    drop(bare);
+    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
+    let records = over(store, &data_key, &clock, Access::ReadWrite);
+    let read = records.read(saved.id).unwrap();
+    assert_eq!(
+        (read.envelope, read.content),
+        (saved.clone(), CONTENT.to_vec())
+    );
+    // The refused update wrote nothing, so the original timestamp still matches.
+    assert!(
+        records
+            .update(saved.id, saved.updated_at, b"changed".to_vec(), vec![])
+            .is_ok()
+    );
+}
+
 #[test]
 fn a_read_only_store_refuses_every_write_and_still_reads() {
     let dir = tempfile::tempdir().unwrap();
````

- **S1.2** Two-sided check: `git stash push crates/meep-storage/src crates/meep-core/src`, run `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test record_ops an_update_at_an_address` and confirm `0 passed; 1 failed`; then `git stash pop` and confirm the same command gives `1 passed`. Put both result lines in the PR comment (S2).

## S2. Accept when

Run the 1924-CT S4 accept block unchanged except for the four counts, which become `run 275`, `run 113`, `run 141` and `run 103`, and the file-list line, which gains this directive's copy. It must print `ACCEPT-OK`.

Commit S0 and S1 as one commit citing 002:T062, FOUND-13 and this directive. No trailers. Push to the PR's branch.

## S3. Finish

Wait for `all-green` and CodeQL on the new head. Add one PR comment with the S1.2 lines and the accept output. Report the head, the checks and the CodeQL result to the orchestrator. Don't mark ready, don't merge, don't touch the review thread.
