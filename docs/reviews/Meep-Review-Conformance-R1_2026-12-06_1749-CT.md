# Conformance audit: PR #117, wave R1 (D115-A hardening: owner-only rewrap, guard fails closed, hyper client features denied)

Drafted 2026-12-06 17:49 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B. Trigger: B1, a directive-driven PR about to merge. The TPM also ran the A5 pre-send check on this directive, on `dac7b68`.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-06_1458-CT.md`, as committed in the PR. It is byte-identical to the copy cleared on A5 (md5 `bb69c4d4`).
- **Evidence:** PR #117 at head `f4c2139`, read through git and the GitHub API. Its directive commits (`e098c91`, `3372796`, `f4c2139`) sit on `dac7b68`, with no merges.
- **Re-runs:** the TPM's A5 replay applied the directive's patches on `dac7b68` one step at a time (`c819e2d`, `b521b00`, `d174379`). Each PR commit's tree equals the replay commit for the same step. So the replay's first side, second side, mutation and accept-block results are this PR's results.

## Summary

| Status | Count |
|---|---|
| Conforms | 16 |
| Partial | 0 |
| Deviated, reported | 0 |
| Deviated, silent | 0 |
| Not done | 0 |

**Headline:** Every one of the 16 ledger rows conforms. The PR's commits equal the TPM's A5 replay step for step, and CI, the code-scanning alerts, the AI review gate and the review threads are clean at `f4c2139`. Ready for the owner's merge go.

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base `origin/main`; expected head; supersedes none | Conforms | Parent of the first commit is `dac7b68` |
| F1-F8 | Stop-if facts | Conforms | All true at `dac7b68` (A5 on that base; the patches applied cleanly) |
| S0.1 | Branch `fix/r1-hardening`; directive added unchanged in the first commit | Conforms | Head ref `fix/r1-hardening`; the directive is in `e098c91`, md5 `bb69c4d4` |
| S1.1 | Tests-first patch | Conforms | `e098c91` equals replay `c819e2d` |
| S1.2 | One commit, exact subject, no trailers | Conforms | Subject matches by `grep -F`; no trailer lines |
| S1.3 | First side: `recovery_keeps_slot` 2 passed; guard stops with `guard: passed with iconv missing` | Conforms | Replay: `2 passed; 0 failed`; `guard: passed with iconv missing`. The Unix owner-only test is compiled out on Windows; per the directive, S4's `File::create` check stands in |
| S2.1 | The fixes patch (D115-A) | Conforms | `3372796` equals replay `b521b00` |
| S2.2 | One commit, exact subject | Conforms | Subject matches |
| S2.3 | Second side: `recovery_keeps_slot` 2 passed; `guard_fails_closed` prints the two `FAIL:` lines and returns 0 | Conforms | Replay: `2 passed; 0 failed`; both `FAIL:` lines; `GFC-RC0`. TPM mutation (guard tolerates exit 127) is caught |
| S3.1 | Spec 001 wording and T156 tick | Conforms | `f4c2139` equals replay `d174379` |
| S3.2 | One commit, exact subject | Conforms | Subject matches |
| S4 | Accept block on the final tree | Conforms | Replay on the same tree: `ACCEPT-OK` |
| S5.1 | Draft PR; body lists both sides, the accept output, the decisions, and the required lines | Conforms | PR opened as a draft; every quoted line in the Finish step is in the body (checked by `grep -F`) |
| S5.2 | Wait for `all-green` and `CodeQL` | Conforms | At head `f4c2139`, read by the TPM on 2026-12-06 at 20:35 CT: 33 of 33 checks pass, including `all-green`, `CodeQL`, `codeql (rust)` and `codeql (actions)`; 0 open code-scanning alerts on the PR |
| S5.3 | Report head, checks, review threads and the AI review gate line to the ORC | Conforms | The builder reported the head, the checks, 0 review threads and the gate line. The TPM re-read them: the pull-request run's gate summary reads `AI security review: 0 finding(s), 0 at high or critical` (job 146299341369); review threads 0 total, 0 unresolved; the Codex review of `f4c2139` completed with no findings. The push run's "nothing to review (not a pull request)" is not the gate line (L9) |
| S5.4 | Don't mark ready, don't merge, don't dismiss an alert | Conforms | The builder left the PR as a draft; the ORC marked it ready (ENG-05 item 2) |

## Root causes and dispositions

None: no row is other than Conforms.

## Owner decisions needed

None.
