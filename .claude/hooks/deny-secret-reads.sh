#!/usr/bin/env bash
# SEC-07 (item 4): a PreToolUse hook on Bash. It blocks a command that names a protected path
# (.github/agent/protected-paths.txt, the same paths as the Read deny rules in settings.json) or
# dumps the environment (.github/agent/dump-commands.txt). Claude Code passes the tool call as JSON
# on stdin; exit 2 blocks it and shows stderr to the model. It fails closed: input it cannot read
# is blocked. It never prints the command or any environment value, only the rule that matched.
# A text match is a guardrail, not a boundary (SEC-07, D141): the controls of record are removal
# (no credentials in an agent's shell) and branch protection.
set -u
root="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
block() { echo "Blocked by SEC-07: $1. Secret files and environment dumps are not read by agents." >&2; exit 2; }

input=$(cat) || block "the hook could not read its input"

# The value of "command" as a JSON string, decoded enough to match: \" \ \/ \t \n.
rest=${input#*\"command\"}
[ "$rest" != "$input" ] || block "no command in the hook input"
rest=${rest#"${rest%%[!$' \t\r\n']*}"}
[ "${rest:0:1}" = ":" ] || block "the hook input is not JSON it can read"
rest=${rest:1}
rest=${rest#"${rest%%[!$' \t\r\n']*}"}
[ "${rest:0:1}" = '"' ] || block "the command is not a JSON string"
cmd=""; i=1; n=${#rest}; closed=0
while [ "$i" -lt "$n" ]; do
  c=${rest:i:1}
  if [ "$c" = '\' ]; then
    e=${rest:i+1:1}
    case "$e" in
      n) cmd+=$'\n' ;; t) cmd+=$'\t' ;; r) cmd+=$'\r' ;;
      u) cmd+="?"; i=$((i + 4)) ;;
      *) cmd+="$e" ;;
    esac
    i=$((i + 2)); continue
  fi
  if [ "$c" = '"' ]; then closed=1; break; fi
  cmd+="$c"; i=$((i + 1))
done
[ "$closed" = 1 ] || block "the command string is not closed"

paths="$root/.github/agent/protected-paths.txt"
dumps="$root/.github/agent/dump-commands.txt"
[ -r "$paths" ] && [ -r "$dumps" ] || block "the protected-path tables are missing"

while IFS=$'\t' read -r rule re; do
  case "$rule" in ''|'#'*) continue ;; esac
  [ -n "$re" ] || block "a protected-path line has no pattern"
  if printf '%s' "$cmd" | grep -Eq -- "$re"; then block "the command names a path under $rule"; fi
done < "$paths"

while IFS= read -r re; do
  case "$re" in ''|'#'*) continue ;; esac
  if printf '%s' "$cmd" | grep -Eiq -- "$re"; then block "the command prints the environment"; fi
done < "$dumps"
exit 0
