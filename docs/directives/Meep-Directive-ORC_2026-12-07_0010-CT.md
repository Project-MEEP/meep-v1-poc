# Meep-Directive-ORC_2026-12-07_0010-CT

| Field | Value |
|---|---|
| Targets | New branch `sec/sec07c-review-env` from `origin/main`. Wave SEC-07c of the secrets onboarding (owner start M-S1): item 5 and the AI review job's protections. Design: `Meep-WDP-SEC07_2026-12-06_2057-CT`, revisions 1 and 2 |
| Expected base | `origin/main` at `dc54d0c` (#122) or later. Check F1 to F3 first |
| Owner decisions | D140-A, D142-A, D143 (keep the token), M-S5 (SEC-07 confirmed), all 2026-12-06. Owner action before merge: the secret `CLAUDE_CODE_OAUTH_TOKEN` set in the `ai-review` environment (the owner pastes the value) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). The A5 check is self-checked; the replay is its evidence.

**What it does:** `environment: ai-review` on `ai-security-review`; `--setting-sources user` on the review action (a pull request's own `.claude/settings.json` and hooks never run where the token is: the pinned action's `parse-sdk-options.ts` otherwise loads user, project and local settings); a `review-path` job in `all-green` that fails a change to the AI review's path or the agent controls until the owner's label `review-path-owner-approved` is on the PR; CI re-runs on `labeled` and `unlabeled`; SEC-07 Confirmed with item 5, the D142-A controls and the D143 exception; shared rule 12 gains the never-add-the-label clause.

**This PR flags itself:** it changes `ci.yml`, so its own `review-path` job fails until the label is added. The owner's instruction of 2026-12-06 ("you do it") lets the orchestrator add the label on this PR only, recorded in the PR.

## Standing rules

- Apply the patches byte for byte with `git apply`. Tests before what they test. Change no other file. No trailers. No local paths or account names in commits or PR text. Don't dismiss alerts.

## Stop-if facts

- F1. `.github/scripts/check-review-path.sh` does not exist; `.github/workflows/ci.yml` has no `environment:` line and no `review-path` job.
- F2. `docs/decisions/SEC-07.md` has `- **Status:** Proposed` once.
- F3. The `CLAUDE.md` and `AGENTS.md` shared rules match (`bash .github/scripts/check-agent-rules-sync.sh`).

## S1. Test first

- **S1.1** Apply:

````diff
diff --git a/.github/scripts/test-review-path.sh b/.github/scripts/test-review-path.sh
new file mode 100644
index 0000000..c6f0c6e
--- /dev/null
+++ b/.github/scripts/test-review-path.sh
@@ -0,0 +1,37 @@
+#!/usr/bin/env bash
+# SEC-07 (D140-A, D142-A): the review-path check's cases, and the workflow lines that put the AI
+# review token in the `ai-review` environment and make `all-green` need the check.
+# Run from the repository root. Exits non-zero on any failure.
+set -u
+check=.github/scripts/check-review-path.sh
+wf=.github/workflows/ci.yml
+fail=0
+[ -f "$check" ] || { echo "FAIL: $check is missing"; exit 1; }
+
+case_() { # $1 = pass|fail, $2 = case ID, $3 = changed paths, $4 = labels, $5 = event
+  local rc
+  EVENT_NAME="${5:-pull_request}" REVIEW_PATH_CHANGED="$3" REVIEW_PATH_LABELS="$4" bash "$check" > /dev/null 2>&1; rc=$?
+  case "$1:$rc" in pass:0|fail:1) ;; *) echo "FAIL: $2 expected $1, the check exited $rc"; fail=1 ;; esac
+}
+nl=$'\n'
+case_ pass P1 "crates/meep-core/src/lib.rs${nl}docs/x.md" ""
+case_ fail F1 ".github/workflows/ci.yml" ""
+case_ pass P2 ".github/workflows/ci.yml" "review-path-owner-approved"
+case_ fail F2 ".github/ai-review/security-review-prompt.md" "documentation"
+case_ fail F3 ".github/scripts/ai-review-gate.sh" ""
+case_ fail F4 ".github/scripts/check-review-path.sh" "review-path-owner-approved-not"
+case_ pass P3 ".github/workflows/ci.yml" "" push
+case_ pass P4 ".github/scripts/guard.sh" ""
+case_ fail F5 ".claude/settings.json" ""
+case_ fail F6 ".claude/hooks/deny-secret-reads.sh" ""
+case_ fail F7 ".github/agent/protected-paths.txt" ""
+case_ pass P5 ".claude/README.md" ""
+
+grep -qE '^    environment: ai-review$' "$wf" || { echo "FAIL: the ai-security-review job does not name the ai-review environment"; fail=1; }
+[ "$(grep -cE '^    environment:' "$wf")" = 1 ] || { echo "FAIL: not exactly one job names an environment"; fail=1; }
+grep -qE '^            --setting-sources user$' "$wf" || { echo "FAIL: the AI review loads settings from the checkout"; fail=1; }
+grep -qE '^    needs: \[.*review-path.*\]$' "$wf" || { echo "FAIL: all-green does not need review-path"; fail=1; }
+grep -qE 'types: \[opened, synchronize, reopened, edited, labeled, unlabeled\]' "$wf" || { echo "FAIL: CI does not re-run when a label changes"; fail=1; }
+
+[ "$fail" = 0 ] && echo "review path: 5 pass, 7 fail as expected; environment, setting sources, needs and triggers in place"
+exit "$fail"
````

- **S1.2** Commit this directive (as `docs/directives/Meep-Directive-ORC_2026-12-07_0010-CT.md`) and S1.1 with the subject `CI: review-path and environment tests first (SEC-07; D140-A, D142-A)`.
- **S1.3** First side: `bash .github/scripts/test-review-path.sh` prints `FAIL: .github/scripts/check-review-path.sh is missing` and exits 1.

## S2. The check and the workflow

- **S2.1** Apply:

````diff
diff --git a/.github/scripts/check-review-path.sh b/.github/scripts/check-review-path.sh
new file mode 100644
index 0000000..7bcaac7
--- /dev/null
+++ b/.github/scripts/check-review-path.sh
@@ -0,0 +1,44 @@
+#!/usr/bin/env bash
+# SEC-07 (owner decision D142-A): a pull request that changes the AI review's own path (the CI
+# workflow, the AI review scripts, the review prompt, this check) or the agent controls
+# (.claude/settings.json, .claude/hooks/, .github/agent/) fails until the owner adds the label
+# `review-path-owner-approved`. Sessions never add that label (shared rule 12): they act
+# through the owner's GitHub sign-in, so the rule is what gives the label its meaning.
+# Limit: under `pull_request` the PR's own copy of the workflow runs, so a PR could remove this
+# check. It is a tripwire that makes such a change visible and stops it by default, not a boundary.
+# Inputs (env): EVENT_NAME, BASE_SHA, HEAD_SHA, PR_NUMBER, REPO, GH_TOKEN. For the unit test only:
+# REVIEW_PATH_CHANGED (newline-separated paths) and REVIEW_PATH_LABELS (newline-separated labels).
+set -u
+label="review-path-owner-approved"
+pattern='^(\.github/workflows/ci\.yml|\.github/scripts/ai-review-[^/]*\.sh|\.github/scripts/check-review-path\.sh|\.github/ai-review/|\.claude/settings\.json|\.claude/hooks/|\.github/agent/)'
+summary() { echo "$1"; [ -n "${GITHUB_STEP_SUMMARY:-}" ] && printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"; return 0; }
+
+if [ "${EVENT_NAME:-pull_request}" != "pull_request" ]; then
+  summary "review path: nothing to check (not a pull request)."; exit 0
+fi
+
+if [ -n "${REVIEW_PATH_CHANGED+set}" ]; then
+  changed="$REVIEW_PATH_CHANGED"
+else
+  [ -n "${BASE_SHA:-}" ] && [ -n "${HEAD_SHA:-}" ] || { summary "FAIL: review path: no base or head commit"; exit 1; }
+  changed=$(git diff --name-only "$BASE_SHA...$HEAD_SHA") || { summary "FAIL: review path: git diff failed"; exit 1; }
+fi
+
+hits=$(printf '%s\n' "$changed" | grep -E "$pattern" || true)
+if [ -z "$hits" ]; then
+  summary "review path: unchanged."; exit 0
+fi
+
+if [ -n "${REVIEW_PATH_LABELS+set}" ]; then
+  labels="$REVIEW_PATH_LABELS"
+else
+  labels=$(gh api "repos/${REPO:-}/issues/${PR_NUMBER:-}/labels" --jq '.[].name') \
+    || { summary "FAIL: review path: the pull request's labels could not be read"; exit 1; }
+fi
+
+files=$(printf '%s' "$hits" | tr '\n' ' ')
+if printf '%s\n' "$labels" | grep -qxF "$label"; then
+  summary "review path: changed ($files) and approved by the owner's label."; exit 0
+fi
+summary "FAIL: review path: this pull request changes the AI review's own path ($files). The owner reviews it and adds the label $label (D142-A)."
+exit 1
diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml
index 7659c0d..23402e2 100644
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -5,7 +5,8 @@ name: CI
 on:
   push:
   pull_request:
-    types: [opened, synchronize, reopened, edited]
+    # labeled and unlabeled: the review-path check re-runs when the owner adds its label (SEC-07, D142-A).
+    types: [opened, synchronize, reopened, edited, labeled, unlabeled]
     branches: [main]
 
 permissions:
@@ -185,6 +186,9 @@ jobs:
   ai-security-review:
     name: ai-security-review
     runs-on: ubuntu-latest
+    # SEC-07, owner decision D140-A: the review token lives in this environment, which only this job
+    # names. No required reviewers (an Adapt, recorded in SEC-07): each use shows in the Deployments log.
+    environment: ai-review
     # VZ-02 (a): first reviewer, Claude Code Action. Enforcing once AI_REVIEW_ENFORCE=true; report-only before.
     # Uses the pull_request event (not pull_request_target), so fork pull requests get no secrets and no write access.
     # The prompt is read from the BASE commit so a pull request cannot rewrite its own reviewer.
@@ -228,7 +232,11 @@ jobs:
           github_token: ${{ github.token }}
           allowed_bots: "dependabot[bot]"
           prompt: ${{ steps.prompt.outputs.text }}
+          # SEC-07 (N1): load no settings from the checkout. By default the action loads the
+          # project settings, so a pull request's own .claude/settings.json (hooks included) would run
+          # here with the token in its environment.
           claude_args: >-
+            --setting-sources user
             --max-turns 25
             --allowedTools "Read,Grep,Glob,Bash(git diff:*),Bash(git log:*),Bash(git show:*)"
             --json-schema '{"type":"object","required":["findings"],"properties":{"findings":{"type":"array","items":{"type":"object","required":["severity","file","summary"],"properties":{"severity":{"enum":["critical","high","medium","low","info"]},"file":{"type":"string"},"summary":{"type":"string"}}}}}}'
@@ -241,6 +249,29 @@ jobs:
           STRUCTURED_OUTPUT: ${{ steps.claude.outputs.structured_output }}
           AI_REVIEW_ENFORCE: ${{ vars.AI_REVIEW_ENFORCE }}
 
+  review-path:
+    name: review-path
+    runs-on: ubuntu-latest
+    # SEC-07, owner decision D142-A: a pull request that changes the AI review's own path fails here
+    # until the owner adds the label review-path-owner-approved. Sessions never add it (rule 12).
+    permissions:
+      contents: read
+      pull-requests: read
+    steps:
+      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
+        with:
+          fetch-depth: 0
+          persist-credentials: false
+      - run: bash .github/scripts/test-review-path.sh
+      - run: bash .github/scripts/check-review-path.sh
+        env:
+          EVENT_NAME: ${{ github.event_name }}
+          BASE_SHA: ${{ github.event.pull_request.base.sha }}
+          HEAD_SHA: ${{ github.event.pull_request.head.sha }}
+          PR_NUMBER: ${{ github.event.pull_request.number }}
+          REPO: ${{ github.repository }}
+          GH_TOKEN: ${{ github.token }}
+
   agent-rules:
     name: agent-rules
     runs-on: ubuntu-latest
@@ -336,7 +367,7 @@ jobs:
   all-green:
     name: all-green
     if: always()
-    needs: [guard, lint, deps, unit, build-windows, build-macos, release-features, forbid-unsafe, ai-security-review, agent-rules, commit-identity, codeql, acceptance-domain, acceptance-web]
+    needs: [guard, lint, deps, unit, build-windows, build-macos, release-features, forbid-unsafe, ai-security-review, review-path, agent-rules, commit-identity, codeql, acceptance-domain, acceptance-web]
     runs-on: ubuntu-latest
     steps:
       - name: Require every job to pass
````

- **S2.2** `git update-index --chmod=+x .github/scripts/check-review-path.sh .github/scripts/test-review-path.sh`. Commit with the subject `CI: AI review token in environment ai-review, review-path check, no checkout settings in the review (SEC-07; D140-A, D142-A)`.
- **S2.3** Second side: the test prints `review path: 5 pass, 7 fail as expected; environment, setting sources, needs and triggers in place`.

## S3. SEC-07 confirmed, and rule 12

- **S3.1** Apply:

````diff
diff --git a/AGENTS.md b/AGENTS.md
index 1a2c326..b95fb92 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -35,7 +35,8 @@ copy the block to the other.
     Every review conversation must be fixed or explicitly answered before merge.
 12. **Secrets (SEC-07).** Never read, print or relay a secret value. Agents are
     blocked from secret files and environment dumps (`.claude/settings.json` and
-    its hook); a blocked command is changed, never worked around.
+    its hook); a blocked command is changed, never worked around. Never add the
+    label `review-path-owner-approved`; only the owner does (D142-A).
 <!-- shared-rules:end -->
 
 ## Review guidelines
diff --git a/CLAUDE.md b/CLAUDE.md
index 23ef34b..dc9c97e 100644
--- a/CLAUDE.md
+++ b/CLAUDE.md
@@ -33,5 +33,6 @@ This repository is PUBLIC.
     Every review conversation must be fixed or explicitly answered before merge.
 12. **Secrets (SEC-07).** Never read, print or relay a secret value. Agents are
     blocked from secret files and environment dumps (`.claude/settings.json` and
-    its hook); a blocked command is changed, never worked around.
+    its hook); a blocked command is changed, never worked around. Never add the
+    label `review-path-owner-approved`; only the owner does (D142-A).
 <!-- shared-rules:end -->
diff --git a/docs/decisions/README.md b/docs/decisions/README.md
index a666331..2e010e0 100644
--- a/docs/decisions/README.md
+++ b/docs/decisions/README.md
@@ -71,7 +71,7 @@ Naming rules for IDs, files and statuses: [STD-01](STD-01.md) (Confirmed) and [N
 | [LOG-01](LOG-01.md) | Logging: History log and Diagnostic log, content-free, FieldRef and record alias | Confirmed | 2026-11-20 |
 | [SEC-05](SEC-05.md) | Input validation and injection: static SQL, autoescape, localhost hardening, name input rules, hostile-input tests | Confirmed | 2026-11-20 |
 | [SEC-06](SEC-06.md) | Local user paths: guard fails on account-naming paths in tracked files and in pull request text | Confirmed | 2026-11-28 |
-| [SEC-07](SEC-07.md) | Secrets management: aligned with the owner's secrets standard; agent shell hook, versioned pre-commit hook, leak response | Proposed | 2026-12-06 |
+| [SEC-07](SEC-07.md) | Secrets management: aligned with the owner's secrets standard; agent shell hook, versioned pre-commit hook, leak response | Confirmed | 2026-12-06 |
 | [LANG-02](LANG-02.md) | UI language: Language setting from v1.0, English only until LTS; never affects names; English fallback; test-only pseudo-locale | Confirmed | 2026-11-21 |
 | [VAL-01](VAL-01.md) | Shared field validation: server is the authority, all failures at once, input kept | Confirmed | 2026-11-21 |
 | [STD-01](STD-01.md) | Meep naming standards (docs/standards/NAMING.md) | Confirmed | 2026-11-21 |
diff --git a/docs/decisions/SEC-07.md b/docs/decisions/SEC-07.md
index 2738683..93eac48 100644
--- a/docs/decisions/SEC-07.md
+++ b/docs/decisions/SEC-07.md
@@ -1,7 +1,7 @@
 # SEC-07: Secrets management, aligned with the owner's secrets standard
 
 - **ID:** SEC-07
-- **Status:** Proposed (the owner confirms; items marked Open are the owner's choices)
+- **Status:** Confirmed (owner, 2026-12-06, M-S5: "confirmed"); items marked Open are the owner's choices
 - **Date:** 2026-12-06
 - **Owner:** Owner (started as M-S1, 2026-12-06)
 - **Refines:** SEC-06 (the guard), VZ-02 (the AI review gate)
@@ -16,7 +16,7 @@ Meep is a regulated project. It follows the owner's secrets management standard:
 | 2 | Secret scanning and push protection | Done | On for this repository |
 | 3 | A server-side scan is a required check; a pre-commit hook is installed | Done | `guard` (SEC-06) runs in CI and `all-green` needs it. The pre-commit hook is versioned in `scripts/hooks/pre-commit`; `docs/standards/DEV-SETUP.md` installs it; `test-precommit.sh` proves it blocks, including in a file with a NUL byte. The hook does not decode UTF-16 files; CI's `guard` does |
 | 4 | Agents cannot read secret files on either path; credentials stay out of agent shells | Done for reading secret files, with a stated limit. Removal: not verified | File tools: the `Read` deny rules in `.claude/settings.json`. Shell (Bash and PowerShell tools): the `PreToolUse` hook `.claude/hooks/deny-secret-reads.sh`, which blocks commands naming a protected path or reading the environment, ignoring case. One table, `.github/agent/protected-paths.txt`, mirrors the deny rules, and CI checks they match. `test-secret-hook.sh` proves the blocks and the allowed commands. Its canary check shows only that the hook itself never prints a credential; nothing yet tests that no credential reaches an agent's shell (removal), so that control is not verified |
-| 5 | Federation where supported; remaining secrets scoped to environments | Open (D140) | The AI review token moves to the environment `ai-review` used only by the `ai-security-review` job. Workload identity federation for the subscription token is not verified; it is revisited at the next rotation |
+| 5 | Federation where supported; remaining secrets scoped to environments | Done, with a stated exception | The AI review token lives in the environment `ai-review`, which only the `ai-security-review` job names (owner decision D140-A, an **Adapt**: no required reviewers, because the job runs on every pull request; each use shows in the Deployments log). A stored token instead of workload identity federation is an owner-chosen exception to WAF SE:09 (D143, 2026-12-06: "keep the token, document in md alt solution if wanted later"); the alternative, `claude-code-action` with `anthropic_federation_rule_id` and `anthropic_organization_id`, is described in the owner's standards repository (`insights/claude-code-action-federated-auth.md`) and is the revisit path |
 | 6 | Credentialed gates fail closed, or report-only has an end date | Open (M-S2) | `ai-security-review` is report-only until `AI_REVIEW_ENFORCE=true` (VZ-02). The owner sets the date; VZ-02 records it |
 | 7 | A rotation runbook per secret; rotation group named | Partial (M-S3) | Kept privately by the owner. The AI review token rotates with the owner's local Claude sign-in |
 | 8 | Leak response linked from the security section | Done | `SECURITY.md`, "If a secret leaks" |
@@ -25,12 +25,19 @@ Meep is a regulated project. It follows the owner's secrets management standard:
 **Stated limit (item 4, owner decision D141-C, 2026-12-06).** On native Windows the Claude Code sandbox does not run, so the shell-path protection is a hook that matches command text. A command can avoid it (an encoded name, a script that builds the path). The owner accepts it as a guardrail now. What it does not cover, by design:
 - reads that never name the file: recursive reads and archives (`grep -r`, `Select-String -Recurse`, `tar`, `Compress-Archive`), globs, and `cd data` followed by a bare file name;
 - secret files outside the table, such as a user's tool credentials in the home folder (`~/.config/gh/hosts.yml`, `~/.claude.json`, `id_rsa`, `.npmrc`);
-- reading one variable by name in a shell (`$X`, `$env:X`);
+- reading one variable by name in a shell (`$X`, `$env:X`), and whole-environment reads the table does not name: bare `export`, `cmd /c set`, or an interpreter one-liner that walks the environment;
 - a hook that cannot start or times out: Claude Code then runs the command. On Windows the hook needs Git Bash;
 - edits to the hook or its tables: they are not denied to agents; a change to them goes through a pull request, review and CI like any other.
 
 It also blocks commands that only mention a protected name in text, such as a pull request body written through a heredoc; such a command is reworded or the text is written with the file tool. Agent sessions move into WSL2 with the sandbox on later, with the workstation work. The controls of record are removal (no credential is placed in an agent's shell; CI passes the token only to the step that uses it), the git-ignored `data/` folder with its deny rules, and branch protection (ENG-03).
 
+**The AI review job (D140-A, D142-A).** Under the `pull_request` trigger the pull request's own copy of the workflow runs, so anyone who can push a branch could name the `ai-review` environment and reach the token; today that is the owner and sessions on the owner's sign-in, and fork pull requests get no secrets. Three controls narrow it:
+- the review action loads no settings from the checkout (`--setting-sources user`), so a pull request's own `.claude/settings.json` and hooks never run in the job that holds the token;
+- the `review-path` job (owner decision D142-A) fails any pull request that changes the AI review's own path (`ci.yml`, the AI review scripts, the review prompt, the check itself) or the agent controls (`.claude/settings.json`, `.claude/hooks/`, `.github/agent/`), until the owner adds the label `review-path-owner-approved`. Sessions never add that label (shared rule 12): they act through the owner's GitHub sign-in, so the rule is what gives the label its meaning. A pull request could remove the check itself, so it is a tripwire, not a boundary; running the review from the base commit's workflow (`pull_request_target`) can follow once sessions have their own identity;
+- the shell hook and its stated limit above (D141-C).
+
+`.github/CODEOWNERS` names the owner for these paths only as a review request: requiring code-owner review would block every pull request, because sessions open them under the owner's account.
+
 **Evidence.** Each item's state above was read on 2026-12-06 (repository settings, CI, agent settings and the owner's private inventory, names only). The tests named in items 3 and 4 run in CI's `agent-rules` job on every pull request. A live Claude Code session on Windows was blocked by the hook from `Get-Content .env` (PowerShell tool) and allowed `Get-Item SECURITY.md`, on 2026-12-06.
 
 ## Why
````

- **S3.2** Commit with the subject `Docs: SEC-07 confirmed; item 5, the AI review protections and the D143 exception; rule 12 label clause (SEC-07; M-S5, D140-A, D142-A, D143)`.

## S4. Accept when

```bash
set -euo pipefail
[ "$(git diff --name-only origin/main...HEAD | sort | tr '
' ' ')" = ".github/scripts/check-review-path.sh .github/scripts/test-review-path.sh .github/workflows/ci.yml AGENTS.md CLAUDE.md docs/decisions/README.md docs/decisions/SEC-07.md docs/directives/Meep-Directive-ORC_2026-12-07_0010-CT.md " ]
for s in check-agent-rules-sync test-secret-hook test-precommit test-review-path guard; do bash ".github/scripts/$s.sh"; done
if [ "$(git ls-files -s .github/scripts/check-review-path.sh .github/scripts/test-review-path.sh | cut -c1-6 | sort -u)" != "100755" ]; then echo 'a script is not executable in git'; exit 1; fi
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

## S5. Finish

Push; open a draft PR titled `CI: SEC-07c, AI review token in an environment, review-path check, no checkout settings in the review (SEC-07; D140-A, D142-A, D143, M-S5)`. After `all-green` fails only on `review-path` (expected), the orchestrator adds the label, CI re-runs, and the PR is marked ready once. Merge only after the owner's go and after the owner has set the environment secret.
