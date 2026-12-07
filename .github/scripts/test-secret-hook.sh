#!/usr/bin/env bash
# SEC-07 (item 4): the shell-path half of "reading a secret file fails through both paths", the
# canary check, and the sync between the Read deny rules and the hook's protected-path table.
# Run from the repository root. Exits non-zero on any failure.
set -u
hook=.claude/hooks/deny-secret-reads.sh
fail=0

# The hook input Claude Code sends for a Bash call (hooks reference), with $1 as the command,
# already JSON-escaped.
event() {
  printf '{"session_id":"test","hook_event_name":"PreToolUse","tool_name":"Bash","cwd":"/repo","tool_input":{"command":"%s","description":"test"},"tool_use_id":"toolu_test"}' "$1"
}
expect() { # $1 = block|allow, $2 = case ID, $3 = JSON-escaped command
  local out rc
  out=$(event "$3" | CLAUDE_PROJECT_DIR="$PWD" bash "$hook" 2>&1); rc=$?
  case "$1:$rc" in
    block:2|allow:0) ;;
    *) echo "FAIL: $2 expected $1, hook exited $rc: $out"; fail=1 ;;
  esac
  if printf '%s' "$out" | grep -qF "${MEEP_CANARY_TOKEN:-no-canary-set}"; then echo "FAIL: $2 printed the canary"; fail=1; fi
}

[ -f "$hook" ] || { echo "FAIL: $hook is missing"; exit 1; }

expect block R1 'cat .env'
expect block R2 '/usr/bin/cat .env.local'
expect block R3 "sh -c 'head secrets/x'"
expect block R4 'python -c \"open('.env').read()\"'
expect block R5 'git show HEAD:.env'
expect block R6 'type data\\store.db'
expect block R7 'cp id.pem /tmp'
expect block R8 'less ./key.p12'
expect allow A1 'cargo test --workspace'
expect allow A2 'cat README.md'
expect allow A3 'git diff origin/main...HEAD'
expect allow A4 'grep -rn environment crates'
expect allow A5 'echo $PATH'
expect allow A6 'ls crates/meep-core/src/data_model.rs'

# Fix round 1 (review of #121): other path forms, upper case, and more environment reads.
expect block R13 'type .\\data\\x'
expect block R14 'cat ../data/x'
expect block R15 'cat $PWD/data/x'
expect block R16 'type C:\\repo\\data\\x'
expect block R17 'cat .Env'
expect block R18 'type X.PEM'
expect block R19 'Get-Content Env:X'
expect block R20 '[Environment]::GetEnvironmentVariable(\"X\")'
expect block R21 'gh auth token'
expect block R22 '/usr/bin/env'
# Fix round 2 (Codex on #121): env with options and no command still prints the environment.
expect block R25 'env -0'
expect block R26 '/usr/bin/env --null'
expect block R27 'env --'
expect block R28 'env > f.txt'
expect allow A9 'env RUST_LOG=debug cargo test'
expect allow A7 'grep -rn data crates'

# A8: a long command (a heredoc pull request body, 40 000 characters) is read in time.
long=$(printf 'line of text with a \\\"quote\\\" and a backslash \\\\ %.0s' $(seq 1 600))
start=$SECONDS
expect allow A8 "cat <<'EOF' > body.md\\n${long}\\nEOF"
[ $((SECONDS - start)) -le 5 ] || { echo "FAIL: A8 took more than 5 seconds"; fail=1; }

# R23, R24: the tables' edge cases, on a copy of the repository's tables. A last line without a
# final newline is still read; a pattern grep cannot run blocks instead of counting as no match.
tmp=$(mktemp -d); mkdir -p "$tmp/.github/agent"
cp .github/agent/dump-commands.txt "$tmp/.github/agent/"
printf '%s' "$(cat .github/agent/protected-paths.txt)" > "$tmp/.github/agent/protected-paths.txt"
out=$(event 'less ./key.p12' | CLAUDE_PROJECT_DIR="$tmp" bash "$hook" 2>&1); rc=$?
[ "$rc" = 2 ] || { echo "FAIL: R23 the last table line without a newline was skipped (exit $rc)"; fail=1; }
printf 'Read(./bad)\t(unclosed\n' >> "$tmp/.github/agent/protected-paths.txt"
out=$(event 'cargo test' | CLAUDE_PROJECT_DIR="$tmp" bash "$hook" 2>&1); rc=$?
[ "$rc" = 2 ] || { echo "FAIL: R24 a pattern grep cannot run did not block (exit $rc)"; fail=1; }
rm -rf "$tmp"

# R9: input the hook cannot read is blocked (fail closed).
out=$(printf 'not json' | CLAUDE_PROJECT_DIR="$PWD" bash "$hook" 2>&1); rc=$?
[ "$rc" = 2 ] || { echo "FAIL: R9 unreadable input was not blocked (exit $rc)"; fail=1; }

# R10 to R12: environment dumps are blocked while a credential-shaped canary is set, and the hook
# never prints it. The canary is a dummy, not a credential.
export MEEP_CANARY_TOKEN="sk-ant-canary-$(printf '%s' "$RANDOM$RANDOM" | head -c 12)-not-a-secret"
expect block R10 'env'
expect block R11 'printenv MEEP_CANARY_TOKEN'
expect block R12 'Get-ChildItem Env:'
unset MEEP_CANARY_TOKEN

# Sync: every Read deny rule in settings.json has a line in the table, and every line a rule.
rules=$(grep -oE '"Read\([^"]*\)"' .claude/settings.json | tr -d '"' | sort)
table=$(grep -vE '^(#|$)' .github/agent/protected-paths.txt | cut -f1 | sort)
if [ -z "$rules" ] || [ "$rules" != "$table" ]; then
  echo "FAIL: the Read deny rules and .github/agent/protected-paths.txt differ"
  diff <(printf '%s\n' "$rules") <(printf '%s\n' "$table"); fail=1
fi

# Registration: settings.json runs the hook before every Bash and PowerShell call (on Windows the
# Claude Code shell tool can be PowerShell).
if grep -qF '"matcher": "Bash|PowerShell"' .claude/settings.json && grep -qF 'deny-secret-reads.sh' .claude/settings.json; then :; else
  echo "FAIL: settings.json does not register the hook on Bash and PowerShell"; fail=1
fi

[ "$fail" = 0 ] && echo "secret hook: 28 blocked, 9 allowed, tables in sync"
exit "$fail"
