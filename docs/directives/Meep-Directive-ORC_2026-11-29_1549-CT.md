# Meep-Directive-ORC_2026-11-29_1549-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `docs/owner-decision-records` off `main`: decision records for owner answers that so far live only in chat (process-log item PL-08) |
| Expected head | `main` at `af042db` (#57 merged; it touches none of this directive's files). If `main` has moved, run `git diff --name-only af042db origin/main`. #56 (guard, SEC-06) touches none of them either. Continue only if none of the files this directive names changed; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** sending this records owner answers already given in chat:
- **D2-A** (2026-11-27): no vendor co-author trailers and no "Generated with" lines
- **D3-A** (2026-11-27): the orchestrator session is the primary driver
- **D4-A** (2026-11-27): model and effort for the orchestrator and builders
- **D5-A** (2026-11-27): the incident exception to the no-change window
- **PL-01 B** (2026-11-27): builders stop at draft plus `all-green`, and the orchestrator marks the PR ready
- **D14-A** (2026-11-28): history rewrite to remove personal data
- **D15-A** (2026-11-28): read-only key proof before a read-write open
- **D17-A** (2026-11-29): JSON type of detail values in the hashed change-log body
- **D19-A** (2026-11-29): the 22:00-07:00 CT no-change window itself
- **D20-A** (2026-11-29): every merge needs the owner's go, and one go covers one pull request

The records use the existing prefixes ENG, COMMIT and PLAN. No new prefix is needed.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_1549-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the A6 report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text. Everything outside an EXACT block is instruction, not content.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A). No local paths in any file, commit, PR title, PR body or comment; use `<repo>` instead. CI's guard (SEC-06) scans the PR title and body, and each body edit re-runs CI, so make all body edits in one save.
- Don't install anything.
- **History note:** `main` was rewritten on 2026-11-28 (owner decision D14-A). Branch only from the current `origin/main`.

## Verified facts (orchestrator, `main` at `695996a`, 2026-11-29 15:49 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `docs/decisions/` has `ENG-03.md` and no other ENG record. ENG-01 and ENG-02 are taken: the repo cites them (the spec's engineering rules, and the `ci.yml` header). Nothing in the repo uses `ENG-04`, `ENG-05` or `ENG-06`.
- F2. Nothing under `docs/` or `specs/` (outside `docs/directives/`) records the 22:00-07:00 no-change window, D2-A to D5-A, PL-01 B, D14-A, D15-A or D17-A.
- F3. The `docs/decisions/README.md` index row for ENG-03 is line 79 and starts `| [ENG-03](ENG-03.md) |`.
- F4. `COMMIT-ID.md`, `PLAN-17.md` and `PLAN-20.md` each have a `- **Owner:**` line as line 6, followed by a blank line and `## Decision`. `COMMIT-ID.md` item 3 reads `No history rewrite.`; ENG-06 item 6 states how the two relate.
- F5. `crates/meep-core/tests/change_log_entry.rs` exists on `main` (#55), and `Store::open`'s read-only proof is on `main` (#54).
- F6. D18-A needs no record here: #56 adds SEC-06 item 3 for it. D16-A is already in SEC-06 item 2.

---

## S0. Record

- **S0.1** Create branch `docs/owner-decision-records` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md && bash .github/scripts/guard.sh`

## S1. New ENG records

- **S1.1** Create `docs/decisions/ENG-04.md` with exactly the EXACT text.

  EXACT:
  ```
  # ENG-04: No-change window and incident exception

  - **ID:** ENG-04
  - **Status:** Confirmed
  - **Date:** 2026-11-27
  - **Owner:** Owner (D19-A for the window, 2026-11-29; D5-A for the exception, 2026-11-27)
  - **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answer given in chat

  ## Decision

  1. Nothing reaches `main` between 22:00 and 07:00 US Central time: no merges and no pushes. Work on branches and draft pull requests may go on.
  2. Exception (D5-A): stabilizing an active incident, by a revert or by switching a feature off, may reach `main` inside the window, and only with the owner's explicit go for that change.

  ## Why

  A quiet period keeps unattended changes out of `main` overnight. The exception keeps a way to stop an active incident.
  ```
- **S1.2** Create `docs/decisions/ENG-05.md` with exactly the EXACT text.

  EXACT:
  ```
  # ENG-05: Orchestration roles and the builder stop point

  - **ID:** ENG-05
  - **Status:** Confirmed
  - **Date:** 2026-11-27
  - **Owner:** Owner (D3-A, D4-A and PL-01 B, 2026-11-27; D20-A, 2026-11-29)
  - **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answers given in chat

  ## Decision

  1. **Primary driver (D3-A).** An orchestrator session is the primary driver of v1.0. It plans, writes directives (STD-02), starts builder sessions, verifies their work, and brings decisions to the owner. The planning chat keeps postmortems, research and the standards documents. Codex is the adversarial reviewer. The owner keeps oversight.
  2. **Builder stop point (PL-01 B).** A builder session opens its pull request as a draft and stops when `all-green` passes. The orchestrator then marks it ready for review (CLAUDE.md rule 11), which starts the Codex review. The builder then fixes or answers every review thread.
  3. **Models (D4-A).** The orchestrator runs on the most capable model at high effort; builder sessions run on Sonnet. The owner sets effort in the app.
  4. **Merge go (D20-A).** Every merge to `main` needs the owner's explicit go, and one go covers one pull request.

  ## Why

  One place plans and verifies the work, and builders never mark their own work ready. Moving the ready step to the orchestrator also moves the start of the AI review there.

  ## Notes

  STD-02 section 2 still describes the roles from before D3-A; updating it is a separate change.
  ```
- **S1.3** Create `docs/decisions/ENG-06.md` with exactly the EXACT text.

  EXACT:
  ```
  # ENG-06: History rewrite to remove personal data (2026-11-28)

  - **ID:** ENG-06
  - **Status:** Confirmed
  - **Date:** 2026-11-28
  - **Owner:** Owner (D14-A, 2026-11-28)
  - **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answer given in chat

  ## Decision

  1. A tracked file in public history held a local file-system path that included the operating-system account name (CLAUDE.md rule 9). The owner chose to rewrite history rather than fix forward.
  2. The rewrite changed that one line in every commit that held it and kept every other commit as it was, so their signatures survive; rewritten commits lost theirs. `main` moved from `0d99da0` to `f118ffc`. Branch protection was lifted only for the push and then restored unchanged.
  3. GitHub Support was asked to remove the old commits that pull request references still held, and their cached views.
  4. From then on, no branch created before `f118ffc` is ever pushed. Work on such a branch is recreated from the current `main`.
  5. Text removed this way can survive in a pull request description's edit history. Such revisions are deleted by hand.
  6. This leaves COMMIT-ID item 3 unchanged: that item is about commit identity metadata.

  ## Follow-up

  SEC-06 makes CI fail on such paths in tracked files and in pull request text.
  ```
- **Accept when:**
  ```
  for r in ENG-04 ENG-05 ENG-06; do f=docs/decisions/$r.md; [ "$(sed -n 1p $f | cut -d: -f1)" = "# $r" ] && grep -q "^- \*\*ID:\*\* $r$" $f && grep -q '^- \*\*Status:\*\* Confirmed$' $f || { echo "bad $r"; exit 1; }; done \
  && grep -q 'between 22:00 and 07:00 US Central time' docs/decisions/ENG-04.md \
  && grep -q '^2\. \*\*Builder stop point (PL-01 B).\*\*' docs/decisions/ENG-05.md \
  && grep -q '^4\. \*\*Merge go (D20-A).\*\*' docs/decisions/ENG-05.md \
  && grep -q 'moved from `0d99da0` to `f118ffc`' docs/decisions/ENG-06.md
  ```

## S2. Index rows

- **S2.1** In `docs/decisions/README.md`, insert the three EXACT rows as new lines right after the row that starts `| [ENG-03](ENG-03.md) |`.

  EXACT:
  ```
  | [ENG-04](ENG-04.md) | No-change window 22:00-07:00 CT; incident stabilization only with the owner's explicit go | Confirmed | 2026-11-27 |
  | [ENG-05](ENG-05.md) | Orchestrator is the primary driver; builders stop at draft plus all-green; model policy; one owner go per merge | Confirmed | 2026-11-27 |
  | [ENG-06](ENG-06.md) | History rewrite of 2026-11-28 to remove personal data; never push a pre-rewrite branch | Confirmed | 2026-11-28 |
  ```
- **Accept when:** `grep -A3 '^| \[ENG-03\](ENG-03.md) |' docs/decisions/README.md | sed -n '2p;3p;4p' | cut -d'|' -f2 | tr -d ' ' | tr '\n' ' ' | grep -qx '\[ENG-04\](ENG-04.md) \[ENG-05\](ENG-05.md) \[ENG-06\](ENG-06.md) '`

## S3. Update lines on existing records

- **S3.1** In `docs/decisions/COMMIT-ID.md`, insert the EXACT line as a new line right after the `- **Owner:**` line.

  EXACT:
  ```
  - **Update 2026-11-27 (owner, D2-A):** commits and pull requests carry no vendor co-author trailers and no "Generated with" lines. Earlier commits that carry such a trailer are kept; history is not rewritten for them. A committed setting and a CI check that enforce this are a separate, later change.
  ```
- **S3.2** In `docs/decisions/PLAN-17.md`, insert the EXACT line as a new line right after the `- **Owner:**` line.

  EXACT:
  ```
  - **Update 2026-11-29 (owner, D17-A):** in the hashed entry body, each `details` value is a JSON string that holds the detail's canonical stored text, so `format_version` 1 is `"1"`, not `1`. Known-answer tests in `crates/meep-core/tests/change_log_entry.rs` fix the format (#55); changing it would break every existing chain.
  ```
- **S3.3** In `docs/decisions/PLAN-20.md`, insert the EXACT line as a new line right after the `- **Owner:**` line.

  EXACT:
  ```
  - **Update 2026-11-28 (owner, D15-A):** a refused unlock must leave a store and its log as they were. `Store::open` proves the key on a read-only connection before any read-write open (T028, #54). Until that landed, the owner accepted at the #51 merge that a refused read-write open could checkpoint or remove the log beside the store.
  ```
- **Accept when:**
  ```
  sed -n 7p docs/decisions/COMMIT-ID.md | grep -q '^- \*\*Update 2026-11-27 (owner, D2-A):\*\*' \
  && sed -n 7p docs/decisions/PLAN-17.md | grep -q '^- \*\*Update 2026-11-29 (owner, D17-A):\*\*' \
  && sed -n 7p docs/decisions/PLAN-20.md | grep -q '^- \*\*Update 2026-11-28 (owner, D15-A):\*\*' \
  && for f in COMMIT-ID PLAN-17 PLAN-20; do [ "$(git diff --numstat origin/main -- docs/decisions/$f.md | cut -f1,2)" = "$(printf '1\t0')" ] || { echo "bad $f"; exit 1; }; done
  ```

## S4. Finish

- **S4.1** Whole-PR check on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = "docs/decisions/COMMIT-ID.md docs/decisions/ENG-04.md docs/decisions/ENG-05.md docs/decisions/ENG-06.md docs/decisions/PLAN-17.md docs/decisions/PLAN-20.md docs/decisions/README.md docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md " ] \
  && bash .github/scripts/guard.sh
  ```
- **S4.2** Open the PR as a draft, titled `Docs: owner decision records (ENG-04 to ENG-06; D2-A, D15-A, D17-A updates)`. Its body lists every instruction ID with its Accept-when command and raw output, and every Deviation.
- **S4.3** Wait for `all-green` on the latest run. Then **stop and report to the orchestrator** (stop point in the standing rules). Don't mark the PR ready.
- **S4.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report with the thread count. Don't merge.

## Not included

- D1 (the #45 amendment, answered 3A): it shaped one PR, and that PR and its directive record the result.
- D16-A and D18-A: recorded in SEC-06 (#53 and #56).
- Enforcing D2-A in code (a committed attribution setting and a CI identity check): its own later PR.
- STD-02 section 2 roles (PL-09): its own standards change.
