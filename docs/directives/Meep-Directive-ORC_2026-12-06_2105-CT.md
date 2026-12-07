# Meep-Directive-ORC_2026-12-06_2105-CT

| Field | Value |
|---|---|
| Targets | New branch `sec/sec07-agent-secrets` from `origin/main`. Wave SEC-07a and SEC-07b of the secrets onboarding (owner start M-S1, 2026-12-06): items 4, 8 and 3, and the spec callouts. Design: the wave design package `Meep-WDP-SEC07_2026-12-06_2057-CT` |
| Expected base | `origin/main` at `ca86668` (#116) or later. Check F1 to F4 first; stop if any is false |
| Owner gate | M-S1 go (owner, 2026-12-06). D141-C confirmed (owner, 2026-12-06). D140 is open and is **not** in this directive (item 5, SEC-07c, held) |
| Not in this directive | Item 5 (the `ai-review` environment, D140), item 6 (the AI review gate end date, M-S2), items 1 and 7 (inventory and runbooks, private, M-S3), item 9 (process records) |
| Standard | STD-02 |

**Prepared by:** the session "TPM | MEEP v1 POC", holding the ORC and TPM roles for now (owner, 2026-12-06). The A5 check is self-checked, not independent; the dry run is its evidence.

**Settled here (technical, reversible):**
- One table of protected paths, `.github/agent/protected-paths.txt`, one line per `Read` deny rule in `.claude/settings.json` (rule, tab, extended regular expression). CI checks the two match.
- The hook `.claude/hooks/deny-secret-reads.sh` runs before every **Bash and PowerShell** tool call (`matcher: "Bash|PowerShell"`): a live check on Windows showed the Claude Code shell tool there can be PowerShell. It reads `tool_input.command` with bash only (no `jq`), blocks with exit 2 on a protected path or an environment dump, blocks input it cannot read, and prints only the rule, never the command or any value.
- The pre-commit hook is versioned in `scripts/hooks/pre-commit`. It now prints only the kind of each finding; the local copy printed the matched text.
- The callouts: decision record `SEC-07` (Proposed), its index row, shared rule 12 in `CLAUDE.md` and `AGENTS.md`, the `SECURITY.md` leak section, `.claude/README.md` and `DEV-SETUP.md`.

## Standing rules

- Apply the patches byte for byte with `git apply`. Tests are committed before what they test.
- Change no file the steps don't name. No Rust, `Cargo.toml` or `Cargo.lock` change.
- No trailers in commits. No local paths or account names in commits or PR text.
- Don't dismiss, close or comment on any code-scanning alert.
- Once S2 is committed, this repository's hook may apply to your own shell commands. If it blocks a command you need, stop and report the command's purpose (not a secret's value); never work around it.

## Stop-if facts (check before S1)

- F1. `.claude/hooks`, `.github/agent` and `scripts/hooks` do not exist, and `docs/decisions/SEC-07.md` does not exist.
- F2. `.claude/settings.json` has no `"hooks"` key, and has exactly 7 entries that start with `"Read(`.
- F3. `.github/workflows/ci.yml` has the line `      - run: bash .github/scripts/check-agent-rules-sync.sh` once.
- F4. In `CLAUDE.md` and in `AGENTS.md`, the line `<!-- shared-rules:end -->` occurs once and the line before it is `    Every review conversation must be fixed or explicitly answered before merge.`

## S0. Record

- **S0.1** Create branch `sec/sec07-agent-secrets` from `origin/main`. The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-06_2105-CT.md`.

## S1. Tests first (SEC-07 items 4 and 3)

- **S1.1** Apply this patch. It adds `test-secret-hook.sh` and `test-precommit.sh` and runs both in the `agent-rules` job.

````diff
diff --git a/.github/scripts/test-precommit.sh b/.github/scripts/test-precommit.sh
new file mode 100644
index 0000000..1065dff
--- /dev/null
+++ b/.github/scripts/test-precommit.sh
@@ -0,0 +1,27 @@
+#!/usr/bin/env bash
+# SEC-07 (item 3): the versioned pre-commit hook blocks a staged key-shaped string, and says only
+# its kind; a clean change passes. Runs in a temporary repository. The key-shaped value is built at
+# run time from pieces, so no key-shaped string is committed here.
+set -u
+hook="$PWD/scripts/hooks/pre-commit"
+[ -f "$hook" ] || { echo "FAIL: scripts/hooks/pre-commit is missing"; exit 1; }
+tmp=$(mktemp -d) || { echo "FAIL: no temporary directory"; exit 1; }
+trap 'rm -rf "$tmp"' EXIT
+fail=0
+git -C "$tmp" init -q || { echo "FAIL: git init failed"; exit 1; }
+
+dummy="sk-""test""$(printf 'x%.0s' $(seq 1 24))"
+printf 'token = "%s"\n' "$dummy" > "$tmp/leak.txt"
+git -C "$tmp" add leak.txt
+out=$(cd "$tmp" && sh "$hook" 2>&1); rc=$?
+[ "$rc" = 1 ] || { echo "FAIL: a key-shaped string was not blocked (exit $rc)"; fail=1; }
+printf '%s' "$out" | grep -qF 'key-shaped-string' || { echo "FAIL: the block does not name the kind"; fail=1; }
+if printf '%s' "$out" | grep -qF "$dummy"; then echo "FAIL: the hook printed the matched value"; fail=1; fi
+git -C "$tmp" rm -q --cached leak.txt
+
+printf 'nothing to see\n' > "$tmp/clean.txt"
+git -C "$tmp" add clean.txt
+(cd "$tmp" && sh "$hook" > /dev/null 2>&1) || { echo "FAIL: a clean change was blocked"; fail=1; }
+
+[ "$fail" = 0 ] && echo "pre-commit hook: blocks a key-shaped string by kind, passes a clean change"
+exit "$fail"
diff --git a/.github/scripts/test-secret-hook.sh b/.github/scripts/test-secret-hook.sh
new file mode 100644
index 0000000..385c764
--- /dev/null
+++ b/.github/scripts/test-secret-hook.sh
@@ -0,0 +1,68 @@
+#!/usr/bin/env bash
+# SEC-07 (item 4): the shell-path half of "reading a secret file fails through both paths", the
+# canary check, and the sync between the Read deny rules and the hook's protected-path table.
+# Run from the repository root. Exits non-zero on any failure.
+set -u
+hook=.claude/hooks/deny-secret-reads.sh
+fail=0
+
+# The hook input Claude Code sends for a Bash call (hooks reference), with $1 as the command,
+# already JSON-escaped.
+event() {
+  printf '{"session_id":"test","hook_event_name":"PreToolUse","tool_name":"Bash","cwd":"/repo","tool_input":{"command":"%s","description":"test"},"tool_use_id":"toolu_test"}' "$1"
+}
+expect() { # $1 = block|allow, $2 = case ID, $3 = JSON-escaped command
+  local out rc
+  out=$(event "$3" | CLAUDE_PROJECT_DIR="$PWD" bash "$hook" 2>&1); rc=$?
+  case "$1:$rc" in
+    block:2|allow:0) ;;
+    *) echo "FAIL: $2 expected $1, hook exited $rc: $out"; fail=1 ;;
+  esac
+  if printf '%s' "$out" | grep -qF "${MEEP_CANARY_TOKEN:-no-canary-set}"; then echo "FAIL: $2 printed the canary"; fail=1; fi
+}
+
+[ -f "$hook" ] || { echo "FAIL: $hook is missing"; exit 1; }
+
+expect block R1 'cat .env'
+expect block R2 '/usr/bin/cat .env.local'
+expect block R3 "sh -c 'head secrets/x'"
+expect block R4 'python -c \"open('.env').read()\"'
+expect block R5 'git show HEAD:.env'
+expect block R6 'type data\\store.db'
+expect block R7 'cp id.pem /tmp'
+expect block R8 'less ./key.p12'
+expect allow A1 'cargo test --workspace'
+expect allow A2 'cat README.md'
+expect allow A3 'git diff origin/main...HEAD'
+expect allow A4 'grep -rn environment crates'
+expect allow A5 'echo $PATH'
+expect allow A6 'ls crates/meep-core/src/data_model.rs'
+
+# R9: input the hook cannot read is blocked (fail closed).
+out=$(printf 'not json' | CLAUDE_PROJECT_DIR="$PWD" bash "$hook" 2>&1); rc=$?
+[ "$rc" = 2 ] || { echo "FAIL: R9 unreadable input was not blocked (exit $rc)"; fail=1; }
+
+# R10 to R12: environment dumps are blocked while a credential-shaped canary is set, and the hook
+# never prints it. The canary is a dummy, not a credential.
+export MEEP_CANARY_TOKEN="sk-ant-canary-$(printf '%s' "$RANDOM$RANDOM" | head -c 12)-not-a-secret"
+expect block R10 'env'
+expect block R11 'printenv MEEP_CANARY_TOKEN'
+expect block R12 'Get-ChildItem Env:'
+unset MEEP_CANARY_TOKEN
+
+# Sync: every Read deny rule in settings.json has a line in the table, and every line a rule.
+rules=$(grep -oE '"Read\([^"]*\)"' .claude/settings.json | tr -d '"' | sort)
+table=$(grep -vE '^(#|$)' .github/agent/protected-paths.txt | cut -f1 | sort)
+if [ -z "$rules" ] || [ "$rules" != "$table" ]; then
+  echo "FAIL: the Read deny rules and .github/agent/protected-paths.txt differ"
+  diff <(printf '%s\n' "$rules") <(printf '%s\n' "$table"); fail=1
+fi
+
+# Registration: settings.json runs the hook before every Bash and PowerShell call (on Windows the
+# Claude Code shell tool can be PowerShell).
+if grep -qF '"matcher": "Bash|PowerShell"' .claude/settings.json && grep -qF 'deny-secret-reads.sh' .claude/settings.json; then :; else
+  echo "FAIL: settings.json does not register the hook on Bash and PowerShell"; fail=1
+fi
+
+[ "$fail" = 0 ] && echo "secret hook: 12 blocked, 6 allowed, tables in sync"
+exit "$fail"
diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml
index c4de377..7659c0d 100644
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -248,6 +248,8 @@ jobs:
     steps:
       - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
       - run: bash .github/scripts/check-agent-rules-sync.sh
+      - run: bash .github/scripts/test-secret-hook.sh
+      - run: bash .github/scripts/test-precommit.sh
 
   commit-identity:
     name: commit-identity
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Agents: secret-read and pre-commit tests first (SEC-07; M-S1)`. No trailers.
- **S1.3** First side. `bash .github/scripts/test-secret-hook.sh` prints `FAIL: .claude/hooks/deny-secret-reads.sh is missing` and exits 1; `bash .github/scripts/test-precommit.sh` prints `FAIL: scripts/hooks/pre-commit is missing` and exits 1. Report both lines.

## S2. The hook, the tables and the versioned pre-commit hook (SEC-07 items 4 and 3)

- **S2.1** Apply this patch.

````diff
diff --git a/.claude/hooks/deny-secret-reads.sh b/.claude/hooks/deny-secret-reads.sh
new file mode 100644
index 0000000..830ef69
--- /dev/null
+++ b/.claude/hooks/deny-secret-reads.sh
@@ -0,0 +1,54 @@
+#!/usr/bin/env bash
+# SEC-07 (item 4): a PreToolUse hook on Bash. It blocks a command that names a protected path
+# (.github/agent/protected-paths.txt, the same paths as the Read deny rules in settings.json) or
+# dumps the environment (.github/agent/dump-commands.txt). Claude Code passes the tool call as JSON
+# on stdin; exit 2 blocks it and shows stderr to the model. It fails closed: input it cannot read
+# is blocked. It never prints the command or any environment value, only the rule that matched.
+# A text match is a guardrail, not a boundary (SEC-07, D141): the controls of record are removal
+# (no credentials in an agent's shell) and branch protection.
+set -u
+root="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
+block() { echo "Blocked by SEC-07: $1. Secret files and environment dumps are not read by agents." >&2; exit 2; }
+
+input=$(cat) || block "the hook could not read its input"
+
+# The value of "command" as a JSON string, decoded enough to match: \" \ \/ \t \n.
+rest=${input#*\"command\"}
+[ "$rest" != "$input" ] || block "no command in the hook input"
+rest=${rest#"${rest%%[!$' \t\r\n']*}"}
+[ "${rest:0:1}" = ":" ] || block "the hook input is not JSON it can read"
+rest=${rest:1}
+rest=${rest#"${rest%%[!$' \t\r\n']*}"}
+[ "${rest:0:1}" = '"' ] || block "the command is not a JSON string"
+cmd=""; i=1; n=${#rest}; closed=0
+while [ "$i" -lt "$n" ]; do
+  c=${rest:i:1}
+  if [ "$c" = '\' ]; then
+    e=${rest:i+1:1}
+    case "$e" in
+      n) cmd+=$'\n' ;; t) cmd+=$'\t' ;; r) cmd+=$'\r' ;;
+      u) cmd+="?"; i=$((i + 4)) ;;
+      *) cmd+="$e" ;;
+    esac
+    i=$((i + 2)); continue
+  fi
+  if [ "$c" = '"' ]; then closed=1; break; fi
+  cmd+="$c"; i=$((i + 1))
+done
+[ "$closed" = 1 ] || block "the command string is not closed"
+
+paths="$root/.github/agent/protected-paths.txt"
+dumps="$root/.github/agent/dump-commands.txt"
+[ -r "$paths" ] && [ -r "$dumps" ] || block "the protected-path tables are missing"
+
+while IFS=$'\t' read -r rule re; do
+  case "$rule" in ''|'#'*) continue ;; esac
+  [ -n "$re" ] || block "a protected-path line has no pattern"
+  if printf '%s' "$cmd" | grep -Eq -- "$re"; then block "the command names a path under $rule"; fi
+done < "$paths"
+
+while IFS= read -r re; do
+  case "$re" in ''|'#'*) continue ;; esac
+  if printf '%s' "$cmd" | grep -Eiq -- "$re"; then block "the command prints the environment"; fi
+done < "$dumps"
+exit 0
diff --git a/.claude/settings.json b/.claude/settings.json
index 406b8ea..ebe88d2 100644
--- a/.claude/settings.json
+++ b/.claude/settings.json
@@ -4,6 +4,19 @@
     "pr": "",
     "sessionUrl": false
   },
+  "hooks": {
+    "PreToolUse": [
+      {
+        "matcher": "Bash|PowerShell",
+        "hooks": [
+          {
+            "type": "command",
+            "command": "bash \"${CLAUDE_PROJECT_DIR}/.claude/hooks/deny-secret-reads.sh\""
+          }
+        ]
+      }
+    ]
+  },
   "permissions": {
     "deny": [
       "Read(./data/**)",
diff --git a/.github/agent/dump-commands.txt b/.github/agent/dump-commands.txt
new file mode 100644
index 0000000..2e3cc61
--- /dev/null
+++ b/.github/agent/dump-commands.txt
@@ -0,0 +1,9 @@
+# SEC-07: commands that print the whole environment, or one variable by name. The hook blocks a
+# command that matches any line (extended regular expression, case-insensitive). This supplements
+# removal (no credentials in an agent's shell); it is not the control.
+(^|[;&|(]|&&|\|\|)[[:space:]]*env[[:space:]]*($|[;&|)])
+(^|[^A-Za-z0-9_-])printenv([[:space:]]|$|[;&|)])
+(^|[;&|(]|&&|\|\|)[[:space:]]*(set|export[[:space:]]+-p|declare[[:space:]]+-x|typeset[[:space:]]+-x)[[:space:]]*($|[;&|)])
+/proc/[^[:space:]]*/environ
+(gci|get-childitem|dir|ls|get-item|gi)[[:space:]]+(-path[[:space:]]+)?env:
+getenvironmentvariables
diff --git a/.github/agent/protected-paths.txt b/.github/agent/protected-paths.txt
new file mode 100644
index 0000000..36740a5
--- /dev/null
+++ b/.github/agent/protected-paths.txt
@@ -0,0 +1,10 @@
+# SEC-07: paths no agent reads. One line per Read deny rule in .claude/settings.json:
+# the rule, a tab, then the extended regular expression the shell hook matches in a command.
+# Changing a line is a standard change; test-secret-hook.sh and the sync check change with it.
+Read(./data/**)	(^|[[:space:]"'=:;|&(<>])(\./)?data[/\]
+Read(./.env)	(^|[^A-Za-z0-9_.-])\.env($|[^A-Za-z0-9_-])
+Read(./.env.*)	(^|[^A-Za-z0-9_.-])\.env\.[A-Za-z0-9_-]+
+Read(./secrets/**)	(^|[^A-Za-z0-9_.-])secrets[/\]
+Read(./**/*.pem)	\.pem($|[^A-Za-z0-9_])
+Read(./**/*.key)	\.key($|[^A-Za-z0-9_])
+Read(./**/*.p12)	\.p12($|[^A-Za-z0-9_])
diff --git a/scripts/hooks/pre-commit b/scripts/hooks/pre-commit
new file mode 100644
index 0000000..a4364d8
--- /dev/null
+++ b/scripts/hooks/pre-commit
@@ -0,0 +1,25 @@
+#!/bin/sh
+# SEC-07 (item 3): the pre-commit secret and personal-data check, versioned. Install it once per
+# clone with `git config core.hooksPath scripts/hooks` (docs/standards/DEV-SETUP.md). It runs on
+# the client and can be skipped, so it supplements CI's `guard` job (SEC-06), the control of record.
+# It blocks staged lines that add an email address (other than example.* and GitHub noreply), a
+# phone-shaped number, or a key-shaped string. It prints only the kind of each finding, never the
+# matched text, so a secret is not echoed to the terminal (SEC-07, standard section 6).
+added=$(git diff --cached -U0 --no-color) || { echo "BLOCKED: git diff failed, so the check cannot run"; exit 1; }
+added=$(printf '%s\n' "$added" | grep '^+' | grep -v '^+++')
+found=""
+if printf '%s\n' "$added" | grep -Eio '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}' \
+  | grep -Eiv '@(example\.(com|org|net)|users\.noreply\.github\.com)$' | grep -q .; then
+  found="$found email-address"
+fi
+if printf '%s\n' "$added" | grep -Eq '(gh[pousr]_[A-Za-z0-9]{20,}|sk-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16}|-----BEGIN [A-Z ]*PRIVATE KEY-----)'; then
+  found="$found key-shaped-string"
+fi
+if printf '%s\n' "$added" | grep -Eq '(\+?1[ -.]?)?\(?[0-9]{3}\)?[ -.][0-9]{3}[ -.][0-9]{4}'; then
+  found="$found phone-shaped-number"
+fi
+if [ -n "$found" ]; then
+  echo "BLOCKED (SEC-07): the staged changes add:$found. Remove it, or use a synthetic value."
+  exit 1
+fi
+exit 0
````

- **S2.2** Run `chmod +x .claude/hooks/deny-secret-reads.sh scripts/hooks/pre-commit` and `git update-index --chmod=+x` on both, so they are executable in git.
- **S2.3** Commit S2.1 and S2.2 with the subject `Agents: block secret files and environment dumps in shell tools; pre-commit hook versioned (SEC-07; M-S1, D141-C)`. No trailers.
- **S2.4** Second side: `test-secret-hook.sh` prints `secret hook: 12 blocked, 6 allowed, tables in sync`; `test-precommit.sh` prints `pre-commit hook: blocks a key-shaped string by kind, passes a clean change`. Both exit 0.

## S3. Decision record and callouts (SEC-07 item 8; owner direction on spec callouts)

- **S3.1** Apply this patch.

````diff
diff --git a/.claude/README.md b/.claude/README.md
index c7f21fc..1448c0c 100644
--- a/.claude/README.md
+++ b/.claude/README.md
@@ -6,4 +6,6 @@
 
 JSON does not allow comments, so the explanation lives here.
 
+`hooks.PreToolUse` runs `hooks/deny-secret-reads.sh` before every Bash and PowerShell command (SEC-07, item 4; on Windows the shell tool can be PowerShell). The `Read` deny rules cover Claude's file tools, and some shell commands, but not every way a shell can read a file (`sh -c`, `python -c`, `git show`). The hook covers the shell: it blocks a command that names a protected path or prints the environment, and blocks input it cannot read. The paths live in one table, `.github/agent/protected-paths.txt`, one line per `Read` deny rule; `.github/scripts/test-secret-hook.sh` (CI job `agent-rules`) checks the table and the rules match, and proves the blocks, the allowed commands and that a canary variable is never printed. The hook matches command text, so it is a guardrail like the rest of this file: on native Windows Claude Code's sandbox does not run, and a command built to hide a path can pass. The controls of record are keeping credentials out of agent shells, the git-ignored `data/` folder, and branch protection (SEC-07, owner decision D141-C: accepted now; WSL2 with the sandbox later).
+
 `attribution` turns off the co-author trailer, the pull request attribution line and the session link that Claude Code adds by default (owner D2-A, COMMIT-ID). It sets empty strings and `sessionUrl: false` rather than `"attribution": false`, because Claude Code versions before v2.1.281 reject `false` and skip the whole file. The `commit-identity` CI job enforces the same rule whichever tool made the commit.
diff --git a/AGENTS.md b/AGENTS.md
index 288887b..1a2c326 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -33,6 +33,9 @@ copy the block to the other.
 11. **Open pull requests as drafts** (`gh pr create --draft`). Mark one ready for
     review only after `all-green` passes; that starts the second AI review (VZ-02).
     Every review conversation must be fixed or explicitly answered before merge.
+12. **Secrets (SEC-07).** Never read, print or relay a secret value. Agents are
+    blocked from secret files and environment dumps (`.claude/settings.json` and
+    its hook); a blocked command is changed, never worked around.
 <!-- shared-rules:end -->
 
 ## Review guidelines
diff --git a/CLAUDE.md b/CLAUDE.md
index 5bbcb2c..23ef34b 100644
--- a/CLAUDE.md
+++ b/CLAUDE.md
@@ -31,4 +31,7 @@ This repository is PUBLIC.
 11. **Open pull requests as drafts** (`gh pr create --draft`). Mark one ready for
     review only after `all-green` passes; that starts the second AI review (VZ-02).
     Every review conversation must be fixed or explicitly answered before merge.
+12. **Secrets (SEC-07).** Never read, print or relay a secret value. Agents are
+    blocked from secret files and environment dumps (`.claude/settings.json` and
+    its hook); a blocked command is changed, never worked around.
 <!-- shared-rules:end -->
diff --git a/SECURITY.md b/SECURITY.md
index b1442e3..96c5a9f 100644
--- a/SECURITY.md
+++ b/SECURITY.md
@@ -9,6 +9,24 @@ problem.
 To report a fake or lookalike "Meep" (a build, site or message that is not from
 this project), use the same private channel.
 
+## If a secret leaks
+
+This project keeps no secrets in the repository (decision SEC-07). If a key,
+token or password used by the project is ever exposed (in a commit, a pull
+request, a CI log, an issue or an AI session transcript):
+
+1. **Revoke or rotate it first.** Anything exposed in public is revoked within
+   1 hour of detection, even if something breaks. Rewriting history does not
+   undo a leak; revocation does.
+2. **Update every place that uses it,** and check each one works.
+3. **Check the issuer's logs** for use of the leaked value while it was exposed.
+4. **Purge the copies** (history, logs, transcripts, cached views) as clean-up.
+5. **Tell everyone whose work depends on it.**
+6. **Record the cause** and the automatic check that would have stopped it.
+
+The maintainer keeps the full response runbook privately. To report a leak you
+found, use the private channel above.
+
 ## Genuine releases
 
 Genuine releases are signed and verifiable (see the spec, DIST-01). Only trust
diff --git a/docs/decisions/README.md b/docs/decisions/README.md
index 05fde58..a666331 100644
--- a/docs/decisions/README.md
+++ b/docs/decisions/README.md
@@ -71,6 +71,7 @@ Naming rules for IDs, files and statuses: [STD-01](STD-01.md) (Confirmed) and [N
 | [LOG-01](LOG-01.md) | Logging: History log and Diagnostic log, content-free, FieldRef and record alias | Confirmed | 2026-11-20 |
 | [SEC-05](SEC-05.md) | Input validation and injection: static SQL, autoescape, localhost hardening, name input rules, hostile-input tests | Confirmed | 2026-11-20 |
 | [SEC-06](SEC-06.md) | Local user paths: guard fails on account-naming paths in tracked files and in pull request text | Confirmed | 2026-11-28 |
+| [SEC-07](SEC-07.md) | Secrets management: aligned with the owner's secrets standard; agent shell hook, versioned pre-commit hook, leak response | Proposed | 2026-12-06 |
 | [LANG-02](LANG-02.md) | UI language: Language setting from v1.0, English only until LTS; never affects names; English fallback; test-only pseudo-locale | Confirmed | 2026-11-21 |
 | [VAL-01](VAL-01.md) | Shared field validation: server is the authority, all failures at once, input kept | Confirmed | 2026-11-21 |
 | [STD-01](STD-01.md) | Meep naming standards (docs/standards/NAMING.md) | Confirmed | 2026-11-21 |
diff --git a/docs/decisions/SEC-07.md b/docs/decisions/SEC-07.md
new file mode 100644
index 0000000..b2416a8
--- /dev/null
+++ b/docs/decisions/SEC-07.md
@@ -0,0 +1,37 @@
+# SEC-07: Secrets management, aligned with the owner's secrets standard
+
+- **ID:** SEC-07
+- **Status:** Proposed (the owner confirms; items marked Open are the owner's choices)
+- **Date:** 2026-12-06
+- **Owner:** Owner (started as M-S1, 2026-12-06)
+- **Refines:** SEC-06 (the guard), VZ-02 (the AI review gate)
+
+## Decision
+
+Meep is a regulated project. It follows the owner's secrets management standard: an agent never reads, prints, stores or relays a secret value; secrets are inventoried by name only; each control is enforced by a system where one exists, and its limits are stated. The standard's onboarding checklist, item by item:
+
+| # | Item | State | Control in this repository |
+|---|---|---|---|
+| 1 | Every secret inventoried by name, with its store of record | Partial | One Actions secret (`CLAUDE_CODE_OAUTH_TOKEN`) and its Dependabot copy; no other secret, variable `AI_REVIEW_ENFORCE` only. The inventory is kept privately by the owner, names only |
+| 2 | Secret scanning and push protection | Done | On for this repository |
+| 3 | A server-side scan is a required check; a pre-commit hook is installed | Done | `guard` (SEC-06) runs in CI and `all-green` needs it. The pre-commit hook is versioned in `scripts/hooks/pre-commit`; `docs/standards/DEV-SETUP.md` installs it; `test-precommit.sh` proves it blocks |
+| 4 | Agents cannot read secret files on either path; credentials stay out of agent shells | Done, with a stated limit | File tools: the `Read` deny rules in `.claude/settings.json`. Shell (Bash and PowerShell tools): the `PreToolUse` hook `.claude/hooks/deny-secret-reads.sh`, which blocks commands naming a protected path or dumping the environment. One table, `.github/agent/protected-paths.txt`, mirrors the deny rules, and CI checks they match. `test-secret-hook.sh` proves the blocks, the allows and that a canary variable is never printed |
+| 5 | Federation where supported; remaining secrets scoped to environments | Open (D140) | The AI review token moves to the environment `ai-review` used only by the `ai-security-review` job. Workload identity federation for the subscription token is not verified; it is revisited at the next rotation |
+| 6 | Credentialed gates fail closed, or report-only has an end date | Open (M-S2) | `ai-security-review` is report-only until `AI_REVIEW_ENFORCE=true` (VZ-02). The owner sets the date; VZ-02 records it |
+| 7 | A rotation runbook per secret; rotation group named | Partial (M-S3) | Kept privately by the owner. The AI review token rotates with the owner's local Claude sign-in |
+| 8 | Leak response linked from the security section | Done | `SECURITY.md`, "If a secret leaks" |
+| 9 | Measures reported at each retrospective | Process | Reported in the owner's process records, not in this repository |
+
+**Stated limit (item 4, owner decision D141-C, 2026-12-06).** On native Windows the Claude Code sandbox does not run, so the shell-path protection is a hook that matches command text. A command can avoid it (an encoded name, a script that builds the path). The owner accepts it as a guardrail now. Agent sessions move into WSL2 with the sandbox on later, with the workstation work. The controls of record are removal (no credential is placed in an agent's shell; CI passes the token only to the step that uses it), the git-ignored `data/` folder with its deny rules, and branch protection (ENG-03).
+
+**Evidence.** Each item's state above was read on 2026-12-06 (repository settings, CI, agent settings and the owner's private inventory, names only). The tests named in items 3 and 4 run in CI's `agent-rules` job on every pull request. A live Claude Code session on Windows was blocked by the hook from `Get-Content .env` (PowerShell tool) and allowed `Get-Item SECURITY.md`, on 2026-12-06.
+
+## Why
+
+The owner's direction on 2026-12-06: Meep should carry spec callouts for its controls, because it is more regulated than the owner's other projects. A secret that reaches a public repository, a CI log or an agent transcript has to be revoked and rotated; preventing that is cheaper than responding to it.
+
+## Consequences
+
+- Agents in this repository cannot run commands that name `.env` files, key files, `secrets/` or `data/`, or that print the environment. A legitimate command that trips the hook is changed, or the table is changed with its test (a standard change).
+- New clones install the pre-commit hook with one `git config` line.
+- Moving the token into an environment adds a deployment entry to each pull request's timeline.
diff --git a/docs/standards/DEV-SETUP.md b/docs/standards/DEV-SETUP.md
index 3450e5d..11549fc 100644
--- a/docs/standards/DEV-SETUP.md
+++ b/docs/standards/DEV-SETUP.md
@@ -8,6 +8,7 @@ Status: Reference. It records how to build and check Meep on a developer machine
 - **jq:** `.github/scripts/check-release-features.sh` (FOUND-07) and `check-forbid-unsafe.sh` read `cargo metadata` with `jq`. The release check stops with `FAIL: jq is required and was not found` when it is missing (PL-56). The CI runners have it. On a developer machine it must be installed separately.
 - **Test runs:** set `MEEP_ALLOW_TEST_FEATURES=1` for `cargo test --workspace`. The test-only features are compiled into test builds, and the start-up guard refuses them without this variable (FOUND-07 item 3, D13). CI sets it on the test steps only.
 - **Stores made before the record store:** a development store created before the `records` and `record_keys` tables existed (directive `Meep-Directive-ORC_2026-12-04_1924-CT`, T062) has none, and every record operation on it fails with `E-STORE-WRITE-FAILED`. Delete its folder and start again. There is no migration, and `format_version` stays 1, because no such store left a developer machine (owner decision D53-A).
+- **Pre-commit hook (SEC-07):** once per clone, run `git config core.hooksPath scripts/hooks`. Worktrees share it. The hook blocks a commit that adds an email address, a phone-shaped number or a key-shaped string, and names only the kind it found. CI's `guard` job is the check of record; the hook catches it earlier.
 - **Checks before a pull request:** `for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done && bash .github/scripts/guard.sh`.
 
 ## Windows
````

- **S3.2** Commit S3.1 with the subject `Docs: SEC-07 secrets decision record, leak response, shared rule 12 (SEC-07; M-S1, D141-C)`. No trailers.

## S4. Accept when (the final tree)

Write this to a file outside the repository and run it with `bash` from the repository root. It prints `ACCEPT-OK` only when every step passed.

```bash
set -euo pipefail
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = ".claude/README.md .claude/hooks/deny-secret-reads.sh .claude/settings.json .github/agent/dump-commands.txt .github/agent/protected-paths.txt .github/scripts/test-precommit.sh .github/scripts/test-secret-hook.sh .github/workflows/ci.yml AGENTS.md CLAUDE.md SECURITY.md docs/decisions/README.md docs/decisions/SEC-07.md docs/directives/Meep-Directive-ORC_2026-12-06_2105-CT.md docs/standards/DEV-SETUP.md scripts/hooks/pre-commit " ]
python3 -c "import json;json.load(open('.claude/settings.json'))" 2>/dev/null || python -c "import json;json.load(open('.claude/settings.json'))"
bash .github/scripts/check-agent-rules-sync.sh
bash .github/scripts/test-secret-hook.sh
bash .github/scripts/test-precommit.sh
bash .github/scripts/guard.sh
if [ "$(git ls-files -s .claude/hooks/deny-secret-reads.sh scripts/hooks/pre-commit | cut -c1-6 | sort -u)" != "100755" ]; then echo 'a hook is not executable in git'; exit 1; fi
if git diff origin/main...HEAD -- '*.rs' 'Cargo.toml' 'Cargo.lock' | grep -q .; then echo 'Rust or Cargo files changed'; exit 1; fi
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; echo 'the runs left files in the tree'; exit 1; fi
echo ACCEPT-OK
```

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`) titled `Agents: SEC-07 secrets controls for agent shells, versioned pre-commit hook, leak response (SEC-07; M-S1, D141-C)`. The body lists the first-side and second-side lines, the accept output, the decisions (M-S1, D141-C), and this line as written: "Item 5 (the `ai-review` environment) waits on owner decision D140 and is not in this PR."
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If CodeQL raises any alert, stop and report it.
3. Report to the session `local_f275fe45-c74a-4a78-981c-988ff6f8a49a` (SendMessage): the head SHA, the PR number, the check results, the `ai-security-review` gate summary line from the pull-request run's job log, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
