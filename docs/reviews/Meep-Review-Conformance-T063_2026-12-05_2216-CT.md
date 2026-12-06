# Conformance audit: PR #99, the envelope acceptance run (T063)

Drafted 2026-12-05 22:16 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B (section 2 roles as amended 2026-12-05). Trigger: B1, a directive-driven PR about to merge. The TPM also ran the A5 pre-send check on this directive. A5 checks the order before dispatch; this audit checks the build against it.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-05_2116-CT.md`, as committed in the PR. It is byte-identical to the copy cleared on A5, including the optional A5 fix to the account-ID step.
- **Evidence:** PR #99 at head `f7d435e`, read through git and the GitHub API. Its base is `a5ae0ce` (#96 merged). It has three directive commits (`1174b9d`, `29aae6d`, `82004ed`), then a GitHub "Update branch" merge of `525147a` (#97).
- **Re-runs:**
  - The directive's patches were replayed on `a5ae0ce` and the trees compared.
  - The S4 accept block was re-run on `f7d435e`, on Windows with `MEEP_ALLOW_TEST_FEATURES=1`. Its file-list base was pinned to `a5ae0ce...82004ed`, because `main` has moved since.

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
- There are no review threads and no open alerts.
- No defects were found in either the directive or its execution.

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base is `origin/main` with #96 merged | Conforms | First commit's parent is `a5ae0ce` (#96 merged) |
| F1 | 2028-CT and `deletion.feature` exist | Conforms | Both at `a5ae0ce` |
| F2 | No `envelope.feature` | Conforms | Absent at `a5ae0ce` |
| F3 | Exactly `deletion.feature` and `store_and_keys.feature` | Conforms | `git ls-tree` at `a5ae0ce` |
| F4 | `- [ ] T063 [US2]` once | Conforms | 1 at `a5ae0ce` |
| F5 | No `serde_json` in the acceptance `Cargo.toml` | Conforms | 0 at `a5ae0ce` |
| SR1 | Patches applied byte for byte; tests first | Conforms | Replayed trees equal `1174b9d`, `29aae6d` and `82004ed`; the feature is committed before its steps |
| SR2 | Only named files; the only `Cargo.lock` change is the one S2 line | Conforms | The S4 file-list check and both Cargo.lock checks pass (mutation-tested at A5: each fails on an extra line, a removed line or the wrong crate) |
| SR3 | No code-scanning alert dismissed or commented | Conforms | 0 open alerts on `refs/pull/99/head` |
| SR4 | No trailers; no local paths or account names | Conforms | 0 trailer lines; guard clean on the head |
| SR5 | PL-57: no literal byte array to a key parameter | Conforms | 0 added `[N u8; 16/24/32]` literals |
| SR6 | No production change | Conforms | 0 files under `crates/` changed |
| S0.1 | Branch from `origin/main`; directive added unchanged in the first commit | Conforms | `1174b9d` adds it; byte-identical to the A5-cleared copy |
| S1.1 | Apply the feature patch | Conforms | Replayed tree equals `1174b9d` |
| S1.2 | One commit, exact subject | Conforms | `Envelope: acceptance feature first (002:T063; R9, R16)` |
| S1.3 | First side reported | Conforms | PR body: `19 scenarios (13 passed, 6 failed)`, `90 steps (84 passed, 6 failed)`, six unmatched steps. The TPM's A5 dry run showed the same |
| S2.1 | Apply the steps patch | Conforms | Replayed tree equals `29aae6d` |
| S2.2 | One commit, exact subject | Conforms | `Envelope: acceptance steps (002:T063; FR-006, FR-007, FR-008)` |
| S2.3 | Second side reported | Conforms | PR body: `19 scenarios (19 passed)`, `110 steps (110 passed)` |
| S3.1 | Apply the tasks patch | Conforms | Replayed tree equals `82004ed` |
| S3.2 | One commit, exact subject | Conforms | `Docs: envelope acceptance task (002:T063)` |
| S4 | Accept block prints `ACCEPT-OK` | Conforms | Re-run on `f7d435e`: see the results below |
| S5.1 | PR body: both sides, accept output, decisions, task | Conforms | All present |
| S5.2 | `all-green` and CodeQL | Conforms | Check rollup SUCCESS on `f7d435e`; 0 open alerts |
| S5.3 | Report to the ORC with thread counts | Conforms | 0 threads, 0 unresolved |
| S5.4 | Never mark ready, merge or dismiss | Conforms | No dismissals; the ORC marked the PR ready |
| Merge | GitHub "Update branch" merge of `525147a` | Conforms | The merge tree equals a clean `git merge-tree` of `525147a` and `82004ed` |

## S4 re-run

On `f7d435e`, file-list base pinned to `a5ae0ce...82004ed`:

```
passed=295 failed=0
passed=143 failed=0
passed=159 failed=0
passed=131 failed=0
19 scenarios (19 passed)
guard: clean
check-sec05: clean
check-logging: clean
ACCEPT-OK
```

The fmt, both clippy runs, the file-list check and the two Cargo.lock checks ran before these lines and passed (the script stops at the first failure).

## Root causes and feedback

None. This is the first wave run end to end under the amended STD-02 roles (ORC drafts, TPM A5, builder, TPM audit). The one issue raised at A5, two assertions that could never fail, was fixed before dispatch and cost no fix round.

## Owner decisions needed

None for this PR. #99 will need one more update-branch before it merges (`main` is at `61cebec`); the owner's update-only rule of 2026-12-05 covers it. Directive 2205-CT is recording that rule in ENG-05 item 4.
