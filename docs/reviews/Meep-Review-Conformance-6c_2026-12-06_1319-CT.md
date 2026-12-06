# Conformance audit: PR #111, wave 6c (the start-up check, T076, T079, T080)

Drafted 2026-12-06 13:19 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B (section 2 roles as amended 2026-12-05). Trigger: B1, a directive-driven PR about to merge. The TPM also ran the A5 pre-send check on this directive, with one fix round (F-1 to F-3). After 6b merged, the TPM re-ran the cleared directive on the real `main` (lesson L8). A5 checks the order before dispatch; this audit checks the build against it.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-05_2348-CT.md`, as committed in the PR. It is byte-identical to the copy cleared on A5 (md5 `e798ab2b`).
- **Evidence:** PR #111 at head `03d3c76`, read through git and the GitHub API.
  - Its three directive commits (`8ec7445`, `f26c63f`, `6552d2c`) sit on `2e1c3b8` (`main` after #106 and #107).
  - It then has a GitHub "Update branch" merge of `1cc705a` (#109).
- **Re-runs:**
  - The directive's patches were replayed on `2e1c3b8` one step at a time, and each tree compared with the matching commit.
  - The S1.3 first side was re-run on `8ec7445`.
  - The S4 accept block was re-run on `03d3c76`, on Windows with `MEEP_ALLOW_TEST_FEATURES=1`. Its file-list base was pinned to `1cc705a...HEAD`.

## Summary

| Status | Count |
|---|---|
| Conforms | 32 |
| Partial | 0 |
| Deviated, reported | 0 |
| Deviated, silent | 0 |
| Not done | 0 |

**Headline:** the PR is the directive, byte for byte, at every commit.
- The accept block passes.
- Both sides and the two required lines are in the PR body.
- The AI security review ran for real on the head.
- There are no review threads and no open alerts.
- No defects were found in the execution.

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base contains 6a, D71 and 6b; start only after 6b merged | Conforms | First commit's parent is `2e1c3b8`, which contains #104, #108 (`0ea9ad7`) and #106 |
| F1 | 2156-CT, 2323-CT and 2349-CT exist; `SAVEPOINT verify_chain` and the `verify` signature present | Conforms | All at `2e1c3b8` |
| F2 | No `startup_check.rs`, no `crash/unexpected_stop.rs` | Conforms | Both absent at `2e1c3b8` |
| F3 | No `fn warnings(`, no `enum Health`, no `fn open_read_only(` | Conforms | 0, 0 and 0 at `2e1c3b8` |
| F4 | `mod save;` once; no `mod unexpected_stop;` | Conforms | 1 and 0 at `2e1c3b8` |
| F5 | `StoreDamagedReadonly` line once; no interim ID; message count 37 once | Conforms | 1, 0 and 1 at `2e1c3b8` |
| F6 | T076, T079 and T080 unticked, once each | Conforms | 1, 1 and 1 at `2e1c3b8` |
| F7 | `### Session 2026-12-05` once; no `### Session 2026-12-06` | Conforms | 1 and 0 at `2e1c3b8` |
| SR1 | Patches applied byte for byte; tests first | Conforms | Replayed trees equal `8ec7445` (`329d57c`), `f26c63f` (`23ca08b`) and `6552d2c` (`cfa1043`); the tests are committed before the code |
| SR2 | Test-run settings | Conforms | The re-run used them; the builder's counts match the TPM's |
| SR3 | PL-31: no formatting calls in `meep-storage/src` outside D11 | Conforms | `check-sec05: clean` on the head |
| SR4 | `meep-web/src/main.rs`, `Cargo.lock` and every `Cargo.toml` unchanged; only named files | Conforms | The S4 file-list and manifest checks pass; 12 files changed, all listed |
| SR5 | No approved message text changed; one ID added | Conforms | The accept block's exact-line check on the approved `store-damaged-readonly` text passes; one new ID, `store-damaged-readonly-interim` |
| SR6 | No code-scanning alert dismissed or commented | Conforms | 0 open alerts on `refs/pull/111/head` |
| SR7 | No trailers; no local paths or account names | Conforms | 0 trailer lines; guard clean; PR body checked |
| SR8 | PL-57: no literal byte array to a key parameter | Conforms | 0 added `[N u8; 16/24/32]` literals |
| SR9 | Nothing in `startup.rs` or `store.rs` logs | Conforms | `check-logging: clean` |
| S0.1 | Branch from `origin/main`; directive added unchanged in the first commit | Conforms | `8ec7445` adds it; byte-identical to the A5-cleared copy |
| S1.1 | Apply the tests patch | Conforms | Replayed tree equals `8ec7445` |
| S1.2 | One commit, exact subject | Conforms | `Start-up: check tests first (002:T076, T079, T080; D72-A, D75-A, D76-B)` |
| S1.3 | First side reported | Conforms | PR body: `startup_check` 1/6, `crash` 17/1, `messages` 7/3, `i18n` 0/2. TPM re-run: the same, and the failing `crash` test is `unexpected_stop::a_start_after_a_kill_with_an_edited_history_opens_read_only` as named |
| S2.1 | Apply the check patch | Conforms | Replayed tree equals `f26c63f` |
| S2.2 | One commit, exact subject | Conforms | `Start-up: check on a read-only connection first; open read-only when the check fails (002:T079, T080; D72-A, D75-A, D76-B)` |
| S2.3 | Second side reported | Conforms | PR body: `startup_check` 7, `crash` 18, `messages` 10, `i18n` 2, all passing |
| S3.1 | Apply the tasks and spec patch | Conforms | Replayed tree equals `6552d2c`; the spec records D77-A, D78-A and D89-A |
| S3.2 | One commit, exact subject | Conforms | `Docs: start-up check tasks and spec clarifications (002:T076, T079, T080; D77-A, D78-A, D89-A)` |
| S4 | Accept block prints `ACCEPT-OK` with 333, 169, 190 and 157 | Conforms | Re-run on `03d3c76`: see below |
| S5.1 | PR body: both sides, accept output, decisions, tasks, the two lines as written | Conforms | All present; both required lines match the directive word for word |
| S5.2 | `all-green` and CodeQL | Conforms | On `03d3c76`: every check passed, `all-green` and CodeQL included; 0 open alerts. The AI review ran for real: run `47690122541` on `03d3c76`, `"is_error": false`, gate line `AI security review: 0 finding(s), 0 at high or critical.` |
| S5.3 | Report to the ORC with thread counts | Conforms | 0 threads, 0 unresolved |
| S5.4 | Never mark ready, merge or dismiss | Conforms | The PR is a draft; no dismissals |
| Merge | GitHub "Update branch" merge of `1cc705a` | Conforms | The merge tree (`f555d9d`) equals a clean `git merge-tree` of `1cc705a` and `6552d2c`; `1cc705a` adds one `docs/reviews/` file only |

## S4 re-run

On `03d3c76`, file-list base pinned to `1cc705a...HEAD`:

```
passed=333 failed=0
passed=169 failed=0
passed=190 failed=0
passed=157 failed=0
19 scenarios (19 passed)
guard: clean
check-sec05: clean
check-logging: clean
ACCEPT-OK
```

The fmt, both clippy runs, the file-list check, the manifest check and the six text checks (the read-only open, the approved and interim texts, D77-A, D78-A and D89-A in the spec, and the D78-A guard) ran before these lines and passed. The script stops at the first failure.

## Root causes and feedback

None for the execution. The directive took one A5 round, for three items, all fixed before dispatch: D89-A was not recorded in the spec or pinned by a test, one first-side line was worded inexactly, and one bullet was misfiled. The L8 re-baseline on the real `main` passed before the start.

Known cost, recorded by the ORC for 6d2: the check adds about 533 ms to every start on a 10,001-entry store (debug build), growing with the history. It is to be measured in a release build.
