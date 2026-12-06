# Conformance audit: PR #104, wave 6a, verifying the change log (T071, T075, T077)

Drafted 2026-12-05 23:09 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B. Trigger: B1. The TPM also ran the A5 pre-send check on this directive. That covered both sides on `main` plus #99, and a review of the verify logic against D66-A (amended) and D67-A.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-05_2156-CT.md`, as committed in the PR. It is byte-identical to the copy cleared on A5 (second send).
- **Evidence:** PR #104 at head `78a1231`, with three directive commits on `61cebec`: `699236b`, `d692cde`, `78a1231`.
- **Re-runs:**
  - The directive's patches were replayed on `61cebec` and the trees compared.
  - The S4 accept block was re-run on `78a1231` (file-list base pinned to `61cebec`). Result: `passed=315`, `162`, `179` and `150` (all `failed=0`), `13 scenarios (13 passed)` (no `envelope.feature` on this base), guard, sec05 and logging clean, `ACCEPT-OK`.

## Summary

| Status | Count |
|---|---|
| Conforms | 24 |
| Partial, Deviated, Not done | 0 |
| Not yet observable | 1 (S5.2: CI was still running at audit time) |

**Headline:** the PR is the directive, byte for byte, at every commit. Both sides and the D53-A line are in the PR body. No defects.

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base is `origin/main` with wave 5a merged | Conforms | First commit's parent is `61cebec` |
| F1 | 2028-CT and 2114-CT exist; `log_store::read` once | Conforms | Checked at A5 on `61cebec` |
| F2 | No `log_verify.rs` or `log_clock.rs` | Conforms | Checked at A5 |
| F3 | No `pub fn verify(` or `change_log_head` in log_store; no `impl ChangeLog for Records` | Conforms | Checked at A5 |
| F4 | `canonical_body` once; no `StoredBody` | Conforms | Checked at A5 |
| F5 | T071, T075 and T077 unticked, once each | Conforms | Checked at A5 |
| SR1 | Patches applied byte for byte; tests first | Conforms | Replayed trees equal `699236b`, `d692cde` and `78a1231`; tests and stub precede the real verify |
| SR2 | PL-31: no formatting macros in `meep-storage/src` outside D11 | Conforms | `check-sec05: clean` |
| SR3 | No change to `meep-web/src/main.rs`, `Cargo.lock` or any `Cargo.toml` | Conforms | S4 manifest check passes (the file list holds none of them) |
| SR4 | No alert dismissed or commented | Conforms | 0 open alerts on `refs/pull/104/head` at audit time |
| SR5 | No trailers; no local paths or account names | Conforms | 0 trailer lines; guard clean |
| SR6 | PL-57: no literal key arrays | Conforms | 0 added `[N u8; 16/24/32]` literals in the `.rs` diff |
| SR7 | Nothing in `log_store.rs` or `records.rs` logs | Conforms | `check-logging: clean` |
| S0.1 | Directive added unchanged in the first commit | Conforms | Byte-identical to the A5-cleared copy |
| S1.1 | Apply the tests-first patch | Conforms | Replayed tree equals `699236b` |
| S1.2 | One commit, exact subject | Conforms | `Log: verification tests first (002:T071, T075; D66-A, D67-A, D68-A)` |
| S1.3 | First side reported | Conforms | PR body: log_clock 1/1, log_store 12/0, log_verify 1/16, in-memory 1/17, meep-core 127/0. The TPM's A5 run matched |
| S2.1 | Apply the anchor, verify and contract patch | Conforms | Replayed tree equals `d692cde`, including the contract's Verification paragraph |
| S2.2 | One commit, exact subject | Conforms | `Log: verify the chain against its head (002:T077; D66-A, D67-A)` |
| S2.3 | Second side | Conforms | The accept counts below |
| S3.1 | Apply the tasks patch | Conforms | Replayed tree equals `78a1231` |
| S3.2 | One commit, exact subject | Conforms | `Docs: log verification tasks (002:T071, T075, T077)` |
| S4 | Accept block prints `ACCEPT-OK` | Conforms | TPM re-run on `78a1231` (see Method); the builder's run in the PR body matches |
| S5.1 | PR body: both sides, accept output, decisions, tasks, the D53-A line | Conforms | All present; the D53-A line is word for word |
| S5.2 | `all-green` and CodeQL | Not yet observable | CI was PENDING at audit time. The ORC merges only on green |

## Root causes and feedback

None for the execution. At A5 the directive gained the contract paragraph (L6: text of record checked against the new behaviour), before dispatch.

## Owner decisions needed

None. The merge waits for CI, the Codex review and the owner's go.

## Addendum 2357-CT (fix round 1 of 2; checked after it landed)

Codex P1 on `log_store.rs:157`: when the last entry was cut outside Meep, the next append replaced it and moved the head, so `verify` passed and the cut was hidden. The TPM ran A5 on the addendum twice. The first send left `destroy_record_key` writing on a broken chain while the ports rule said "every write"; the re-send closed that with `log_store::chain_end`.

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| 2357 S0.1 | Directive added unchanged | Conforms | Byte-identical to the copy cleared on A5 (second send) |
| 2357 S1.1 | Apply the fix and its tests | Conforms | `0d54047`, one commit on `697e3a6`; tree `48e73f1` equals the A5 dry tree |
| 2357 S1.2 | Both sides | Conforms | TPM A5 runs: tests only, 3 new tests fail (log_verify 17/2, record_ops 25/1); final record_ops 26/0, log_verify 19/0 |
| 2357 S2 | Accept block | Conforms | The builder's run in the PR (317, 165, 181, 152; 19 scenarios; `ACCEPT-OK`) matches the ORC's and the TPM's A5 runs on the same tree |
| 2357 S3 | One commit, exact subject, no trailers | Conforms | `Log: refuse writes when the head does not name the last entry (002:T077; D66-A, D67-A)`; 0 trailers |
| Merge | "Update branch" merge of `b37b859` (#103) | Conforms | Head `46b1a91` equals a clean merge of `0d54047` and `b37b859`. The PR's own diff (`b37b859..46b1a91`) equals `0aa9f6d..0d54047`, and its changed lines equal the audited `61cebec..78a1231` plus the addendum (context lines aside) |
| Threads, alerts | Answered and resolved; no open alerts | Conforms | 1 thread, 0 unresolved; 0 open alerts at audit time |
| CI, re-review | `all-green`; the Codex re-review | Not yet observable | Running at audit time; the ORC merges only on green |

Totals with the addendum: Conforms 31, Partial 0, Deviated 0, Not yet observable 2 (S5.2 and the addendum's CI).

**Known and routed, not a defect of this PR:**
- `verify` reads the rows and the head in two statements, so a concurrent write can make a whole chain report `ChainBroken`. Nothing calls `verify` in production until 6c (T079). Wave 6b (directive 2349-CT) fixes it with one savepoint, and 6c starts only after 6b.
- `settle` checkpoints before the chain check, so a broken store is still written to (FR-029). This predates this PR (D56-A, D71-A) and is routed to 6c's start-up check (FR-034).

The owner's go given before this addendum does not cover the new diff under the update-only rule. The ORC asks for a fresh go.

