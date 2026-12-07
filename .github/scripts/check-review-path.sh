#!/usr/bin/env bash
# SEC-07 (owner decision D142-A): a pull request that changes anything under .github/ (workflows,
# actions, CI scripts, the review prompt, CODEOWNERS) or .claude/ (settings, hooks, skills), or
# .mcp.json, fails until the owner adds the label `review-path-owner-approved` after GitHub first
# saw the head commit. Sessions never add that label (shared rule 12): they act through the owner's
# GitHub sign-in, so the rule is what gives the label its meaning.
# Renames count on both sides (`--no-renames`). Both times are GitHub's own: the label's "labeled"
# event, and the earliest check suite created for the head commit (when the push reached GitHub),
# not the commit's own date, which the pusher sets. A push after the label needs it removed and
# added again. Anything that cannot be read fails.
# Limit: under `pull_request` the PR's own copy of the workflow runs, so a PR could remove this
# check. It is a tripwire that makes such a change visible and stops it by default, not a boundary.
# Inputs (env): EVENT_NAME, BASE_SHA, HEAD_SHA, PR_NUMBER, REPO, GH_TOKEN.
set -uo pipefail
label="review-path-owner-approved"
pattern='^(\.github/|\.claude/|\.mcp\.json$)'
summary() { echo "$1"; [ -n "${GITHUB_STEP_SUMMARY:-}" ] && printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"; return 0; }
fail() { summary "FAIL: review path: $1"; exit 1; }
epoch() { [ -n "$1" ] || return 1; date -d "$1" +%s 2>/dev/null; }

if [ "${EVENT_NAME:-pull_request}" != "pull_request" ]; then
  summary "review path: nothing to check (not a pull request; the AI review job does not run either)."; exit 0
fi

[ -n "${BASE_SHA:-}" ] && [ -n "${HEAD_SHA:-}" ] || fail "no base or head commit"
changed=$(git diff --no-renames --name-only "$BASE_SHA...$HEAD_SHA") || fail "git diff failed"

hits=$(printf '%s\n' "$changed" | grep -E "$pattern" || true)
if [ -z "$hits" ]; then
  summary "review path: unchanged."; exit 0
fi
files=$(printf '%s' "$hits" | tr '\n' ' ')

labels=$(gh api "repos/${REPO:-}/issues/${PR_NUMBER:-}/labels" --jq '.[].name') || fail "the pull request's labels could not be read"
if ! printf '%s\n' "$labels" | grep -xF "$label" > /dev/null; then
  fail "this pull request changes the AI review's path or the agent controls ($files). The owner reviews it and adds the label $label (D142-A)."
fi

labeled_at=$(gh api --paginate "repos/${REPO:-}/issues/${PR_NUMBER:-}/events" \
  --jq ".[] | select(.event == \"labeled\" and .label.name == \"$label\") | .created_at") || fail "the label's history could not be read"
labeled_at=$(printf '%s\n' "$labeled_at" | grep . | tail -1 || true)
label_time=$(epoch "$labeled_at") || fail "the label has no readable labeled event"

seen_at=$(gh api "repos/${REPO:-}/commits/$HEAD_SHA/check-suites" --jq '[.check_suites[].created_at] | min // empty') || fail "the head commit's check suites could not be read"
head_time=$(epoch "$seen_at") || fail "GitHub's time for the head commit could not be read"

if [ "$label_time" -lt "$head_time" ]; then
  fail "the label was added before GitHub saw the latest commit ($files). The owner reviews the new commit, then removes and re-adds $label."
fi
summary "review path: changed ($files) and approved by the owner's label after the latest push."
exit 0
