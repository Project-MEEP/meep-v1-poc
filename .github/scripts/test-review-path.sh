#!/usr/bin/env bash
# SEC-07 (D140-A, D142-A): the review-path check's cases, run through real `git diff` in a scratch
# repository and through the check's real GitHub reads, answered by a stub `gh`; and the workflow
# lines that keep the AI review token in the `ai-review` environment, out of push events and away
# from the checkout's settings. Run from the repository root. Exits non-zero on any failure.
set -u
check="$PWD/.github/scripts/check-review-path.sh"
wf=.github/workflows/ci.yml
fail=0; passed=0; failed=0
[ -f "$check" ] || { echo "FAIL: .github/scripts/check-review-path.sh is missing"; exit 1; }

tmp=$(mktemp -d) || { echo "FAIL: no temporary directory"; exit 1; }
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/repo" "$tmp/bin"
# The stub answers the three reads the check makes. STUB_FAIL names a read that errors.
cat > "$tmp/bin/gh" <<'STUB'
#!/usr/bin/env bash
case "$*" in *"${STUB_FAIL:-no-read-fails}"*) exit 1 ;; esac
case "$*" in
  */labels*) printf '%s\n' "${STUB_LABELS:-}" ;;
  */events*) [ -n "${STUB_LABELED_AT:-}" ] && printf '%s\n' "$STUB_LABELED_AT" ;;
  */actions/runs*) [ -n "${STUB_SEEN_AT:-}" ] && printf '%s\n' "$STUB_SEEN_AT" ;;
esac
exit 0
STUB
chmod +x "$tmp/bin/gh"

r="$tmp/repo"
g() { git -C "$r" -c core.autocrlf=false -c user.name=t -c user.email=t@example.com "$@"; }
g init -q
mkdir -p "$r/.github/workflows" "$r/.claude/hooks" "$r/crates"
for f in .github/workflows/ci.yml .github/CODEOWNERS .claude/hooks/h.sh crates/a.rs; do echo base > "$r/$f"; done
g add -A; g commit -qm base; base=$(g rev-parse HEAD)

# case_ expect id change [labels] [labeled-at] [seen-at] [failing-read] [event]
case_() {
  local expect=$1 id=$2 change=$3 head rc
  g checkout -q --detach "$base"
  (cd "$r" && eval "$change") && g add -A && g commit -qm "$id" --allow-empty
  head=$(g rev-parse HEAD)
  (
    cd "$r"
    export PATH="$tmp/bin:$PATH" EVENT_NAME="${8:-pull_request}" BASE_SHA="$base" HEAD_SHA="$head"
    export REPO=o/r PR_NUMBER=1 STUB_LABELS="${4-}" STUB_LABELED_AT="${5-}" STUB_SEEN_AT="${6-}" STUB_FAIL="${7:-no-read-fails}"
    bash "$check" > /dev/null 2>&1
  ); rc=$?
  case "$expect:$rc" in
    pass:0) passed=$((passed + 1)) ;;
    fail:1) failed=$((failed + 1)) ;;
    *) echo "FAIL: $id expected $expect, the check exited $rc"; fail=1 ;;
  esac
}
L=review-path-owner-approved
W='echo "    environment: ai-review" > .github/workflows/x.yml'
case_ pass U1 'echo x >> crates/a.rs'
case_ fail F1 'git mv .github/workflows/ci.yml .github/workflows/ci2.yml'
case_ fail F2 "$W"
case_ fail F3 'echo "{}" > .mcp.json'
case_ fail F4 'echo x >> .github/CODEOWNERS'
case_ fail F5 'mkdir -p scripts && git mv .claude/hooks/h.sh scripts/h.sh'
case_ fail F6 "$W" documentation
# F13: a protected name Git would quote (non-ASCII) is still matched (Codex on #123).
case_ fail F13 'printf "x\n" > .github/workflows/$(printf "\303\251").yml'
case_ pass P1 "$W" "$L" 2026-12-07T10:00:00Z 2026-12-07T09:00:00Z
# The label before the head commit reached this pull request, whatever date the commit carries.
case_ fail F7 "$W" "$L" 2026-12-07T08:00:00Z 2026-12-07T09:00:00Z
# Fail-closed reads: no labeled event, no workflow run of this pull request, a read that errors.
# F9: an empty label time must fail, not read as midnight today (head seen long before today).
case_ fail F9 "$W" "$L" "" 2020-01-01T00:00:00Z
case_ fail F10 "$W" "$L" 2026-12-07T10:00:00Z ""
case_ fail F11 "$W" "$L" 2026-12-07T10:00:00Z 2026-12-07T09:00:00Z /events
case_ fail F12 "$W" "$L" 2026-12-07T10:00:00Z 2026-12-07T09:00:00Z /actions/runs
case_ pass P2 'echo x >> .github/workflows/ci.yml' "" "" "" "" push
out=$(cd "$r" && PATH="$tmp/bin:$PATH" EVENT_NAME=pull_request BASE_SHA= HEAD_SHA= bash "$check" 2>&1); rc=$?
if [ "$rc" = 1 ]; then failed=$((failed + 1)); else echo "FAIL: F8 a missing base commit did not fail (exit $rc)"; fail=1; fi

# The two jq filters themselves, on saved samples of GitHub's responses (the stub above skips them).
# jq is on CI's runners; a developer machine without it skips this part, and CI fails without it.
samples=.github/scripts/review-path-samples
filter() { bash "$check" --filters "$2" | awk -F'\t' -v k="$1" '$1 == k {print $2}'; }
if command -v jq > /dev/null; then
  got=$(jq -r "$(filter labeled 1)" "$samples/events.json" | sort | tail -1)
  [ "$got" = "2026-12-07T10:00:00Z" ] || { echo "FAIL: J1 the labeled filter gave '$got', not the latest labeled event of the label"; fail=1; }
  got=$(jq -r "$(filter runs 1)" "$samples/runs.json" | sort | head -1)
  [ "$got" = "2026-12-07T09:00:00Z" ] || { echo "FAIL: J2 the runs filter gave '$got', not this pull request's first run (an earlier run on another branch must not count)"; fail=1; }
  got=$(jq -r "$(filter runs 3)" "$samples/runs.json")
  [ -z "$got" ] || { echo "FAIL: J3 the runs filter found runs for a pull request that has none"; fail=1; }
  got=$(jq -r "$(filter labeled_by 1)" "$samples/events.json" | sort | tail -1)
  [ "$got" = "2026-12-07T10:00:00Z sample-owner" ] || { echo "FAIL: J4 the labeled_by filter gave '$got', not the latest label's time and account"; fail=1; }
elif [ -n "${CI:-}" ]; then
  echo "FAIL: jq is required in CI for the filter tests"; fail=1
else
  echo "note: jq is not installed here; the filter tests J1 to J4 run in CI"
fi

grep -qE '^    environment: ai-review$' "$wf" || { echo "FAIL: the ai-security-review job does not name the ai-review environment"; fail=1; }
[ "$(grep -cE '^    environment:' "$wf")" = 1 ] || { echo "FAIL: not exactly one job names an environment"; fail=1; }
grep -qE "^    if: github.event_name == 'pull_request'$" "$wf" || { echo "FAIL: the AI review job is not limited to pull requests"; fail=1; }
grep -qF '.key == "ai-security-review" and .value.result == "skipped"' "$wf" || { echo "FAIL: all-green does not accept the review job skipped outside pull requests"; fail=1; }
grep -qE '^            --setting-sources user$' "$wf" || { echo "FAIL: the AI review loads settings from the checkout"; fail=1; }
grep -qE '^    needs: \[.*review-path.*\]$' "$wf" || { echo "FAIL: all-green does not need review-path"; fail=1; }
grep -qE 'types: \[opened, synchronize, reopened, edited, labeled, unlabeled\]' "$wf" || { echo "FAIL: CI does not re-run when a label changes"; fail=1; }

grep -qE '^  push:$' "$wf" && grep -qE '^    branches: \[main\]$' "$wf" || { echo "FAIL: CI push trigger is not limited to main"; fail=1; }
[ "$fail" = 0 ] && echo "review path: $passed pass, $failed fail as expected through git diff and the label reads; environment, pull-request-only review, setting sources, needs and triggers in place"
exit "$fail"
