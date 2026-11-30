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
