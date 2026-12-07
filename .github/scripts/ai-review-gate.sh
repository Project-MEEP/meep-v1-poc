#!/usr/bin/env bash
# VZ-02: the gate for the Claude Code security review.
# Inputs (env): PLAN_RUN (true|false), PLAN_REASON, ACTION_OUTCOME (success|failure|skipped),
#   STRUCTURED_OUTPUT (JSON {"findings":[{"severity","file","summary"}]}), AI_REVIEW_ENFORCE (true|false),
#   IS_FORK (true|false: the pull request comes from a fork).
# Two kinds of failure (owner decision M-S2b, 2026-12-07, "M-S2b yes"; process log PL-79):
# - A review that should have run and did not (no token on a same-repository pull request, no prompt, the action
#   failed or returned no valid result) FAILS ALWAYS: a report-only gate once hid an authentication failure.
# - Findings at high or critical fail only once the owner sets AI_REVIEW_ENFORCE=true (report-only before).
# Legitimate skips pass: not a pull request, nothing reviewable changed, and a fork pull request (no secrets by
# design; Codex is the reviewer of record for forks, VZ-02).
set -u
summary() { echo "$1"; [ -n "${GITHUB_STEP_SUMMARY:-}" ] && printf '%s\n' "$1" >> "$GITHUB_STEP_SUMMARY"; return 0; }
enforce="${AI_REVIEW_ENFORCE:-false}"
not_run() { summary "FAIL: AI security review did not run: $1 (M-S2b: this fails even in report-only mode)."; exit 1; }
findings_fail() { if [ "$enforce" = "true" ]; then summary "FAIL: $1"; exit 1; fi; summary "WARNING (report-only, VZ-02): $1"; exit 0; }

if [ "${PLAN_RUN:-}" != "true" ]; then
  case "${PLAN_REASON:-}" in
    "not a pull request"|"no source, build, workflow or rules files changed")
      summary "AI security review: nothing to review (${PLAN_REASON})."; exit 0 ;;
    "CLAUDE_CODE_OAUTH_TOKEN is not available to this run"*)
      if [ "${IS_FORK:-false}" = "true" ]; then
        summary "AI security review: nothing to review (a fork pull request gets no secrets; Codex reviews it, VZ-02)."; exit 0
      fi
      not_run "${PLAN_REASON}" ;;
    *) not_run "${PLAN_REASON:-the plan gave no reason}" ;;
  esac
fi
[ "${ACTION_OUTCOME:-}" = "success" ] || not_run "the review action did not complete (${ACTION_OUTCOME:-unknown})"
command -v jq > /dev/null || { summary "FAIL: jq missing"; exit 1; }
# Every finding must be an object with a known severity; anything else is not a review result.
valid='(.findings | type == "array") and (.findings | all(.[]; type == "object" and (.severity | IN("critical","high","medium","low","info"))))'
if ! printf '%s' "${STRUCTURED_OUTPUT:-}" | jq -e "$valid" > /dev/null 2>&1; then
  not_run "the review returned no valid structured result"
fi
blocking=$(printf '%s' "$STRUCTURED_OUTPUT" | jq -r '[.findings[] | select(.severity=="high" or .severity=="critical")] | length' 2>/dev/null)
total=$(printf '%s' "$STRUCTURED_OUTPUT" | jq -r '.findings | length' 2>/dev/null)
case "$blocking:$total" in *[!0-9:]*|:*|*:) not_run "the review's finding counts could not be read" ;; esac
summary "AI security review: $total finding(s), $blocking at high or critical."
printf '%s' "$STRUCTURED_OUTPUT" | jq -r '.findings[] | "- [\(.severity)] \(.file): \(.summary)"' | while IFS= read -r l; do summary "$l"; done
[ "$blocking" -gt 0 ] && findings_fail "$blocking finding(s) at high or critical."
exit 0
