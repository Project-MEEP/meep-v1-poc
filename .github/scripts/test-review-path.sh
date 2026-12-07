#!/usr/bin/env bash
# SEC-07 (D140-A, D142-A): the review-path check's cases, and the workflow lines that put the AI
# review token in the `ai-review` environment and make `all-green` need the check.
# Run from the repository root. Exits non-zero on any failure.
set -u
check=.github/scripts/check-review-path.sh
wf=.github/workflows/ci.yml
fail=0
[ -f "$check" ] || { echo "FAIL: $check is missing"; exit 1; }

case_() { # $1 = pass|fail, $2 = case ID, $3 = changed paths, $4 = labels, $5 = event
  local rc
  EVENT_NAME="${5:-pull_request}" REVIEW_PATH_CHANGED="$3" REVIEW_PATH_LABELS="$4" bash "$check" > /dev/null 2>&1; rc=$?
  case "$1:$rc" in pass:0|fail:1) ;; *) echo "FAIL: $2 expected $1, the check exited $rc"; fail=1 ;; esac
}
nl=$'\n'
case_ pass P1 "crates/meep-core/src/lib.rs${nl}docs/x.md" ""
case_ fail F1 ".github/workflows/ci.yml" ""
case_ pass P2 ".github/workflows/ci.yml" "review-path-owner-approved"
case_ fail F2 ".github/ai-review/security-review-prompt.md" "documentation"
case_ fail F3 ".github/scripts/ai-review-gate.sh" ""
case_ fail F4 ".github/scripts/check-review-path.sh" "review-path-owner-approved-not"
case_ pass P3 ".github/workflows/ci.yml" "" push
case_ pass P4 ".github/scripts/guard.sh" ""
case_ fail F5 ".claude/settings.json" ""
case_ fail F6 ".claude/hooks/deny-secret-reads.sh" ""
case_ fail F7 ".github/agent/protected-paths.txt" ""
case_ pass P5 ".claude/README.md" ""

grep -qE '^    environment: ai-review$' "$wf" || { echo "FAIL: the ai-security-review job does not name the ai-review environment"; fail=1; }
[ "$(grep -cE '^    environment:' "$wf")" = 1 ] || { echo "FAIL: not exactly one job names an environment"; fail=1; }
grep -qE '^            --setting-sources user$' "$wf" || { echo "FAIL: the AI review loads settings from the checkout"; fail=1; }
grep -qE '^    needs: \[.*review-path.*\]$' "$wf" || { echo "FAIL: all-green does not need review-path"; fail=1; }
grep -qE 'types: \[opened, synchronize, reopened, edited, labeled, unlabeled\]' "$wf" || { echo "FAIL: CI does not re-run when a label changes"; fail=1; }

[ "$fail" = 0 ] && echo "review path: 5 pass, 7 fail as expected; environment, setting sources, needs and triggers in place"
exit "$fail"
