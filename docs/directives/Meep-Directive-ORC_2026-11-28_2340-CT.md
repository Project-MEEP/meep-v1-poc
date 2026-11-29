# Meep-Directive-ORC_2026-11-28_2340-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `docs/cleanup-2026-11-28` off `main`: ten wording fixes to stale or misplaced text (C1-C10) |
| Expected head | `main` at `f118ffc`. If `main` has moved, run `git diff --name-only f118ffc origin/main`. Continue only if none of the files this directive names changed; otherwise stop and report. |
| Supersedes | Nothing. Replaces the orchestrator's unsent docs-cleanup draft. |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** none needed. Every item corrects stale or misplaced text and changes no decision (orchestrator, H-01 two-way). The owner sees the full list in the merge ask. FOUND-14's missing header fields (S6) were accepted by the owner as a later fix at the #49 merge.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-28_2340-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a test or a grep check; otherwise answer the thread and stop. Then send the A6 report.
- **EXACT** blocks land verbatim. Everything outside an EXACT block is instruction, not content.
- Change only the text each step names. No reflowing, no other edits on the same line or nearby lines.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A). No local file paths in the PR body or comments.
- Don't install anything.
- **History note:** `main` was rewritten on 2026-11-28 (owner decision D14-A). Branch only from the current `origin/main`. Never push a branch that was created before `f118ffc`.

## Verified facts (orchestrator, `main` at `f118ffc`, 2026-11-28 23:40 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `docs/decisions/LOG-01.md` line 31 ends with `; there is no LOG-02.` `docs/decisions/LOG-02.md` exists (log content and erasure policy, 2026-11-22).
- F2. `specs/002-foundation/contracts/diagnostic-codes.md` lines 1-2 are the `E-ADDRESS-UNREGISTERED` and `E-ADDRESS-ALREADY-REGISTERED` table rows, above the `# Contract: Diagnostic codes (foundation)` title on line 3. The `E-ADDRESS-SEGMENT-CHARS` row is line 17.
- F3. `specs/002-foundation/tasks.md` lines 226-227 are T124 and T125, both `- [ ]`. Both scripts were added in #25 (`d79d84b`), which also wired them into CI's `guard` job (`ci.yml` lines 25-28, step "Injection and logging checks (SEC-05, LOG-01)"). `all-green` lists `guard` in its `needs` (`ci.yml` line 247). No `sec-checks` job exists.
- F4. `tasks.md` line 311 reads `- Phase 2: T015, T016, T017, T018, T029, T031 and T032 in parallel; T021 follows T020.` Line 289 says the crash harness and the scan helper need the store core (T023) first.
- F5. `crates/meep-storage/Cargo.toml` line 24 is a comment ending `(T034).` The macOS and Linux SQLCipher check is T038 (`tasks.md` line 86).
- F6. `docs/decisions/FOUND-14.md`: line 1 is the title and line 2 is `- **Status:** Confirmed (vNext) (owner, 2026-11-22)`. It has no ID, Date, Owner or Source lines. `docs/decisions/FOUND-13.md` shows the house order: title, blank line, ID, Status, Date, Owner, Source.
- F7. `tasks.md` line 105 (T048) contains `over \`keyring\` 4.2.0 for the store key, the entry named by`. FOUND-12 and `data-model.md` (Confirmed) say the OS keychain holds the keychain slot's wrapping key.
- F8. `docs/decisions/PLAN-15.md` line 22 contains `Open: recovery-key presentation, \`keyring\` backends per platform.` PLAN-29 (Confirmed 2026-11-20) settled recovery-key presentation.
- F9. `.github/workflows/ci.yml` line 4 is the comment `# Rust jobs, including the Windows build, are skipped until a Cargo.toml exists (the workspace is not scaffolded yet).` The workflow still has 21 `hashFiles('Cargo.toml')` guards.
- F10. `specs/002-foundation/research.md` line 14 contains `to be confirmed in the first scaffold task against`. The keyring backend spike is T035 (`tasks.md` line 83).

---

## S0. Record

- **S0.1** Create branch `docs/cleanup-2026-11-28` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_2340-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-28_2340-CT.md`

## S1. LOG-01 says there is no LOG-02 (C1)

- **S1.1** In `docs/decisions/LOG-01.md` line 31, replace the text `; there is no LOG-02.` with the EXACT text below. The rest of the line stays as it is.

  EXACT:
  ```
  . A later, separate record took the number LOG-02 (log content and erasure policy, 2026-11-22).
  ```
- **Accept when:** `! grep -q 'there is no LOG-02' docs/decisions/LOG-01.md && grep -q 'folded both into this one record. A later, separate record took the number LOG-02 (log content and erasure policy, 2026-11-22).$' docs/decisions/LOG-01.md`

## S2. Diagnostic-code rows above the title (C2)

- **S2.1** In `specs/002-foundation/contracts/diagnostic-codes.md`, cut lines 1 and 2 (the `E-ADDRESS-UNREGISTERED` and `E-ADDRESS-ALREADY-REGISTERED` rows) and paste them, unchanged and in the same order, right after the `E-ADDRESS-SEGMENT-CHARS` row. The file then starts with the `# Contract` title.
- **Accept when:**
  ```
  head -1 specs/002-foundation/contracts/diagnostic-codes.md | grep -q '^# Contract: Diagnostic codes (foundation)$' \
  && for c in E-ADDRESS-UNREGISTERED E-ADDRESS-ALREADY-REGISTERED; do [ "$(grep -c "^| \`$c\`" specs/002-foundation/contracts/diagnostic-codes.md)" -eq 1 ] || exit 1; done \
  && grep -A2 '^| `E-ADDRESS-SEGMENT-CHARS`' specs/002-foundation/contracts/diagnostic-codes.md | sed -n 2p | grep -q '^| `E-ADDRESS-UNREGISTERED`' \
  && grep -q 'fn the_code_registry_lists_every_code' crates/meep-core/tests/errors.rs \
  && cargo test -p meep-core --test errors the_code_registry_lists_every_code
  ```

## S3. T124 and T125 are done (C3)

- **S3.1** In `specs/002-foundation/tasks.md`, change `- [ ] T124 ` to `- [x] T124 ` and `- [ ] T125 ` to `- [x] T125 `.
- **S3.2** Append the EXACT text to the end of the T124 line, and again to the end of the T125 line. It starts with a space.

  EXACT:
  ```
   Done in #25; wired into the existing `guard` job rather than a separate `sec-checks` job.
  ```
- **Stop if:** `all-green`'s `needs` in `.github/workflows/ci.yml` does not include `guard`, or the `guard` job does not run both `check-sec05.sh` and `check-logging.sh`.
- **Accept when:**
  ```
  grep -qE '^- \[x\] T124 .* Done in #25; wired into the existing `guard` job rather than a separate `sec-checks` job\.$' specs/002-foundation/tasks.md \
  && grep -qE '^- \[x\] T125 .* Done in #25; wired into the existing `guard` job rather than a separate `sec-checks` job\.$' specs/002-foundation/tasks.md \
  && grep -qE 'needs: \[guard,' .github/workflows/ci.yml
  ```

## S4. Phase 2 parallel list (C4)

- **S4.1** In `specs/002-foundation/tasks.md`, replace the whole line `- Phase 2: T015, T016, T017, T018, T029, T031 and T032 in parallel; T021 follows T020.` with the EXACT line.

  EXACT:
  ```
  - Phase 2: T015, T016, T017, T018 and T029 in parallel; T021 follows T020; T031 and T032 follow the store core (T023).
  ```
- **Accept when:** `! grep -q 'T029, T031 and T032 in parallel' specs/002-foundation/tasks.md && [ "$(grep -c '^- Phase 2: T015, T016, T017, T018 and T029 in parallel; T021 follows T020; T031 and T032 follow the store core (T023)\.$' specs/002-foundation/tasks.md)" -eq 1 ]`

## S5. Wrong task number in Cargo.toml (C5)

- **S5.1** In `crates/meep-storage/Cargo.toml` line 24, change `(T034)` to `(T038)`. Change nothing else in the file.
- **Accept when:** `! grep -q 'T034' crates/meep-storage/Cargo.toml && grep -q 'macOS and Linux check (T038)\.$' crates/meep-storage/Cargo.toml && cargo metadata --format-version 1 --no-deps >/dev/null`

## S6. FOUND-14 header fields (C6)

- **S6.1** In `docs/decisions/FOUND-14.md`, insert one blank line after the title line, then the EXACT line below, so both come before the Status line.

  EXACT:
  ```
  - **ID:** FOUND-14
  ```
- **S6.2** Insert the EXACT lines right after the Status line, in this order.

  EXACT:
  ```
  - **Date:** 2026-11-22
  - **Owner:** Owner
  - **Source:** `docs/directives/Meep-Directive-ORC_2026-11-22_1315-CT.md` (S4)
  ```
- **S6.3** Change nothing else in the file. Before committing, check that `docs/directives/Meep-Directive-ORC_2026-11-22_1315-CT.md` exists and that its S4 is "Owner-backup encryption" (S4.1 creates the next free FOUND record, which became FOUND-14). **Stop if** it isn't.
- **Accept when:**
  ```
  [ "$(sed -n 3p docs/decisions/FOUND-14.md)" = '- **ID:** FOUND-14' ] \
  && sed -n 4p docs/decisions/FOUND-14.md | grep -q '^- \*\*Status:\*\* Confirmed (vNext) (owner, 2026-11-22)$' \
  && [ "$(sed -n 5p docs/decisions/FOUND-14.md)" = '- **Date:** 2026-11-22' ] \
  && [ "$(sed -n 6p docs/decisions/FOUND-14.md)" = '- **Owner:** Owner' ] \
  && sed -n 7p docs/decisions/FOUND-14.md | grep -qF -- '- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-22_1315-CT.md` (S4)' \
  && [ "$(git diff --numstat origin/main -- docs/decisions/FOUND-14.md | cut -f2)" = 0 ]
  ```

## S7. What the OS keychain holds (C7)

- **S7.1** In `specs/002-foundation/tasks.md`, on the T048 line only, replace `for the store key,` with the EXACT text.

  EXACT:
  ```
  for the keychain slot's wrapping key (FOUND-12),
  ```
- **Stop if:** the T048 line does not contain `for the store key,`.
- **Accept when:** `grep -E '^- \[ \] T048 ' specs/002-foundation/tasks.md | grep -q "for the keychain slot's wrapping key (FOUND-12), the entry named by" && ! grep -E '^- \[ \] T048 ' specs/002-foundation/tasks.md | grep -q 'for the store key'`

## S8. PLAN-15 open items (C8)

- **S8.1** In `docs/decisions/PLAN-15.md` line 22, replace the text `` Open: recovery-key presentation, `keyring` backends per platform. `` with the EXACT text. Change nothing else on the line.

  EXACT:
  ```
  Open: `keyring` backends per platform (recovery-key presentation was closed by PLAN-29, 2026-11-20).
  ```
- **Accept when:** `! grep -q 'Open: recovery-key presentation' docs/decisions/PLAN-15.md && grep -qF 'Open: `keyring` backends per platform (recovery-key presentation was closed by PLAN-29, 2026-11-20). Refines PLAN-03, PLAN-04, PLAN-05.' docs/decisions/PLAN-15.md`

## S9. CI header comment (C9)

- **S9.1** In `.github/workflows/ci.yml`, replace line 4 (the comment that ends `(the workspace is not scaffolded yet).`) with the EXACT line. Change nothing else in the workflow.

  EXACT:
  ```
  # The workspace is scaffolded; jobs that found no Cargo.toml used to skip, and those guards remain.
  ```
- **Accept when:** `! grep -q 'not scaffolded yet' .github/workflows/ci.yml && [ "$(sed -n 4p .github/workflows/ci.yml)" = '# The workspace is scaffolded; jobs that found no Cargo.toml used to skip, and those guards remain.' ] && [ "$(git diff --numstat origin/main -- .github/workflows/ci.yml | cut -f1,2)" = "$(printf '1\t1')" ]`

## S10. Keyring check task number (C10)

- **S10.1** In `specs/002-foundation/research.md` line 14, replace `the first scaffold task` with `T035`. Change nothing else.
- **Accept when:** `sed -n 14p specs/002-foundation/research.md | grep -q 'to be confirmed in T035 against' && ! grep -q 'first scaffold task' specs/002-foundation/research.md`

## Not included (checked, not defects)

- `E-STORE-READONLY` appears only in `docs/directives/Meep-Directive-ORC_2026-11-21_2050-CT.md`. Directive files are records and are never edited.
- `specs/001-identity-names/research.md` line 11 also says "first scaffold task". It belongs to spec 001's own plan, so it is out of scope here.
- T121 and `plan.md` lines 134-135 cite spec 001's task numbers in text that is explicitly about spec 001's tasks, so they read correctly.

## S11. Finish

- **S11.1** Whole-PR check, run on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".github/workflows/ci.yml crates/meep-storage/Cargo.toml docs/decisions/FOUND-14.md docs/decisions/LOG-01.md docs/decisions/PLAN-15.md docs/directives/Meep-Directive-ORC_2026-11-28_2340-CT.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/research.md specs/002-foundation/tasks.md " ] \
  && bash .github/scripts/guard.sh
  ```
- **S11.2** Open the PR as a draft, titled `Docs: stale-text cleanup (C1-C10; LOG-01, T124, T125, FOUND-14, PLAN-15)`. Its body lists:
  - every instruction ID with its Accept-when command and raw output
  - every Deviation
- **S11.3** Wait for `all-green`. Then **stop and report to the orchestrator** (stop point in the standing rules). Don't mark the PR ready.
- **S11.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report. Don't merge.
