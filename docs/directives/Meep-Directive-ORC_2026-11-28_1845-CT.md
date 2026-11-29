# Meep-Directive-ORC_2026-11-28_1845-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `ci/local-path-guard` off `main`: a guard check for local user paths in tracked files and in PR text, and its record SEC-06 |
| Expected head | `main` at `89d6601` (#52 merged). If `main` has moved, run `git diff --name-only 89d6601 origin/main`. Continue only if none of the files this directive names changed; otherwise stop and report. |
| Supersedes | Nothing. Replaces the orchestrator's unsent local-path-guard draft. |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** sending this records the owner's answer **D16-A** (2026-11-28, in chat), which was given on the full plan: a check in tracked files plus the same check on the PR title and body, with CI also running when a PR is edited.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-28_1845-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a test or a check command; otherwise answer the thread and stop. Then send the A6 report.
- **EXACT** blocks land verbatim. Everything outside an EXACT block is instruction, not content. Copy EXACT blocks with a file tool, not through a shell command line, because shells can collapse doubled backslashes (`\\`), and this directive's EXACT blocks contain them.
- Change only what each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A). Synthetic data only.
- **Never write a local path that names a real account** in any file, commit, PR title, PR body or comment. Cut such paths from pasted output and use `<repo>` instead. Once S3 lands, CI enforces this for this PR's own title and body.
- **PR body edits re-run CI** once S3 is pushed (that is the point of D16-A). Make your body edits in as few saves as you can, and wait for `all-green` after the last one.
- Don't install anything.
- **History note:** `main` was rewritten on 2026-11-28 (owner decision D14-A). Branch only from the current `origin/main`.

## Verified facts (orchestrator, `main` at `89d6601`, 2026-11-28 18:45 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `.github/scripts/guard.sh` is 37 lines with four numbered checks (1 `data/`, 2 images and PDFs, 3 secrets, 4 emails). Checks 3 and 4 scan `$scan`, which is every tracked file except `.github/scripts/guard.sh` and `.github/workflows/ci.yml`. Line 36 is `[ "$fail" -eq 0 ] && echo "guard: clean"` and line 37 is `exit "$fail"`.
- F2. In `.github/workflows/ci.yml`, lines 5-8 are:
  ```
  on:
    push:
    pull_request:
      branches: [main]
  ```
  Lines 23-24 are the guard job's first step: `- name: Secret, data and personal-info guard` and `run: bash .github/scripts/guard.sh`. `all-green` lists `guard` in its `needs` and fails unless every listed job succeeds.
- F3. Baseline: every Windows `Users`-folder, `/home` and `/Users` path in tracked files uses the synthetic name `bob` or `alice` (`crates/meep-core/tests/panic_hook.rs`; directive 1315 lines 179-180). No tracked file has a Claude temp-folder or worktree path. The check in S2 passes on `main` today (dry run by the orchestrator).
- F4. `SEC-06` is unused: only SEC-01 to SEC-05 appear anywhere in the repo, and `docs/decisions/` has only `SEC-05.md`. `SEC` is in the prefix registry. In `docs/decisions/README.md`, the `SEC-05` index row is line 72.

---

## S0. Record

- **S0.1** Create branch `ci/local-path-guard` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_1845-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-28_1845-CT.md && bash .github/scripts/guard.sh`

## S1. Record SEC-06

- **S1.1** Create `docs/decisions/SEC-06.md` with exactly the EXACT text.

  EXACT:
  ```
  # SEC-06: Local user paths in the public repository

  - **ID:** SEC-06
  - **Status:** Confirmed
  - **Date:** 2026-11-28
  - **Owner:** Owner (D16-A, given on the full plan below)
  - **Source:** `docs/directives/Meep-Directive-ORC_2026-11-28_1845-CT.md`

  ## Decision

  1. CI's `guard` job fails when a tracked file holds a local user path: a Windows `Users`-folder path, a `/home` path or a `/Users` path that names an account, a Claude temp-folder path, or a Claude worktree path. Only the synthetic names `bob`, `alice` and `example`, and GitHub's `runner`, are allowed. Each hit is printed with the account name masked as `<name>`, so the CI log never repeats it.
  2. The same check runs on the pull request title and body. CI runs on the pull request events `opened`, `synchronize`, `reopened` and `edited`, so editing a title or body re-runs CI, and `all-green` (which needs `guard`) fails while a path is there. The title and body reach the script through `env`, never by interpolation into the script.

  ## Why

  On 2026-11-28 a local Windows path holding the OS account name was found in public history, in a file merged in #17. The owner had the history rewritten to remove it, and a copy also survived in a pull request description's edit history. Review had missed it; a mechanical check doesn't depend on someone noticing (CLAUDE.md rule 4).

  ## Consequences

  - Every pull request title or body edit re-runs the whole CI, including the AI review (about 10 minutes); the earlier run is cancelled.
  - GitHub keeps pull request description edit history, so a path caught after it was posted still needs that revision deleted by hand.
  - Synthetic test paths use one of the allowed names.
  ```
- **S1.2** In `docs/decisions/README.md`, insert the EXACT row as a new line right after the `SEC-05` row.

  EXACT:
  ```
  | [SEC-06](SEC-06.md) | Local user paths: guard fails on account-naming paths in tracked files and in pull request text | Confirmed | 2026-11-28 |
  ```
- **Accept when:** `grep -q '^- \*\*Status:\*\* Confirmed$' docs/decisions/SEC-06.md && grep -A1 '^| \[SEC-05\]' docs/decisions/README.md | sed -n 2p | grep -q '^| \[SEC-06\](SEC-06.md) |' && [ "$(git grep -c 'SEC-06.md' -- docs/decisions/README.md | cut -d: -f2)" -eq 1 ]`

## S2. Guard checks 5 and 6

- **S2.1** In `.github/scripts/guard.sh`, insert the EXACT block right before the line `[ "$fail" -eq 0 ] && echo "guard: clean"`. Use a file tool (standing rules): the block contains `[\\/]`, which must land with both backslashes.

  EXACT:
  ```

  # 5. Local user paths (CLAUDE.md rule 4, SEC-06): a Windows Users-folder, /home or /Users path
  #    that names an account, a Claude temp folder, or a Claude worktree path. Only the synthetic
  #    names bob, alice and example, and GitHub's runner, are allowed. Hits print with the name masked.
  path_re='([A-Za-z]:[\\/]Users[\\/]|/home/|/Users/)[A-Za-z0-9._-]+|AppData[\\/]Local[\\/]Temp[\\/]claude|[\\/][.]claude[\\/]worktrees[\\/]'
  allow_re='^([A-Za-z]:[\\/]Users[\\/]|/home/|/Users/)(bob|alice|example|runner)$'
  mask_paths() {
    grep -Eiv "$allow_re" | sed -E 's#(Users[\\/]|home/)[A-Za-z0-9._-]+#\1<name>#I'
  }
  paths=$(printf '%s\n' "$scan" | xargs -r -d '\n' grep -InEoi "$path_re" 2>/dev/null \
    | awk '{ i = index($0, ":"); rest = substr($0, i + 1); j = index(rest, ":"); print substr($0, 1, i + j - 1) "\t" substr(rest, j + 1) }' \
    | while IFS=$'\t' read -r where hit; do
        printf '%s\n' "$hit" | mask_paths | sed "s#^#$where: #"
      done || true)
  if [ -n "$paths" ]; then
    echo "FAIL: local user path found:"; echo "$paths"; fail=1
  fi

  # 6. The same check on the pull request title and body (SEC-06, owner D16-A). CI passes them in
  #    through env, never by interpolating them into the script.
  if [ -n "${PR_TITLE:-}${PR_BODY:-}" ]; then
    prpaths=$(printf '%s\n%s\n' "${PR_TITLE:-}" "${PR_BODY:-}" | grep -Eoi "$path_re" | mask_paths || true)
    if [ -n "$prpaths" ]; then
      echo "FAIL: local user path in the pull request title or body:"; echo "$prpaths"; fail=1
    fi
  fi
  ```
- **S2.2** Change nothing else in `guard.sh`. The probes below build their test paths with `printf` arguments on purpose: a literal one in this file would make the committed directive fail its own check.
- **Stop if:** `bash .github/scripts/guard.sh` fails on the tree with only S0-S2 applied. Report the masked output only.
- **Accept when** (run from the repository root; each block's output goes in the PR body):
  - Clean tree passes, and the backslashes landed: `bash .github/scripts/guard.sh && [ "$(grep -cF '[\\/]Users[\\/]' .github/scripts/guard.sh)" -eq 2 ]`
  - File probe. It must print `PASS file probe`. The probe file must not be committed.
    ```
    n=zed
    printf 'C:\134Users\134%s\134x\n/home/%s/x\n/Users/%s/x\n/home/bob/ok\nD:\134Users\134Runner\134ok\nAppData/Local/Temp/%s/x\nE:\134src\134.claude\134worktrees\134y\n' "$n" "$n" "$n" claude > zz_probe.md
    git add zz_probe.md
    out=$(bash .github/scripts/guard.sh); rc=$?
    git rm -q --cached zz_probe.md; rm -f zz_probe.md
    echo "$out"
    [ "$rc" -eq 1 ] && [ "$(printf '%s\n' "$out" | grep -c '^zz_probe.md:')" -eq 5 ] && ! printf '%s' "$out" | grep -q "$n" && echo "PASS file probe"
    ```
  - PR-text probe. It must print `PASS PR probe`.
    ```
    n=zed
    out=$(PR_TITLE=t PR_BODY="$(printf 'see C:\134Users\134%s\134repo\nfine /home/runner/work\n' "$n")" bash .github/scripts/guard.sh); rc=$?
    echo "$out"
    [ "$rc" -eq 1 ] && printf '%s' "$out" | grep -q 'pull request title or body' && ! printf '%s' "$out" | grep -q "$n" \
    && PR_TITLE=t PR_BODY='fine /home/runner/work' bash .github/scripts/guard.sh && echo "PASS PR probe"
    ```
  - `git status --porcelain` shows no `zz_probe.md`.

## S3. CI wiring (D16-A)

- **S3.1** In `.github/workflows/ci.yml`, insert the EXACT line right after the line `  pull_request:` (line 7), at the same indentation as `branches: [main]`.

  EXACT:
  ```
      types: [opened, synchronize, reopened, edited]
  ```
- **S3.2** In the `guard` job, insert the EXACT lines right after `        run: bash .github/scripts/guard.sh` (line 24), so they belong to the step `Secret, data and personal-info guard`.

  EXACT:
  ```
          env:
            PR_TITLE: ${{ github.event.pull_request.title }}
            PR_BODY: ${{ github.event.pull_request.body }}
  ```
- **S3.3** Change nothing else in the workflow.
- **Accept when:**
  ```
  sed -n 7,9p .github/workflows/ci.yml | grep -q '^    types: \[opened, synchronize, reopened, edited\]$' \
  && grep -A4 'name: Secret, data and personal-info guard' .github/workflows/ci.yml | grep -q 'PR_BODY: ${{ github.event.pull_request.body }}' \
  && [ "$(git diff --numstat origin/main -- .github/workflows/ci.yml | cut -f1,2)" = "$(printf '4\t0')" ] \
  && ! grep -nE 'run:.*github\.event\.pull_request\.(title|body)' .github/workflows/ci.yml
  ```

## S4. Finish

- **S4.1** Whole-PR check, run on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".github/scripts/guard.sh .github/workflows/ci.yml docs/decisions/README.md docs/decisions/SEC-06.md docs/directives/Meep-Directive-ORC_2026-11-28_1845-CT.md " ] \
  && bash .github/scripts/guard.sh && bash .github/scripts/check-sec05.sh && bash .github/scripts/check-logging.sh
  ```
- **S4.2** Open the PR as a draft, titled `CI: local user path guard for files and PR text (SEC-06, D16-A)`. Its body lists every instruction ID with its Accept-when command and raw output (with any real local path replaced by `<repo>`), and every Deviation.
- **S4.3** Wait for `all-green` on the latest run, which is the run after your last body edit. Confirm that the `guard` job log for the `pull_request` run contains `guard: clean`. Then **stop and report to the orchestrator** (stop point in the standing rules). Don't mark the PR ready.
- **S4.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report. Don't merge.
