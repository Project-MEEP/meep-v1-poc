# Meep-Directive-ORC_2026-11-29_1855-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `ci/commit-identity` off `main`: enforce owner decision D2-A (COMMIT-ID). This adds a committed Claude Code setting that turns attribution off, and a CI check that fails a pull request whose new commits, title or body carry a co-author trailer, a "Generated with <AI tool>" line or an AI session link. |
| Expected head | `main` at `fb62af2` (#59 merged). If `main` has moved, run `git diff --name-only fb62af2 origin/main`. Continue only if none of `.github/workflows/ci.yml`, `.claude/settings.json`, `.claude/README.md` or `docs/decisions/COMMIT-ID.md` changed; otherwise stop and report. |
| Supersedes | Nothing. Carries out the "separate, later change" named in the COMMIT-ID update of 2026-11-27 (owner D2-A). |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner gave the go for this PR on 2026-11-29. D2-A is Confirmed: commits and pull requests carry no vendor co-author trailers and no "Generated with" lines, and earlier commits are kept. Four details are the orchestrator's reversible choices (H-01). They are told to the owner in the merge ask:
- **Every co-author trailer fails**, not only a vendor's, because the repository has one human author. Mentioning the trailer in the middle of a line is fine; only a line that starts with it fails.
- **AI session links** (the claude.ai session URL that cloud sessions add) fail too, because they carry the same attribution.
- **No author or committer email check.** COMMIT-ID item 1 allows the owner's alias email in metadata, and an allowlist would need that email in a file or a repository variable. The guard already keeps addresses out of file contents.
- **Only new commits are read:** the pull request's `base..head` range, or `HEAD` alone on a push to `main`. 46 commits already on `main` carry a trailer, and history is not rewritten (COMMIT-ID item 3).

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_1855-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex:
  - Fix a finding only if the fix is under 20 lines and has a test (a probe case). Otherwise answer the thread and stop.
  - Every thread must end up fixed or answered (CLAUDE.md rule 11).
  - Confirm that with the GraphQL `reviewThreads` count, and put the count in your report.
- **Keep your turn going while you wait** for CI or Codex: poll every 60 seconds. Never end a turn while saying you are waiting.
- **EXACT** blocks and the S5 probe script land with the Write or Edit tool, never through shell command text: they hold octal escapes and quoting that shell command lines can change.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- **The new check reads this PR's own commits, title and body.** No commit message and no line of the PR body may start with a co-author trailer or name an AI tool in a "Generated with" line (owner D2-A). Paste the probe output as it is: it prints only labels such as `<co-author trailer>`.
- Synthetic data only. **Never write a real local path, a real email address or a secret-looking value** in any file, commit, PR title, PR body or comment; use `<repo>`. CI scans the PR title and body, and each body edit re-runs CI, so make body edits in one save.
- Don't install anything.

## Verified facts (orchestrator, `main` at `fb62af2`, 2026-11-29 18:55 CT)

- F1. The Claude Code settings reference (code.claude.com, "Git and attribution", read 2026-11-29):
  - `attribution` takes an object with `commit` and `pr` strings and a `sessionUrl` Boolean.
  - An empty `commit` or `pr` hides that part, and `sessionUrl: false` drops the session link.
  - `attribution: false` needs v2.1.281 or later. Earlier versions reject it and skip the whole settings file, so the reference advises empty strings plus `sessionUrl: false` for a file that older versions also read.
  - `includeCoAuthoredBy` has been deprecated since v2.0.62, and Claude Code ignores it once `attribution.commit` or `attribution.pr` is set.
- F2. `.claude/settings.json` (tracked) has a single top-level key, `permissions`, which opens on line 2. `.claude/settings.local.json` is git-ignored.
- F3. `.github/workflows/ci.yml`:
  - The `agent-rules` job ends just before `  codeql:` (line 197).
  - The `all-green` `needs:` list is line 258.
  - Jobs that read the PR pass only `PR_NUMBER` and `GH_TOKEN`, and `guard.sh` check 6 fetches the title and body with `gh api` (the PL-21 lesson).
  - `ai-security-review` passes `BASE_SHA` and `HEAD_SHA` from the event. They are commit hashes, not PR-controlled text.
- F4. `docs/decisions/COMMIT-ID.md` line 7 is the D2-A update, which ends `are a separate, later change.`
- F5. Measured by the orchestrator in a scratch worktree at `fb62af2` on Windows (Git Bash):
  - The S5 probe passes 16 of 16 with the S1 script and fails 16 of 16 without it.
  - The script passes on `89d6601^..origin/main`, the 8 squash merges #52 to #59 (`commit-identity: clean (8 commits)`).
  - On all of `origin/main` it fails, with 92 masked hits from the old commits, so it does read real trailers.
  - With S1 to S4 applied and staged, these all pass: `guard.sh`, `check-agent-rules-sync.sh`, `check-forbid-unsafe.sh`, `check-logging.sh`, `check-sec05.sh` and the new script.

**Hints to check, not facts:**

- H1. Locally, `check-release-features.sh` failed for the orchestrator, but only because the vendored OpenSSL build didn't work with Git Bash's perl. This PR changes no Rust or Cargo file. Run it if your shell can build OpenSSL, otherwise report it as not run locally, and rely on the CI `release-features` job. Also, `check-forbid-unsafe.sh` calls `jq`. In a shell without `jq` it prints `jq: command not found` and still says `clean`, because its checks 1 and 2 then read nothing. If that happens, report it as not run locally and rely on the CI `forbid-unsafe` job.
- H2. With `fetch-depth: 0`, `actions/checkout` should create `origin/main` on push runs, so the no-argument default `origin/main..HEAD` works there. Check the push run's `commit-identity` log. It should read the PR's commits on a feature-branch push, and `(1 commits)` would mean the range came out empty.

---

## S0. Record

- **S0.1** Create branch `ci/commit-identity` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_1855-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_1855-CT.md && bash .github/scripts/guard.sh`

## S1. The check script

- **S1.1** Create `.github/scripts/check-commit-identity.sh` with the EXACT content, using the Write tool, and make it executable (`git update-index --chmod=+x` after `git add`).

  EXACT:
  ```
  #!/usr/bin/env bash
  # COMMIT-ID, owner D2-A: the commits a pull request adds, and its title and body, carry no
  # co-author trailer, no "Generated with <AI tool>" line and no AI session link. Earlier commits on
  # main that carry one are kept (no history rewrite), so only the new range is read.
  # Run from the repository root. Usage: check-commit-identity.sh [<rev-list range>]
  #   With no argument: BASE_SHA..HEAD_SHA when both are set (the pull_request event), otherwise
  #   origin/main..HEAD. When that range is empty (a push to main itself), HEAD alone is read.
  #   PR_NUMBER set: the title and body are fetched here with the job's read-only token, so they
  #   never appear in the workflow log. PR_TEXT stands in for them in local tests.
  # Hits print as the short commit hash and the kind of line, never the line itself.
  set -u
  fail=0

  attr_re='^[[:space:]]*co-authored-by:|generated (with|by) \[?(claude|copilot|codex|chatgpt|gemini|cursor)|noreply@anthropic[.]com|claude[.]ai/code/session'
  attr_kind() {
    case "$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')" in
      *co-authored-by:*) echo "<co-author trailer>" ;;
      generated*) echo "<generated-with line>" ;;
      *noreply@*) echo "<vendor address>" ;;
      *) echo "<AI session link>" ;;
    esac
  }
  scan_text() { # stdin: text; $1: label printed before each kind
    grep -aEio -- "$attr_re" | while IFS= read -r m; do printf '%s: %s\n' "$1" "$(attr_kind "$m")"; done
  }

  if [ $# -ge 1 ]; then
    range=$1
  elif [ -n "${BASE_SHA:-}" ] && [ -n "${HEAD_SHA:-}" ]; then
    range="$BASE_SHA..$HEAD_SHA"
  else
    range="origin/main..HEAD"
  fi
  if ! commits=$(git rev-list "$range" 2>/dev/null); then
    echo "FAIL: cannot list the commits in $range"; exit 1
  fi
  [ -n "$commits" ] || commits=$(git rev-parse HEAD)

  hits=$(for c in $commits; do
      git log -1 --format=%B "$c" | scan_text "$(git rev-parse --short "$c")"
    done | awk '!seen[$0]++')
  if [ -n "$hits" ]; then
    echo "FAIL: attribution in a commit message (COMMIT-ID, D2-A):"; echo "$hits"; fail=1
  fi

  if [ -n "${PR_NUMBER:-}" ]; then
    if ! PR_TEXT=$(gh api "repos/${GITHUB_REPOSITORY}/pulls/${PR_NUMBER}" --jq '.title, (.body // "")' 2>/dev/null); then
      echo "FAIL: could not read the pull request title and body"; fail=1
    fi
  fi
  if [ -n "${PR_TEXT:-}" ]; then
    prhits=$(printf '%s\n' "$PR_TEXT" | scan_text "pull request" | awk '!seen[$0]++')
    if [ -n "$prhits" ]; then
      echo "FAIL: attribution in the pull request title or body (COMMIT-ID, D2-A):"; echo "$prhits"; fail=1
    fi
  fi

  n=$(printf '%s\n' "$commits" | wc -l | tr -d ' ')
  [ "$fail" -eq 0 ] && echo "commit-identity: clean ($n commits)"
  exit "$fail"
  ```

## S2. The CI job

- **S2.1** In `.github/workflows/ci.yml`, insert the EXACT block right before the line `  codeql:`, so it follows the `agent-rules` job. Its last line is blank, which keeps one blank line between jobs.

  EXACT:
  ```
    commit-identity:
      name: commit-identity
      runs-on: ubuntu-latest
      # COMMIT-ID, owner D2-A: no co-author trailer, "Generated with" line or AI session link in the
      # commits a pull request adds or in its title and body. Only commit hashes and the PR number
      # reach the step environment; the script fetches the title and body itself.
      permissions:
        contents: read
        pull-requests: read
      steps:
        - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
          with:
            fetch-depth: 0
            persist-credentials: false
        - run: bash .github/scripts/check-commit-identity.sh
          env:
            GH_TOKEN: ${{ github.token }}
            PR_NUMBER: ${{ github.event.pull_request.number }}
            BASE_SHA: ${{ github.event.pull_request.base.sha }}
            HEAD_SHA: ${{ github.event.pull_request.head.sha }}

  ```
- **S2.2** In the `all-green` job, replace the `needs:` line with the EXACT line. The only change is that `commit-identity` is added after `agent-rules`.

  EXACT:
  ```
      needs: [guard, lint, deps, unit, build-windows, release-features, forbid-unsafe, ai-security-review, agent-rules, commit-identity, codeql, acceptance-domain, acceptance-web]
  ```

## S3. The setting

- **S3.1** In `.claude/settings.json`, insert the EXACT lines right after the opening `{` on line 1, before `  "permissions": {`. Change nothing else.

  EXACT:
  ```
    "attribution": {
      "commit": "",
      "pr": "",
      "sessionUrl": false
    },
  ```
- **S3.2** At the end of `.claude/README.md`, add one blank line and then the EXACT paragraph.

  EXACT:
  ```
  `attribution` turns off the co-author trailer, the pull request attribution line and the session link that Claude Code adds by default (owner D2-A, COMMIT-ID). It sets empty strings and `sessionUrl: false` rather than `"attribution": false`, because Claude Code versions before v2.1.281 reject `false` and skip the whole file. The `commit-identity` CI job enforces the same rule whichever tool made the commit.
  ```

## S4. The record

- **S4.1** In `docs/decisions/COMMIT-ID.md`, insert the EXACT line right after line 7 (the D2-A update that ends `are a separate, later change.`). Change nothing else.

  EXACT:
  ```
  - **Update 2026-11-29 (D2-A enforcement):** `.claude/settings.json` turns off Claude Code's commit and pull request attribution, and the CI job `commit-identity` (`.github/scripts/check-commit-identity.sh`) fails a pull request whose new commits, title or body carry a co-author trailer, a "Generated with <AI tool>" line or an AI session link. Commits already on `main` are not read.
  ```

## S5. Accept when

- **S5.1** Write the EXACT probe script with the Write tool to a file **outside the repository**, for example in your session's scratch folder. From the repository root, run `bash <that file> .github/scripts/check-commit-identity.sh`. It must end with `passed=16 failed=0`. It builds throwaway commit objects with `git commit-tree`, so HEAD, the index and the working tree don't change. Put its full output in the PR body.

  EXACT:
  ```
  #!/usr/bin/env bash
  # Usage: probe-cid.sh <candidate check-commit-identity.sh>, from the repo root. Builds throwaway
  # commit objects with git commit-tree (HEAD, the index and the working tree are not touched).
  # Vendor strings are built at run time, so this script holds no literal address or trailer.
  s="$1"; pass=0; failn=0
  ok() { echo "ok:   $1"; pass=$((pass+1)); }
  bad() { echo "BAD:  $1"; failn=$((failn+1)); }
  g() { git -c user.name=bob -c user.email=bob@example.com "$@"; }
  base=$(git rev-parse HEAD)
  mk() { printf '%s\n' "$2" | g commit-tree "$1^{tree}" -p "$1"; }
  co="Co-Authored-By"; addr="noreply@""anthropic.com"; gen="Generated with [Cla""ude Code]"
  sess="https://claude.ai/code/""session_zz"
  expect() { # $1 label, $2 flag|clean, $3 expected kind or "", then the command
    local label=$1 want=$2 kind=$3; shift 3
    out=$("$@" 2>&1); rc=$?
    if [ "$want" = flag ]; then
      if [ "$rc" -eq 1 ] && printf '%s' "$out" | grep -qF -- "$kind" && ! printf '%s' "$out" | grep -qiF -e "$addr" -e "claude code" -e "session_zz"; then ok "flagged, masked: $label"
      else bad "expected flag: $label rc=$rc"; printf '%s\n' "$out" | tail -3; fi
    else
      if [ "$rc" -eq 0 ]; then ok "clean: $label"; else bad "expected clean: $label"; printf '%s\n' "$out" | tail -3; fi
    fi
  }
  c1=$(mk "$base" "$(printf 'Plain subject (T001)\n\nBody text.')")
  expect "plain commit" clean "" bash "$s" "$base..$c1"
  c2=$(mk "$c1" "$(printf 'Subject\n\nBody.\n\n%s: Claude <%s>' "$co" "$addr")")
  expect "co-author trailer" flag "<co-author trailer>" bash "$s" "$base..$c2"
  c3=$(mk "$base" "$(printf 'Subject\n\n\360\237\244\226 %s(https://claude.com/claude-code)' "$gen")")
  expect "generated-with line" flag "<generated-with line>" bash "$s" "$base..$c3"
  c4=$(mk "$base" "$(printf 'Subject\n\n%s' "$sess")")
  expect "session link" flag "<AI session link>" bash "$s" "$base..$c4"
  c5=$(mk "$base" "$(printf 'Subject\n\n   co-authored-by: Someone <someone@example.com>')")
  expect "indented lower-case trailer" flag "<co-author trailer>" bash "$s" "$base..$c5"
  c6=$(mk "$base" "$(printf 'Subject\n\nThe check rejects %s: trailers and "Generated with" lines.\n\nSigned-off-by: bob <bob@example.com>' "$co")")
  expect "mid-line mention and Signed-off-by" clean "" bash "$s" "$base..$c6"
  m=$(printf 'Merge branch main into feature\n' | g commit-tree "$c1^{tree}" -p "$c1" -p "$base")
  expect "merge commit" clean "" bash "$s" "$base..$m"
  expect "trailer two commits back" flag "<co-author trailer>" bash "$s" "$base..$(mk "$c2" "Later fix")"
  expect "BASE_SHA and HEAD_SHA" flag "<co-author trailer>" env BASE_SHA="$base" HEAD_SHA="$c2" bash "$s"
  expect "BASE_SHA and HEAD_SHA, clean" clean "" env BASE_SHA="$base" HEAD_SHA="$c1" bash "$s"
  expect "empty range reads HEAD" clean "" bash "$s" "HEAD..HEAD"
  out=$(bash "$s" "HEAD..HEAD"); printf '%s' "$out" | grep -qF '(1 commits)' && ok "empty range counted HEAD" || bad "empty range: $out"
  expect "unknown range" flag "FAIL: cannot list" bash "$s" "zz-no-such-ref..HEAD"
  expect "PR text generated line" flag "pull request: <generated-with line>" env PR_TEXT="$(printf 'Title\n\n%s' "$gen")" bash "$s" "$base..$c1"
  expect "PR text trailer" flag "pull request: <co-author trailer>" env PR_TEXT="$(printf 'Title\n%s: x <%s>' "$co" "$addr")" bash "$s" "$base..$c1"
  expect "PR text clean" clean "" env PR_TEXT="$(printf 'Title\n\nNo attribution here; see D2-A.')" bash "$s" "$base..$c1"
  echo "passed=$pass failed=$failn"
  ```
- **S5.2** Two-sided (PL-18): run the same probe once with a path that doesn't exist (`bash <that file> .github/scripts/no-such.sh`). It must end with `passed=0 failed=16`. Put that last line in the PR body.
- **S5.3** Also run:
  ```
  bash .github/scripts/check-commit-identity.sh "89d6601^..origin/main" \
  && ! bash .github/scripts/check-commit-identity.sh origin/main >/dev/null \
  && bash .github/scripts/check-commit-identity.sh \
  && node -e "const a=JSON.parse(require('fs').readFileSync('.claude/settings.json','utf8')).attribution; if (a.commit !== '' || a.pr !== '' || a.sessionUrl !== false) process.exit(1)" \
  && grep -qF 'agent-rules, commit-identity, codeql' .github/workflows/ci.yml \
  && [ "$(grep -c 'check-commit-identity.sh' .github/workflows/ci.yml)" -eq 1 ] \
  && ! grep -nE '\$\{\{ *github\.event\.pull_request\.(title|body)' .github/workflows/ci.yml \
  && grep -q '^- \*\*Update 2026-11-29 (D2-A enforcement):\*\*' docs/decisions/COMMIT-ID.md \
  && for f in .github/scripts/check-*.sh .github/scripts/guard.sh; do echo "== $f"; bash "$f" || exit 1; done \
  && [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".claude/README.md .claude/settings.json .github/scripts/check-commit-identity.sh .github/workflows/ci.yml docs/decisions/COMMIT-ID.md docs/directives/Meep-Directive-ORC_2026-11-29_1855-CT.md " ]
  ```
  If `node` isn't on your PATH, check the three `attribution` values by reading the file, and report that under Deviations. For `check-release-features.sh`, see H1. If it fails only on the local OpenSSL build, report it as not run locally rather than as a failure.
- **S5.4** After the push:
  - The `pull_request` run's `commit-identity` log ends with `commit-identity: clean (N commits)`, where N is this PR's commit count.
  - Its step environment shows `PR_NUMBER`, `BASE_SHA` and `HEAD_SHA`, and no title or body.
  - Report the push run's line too (H2).

## S6. Finish

- **S6.1** Open the PR as a draft, titled `CI: commit identity check and attribution setting (COMMIT-ID, D2-A)`. Its body lists every instruction ID with its Accept-when command and raw output, every Deviation, and the four orchestrator choices from the header. Make it one save.
- **S6.2** Wait for `all-green` on the latest run, keeping your turn going. Then **stop and report to the orchestrator** (the stop point). Don't mark the PR ready.
- **S6.3** When the orchestrator says the PR is ready, wait for both Codex reviews (poll every 60 seconds, up to 30 minutes, keeping your turn going). Handle each thread under the standing rules, and re-run the S5.1 probe after any fix. Then send the A6 report with the thread count. Don't merge.
