#!/usr/bin/env bash
# SEC-07 (owner decision D142-A): a pull request that changes anything under .github/ (workflows,
# actions, CI scripts, the review prompt, CODEOWNERS) or .claude/ (settings, hooks, skills), or
# .mcp.json, fails until the owner adds the label `review-path-owner-approved` after its latest
# commit. Sessions never add that label (shared rule 12): they act through the owner's GitHub
# sign-in, so the rule is what gives the label its meaning.
# Renames count on both sides (`--no-renames`). A label added before the head commit does not
# count, so a push after the owner's review needs the label again (remove and re-add it).
# Limit: under `pull_request` the PR's own copy of the workflow runs, so a PR could remove this
# check. It is a tripwire that makes such a change visible and stops it by default, not a boundary.
# Inputs (env): EVENT_NAME, BASE_SHA, HEAD_SHA, PR_NUMBER, REPO, GH_TOKEN. For the unit test only:
# REVIEW_PATH_LABELS (newline-separated labels), REVIEW_PATH_LABEL_TIME and REVIEW_PATH_HEAD_TIME
# (seconds since the epoch), in place of the GitHub API reads.
set -u
label="review-path-owner-approved"
pattern='^(\.github/|\.claude/|\.mcp\.json$)'
summary() { echo "$1"; [ -n "${GITHUB_STEP_SUMMARY:-}" ] && printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"; return 0; }

if [ "${EVENT_NAME:-pull_request}" != "pull_request" ]; then
  summary "review path: nothing to check (not a pull request; the AI review job does not run either)."; exit 0
fi

[ -n "${BASE_SHA:-}" ] && [ -n "${HEAD_SHA:-}" ] || { summary "FAIL: review path: no base or head commit"; exit 1; }
changed=$(git diff --no-renames --name-only "$BASE_SHA...$HEAD_SHA") || { summary "FAIL: review path: git diff failed"; exit 1; }

hits=$(printf '%s\n' "$changed" | grep -E "$pattern" || true)
if [ -z "$hits" ]; then
  summary "review path: unchanged."; exit 0
fi
files=$(printf '%s' "$hits" | tr '\n' ' ')

if [ -n "${REVIEW_PATH_LABELS+set}" ]; then
  labels="$REVIEW_PATH_LABELS"
else
  labels=$(gh api "repos/${REPO:-}/issues/${PR_NUMBER:-}/labels" --jq '.[].name') \
    || { summary "FAIL: review path: the pull request's labels could not be read"; exit 1; }
fi
if ! printf '%s\n' "$labels" | grep -xF "$label" > /dev/null; then
  summary "FAIL: review path: this pull request changes the AI review's path or the agent controls ($files). The owner reviews it and adds the label $label (D142-A)."
  exit 1
fi

if [ -n "${REVIEW_PATH_LABEL_TIME+set}" ]; then
  label_time="$REVIEW_PATH_LABEL_TIME"
else
  labeled_at=$(gh api --paginate "repos/${REPO:-}/issues/${PR_NUMBER:-}/events" \
    --jq ".[] | select(.event == \"labeled\" and .label.name == \"$label\") | .created_at" | tail -1) \
    || { summary "FAIL: review path: the label's history could not be read"; exit 1; }
  label_time=$(date -d "$labeled_at" +%s 2>/dev/null) || { summary "FAIL: review path: the label's time could not be read"; exit 1; }
fi
if [ -n "${REVIEW_PATH_HEAD_TIME+set}" ]; then
  head_time="$REVIEW_PATH_HEAD_TIME"
else
  head_time=$(git log -1 --format=%ct "$HEAD_SHA") || { summary "FAIL: review path: the head commit's time could not be read"; exit 1; }
fi
case "$label_time$head_time" in *[!0-9]*|'') summary "FAIL: review path: a time is not a number"; exit 1 ;; esac
if [ "$label_time" -lt "$head_time" ]; then
  summary "FAIL: review path: the label was added before the latest commit ($files). The owner reviews the new commit, then removes and re-adds $label."
  exit 1
fi
summary "review path: changed ($files) and approved by the owner's label after the latest commit."
exit 0
