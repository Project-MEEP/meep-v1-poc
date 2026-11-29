# Meep-Directive-ORC_2026-11-28_2025-CT

| Field | Value |
|---|---|
| Targets | PR #53, branch `ci/local-path-guard`. Addendum to `Meep-Directive-ORC_2026-11-28_1845-CT`. |
| Expected head | `378c947`. Stop if the PR head differs. |
| Supersedes | In 1845: the `mask_paths` function and check 6 in S2.1, the S3.2 `env` lines, and the last sentence of SEC-06 item 2 in S1.1, each only as replaced below. Everything else in 1845 stands. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 1845 directive and keeps D16-A as decided: PR text is still checked in the `guard` job, and CI still runs on `edited`.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-28_2025-CT#S<step>.<item>`.

## Standing rules

The 1845 standing rules apply unchanged, including landing EXACT blocks with a file tool (they contain `[\\/]`) and the stop point.

## Verified facts (orchestrator, PR head `378c947`)

- F1. **The defect:** GitHub prints a step's `env:` values in the public Actions log. Run 46207706639's `guard` log lists `PR_TITLE` and the whole `PR_BODY`. A body holding a real local path would be copied, unmasked, into a log that outlives the body edit, so the check's own masking would be pointless. No run so far leaked anything: the orchestrator searched all three #53 run logs for the account name and found 0 hits.
- F2. Hits for the temp-folder and worktree patterns print the matched text unmasked. Quoted in the PR body, that output trips check 6 on this PR itself. That is why the PR body currently masks two lines by hand.
- F3. The workflow-level `permissions` are `contents: read` only. Job-level `permissions` replace the workflow level entirely, so the `guard` job needs both `contents: read` and `pull-requests: read` to read the PR with `gh api`.
- F4. The orchestrator tested the replacements below on a copy of `guard.sh` at `378c947`:
  - the file probe gives 5 hits, 0 name leaks, and no unmasked temp-folder or worktree text
  - that output, re-scanned as PR text, is clean
  - a `PR_TEXT` probe fails and is masked
  - with a stub `gh`: a body holding a path fails, a clean body passes, and a failed fetch fails closed

---

## S0. Record

- **S0.1** The next commit on the branch adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_2025-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-28_2025-CT.md && bash .github/scripts/guard.sh`

## S1. Mask every hit (F2)

- **S1.1** In `.github/scripts/guard.sh`, replace the whole `mask_paths() { … }` function (from its first line through its closing `}`) with the EXACT block.

  EXACT:
  ```
  mask_paths() {
    grep -Eiv "$allow_re" | sed -E -e 's#(Users[\\/]|home/)[A-Za-z0-9._-]+#\1<name>#I' \
      -e 's#AppData[\\/]Local[\\/]Temp[\\/]claude#<claude-temp>#I' \
      -e 's#[\\/][.]claude[\\/]worktrees[\\/]#<claude-worktree>#I'
  }
  ```

## S2. PR text is fetched, never passed in env (F1, F3)

- **S2.1** In `.github/scripts/guard.sh`, replace check 6, from its `# 6.` comment line through the `fi` that closes it, with the EXACT block.

  EXACT:
  ```
  # 6. The same check on the pull request title and body (SEC-06, owner D16-A). CI passes only the
  #    pull request number; the title and body are fetched here with the job's read-only token, so
  #    they never appear in the workflow log. PR_TEXT stands in for them in local tests.
  if [ -n "${PR_NUMBER:-}" ]; then
    if ! PR_TEXT=$(gh api "repos/${GITHUB_REPOSITORY}/pulls/${PR_NUMBER}" --jq '.title, (.body // "")' 2>/dev/null); then
      echo "FAIL: could not read the pull request title and body"; fail=1
    fi
  fi
  if [ -n "${PR_TEXT:-}" ]; then
    prpaths=$(printf '%s\n' "$PR_TEXT" | grep -Eoi "$path_re" | mask_paths || true)
    if [ -n "$prpaths" ]; then
      echo "FAIL: local user path in the pull request title or body:"; echo "$prpaths"; fail=1
    fi
  fi
  ```
- **S2.2** In `.github/workflows/ci.yml`, replace the three lines that S3.2 of 1845 added (`env:`, `PR_TITLE: …`, `PR_BODY: …`) under the step `Secret, data and personal-info guard` with the EXACT lines, at the same indentation.

  EXACT:
  ```
          env:
            GH_TOKEN: ${{ github.token }}
            PR_NUMBER: ${{ github.event.pull_request.number }}
  ```
- **S2.3** In the `guard` job, insert the EXACT lines right after `    runs-on: ubuntu-latest` (the guard job's line, not any other job's).

  EXACT:
  ```
      permissions:
        contents: read
        pull-requests: read
  ```
- **S2.4** In `docs/decisions/SEC-06.md`, item 2, replace the sentence `The title and body reach the script through `env`, never by interpolation into the script.` with the EXACT sentence. Change nothing else in the file.

  EXACT:
  ```
  CI passes the script only the pull request number; the script reads the title and body itself with the job's read-only token, so they never appear in the workflow log, and never by interpolation into the script.
  ```
- **Stop if:** after you push, the `guard` job of the `pull_request` run fails with `could not read the pull request title and body`. Report the job log's masked output. Don't widen any other permission.

## S3. Accept when

Run from the repository root. Put each block's raw output in the PR body. Hand masking is no longer needed: the probe output is masked by the script.

- Clean tree, backslashes landed, and no PR text in env:
  ```
  bash .github/scripts/guard.sh \
  && [ "$(grep -cF '[\\/]Users[\\/]' .github/scripts/guard.sh)" -eq 2 ] \
  && grep -qF 's#AppData[\\/]Local[\\/]Temp[\\/]claude#<claude-temp>#I' .github/scripts/guard.sh \
  && ! grep -nE 'PR_TITLE|PR_BODY|pull_request\.(title|body)' .github/workflows/ci.yml .github/scripts/guard.sh \
  && grep -A4 'name: Secret, data and personal-info guard' .github/workflows/ci.yml | grep -q 'PR_NUMBER: ${{ github.event.pull_request.number }}' \
  && grep -A5 '^  guard:' .github/workflows/ci.yml | grep -q 'pull-requests: read' \
  && grep -q 'reads the title and body itself' docs/decisions/SEC-06.md
  ```
- File probe. It must print `PASS file probe`.
  ```
  n=zed
  printf 'C:\134Users\134%s\134x\n/home/%s/x\n/Users/%s/x\n/home/bob/ok\nD:\134Users\134Runner\134ok\nAppData/Local/Temp/%s/x\nE:\134src\134.claude\134worktrees\134y\n' "$n" "$n" "$n" claude > zz_probe.md
  git add zz_probe.md
  out=$(bash .github/scripts/guard.sh); rc=$?
  git rm -q --cached zz_probe.md; rm -f zz_probe.md
  echo "$out"
  [ "$rc" -eq 1 ] && [ "$(printf '%s\n' "$out" | grep -c '^zz_probe.md:')" -eq 5 ] && ! printf '%s' "$out" | grep -q "$n" \
  && printf '%s' "$out" | grep -q '<claude-temp>' && printf '%s' "$out" | grep -q '<claude-worktree>' \
  && PR_TEXT="$out" bash .github/scripts/guard.sh && echo "PASS file probe"
  ```
- PR-text probe. It must print `PASS PR probe`.
  ```
  n=zed
  out=$(PR_TEXT="$(printf 'title\nsee C:\134Users\134%s\134repo\n' "$n")" bash .github/scripts/guard.sh); rc=$?
  echo "$out"
  [ "$rc" -eq 1 ] && printf '%s' "$out" | grep -q 'pull request title or body' && ! printf '%s' "$out" | grep -q "$n" \
  && PR_TEXT='fine /home/runner/work' bash .github/scripts/guard.sh && echo "PASS PR probe"
  ```
- After the push, in the `pull_request` run's `guard` log, the step `Secret, data and personal-info guard` shows `PR_NUMBER` and no `PR_TITLE` or `PR_BODY`, and ends with `guard: clean`.

## S4. Finish

- **S4.1** Push and replace the hand-masked probe lines in the PR body with the fresh raw output. Add this directive's IDs with their output. Make all body edits in one save.
- **S4.2** Wait for `all-green` on the latest run. Then comment `@codex review` and `@codex security review` on the PR, so Codex reviews the new head.
- **S4.3** Handle Codex threads under the standing rules. Then send the A6 report covering 1845 and 2025, with every deviation. Don't merge.
