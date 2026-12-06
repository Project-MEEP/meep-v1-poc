# Conformance audit: PR #106, wave 6b (T073, T074, T078)

Drafted 2026-12-06 11:49 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B (section 2 roles as amended 2026-12-05). Trigger: B1, a directive-driven PR about to merge. The TPM also ran the A5 pre-send check on this directive. A5 checks the order before dispatch; this audit checks the build against it.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-05_2349-CT.md`, as committed in the PR. It is byte-identical to the copy cleared on A5.
- **Evidence:** PR #106 at head `c0ba29a`, read through git and the GitHub API. Its base is `0336b5b` (`main` after #104 and #105). It has three directive commits (`9783c6c`, `9b3d39a`, `c0ba29a`) and no merges.
- **Re-runs:**
  - The directive's patches were replayed on `0336b5b` one step at a time, and each tree compared with the matching commit.
  - The S1.3 first side was re-run on `9783c6c`, with `log_order` run three times.
  - The S4 accept block was re-run on `c0ba29a`, on Windows with `MEEP_ALLOW_TEST_FEATURES=1`. Its file-list base was pinned to `0336b5b...HEAD`.

## Summary

| Status | Count |
|---|---|
| Conforms | 27 |
| Partial | 0 |
| Deviated, reported | 0 |
| Deviated, silent | 0 |
| Not done | 0 |

**Headline:** the PR is the directive, byte for byte, at every commit.
- The accept block passes.
- Both sides are in the PR body.
- The PR body states the defect fix in 6a's `verify`, as S5.1 requires.
- There are no review threads and no open alerts.
- No defects were found in either the directive or its execution.

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base is `origin/main` with wave 6a and its addendum merged | Conforms | First commit's parent is `0336b5b`, which contains #104 (`c3a3cdd`) |
| F1 | 2156-CT and 2357-CT exist; `verify` and `chain_end` signatures once each | Conforms | Both directives and both lines present at `0336b5b` |
| F2 | No `log_registry.rs`, no `log_order.rs` | Conforms | Both absent at `0336b5b` |
| F3 | No `pub fn kinds(`, no `SAVEPOINT verify_chain` | Conforms | 0 and 0 at `0336b5b` |
| F4 | T073, T074 and T078 unticked, once each | Conforms | 1, 1 and 1 at `0336b5b` |
| SR1 | Patches applied byte for byte; tests first | Conforms | Replayed trees equal `9783c6c` (`6ef33ac`), `9b3d39a` (`89136ec`) and `c0ba29a` (`92a7b6f`); tests are committed before the code |
| SR2 | Test-run settings | Conforms | The re-run used them; the builder's counts match the TPM's |
| SR3 | PL-31: no formatting calls in `meep-storage/src` outside D11 | Conforms | `check-sec05: clean` on the head |
| SR4 | `meep-web/src/main.rs`, `Cargo.lock` and every `Cargo.toml` unchanged; only named files | Conforms | The S4 file-list and manifest checks pass; 6 files changed, all named |
| SR5 | No code-scanning alert dismissed or commented | Conforms | 0 open alerts on `refs/pull/106/head` |
| SR6 | No trailers; no local paths or account names | Conforms | 0 trailer lines; guard clean; PR body checked |
| SR7 | PL-57: no literal byte array to a key parameter | Conforms | 0 added `[N u8; 16/24/32]` literals |
| SR8 | Nothing in `log_store.rs` logs | Conforms | `check-logging: clean` |
| S0.1 | Branch from `origin/main`; directive added unchanged in the first commit | Conforms | `9783c6c` adds it; byte-identical to the A5-cleared copy |
| S1.1 | Apply the tests patch | Conforms | Replayed tree equals `9783c6c` |
| S1.2 | One commit, exact subject | Conforms | `Log: registry and ordering tests first (002:T073, T074; FR-014, D47-A)` |
| S1.3 | First side reported | Conforms | PR body: log_registry 3/3, log_order 1/1 (`ChainBroken`), log_verify 19, log_store 12. TPM re-run: the same, and `log_order` failed in 3 of 3 runs |
| S2.1 | Apply the code patch | Conforms | Replayed tree equals `9b3d39a` |
| S2.2 | One commit, exact subject | Conforms | `Log: one value per detail key, kinds listed, verify in one snapshot (002:T078, T074; FR-014, FR-041, D47-A)` |
| S2.3 | Second side reported | Conforms | PR body: log_registry 6, log_order 2, log_verify 19, log_store 12 |
| S3.1 | Apply the tasks patch | Conforms | Replayed tree equals `c0ba29a` |
| S3.2 | One commit, exact subject | Conforms | `Docs: registry and ordering tasks (002:T073, T074, T078)` |
| S4 | Accept block prints `ACCEPT-OK` with 325, 167, 183 and 154 | Conforms | Re-run on `c0ba29a`: see the results below |
| S5.1 | PR body: both sides, accept output, decisions, tasks, the `verify` defect fix stated | Conforms | All present |
| S5.2 | `all-green` and CodeQL | Conforms | On `c0ba29a`: `all-green` passed, both `codeql (rust)` jobs and the separate `CodeQL` check passed; 0 open alerts. **Corrected 2026-12-06:** this row first said `ai-security-review` passed. Its job was green, but the review did not run (see the addendum) |
| S5.3 | Report to the ORC with thread counts | Conforms | 0 threads, 0 unresolved |
| S5.4 | Never mark ready, merge or dismiss | Conforms | The PR is a draft; no dismissals |

## S4 re-run

On `c0ba29a`, file-list base pinned to `0336b5b...HEAD`:

```
passed=325 failed=0
passed=167 failed=0
passed=183 failed=0
passed=154 failed=0
19 scenarios (19 passed)
guard: clean
check-sec05: clean
check-logging: clean
ACCEPT-OK
```

The fmt, both clippy runs, the file-list check, the manifest check and the snapshot grep ran before these lines and passed (the script stops at the first failure).

## Root causes and feedback

None for this wave. The directive went through two A5 rounds before dispatch. The A5 dry runs also caught that the base this wave was planned on must include the 2357-CT addendum, and the expected counts were re-baselined before sending. Both fixes cost no build round.

Merge note, outside this audit's scope: a rotation of the CI Claude token was announced on 2026-12-06. The ORC holds merges that depend on `ai-security-review` until the rotation is confirmed.

## Addendum, 2026-12-06 12:35 CT: fix round 1 and the AI review evidence

Two facts arrived after this audit was drafted.

**1. The AI security review did not run on `c0ba29a`.** The `ai-security-review` job was green, but its log shows the Claude step failed (`"is_error": true`, cost 0, "--json-schema was provided but Claude did not return structured_output"). The gate printed `WARNING (report-only, VZ-02): the review action did not complete (failure).` and passed, because `AI_REVIEW_ENFORCE` is unset, so the gate is report-only (VZ-02). The S5.2 row cited the job as evidence; it was not. From this addendum on, the TPM's audits cite the gate summary line, never the job conclusion. The defect itself, and retroactive reviews, are the owner's decision D113.

**2. Fix round 1 (`Meep-Directive-ORC_2026-12-06_1156-CT`).** After this audit, the Codex review raised one P2 thread at `crates/meep-storage/tests/log_order.rs:106`: the reader-and-writer test could fail on a valid chain if the scheduler delayed the reader. The ORC wrote a test-only fix round, which the TPM cleared on A5. The builder applied it as `d2e35e5`.

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| 1156 Header | Expected head `c0ba29a`; fix round 1 of 2 | Conforms | `d2e35e5`'s parent is `c0ba29a` |
| 1156 SR | Only the named files; no manifest change; thread left to the ORC | Conforms | Two files: `log_order.rs` and the addendum directive |
| 1156 S0.1 | Directive added unchanged | Conforms | Byte-identical to the A5-cleared copy |
| 1156 S1.1 | Apply the patch | Conforms | Replayed tree equals `d2e35e5` (`3785708`) |
| 1156 S1.2 | `log_order` passes three times | Conforms | TPM A5 run: 2/0 three times out of three |
| 1156 S2 | Accept block prints `ACCEPT-OK` | Conforms | TPM A5 run on the replayed commit: 325/167/183/154, 0 failed, 19 scenarios, ACCEPT-OK |
| 1156 S3 | One commit, exact subject, no trailers; CI; report | Conforms | Subject exact; body cites the directive; 0 trailer lines. On `d2e35e5`: 33 checks pass, 0 open alerts, and the gate shows a real review: `AI security review: 0 finding(s), 0 at high or critical.` (`is_error: false`) |

TPM checks of the fix at A5:
- With a 200 ms reader delay, the merged test fails with "the reader checked only 0 times while the writer ran", and the fixed test passes.
- With `verify`'s snapshot removed, the fixed test fails in 5 of 5 runs, so it still catches the 6b defect.

**Review thread (CLAUDE.md rule 11):** the Codex thread is answered (the reply cites `d2e35e5` and the reproduction) and resolved: 1 thread, 0 unresolved.

Updated count: 34 Conforms (27, plus 7 fix-round rows), 0 Partial, 0 Deviated, 0 Not done.
