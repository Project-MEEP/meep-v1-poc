# Conformance audit: PR #108, D71-A (owed checkpoint at open and close, T069)

Drafted 2026-12-06 12:12 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B (section 2 roles as amended 2026-12-05). Trigger: B1, a directive-driven PR about to merge. The TPM also ran the A5 pre-send check on this directive. A5 checks the order before dispatch; this audit checks the build against it.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-05_2323-CT.md`.
  - The PR first commits the text cleared on A5.
  - Its fourth commit replaces that text with the ORC's amended copy.
  - The amendment changes only the S4 expected counts (lines 301 to 304 and 312). The patches are byte-identical to the A5-cleared ones.
- **Evidence:** PR #108 at head `e89cb2c`, read through git and the GitHub API. Its base is `0336b5b` (`main` after #104 and #105). It has four commits (`45121a3`, `06c9f63`, `c24154a`, `e89cb2c`) and no merges.
- **Re-runs:**
  - The directive's patches were replayed on `0336b5b` one step at a time, and each tree compared with the matching commit.
  - The S1.3 first side was re-run on `45121a3`.
  - The S4 accept block was re-run on `e89cb2c`, on Windows with `MEEP_ALLOW_TEST_FEATURES=1`. Its file-list base was pinned to `0336b5b...HEAD`.

## Summary

| Status | Count |
|---|---|
| Conforms | 24 |
| Partial | 0 |
| Deviated, reported | 1 (S4: the expected counts were stale; the builder stopped and reported, and the directive was amended in the PR) |
| Deviated, silent | 0 |
| Not done | 0 |

**Headline:** the code is the directive, byte for byte, at every commit.
- The one deviation is a directive defect that the TPM's A5 check missed. The builder handled it correctly: it stopped, reported, and changed nothing by hand.
- The accept block passes with the amended counts.
- The AI security review ran for real on the head.
- There are no review threads and no open alerts.

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base is `origin/main` with #104 merged | Conforms | First commit's parent is `0336b5b`, which contains #104 (`c3a3cdd`) |
| F1 | 2156-CT exists; `log_store.rs` has `change_log_head` | Conforms | Both at `0336b5b` |
| F2 | `checkpoint_owed` line once; no `records.settle(...)` call | Conforms | 1 and 0 at `0336b5b` |
| F3 | The `docs/deletion.md` line to replace is present once | Conforms | 1 at `0336b5b` |
| F4 | No close test in `destruction_scan.rs` | Conforms | 0 at `0336b5b` |
| F5 | `tasks.md` has no `D71-A` | Conforms | 0 at `0336b5b` |
| SR1 | CLAUDE.md and AGENTS.md as of the base | Conforms | Draft PR, no trailers; see SR2 and S5.4 |
| SR2 | Open as a draft; ready only after `all-green` | Conforms | Opened as a draft; the ORC marked it ready after `all-green` passed |
| SR3 | No trailers; no local paths or account names | Conforms | 0 trailer lines; guard clean; PR body checked |
| SR4 | PL-57: no literal key bytes | Conforms | 0 added `[N u8; 16/24/32]` literals |
| SR5 | Only the S4 file list; no manifest or lock change | Conforms | The S4 file-list and manifest checks pass; 7 files changed, all listed |
| S0.1 | Branch from `origin/main`; directive added unchanged in the first commit | Conforms | `45121a3` adds the A5-cleared text unchanged (md5 `f0fbd515`) |
| S1.1 | Apply the tests patch | Conforms | Replayed tree equals `45121a3` (`0f80dca`) |
| S1.2 | One commit, exact subject | Conforms | `Delete: an owed checkpoint at open and close, tests first (002:T069; D71-A)` |
| S1.3 | First side reported | Conforms | PR body: `destruction_scan` 6/1, `crash` 14/1, with the named tests. TPM re-run: the same, same tests |
| S2.1 | Apply the code and docs patch | Conforms | Replayed tree equals `06c9f63` (`a8a0a42`) |
| S2.2 | One commit, exact subject | Conforms | `Delete: an owed checkpoint is tried when the store opens (002:T069; D71-A, D56-A, FR-041)` |
| S3.1 | Apply the tasks patch | Conforms | Replayed tree equals `c24154a` (`c73855b`) |
| S3.2 | One commit, exact subject | Conforms | `Docs: D71-A noted under T069 (002:T069)` |
| S4 | Accept block prints `ACCEPT-OK` with the expected counts | Deviated, reported | The directive as sent expected 315/164/179/150. The build gave 317/167/181/152 with 0 failures, because #104's fix round (2357-CT) added 2 tests to each run after A5. The builder stopped at the first count, reported, and edited nothing. The ORC amended the counts and the builder committed the amended directive as `e89cb2c`. TPM re-run on `e89cb2c` with the amended block: see below |
| S5.1 | PR body: S1.3 lines, S4 output, the close Fact line | Conforms | All present, plus a line citing the amendment |
| S5.2 | `all-green` and CodeQL | Conforms | On `e89cb2c`: 33 checks pass, 0 open alerts. The AI review ran for real on the re-run (run `47682144178`): the gate printed `AI security review: 0 finding(s), 0 at high or critical.` |
| S5.3 | Report to the ORC with thread counts | Conforms | 0 threads, 0 unresolved |
| S5.4 | Never mark ready, merge or dismiss | Conforms | The builder did neither; the ORC marked it ready |
| Amendment | `e89cb2c` replaces the directive with the amended copy only | Conforms | One file changed; the replayed tree equals `e89cb2c` (`6bd11ed`); the committed copy equals the ORC's amended copy (md5 `2a8a088c`) |

## S4 re-run

On `e89cb2c`, file-list base pinned to `0336b5b...HEAD`, amended counts:

```
passed=317 failed=0
passed=167 failed=0
passed=181 failed=0
passed=152 failed=0
19 scenarios (19 passed)
guard: clean
check-sec05: clean
check-logging: clean
ACCEPT-OK
```

The fmt, both clippy runs, the file-list check, the manifest check and the `must` and `mustnot` text checks ran before these lines and passed (the script stops at the first failure).

## Root causes and feedback

- **Directive defect: stale expected counts (S4).** The TPM ran A5 on this directive on #104's head before #104's fix round (2357-CT) existed. When 2357-CT landed and added 2 tests to each run, the TPM re-baselined 6b (2349-CT), which was queued on the same base, but not this directive. The cost was one stop-and-amend round and no code change. Feedback: the A5 checklist gains an item, "when a prerequisite's head moves after A5, re-run the accept block of every queued directive that depends on it before its start", and each A5 record names the base SHA it ran on.
- **Directive wording (minor):** the standing rules say "mark it ready only after `all-green` passes", and S5.4 says "Do not mark the PR ready". The builder followed S5.4, and the ORC marked it ready. Future directives should keep only S5.4's wording.
- **AI review evidence:** from this audit on, S5.2 cites the gate's summary line, not the job conclusion. Until `AI_REVIEW_ENFORCE` is set, the gate is report-only, and a green job does not mean a review ran.
