#!/usr/bin/env bash
# SEC-07 (owner decision D142-A): a pull request that changes anything under .github/ (workflows,
# actions, CI scripts, the review prompt, CODEOWNERS) or .claude/ (settings, hooks, skills), or
# .mcp.json, fails until the label `review-path-owner-approved` is added after the head commit
# reached this pull request: by the owner, or by Executive Coordination at the owner's standing
# instruction once the independent review has read the diff (D142-A, amended 2026-12-08). Other
# sessions never add that label (shared rule 12): they act through the owner's GitHub sign-in, so
# the rule is what gives the label its meaning.
# Renames count on both sides (`--no-renames`). Both times are GitHub's own: the label's "labeled"
# event, and the earliest `pull_request` workflow run of THIS pull request for the head commit. Not
# the commit's date (the pusher sets it), and not the commit's first check suite (a commit pushed to
# another branch first would carry an older one). A push after the label needs it removed and added
# again. Anything that cannot be read fails. `--filters` prints the two jq filters for the tests.
# Limits: under `pull_request` the PR's own copy of the workflow runs, so a PR could remove this
# check. It is a tripwire that makes such a change visible and stops it by default, not a boundary.
# Restoring an earlier head of this pull request's own branch after the label passes, because that
# head's first run on this pull request predates the label; it needs write access (owner decision
# "123 accept", 2026-12-07). A pull request whose runs list no pull request (a fork, an odd head
# state) can never pass: the run read comes back empty, which fails closed. Any account with triage
# or write access can add the label; the check reads no actor, because today every such account is
# the owner's, which sessions share, so an actor check could not tell the owner from a session. Add
# one when a second collaborator or a session identity exists (owner: "Answer M-S6 accept",
# 2026-12-07).
# Inputs (env): EVENT_NAME, BASE_SHA, HEAD_SHA, PR_NUMBER, REPO, GH_TOKEN.
set -uo pipefail
label="review-path-owner-approved"
pattern='^(\.github/|\.claude/|\.mcp\.json$)'
summary() { echo "$1"; [ -n "${GITHUB_STEP_SUMMARY:-}" ] && printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"; return 0; }
fail() { summary "FAIL: review path: $1"; exit 1; }
epoch() { [ -n "$1" ] || return 1; date -d "$1" +%s 2>/dev/null; }
# The label's "labeled" times, one per line, from the issue events.
labeled_filter=".[] | select(.event == \"labeled\" and .label.name == \"$label\") | .created_at"
# The same events with who added the label: "<time> <account>", one per line. Visibility only, for
# the job summary (owner, "135 yes + log", 2026-12-08); it is never a control.
labeled_by_filter=".[] | select(.event == \"labeled\" and .label.name == \"$label\") | .created_at + \" \" + (.actor.login // \"unknown\")"
# This pull request's own workflow runs for the head commit: their creation times, one per line.
runs_filter() { printf '.workflow_runs[] | select(any(.pull_requests[]?; .number == %s)) | .created_at' "$1"; }
if [ "${1:-}" = "--filters" ]; then
  printf 'labeled\t%s\nruns\t%s\nlabeled_by\t%s\n' "$labeled_filter" "$(runs_filter "${2:-0}")" "$labeled_by_filter"; exit 0
fi

if [ "${EVENT_NAME:-pull_request}" != "pull_request" ]; then
  summary "review path: nothing to check (not a pull request; the AI review job does not run either)."; exit 0
fi

[ -n "${BASE_SHA:-}" ] && [ -n "${HEAD_SHA:-}" ] || fail "no base or head commit"
# NUL-delimited names (-z): Git does not quote them, so a name with non-ASCII characters or a line
# break is matched as it is (Codex on #123: a quoted ".github/..." name escaped the pattern).
names=$(mktemp) || fail "no temporary file"
trap 'rm -f "$names"' EXIT
git diff --no-renames --name-only -z "$BASE_SHA...$HEAD_SHA" > "$names" || fail "git diff failed"
hits=$(grep -zE "$pattern" "$names" | tr '\0' '\n' || true)
if [ -z "$hits" ]; then
  summary "review path: unchanged."; exit 0
fi
files=$(printf '%s' "$hits" | tr '\n' ' ')

labels=$(gh api "repos/${REPO:-}/issues/${PR_NUMBER:-}/labels" --jq '.[].name') || fail "the pull request's labels could not be read"
if ! printf '%s\n' "$labels" | grep -xF "$label" > /dev/null; then
  fail "this pull request changes the AI review's path or the agent controls ($files). The owner reviews it and adds the label $label (D142-A)."
fi

labeled_at=$(gh api --paginate "repos/${REPO:-}/issues/${PR_NUMBER:-}/events" --jq "$labeled_filter") \
  || fail "the label's history could not be read"
labeled_at=$(printf '%s\n' "$labeled_at" | grep . | sort | tail -1 || true)
label_time=$(epoch "$labeled_at") || fail "the label has no readable labeled event"

case "${PR_NUMBER:-}" in ''|*[!0-9]*) fail "no pull request number" ;; esac
seen_at=$(gh api --paginate "repos/${REPO:-}/actions/runs?head_sha=$HEAD_SHA&event=pull_request&per_page=100" \
  --jq "$(runs_filter "$PR_NUMBER")") || fail "this pull request's workflow runs could not be read"
seen_at=$(printf '%s\n' "$seen_at" | grep . | sort | head -1 || true)
head_time=$(epoch "$seen_at") || fail "no workflow run of this pull request for the head commit"

if [ "$label_time" -lt "$head_time" ]; then
  fail "the label was added before the latest commit reached this pull request ($files). The owner reviews the new commit, then removes and re-adds $label."
fi
summary "review path: changed ($files) and approved by the label after the latest push."
# Who added the latest label, and when: visibility only. A read that fails is reported, never a
# failure of the check; every account that can label is the owner's today (D142-A, M-S6).
labeled_by=$(gh api --paginate "repos/${REPO:-}/issues/${PR_NUMBER:-}/events" --jq "$labeled_by_filter" 2>/dev/null \
  | grep . | sort | tail -1 || true)
summary "review path: label $label last added at ${labeled_by:-an unknown time by an unknown account}."
exit 0
