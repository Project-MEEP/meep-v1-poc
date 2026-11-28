# Meep-Directive-ORC_2026-11-28_1310-CT

| Field | Value |
|---|---|
| Targets | PR #51, branch `feat/002-store-core`. Third and last addendum to `Meep-Directive-ORC_2026-11-28_0730-CT`. |
| Expected head | `39b8f4a`. Stop if the PR head differs. |
| Supersedes | `Meep-Directive-ORC_2026-11-28_1155-CT#S1.2`'s test and its Accept-when name list, as recorded in S0 below |
| Standard | STD-02 |

**Owner confirmation:** none needed. S0 records in a file a reversible change of the orchestrator's that was first given in chat (STD-02 A1). S1 and S2 fix findings from the delta audit (`Meep-Review-Conformance-PR51_2026-11-28`, "Delta 39b8f4a"). The owner decides the one residual risk (S-D2) in the merge ask; this file doesn't decide it.

## S0. Record the 1155 S1.2 change

- **S0.1** Commit this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_1310-CT.md`. This file is the record of the change made in chat on 2026-11-28 at about 12:10 CT:
  - **1155#S1.2's test** is replaced by `a_wrong_key_open_keeps_the_committed_data`, which asserts that committed data is intact rather than that files are byte-identical.
  - **Finding behind it:** a read-write close checkpoints the WAL into `store.db` without the key. The frames are already-encrypted pages, so nothing is decrypted or lost, and PLAN-20 expects this.
  - **1155's Accept-when list** uses the new name in place of `a_wrong_key_with_a_wal_present_changes_nothing`.

## S1. Close three check-5 gaps (audit S-D3, P2)

- **S1.1** In `.github/scripts/check-sec05.sh` check 5:
  - (a) Add `.replacen(` and `.add(` to the banned list.
  - (c) Accept an `UPPER_SNAKE_CASE` identifier only when its `const NAME: &str` or `static NAME: &str` declaration is on a line that isn't a comment: ignore everything after `//` on a line before matching.
- **S1.2** Extend the negative dry run with one probe line for each of the three gaps. The script must fail and name each line. Unstage and delete the probe file, and record the output in the PR body.

## S2. PR body accuracy (audit D16, 1155#S7.2 Partial)

- **S2.1** Correct the four stale passages. Edit them in place; don't append notes beside them.
  - The S4.4 section: say the key statement's copies were left unwiped until 1215, and that since 1215 they come from the heap and are wiped on free.
  - The top table: replace "`the_store_file_is_owner_only_on_unix` did not run" with the CI evidence for `the_store_files_are_owner_only_on_unix` (job and result).
  - The 0730 Deviations line "No Accept-when command was changed": list the changes that were made (1155 S1.2's name list; nothing else).
  - Replace the summarized 1155 grep results with raw output, with local paths cut.
- **S2.2** Add this file's IDs with their Accept-when output.

## S3. Finish

- **S3.1** Push, wait for `all-green`, and handle any new Codex thread under the standing rules. Then send the A6 report covering 0730, 1155, 1215 and 1310, with every deviation. Don't merge.

## Accept when

```
grep -q 'replacen' .github/scripts/check-sec05.sh && grep -q '\.add(' .github/scripts/check-sec05.sh \
&& bash .github/scripts/check-sec05.sh \
&& cargo test -p meep-storage \
&& ! gh pr view 51 --json body -q .body | grep -q 'did not run' \
&& ! gh pr view 51 --json body -q .body | grep -q 'No Accept-when command was changed' \
&& ! gh pr view 51 --json body -q .body | grep -qiE '[A-Z]:\\Users\\|/home/|/Users/|worktrees|AppData|OneDrive'
```
