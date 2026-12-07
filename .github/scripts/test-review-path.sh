#!/usr/bin/env bash
# SEC-07 (D140-A, D142-A): the review-path check's cases, run through real `git diff` in a scratch
# repository, and the workflow lines that keep the AI review token in the `ai-review` environment,
# out of push events and away from the checkout's settings.
# Run from the repository root. Exits non-zero on any failure.
set -u
check="$PWD/.github/scripts/check-review-path.sh"
wf=.github/workflows/ci.yml
fail=0; passed=0; failed=0
[ -f "$check" ] || { echo "FAIL: .github/scripts/check-review-path.sh is missing"; exit 1; }

tmp=$(mktemp -d) || { echo "FAIL: no temporary directory"; exit 1; }
trap 'rm -rf "$tmp"' EXIT
g() { git -C "$tmp" -c core.autocrlf=false -c user.name=t -c user.email=t@example.com "$@"; }
g init -q
mkdir -p "$tmp/.github/workflows" "$tmp/.claude/hooks" "$tmp/crates"
for f in .github/workflows/ci.yml .github/CODEOWNERS .claude/hooks/h.sh crates/a.rs; do echo base > "$tmp/$f"; done
g add -A; g commit -qm base; base=$(g rev-parse HEAD)

# case_ expect id change-commands [labels] [label-time-offset] [event]
case_() {
  local expect=$1 id=$2 change=$3 labels=${4-} offset=${5-} event=${6:-pull_request} head rc ht
  g checkout -q --detach "$base"
  (cd "$tmp" && eval "$change") && g add -A && g commit -qm "$id" --allow-empty
  head=$(g rev-parse HEAD); ht=$(g log -1 --format=%ct HEAD)
  (
    cd "$tmp"
    export EVENT_NAME="$event" BASE_SHA="$base" HEAD_SHA="$head" REVIEW_PATH_LABELS="$labels"
    export REVIEW_PATH_HEAD_TIME="$ht" REVIEW_PATH_LABEL_TIME="$((ht + ${offset:-0}))"
    bash "$check" > /dev/null 2>&1
  ); rc=$?
  case "$expect:$rc" in
    pass:0) passed=$((passed + 1)) ;;
    fail:1) failed=$((failed + 1)) ;;
    *) echo "FAIL: $id expected $expect, the check exited $rc"; fail=1 ;;
  esac
}
L=review-path-owner-approved
case_ pass U1 'echo x >> crates/a.rs'
case_ fail F1 'git mv .github/workflows/ci.yml .github/workflows/ci2.yml'
case_ fail F2 'echo "    environment: ai-review" > .github/workflows/x.yml'
case_ fail F3 'echo "{}" > .mcp.json'
case_ fail F4 'echo x >> .github/CODEOWNERS'
case_ fail F5 'mkdir -p scripts && git mv .claude/hooks/h.sh scripts/h.sh'
case_ fail F6 'echo "    environment: ai-review" > .github/workflows/x.yml' "documentation"
case_ pass P1 'echo "    environment: ai-review" > .github/workflows/x.yml' "$L" 60
case_ fail F7 'echo "    environment: ai-review" > .github/workflows/x.yml' "$L" -60
case_ pass P2 'echo x >> .github/workflows/ci.yml' "" "" push
out=$(cd "$tmp" && EVENT_NAME=pull_request BASE_SHA= HEAD_SHA= bash "$check" 2>&1); rc=$?
if [ "$rc" = 1 ]; then failed=$((failed + 1)); else echo "FAIL: F8 a missing base commit did not fail (exit $rc)"; fail=1; fi

grep -qE '^    environment: ai-review$' "$wf" || { echo "FAIL: the ai-security-review job does not name the ai-review environment"; fail=1; }
[ "$(grep -cE '^    environment:' "$wf")" = 1 ] || { echo "FAIL: not exactly one job names an environment"; fail=1; }
grep -qE "^    if: github.event_name == 'pull_request'$" "$wf" || { echo "FAIL: the AI review job is not limited to pull requests"; fail=1; }
grep -qF '.key == "ai-security-review" and .value.result == "skipped"' "$wf" || { echo "FAIL: all-green does not accept the review job skipped outside pull requests"; fail=1; }
grep -qE '^            --setting-sources user$' "$wf" || { echo "FAIL: the AI review loads settings from the checkout"; fail=1; }
grep -qE '^    needs: \[.*review-path.*\]$' "$wf" || { echo "FAIL: all-green does not need review-path"; fail=1; }
grep -qE 'types: \[opened, synchronize, reopened, edited, labeled, unlabeled\]' "$wf" || { echo "FAIL: CI does not re-run when a label changes"; fail=1; }

[ "$fail" = 0 ] && echo "review path: $passed pass, $failed fail as expected through git diff; environment, pull-request-only review, setting sources, needs and triggers in place"
exit "$fail"
