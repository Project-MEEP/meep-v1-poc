# Conformance audit: PR #110, wave 6d1 (the chain walk in core and its property test, T072)

Drafted 2026-12-06 13:19 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B (section 2 roles as amended 2026-12-05). Trigger: B1, a directive-driven PR about to merge. The TPM also ran the A5 pre-send check on this directive. After 6b merged, the TPM re-ran the cleared directive on the real `main` (lesson L8). A5 checks the order before dispatch; this audit checks the build against it.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-06_1149-CT.md`, as committed in the PR. It is byte-identical to the copy cleared on A5 (md5 `f337a24b`).
- **Evidence:** PR #110 at head `603f0f9`, read through git and the GitHub API. Its three directive commits (`4845172`, `2e18bbe`, `603f0f9`) sit on `2e1c3b8` (`main` after #106 and #107), and there are no merges.
- **Re-runs:**
  - The directive's patches were replayed on `2e1c3b8` one step at a time, and each tree compared with the matching commit.
  - The S1.3 first side was re-run on `4845172`.
  - The S4 accept block was re-run on `603f0f9`, on Windows with `MEEP_ALLOW_TEST_FEATURES=1`. Its file-list base was pinned to `2e1c3b8...HEAD`.

## Summary

| Status | Count |
|---|---|
| Conforms | 26 |
| Partial | 0 |
| Deviated, reported | 0 |
| Deviated, silent | 0 |
| Not done | 0 |

**Headline:** the PR is the directive, byte for byte, at every commit.
- The accept block passes, including the check that the property test leaves no files in the tree.
- Both sides and the two required lines are in the PR body.
- The AI security review ran for real.
- There are no review threads and no open alerts.
- No defects were found in either the directive or its execution.

At drafting, `main` has moved one docs-only commit (`1cc705a`, #109) past the PR's base, so GitHub shows the PR as behind. Updating it falls under ENG-05 item 4 (D114-A, patch-id).

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base contains 6b and D71; start only after 6b merged | Conforms | First commit's parent is `2e1c3b8`, which contains #108 and #106 |
| F1 | 2349-CT and 2323-CT exist; `SAVEPOINT verify_chain`, `check_chain`, the old `head_break` and `impl ChainRow` once each | Conforms | All at `2e1c3b8` |
| F2 | No `crates/meep-core/tests/chain_property.rs` | Conforms | Absent at `2e1c3b8` |
| F3 | No `pub fn verify_chain(`, `pub struct ChainRow` or `pub struct ChainHead` in core | Conforms | 0 at `2e1c3b8` |
| F4 | The old T072 line once | Conforms | 1 at `2e1c3b8` |
| SR1 | Patches applied byte for byte; tests first | Conforms | Replayed trees equal `4845172` (`8f1b055`), `2e18bbe` (`279e7a1`) and `603f0f9` (`8b75d45`); the test is committed before the walk |
| SR2 | Test-run settings | Conforms | The re-run used them; the builder's counts match the TPM's |
| SR3 | PL-31: no formatting calls in `meep-storage/src` outside D11 | Conforms | `check-sec05: clean` on the head |
| SR4 | Only named files; `Cargo.lock` and every `Cargo.toml` unchanged | Conforms | The S4 file-list and manifest checks pass; 5 files changed, all listed |
| SR5 | No code-scanning alert dismissed or commented | Conforms | 0 open alerts on `refs/pull/110/head` |
| SR6 | No trailers; no local paths or account names | Conforms | 0 trailer lines; guard clean; PR body checked |
| SR7 | Nothing in `log_store.rs` or `change_log.rs` logs | Conforms | `check-logging: clean` |
| S0.1 | Branch from `origin/main`; directive added unchanged in the first commit | Conforms | `4845172` adds it; byte-identical to the A5-cleared copy |
| S1.1 | Apply the test-and-stub patch | Conforms | Replayed tree equals `4845172` |
| S1.2 | One commit, exact subject | Conforms | `Log: chain property test first (002:T072; D73-A, D79-A)` |
| S1.3 | First side reported | Conforms | PR body: `chain_property` 2/12 with the two passing tests named; `log_order` 2 and `log_verify` 19 pass. TPM re-run: the same |
| S2.1 | Apply the walk patch | Conforms | Replayed tree equals `2e18bbe` |
| S2.2 | One commit, exact subject | Conforms | `Log: the chain walk moves into core, unchanged (002:T072, T077; D79-A)` |
| S2.3 | Second side reported | Conforms | PR body: `chain_property` 14, `log_order` 2, `log_verify` 19, `log_registry` 6, in-memory `log_verify` 20. The three earlier files are not in the change, which is D79-A's proof that behaviour did not change |
| S3.1 | Apply the tasks patch | Conforms | Replayed tree equals `603f0f9` |
| S3.2 | One commit, exact subject | Conforms | `Docs: chain property task (002:T072; D73-A, D79-A)` |
| S4 | Accept block prints `ACCEPT-OK` with 339, 169, 183 and 154 | Conforms | Re-run on `603f0f9`: see below |
| S5.1 | PR body: both sides, accept output, decisions, task, the two lines as written | Conforms | All present; both required lines match the directive word for word |
| S5.2 | `all-green` and CodeQL | Conforms | On `603f0f9`: 33 checks pass, 0 open alerts. The AI review ran for real: run `47689953569`, `"is_error": false`, gate line `AI security review: 0 finding(s), 0 at high or critical.` |
| S5.3 | Report to the ORC with thread counts | Conforms | 0 threads, 0 unresolved |
| S5.4 | Never mark ready, merge or dismiss | Conforms | The PR is a draft; no dismissals |

## S4 re-run

On `603f0f9`, file-list base pinned to `2e1c3b8...HEAD`:

```
passed=339 failed=0
passed=169 failed=0
passed=183 failed=0
passed=154 failed=0
19 scenarios (19 passed)
guard: clean
check-sec05: clean
check-logging: clean
ACCEPT-OK
```

The fmt, both clippy runs, the file-list check, the manifest check and the four text checks (the core walk, no second walk left in `log_store`, `verify` calling the core walk inside its snapshot, and `failure_persistence: None`) ran before these lines and passed. The final check, a clean `git status` after the runs, passed too. The script stops at the first failure.

## Root causes and feedback

None. At A5, two TPM mutations beyond the ORC's eleven were caught by both the property test and `log_verify`:
- the alias left out of the walk's hash;
- the head's hash ignored.
