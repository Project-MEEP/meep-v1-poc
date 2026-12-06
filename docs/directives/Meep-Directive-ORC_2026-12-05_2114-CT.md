# Meep-Directive-ORC_2026-12-05_2114-CT

| Field | Value |
|---|---|
| Targets | PR #96, its head branch `feat/002-deletion-acceptance`. Addendum to `Meep-Directive-ORC_2026-12-05_2028-CT`. Fix round 1 of 2 (two-round cap). |
| Expected head | `3df81af`. Stop if the PR head differs. |
| Supersedes | Nothing in 2028-CT is replaced. One owner-facing paragraph of `docs/deletion.md` is reworded. No code change; every test count is unchanged. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 2028-CT text, found by the Codex review on PR #96 (P2, `docs/deletion.md`).

The page said a deleted record's bytes were gone at once, even to someone who later holds the store's key. The code erases them in a checkpoint right after the delete. That checkpoint does not wait for a reader such as a backup (FR-041). If it cannot finish, it is owed and tried again before each later write, and again after a reopen (D56-A); `destruction_scan.rs` (`a_checkpoint_blocked_by_a_reader_is_retried_before_the_next_write`) shows the bytes stay until then. The page now separates the two: the record cannot be read at once; its bytes are erased by the checkpoint. It states the window plainly, as FR-010 and D56-A have it. The sentences that scenario 5 checks are unchanged.

## Standing rules

The 2028-CT standing rules apply unchanged. Don't dismiss, close or comment on any code-scanning alert, and don't resolve or answer the review thread; the orchestrator answers it. Change no other file.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2114-CT.md`.

## S1. The fix

- **S1.1** Save the patch below, exactly, to a file outside the repository, then from the repository root run `git apply --check` on it and, if that passes, `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/docs/deletion.md b/docs/deletion.md
index 78e0cbf..72dd51c 100644
--- a/docs/deletion.md
+++ b/docs/deletion.md
@@ -5,10 +5,15 @@ What deleting a record in Meep does, what it cannot do, and what the change log
 
 ## What deleting does
 
-- The record's content and its own key are destroyed. Nothing in Meep can read the record again:
-  not a feature, not you, and not anyone who later holds the store's key (FR-010, R8).
-- No copy of either is left anywhere Meep manages: the store file, its history working files
-  (the write-ahead log) and its freed space (FR-010, SC-002).
+- The record's content and its own key are destroyed. From that moment nothing in Meep can read
+  the record again: not a feature and not you (FR-010, R8).
+- Its old bytes are then erased from everything Meep manages: the store file, its history working
+  files (the write-ahead log) and its freed space (FR-010, SC-002). Meep does this straight after
+  the deletion. If a backup or another reader is using the store at that moment, Meep does not
+  wait for it (FR-041). Then, or if the erasure fails, it is tried again before each later change
+  is saved until it succeeds, and also when Meep next starts and saves a change (D56-A). Until it
+  has succeeded, the old bytes are still in the store file, so someone who held both that file and
+  the store's key could recover the record. Once it has succeeded, not even they can.
 - Values a feature made from the record's key for a purpose (for example a fingerprint of an
   earlier value) become meaningless, because the key they came from is gone (FR-012, NAMES-02).
 - The change log gains one entry: that a record was deleted, and the date (FR-011).
````

## S2. Accept when

Run this block as one script in Git Bash from the repository root, after the S3 commit. It must print `ACCEPT-OK`.

```bash
set -euo pipefail
[ "$(git diff --name-only HEAD~1 HEAD | sort | tr '\n' ' ')" = "docs/deletion.md docs/directives/Meep-Directive-ORC_2026-12-05_2114-CT.md " ]
grep -q 'From that moment nothing in Meep can read' docs/deletion.md
grep -q 'has succeeded, the old bytes are still in the store file' docs/deletion.md
if grep -q 'not anyone who later holds the store' docs/deletion.md; then echo 'old claim present'; exit 1; fi
out="$(mktemp)"
MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
grep -q '13 scenarios (13 passed)' "$out"
bash .github/scripts/guard.sh
echo ACCEPT-OK
```

## S3. Commit and finish

Commit S0 and S1 as one commit, subject `Docs: deletion page states when the bytes are erased (002:T070; FR-010, FR-041, D56-A)`, citing this directive in the body. No trailers. Run S2. Push to the PR's branch.

Wait for `all-green` and CodeQL on the new head. Add one PR comment with the accept output. Report the head, the checks and the CodeQL result to the orchestrator. Don't mark ready, don't merge, don't touch the review thread.
