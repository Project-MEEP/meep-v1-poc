#!/usr/bin/env bash
# SEC-07 (item 4): a PreToolUse hook on the Bash and PowerShell tools. It blocks a command that
# names a protected path (.github/agent/protected-paths.txt, the same paths as the Read deny rules
# in settings.json) or reads the environment (.github/agent/dump-commands.txt). Claude Code passes
# the tool call as JSON on stdin; exit 2 blocks it and shows stderr to the model. Input it cannot
# read, a missing table and a pattern grep cannot run are blocked too. It never prints the command
# or any environment value, only the rule that matched. Matching ignores case (Windows paths do).
# Limits (SEC-07, owner decision D141-C): this is a text match, a guardrail and not a boundary. On
# Windows Claude Code runs `bash` hooks in Git Bash, so Git Bash must be installed; if the hook
# cannot start at all, or times out, Claude Code treats that as no decision and the command runs.
# The controls of record are removal (no credentials in an agent's shell) and branch protection.
set -u
root="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
block() { echo "Blocked by SEC-07: $1. Secret files and environment reads are not run by agents." >&2; exit 2; }

input=$(cat) || block "the hook could not read its input"

# The value of the first "command" key, as a JSON string, decoded enough to match: \" \\ \/ \t \n.
# It jumps from one quote or backslash to the next, so a long command (a heredoc) stays fast.
rest=${input#*\"command\"}
[ "$rest" != "$input" ] || block "no command in the hook input"
rest=${rest#"${rest%%[!$' \t\r\n']*}"}
[ "${rest:0:1}" = ":" ] || block "the hook input is not JSON it can read"
rest=${rest:1}
rest=${rest#"${rest%%[!$' \t\r\n']*}"}
[ "${rest:0:1}" = '"' ] || block "the command is not a JSON string"
rest=${rest:1}
cmd=""
while :; do
  chunk=${rest%%[\"\\]*}
  cmd+=$chunk
  rest=${rest:${#chunk}}
  [ -n "$rest" ] || block "the command string is not closed"
  [ "${rest:0:1}" = '"' ] && break
  e=${rest:1:1}
  case "$e" in
    n) cmd+=$'\n'; rest=${rest:2} ;;
    t) cmd+=$'\t'; rest=${rest:2} ;;
    r) cmd+=$'\r'; rest=${rest:2} ;;
    u) cmd+="?"; rest=${rest:6} ;;
    '') block "the command string is not closed" ;;
    *) cmd+="$e"; rest=${rest:2} ;;
  esac
done

paths="$root/.github/agent/protected-paths.txt"
dumps="$root/.github/agent/dump-commands.txt"
[ -r "$paths" ] && [ -r "$dumps" ] || block "the protected-path tables are missing"

# match: 0 = matches, 1 = no match, anything else (a bad pattern) blocks.
match() { printf '%s' "$cmd" | grep -Eiq -- "$1"; local rc=$?; [ "$rc" -le 1 ] || block "a table pattern cannot run"; return "$rc"; }

rules=(); res=(); dumpres=()
while IFS=$'\t' read -r rule re || [ -n "$rule" ]; do
  case "$rule" in ''|'#'*) continue ;; esac
  [ -n "$re" ] || block "a protected-path line has no pattern"
  rules+=("$rule"); res+=("$re")
done < "$paths"
while IFS= read -r re || [ -n "$re" ]; do
  case "$re" in ''|'#'*) continue ;; esac
  dumpres+=("$re")
done < "$dumps"
[ "${#res[@]}" -gt 0 ] && [ "${#dumpres[@]}" -gt 0 ] || block "a protected-path table is empty"

# One grep for every pattern (each grep start is slow on Windows); the rule is named only on a hit.
all=$(printf '(%s)|' "${res[@]}" "${dumpres[@]}"); all=${all%|}
if ! match "$all"; then exit 0; fi
for i in "${!res[@]}"; do
  if match "${res[$i]}"; then block "the command names a path under ${rules[$i]}"; fi
done
block "the command reads the environment"
