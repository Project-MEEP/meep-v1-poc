# Meep-Directive-ORC_2026-12-06_1156-CT

| Field | Value |
|---|---|
| Targets | PR #106, its head branch `feat/002-log-registry`. Addendum to `Meep-Directive-ORC_2026-12-05_2349-CT`. Fix round 1 of 2 (two-round cap). |
| Expected head | `c0ba29a`. Stop if the PR head differs. |
| Supersedes | Nothing in 2349-CT is replaced. One test in `crates/meep-storage/tests/log_order.rs` is made independent of thread scheduling. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 2349-CT, found by the Codex review on PR #106 (P2, `crates/meep-storage/tests/log_order.rs` line 106). It changes no decision and no production code.

**The defect.** `a_reader_checking_while_a_thread_saves_always_finds_a_whole_chain` asserted that the reader checked the chain at least twice while the writer ran, but nothing made the two threads overlap. If the reader was descheduled after the writer started, the writer could finish all 20 saves before the first check, and the test failed on a valid chain. The orchestrator reproduced it: with a 200 ms pause added before the reader's loop, the test as merged fails with "the reader checked only 0 times while the writer ran".

**The fix.** The test gets its own writer thread, which stops after half the saves until the reader has checked twice (a shared `AtomicU64` counter, spinning with `thread::yield_now`). So at least two checks always fall inside the run of saves, and the remaining saves come after them. The assertions are unchanged. The two tests in the file keep their names, and no test is added, so the counts stay as in 2349-CT. With the same 200 ms pause, the fixed test passes.

## Standing rules

The 2349-CT standing rules apply unchanged (PL-57 included; `Cargo.lock` and every `Cargo.toml` unchanged). Don't dismiss, close or comment on any code-scanning alert, and don't resolve or answer the review thread; the orchestrator answers it. Change no other file.

**How to apply the patch.** Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository. Run `git apply --check <file>` from the repository root; if it passes, run `git apply <file>`. If `--check` fails, stop and report; do not edit by hand.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-06_1156-CT.md`.

## S1. The fix

- **S1.1** Apply this patch.

````diff
diff --git a/crates/meep-storage/tests/log_order.rs b/crates/meep-storage/tests/log_order.rs
index ecd7499..98e9616 100644
--- a/crates/meep-storage/tests/log_order.rs
+++ b/crates/meep-storage/tests/log_order.rs
@@ -21,6 +21,7 @@ use meep_storage::records::{Access, Records};
 use meep_storage::store::Store;
 use std::path::Path;
 use std::sync::Arc;
+use std::sync::atomic::{AtomicU64, Ordering};
 use std::thread;
 
 const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
@@ -88,18 +89,40 @@ fn two_threads_saving_at_once_give_one_chain() {
 fn a_reader_checking_while_a_thread_saves_always_finds_a_whole_chain() {
     let dir = tempfile::tempdir().unwrap();
     let (records, key) = records_in(dir.path());
-    // The reader is open before the writer starts, so its first check overlaps the saves.
     let reader = support::keyed(dir.path(), &key);
-    let writer = save_many(&records, b"synthetic content");
+    // The writer stops halfway until the reader has checked twice, so at least two checks fall
+    // inside the run of saves whatever the scheduler does, and the rest of the saves follow them.
+    let checks = Arc::new(AtomicU64::new(0));
+    let writer = {
+        let records = Arc::clone(&records);
+        let checks = Arc::clone(&checks);
+        thread::spawn(move || {
+            for i in 0..SAVES {
+                if i == SAVES / 2 {
+                    while checks.load(Ordering::SeqCst) < 2 {
+                        thread::yield_now();
+                    }
+                }
+                records
+                    .save(
+                        NOTES,
+                        b"synthetic content".to_vec(),
+                        Provenance::Entered,
+                        vec![],
+                    )
+                    .unwrap();
+            }
+        })
+    };
     let mut last = 0;
-    let mut checks = 0;
     while !writer.is_finished() {
         let count = log_store::verify(&reader).unwrap();
         assert!(count >= last, "the log went from {last} to {count} entries");
         last = count;
-        checks += 1;
+        checks.fetch_add(1, Ordering::SeqCst);
     }
     writer.join().unwrap();
+    let checks = checks.load(Ordering::SeqCst);
     assert!(
         checks >= 2,
         "the reader checked only {checks} times while the writer ran"
````

- **S1.2** Run `cargo test -p meep-storage --test log_order` three times; each run prints `2 passed; 0 failed`.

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
[ "$(git diff --name-only HEAD~1 HEAD | sort | tr '\n' ' ')" = "crates/meep-storage/tests/log_order.rs docs/directives/Meep-Directive-ORC_2026-12-06_1156-CT.md " ]
if [ -n "$(git diff --name-only HEAD~1 HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if grep -qF 'while checks.load(Ordering::SeqCst) < 2 {' crates/meep-storage/tests/log_order.rs; then :; else echo 'the writer does not wait for the reader'; exit 1; fi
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

The four test runs print `passed=325`, `passed=167`, `passed=183` and `passed=154`, each with `failed=0`, the same as on `c0ba29a`. The acceptance run is `19 scenarios (19 passed)`.

## S3. Commit and finish

Commit S0 and S1 as one commit, subject `Log: the reader-and-writer test waits for two checks before the writer finishes (002:T074; FR-013)`, citing this directive in the body. No trailers. Run S2. Push to `feat/002-log-registry`.

Wait for `all-green` and CodeQL on the new head. The `ai-security-review` job may fail with an authentication error while the CI token is being replaced; if it does, report it with its error line and do not re-run it. Add one PR comment with the accept output. Report the head, the checks and the CodeQL result to the orchestrator. Don't mark anything, don't merge, don't touch the review thread.
