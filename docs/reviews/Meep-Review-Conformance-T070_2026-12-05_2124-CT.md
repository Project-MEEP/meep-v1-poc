# Conformance audit: PR #96, the deletion acceptance run (T070, T077 read)

Drafted 2026-12-05 21:24 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the executor (builder b5a), per STD-02 Part B and the 2026-12-05 roles amendment. Trigger: B1, a directive-driven PR about to merge.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-05_2028-CT.md`, as committed in the PR.
- **Evidence:** PR #96 at head `3df81af`, read through git and the GitHub API. Its base is `9945540` (wave 4d2 merged). It has three directive commits (`9ac8cac`, `d53a953`, `17ca0ce`), then a GitHub "Update branch" merge of `main` (`a0cae4d`).
- **Re-runs:**
  - The directive's patches were replayed on `9945540` and the trees compared.
  - The S4 accept block was re-run on `3df81af`.
  - The S1.3 first side was re-run on `9ac8cac`.
  - All on Windows, with `MEEP_ALLOW_TEST_FEATURES=1`.

## Summary

| Status | Count |
|---|---|
| Conforms | 26 |
| Partial | 1 |
| Deviated, reported | 1 |
| Deviated, silent | 0 |
| Not done | 0 |

**Headline:** the PR is the directive, byte for byte.
- Replaying the three patches gives exactly the PR's tree at every commit.
- The S4 accept block passes on the head.
- There are no silent deviations.
- One defect sits in the directive itself, not the execution: its EXACT text for `docs/deletion.md` promised immediate erasure, which D56-A does not give. Codex found it (P2). The fix is addendum `Meep-Directive-ORC_2026-12-05_2114-CT`, which the TPM cleared on A5, and owner question D69.
- The builder skipped the S1.3 first side but said so in the PR body. The audit ran it, and it matches the directive exactly.

## Ledger

| ID | Instruction (summary) | Status | Evidence | Root cause | Recommended disposition |
|---|---|---|---|---|---|
| Header | Base is `origin/main` with wave 4d2 merged | Conforms | First commit's parent is `9945540` (#94 merged) | | |
| F1 | 1550-CT and 1950-CT exist; `impl EnvelopeRow {` once | Conforms | Both files at `9945540`; count 1 | | |
| F2 | No `deletion.feature`, no `docs/deletion.md` | Conforms | Both absent at `9945540` | | |
| F3 | No `pub fn read(` in log_store, no `fn read_log(` in records | Conforms | 0 and 0 at `9945540` | | |
| F4 | Features folder holds only `store_and_keys.feature` | Conforms | `git ls-tree` at `9945540` | | |
| F5 | `- [ ] T070 [US3]` and `- [ ] T077 [US4]` once each | Conforms | 1 and 1 at `9945540` | | |
| SR1 | Patches applied byte for byte | Conforms | Replayed trees identical: `9ac8cac`, `d53a953`, `17ca0ce` (tree `ea6ab05`) | | |
| SR2 | Tests committed before the code they test | Conforms | `9ac8cac` (tests + stub) precedes `d53a953` (reader) | | |
| SR3 | PL-31: no formatting macros in `meep-storage/src` outside D11 | Conforms | `check-sec05: clean` on `3df81af` | | |
| SR4 | No change to `meep-web/src/main.rs`, `Cargo.lock` or any `Cargo.toml`; only named files | Conforms | 0 such files changed; S4 file-list check passes | | |
| SR5 | No code-scanning alert dismissed or commented | Conforms | 0 alerts on `refs/pull/96/head`; CodeQL checks pass | | |
| SR6 | No trailers; no local paths or account names in commits or PR text | Conforms | 0 trailer lines in the three commits; 0 path hits in the PR body | | |
| SR7 | PL-57: no literal byte array to a key parameter | Conforms | 0 added `[N u8; 16/24/32]` literals in the `.rs` diff | | |
| SR8 | Nothing in `records.rs` or `log_store.rs` logs | Conforms | 0 added print or log calls; `check-logging: clean` | | |
| S0.1 | Branch from `origin/main`; directive added unchanged in the first commit | Conforms | `9ac8cac` adds the file; branch `feat/002-deletion-acceptance` | | |
| S1.1 | Apply the tests-first patch | Conforms | Replayed tree equals `9ac8cac` | | |
| S1.2 | One commit, exact subject | Conforms | `Deletion: tests first (002:T070, T077 read; D63-A, D64-A, D65-A)` | | |
| S1.3 | First side: report the failing results | Deviated, reported | The PR body says it was not run. The audit's re-run on `9ac8cac` matches the directive exactly: log_store 9/3 and 10/3, record_ops 15/1 and 23/2, `13 scenarios (8 passed, 5 failed)` | Execution defect (step skipped, but reported) | Accept: evidence now exists. Keep "report each result line" in builder briefs |
| S2.1 | Apply the reader and page patch | Conforms (as written) | Replayed tree equals `d53a953`. The EXACT page text itself is defective; see row D1 | | |
| S2.2 | One commit, exact subject | Conforms | `Deletion: read the log back, and the owner's page (002:T070, T077 read; D63-A)` | | |
| S2.3 | Second side passes with the stated counts | Conforms | S4 re-run counts below; the PR body gives the accept counts | | |
| S3.1 | Apply the tasks patch | Conforms | Replayed tree equals `17ca0ce` | | |
| S3.2 | One commit, exact subject | Conforms | `Docs: deletion acceptance task (002:T070, T077)` | | |
| S4 | Accept block prints `ACCEPT-OK` | Conforms | Re-run on `3df81af`: passed 295, 143, 159 and 131 (0 failed), `13 scenarios (13 passed)`, guard, sec05 and logging clean, `ACCEPT-OK` | | |
| S5.1 | PR body lists first-side and second-side lines, accept output, decisions, tasks | Partial | Accept output, decisions and tasks are present; the first-side lines are missing (S1.3) | Execution defect (follows from S1.3) | Accept; this audit supplies the lines |
| S5.2 | `all-green` and CodeQL | Conforms | Check rollup SUCCESS on `3df81af`; 0 non-success checks | | |
| S5.3 / S5.4 | Report to the ORC; never mark ready, merge or dismiss | Conforms | No dismissals; the ORC reports that it marked the PR ready | | |
| Merge | GitHub "Update branch" merge of `a0cae4d` | Conforms | The merge tree equals a clean `git merge-tree` of `a0cae4d` and `17ca0ce`; its diff against `a0cae4d` is the directive's 9 files | | |
| D1 | The directive's EXACT `docs/deletion.md` lines 9 to 12 promise that no copy is left and that nobody who later holds the store key can read the record | Defect in the directive (counted under S2.1) | Codex P2. `destruction_scan.rs:161` asserts the bytes remain while a reader blocks the checkpoint, and D56-A allows that. Spec FR-010 and SC-002 read as immediate | Directive defect, plus upstream defect (FR-010 and SC-002 against D56-A and FR-041) | Fix with addendum 2114-CT (A5 cleared, round 1 of 2). Owner question D69, recommended option A: amend FR-010 and SC-002 to "once the post-delete checkpoint completes" |

## Root causes

| Root cause | Rows | Note |
|---|---|---|
| Directive defect | D1 | The ORC wrote the owner-facing page from FR-010's text, not from the Confirmed D56-A behaviour. The PL-61 walk covered the code, not the prose. A5 had not yet moved to the TPM when 2028-CT was sent |
| Execution defect | S1.3, S5.1 | The builder skipped the first side and said so |
| Upstream defect | D1 | FR-010 and SC-002 have not been updated since D56-A |

## Feedback (STD-02 B2 item 6)

- **New A5 item, proposed:** "Owner-facing text in an EXACT block is checked against every Confirmed decision on the same behaviour, not only against the FR it cites." This is the PL-61 walk, applied to prose.
- **A4, reinforced:** found while the TPM was pre-checking 2114-CT, not in 2028-CT. A negated check (`! grep`) does not stop a `set -e` script. Use `if grep …; then exit 1; fi`.

## Owner decisions needed

1. **D69** (sent by the ORC with 2114-CT): amend FR-010 and SC-002 to match D56-A (recommended, option A), or make deletion wait for the checkpoint (option B, which reopens FR-041).

## Addendum 2114-CT (checked after it landed)

PR #96's head moved to `57f0d11` (parent `3df81af`). The TPM checked it before the merge:

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| 2114 S0.1 | Directive file added unchanged | Conforms | Byte-identical to the copy the TPM cleared on A5 |
| 2114 S1.1 | Apply the page patch | Conforms | `docs/deletion.md` at `57f0d11` equals `3df81af` plus the 2114-CT patch |
| 2114 S2 | Accept block | Conforms | File list is exactly `docs/deletion.md` and the directive; both new sentences are present; the old claim is absent; guard clean. The acceptance scenarios were not re-run by the TPM (docs-only change); CI passed |
| 2114 S3 | One commit, exact subject, no trailers; CI | Conforms | `Docs: deletion page states when the bytes are erased (002:T070; FR-010, FR-041, D56-A)`; 0 trailers; 0 failing checks on `57f0d11` |
| D1 | Disposition of the directive defect | Fixed in round 1 of 2 | The Codex thread is resolved; the re-review found nothing (as reported by the ORC) |

Totals with the addendum: Conforms 30, Partial 1, Deviated (reported) 1, Deviated (silent) 0. D69 stays with the owner.
