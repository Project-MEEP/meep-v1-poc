#!/usr/bin/env bash
# SEC-07 (owner decision D142-A): a pull request that changes the AI review's own path (the CI
# workflow, the AI review scripts, the review prompt, this check) or the agent controls
# (.claude/settings.json, .claude/hooks/, .github/agent/) fails until the owner adds the label
# `review-path-owner-approved`. Sessions never add that label (shared rule 12): they act
# through the owner's GitHub sign-in, so the rule is what gives the label its meaning.
# Limit: under `pull_request` the PR's own copy of the workflow runs, so a PR could remove this
# check. It is a tripwire that makes such a change visible and stops it by default, not a boundary.
# Inputs (env): EVENT_NAME, BASE_SHA, HEAD_SHA, PR_NUMBER, REPO, GH_TOKEN. For the unit test only:
# REVIEW_PATH_CHANGED (newline-separated paths) and REVIEW_PATH_LABELS (newline-separated labels).
set -u
label="review-path-owner-approved"
pattern='^(\.github/workflows/ci\.yml|\.github/scripts/ai-review-[^/]*\.sh|\.github/scripts/check-review-path\.sh|\.github/ai-review/|\.claude/settings\.json|\.claude/hooks/|\.github/agent/)'
summary() { echo "$1"; [ -n "${GITHUB_STEP_SUMMARY:-}" ] && printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"; return 0; }

if [ "${EVENT_NAME:-pull_request}" != "pull_request" ]; then
  summary "review path: nothing to check (not a pull request)."; exit 0
fi

if [ -n "${REVIEW_PATH_CHANGED+set}" ]; then
  changed="$REVIEW_PATH_CHANGED"
else
  [ -n "${BASE_SHA:-}" ] && [ -n "${HEAD_SHA:-}" ] || { summary "FAIL: review path: no base or head commit"; exit 1; }
  changed=$(git diff --name-only "$BASE_SHA...$HEAD_SHA") || { summary "FAIL: review path: git diff failed"; exit 1; }
fi

hits=$(printf '%s\n' "$changed" | grep -E "$pattern" || true)
if [ -z "$hits" ]; then
  summary "review path: unchanged."; exit 0
fi

if [ -n "${REVIEW_PATH_LABELS+set}" ]; then
  labels="$REVIEW_PATH_LABELS"
else
  labels=$(gh api "repos/${REPO:-}/issues/${PR_NUMBER:-}/labels" --jq '.[].name') \
    || { summary "FAIL: review path: the pull request's labels could not be read"; exit 1; }
fi

files=$(printf '%s' "$hits" | tr '\n' ' ')
if printf '%s\n' "$labels" | grep -qxF "$label"; then
  summary "review path: changed ($files) and approved by the owner's label."; exit 0
fi
summary "FAIL: review path: this pull request changes the AI review's own path ($files). The owner reviews it and adds the label $label (D142-A)."
exit 1
