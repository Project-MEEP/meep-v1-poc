#!/usr/bin/env bash
# M-S2b (PL-79): the AI review gate fails whenever the review should have run and did not, even in
# report-only mode; findings still fail only when AI_REVIEW_ENFORCE=true. Run from the repository root.
set -u
gate=.github/scripts/ai-review-gate.sh
fail=0; n=0
[ -f "$gate" ] || { echo "FAIL: $gate is missing"; exit 1; }
command -v jq > /dev/null || { if [ -n "${CI:-}" ]; then echo "FAIL: jq is required in CI"; exit 1; fi; echo "note: jq is not installed here; the gate tests run in CI"; exit 0; }

clean='{"findings":[]}'
high='{"findings":[{"severity":"high","file":"a.rs","summary":"x"}]}'
tok="CLAUDE_CODE_OAUTH_TOKEN is not available to this run (not set, or a fork pull request)"
# case_ expect id PLAN_RUN PLAN_REASON ACTION_OUTCOME STRUCTURED_OUTPUT AI_REVIEW_ENFORCE IS_FORK
case_() {
  local rc
  PLAN_RUN="$3" PLAN_REASON="$4" ACTION_OUTCOME="$5" STRUCTURED_OUTPUT="$6" AI_REVIEW_ENFORCE="$7" IS_FORK="$8" \
    bash "$gate" > /dev/null 2>&1; rc=$?
  n=$((n + 1))
  case "$1:$rc" in pass:0|fail:1) ;; *) echo "FAIL: $2 expected $1, the gate exited $rc"; fail=1 ;; esac
}
# Legitimate skips pass.
case_ pass S1 false "not a pull request" skipped "" false false
case_ pass S2 false "no source, build, workflow or rules files changed" skipped "" false false
case_ pass S3 false "$tok" skipped "" false true
# The review should have run and did not: fails even in report-only mode.
case_ fail N1 false "$tok" skipped "" false false
case_ fail N2 false "no review prompt on the base commit yet (first pull request that adds it)" skipped "" false false
case_ fail N3 true "review required" failure "" false false
case_ fail N4 true "review required" success "" false false
case_ fail N5 true "review required" success "not json" false false
case_ fail N6 false "" skipped "" false false
case_ fail N7 true "review required" cancelled "" false false
case_ fail N8 true "review required" skipped "" false false
case_ fail N9 true "review required" success '{}' false false
case_ fail N10 true "review required" success '{"findings":null}' false false
case_ fail N11 true "review required" success '{"findings":["x"]}' true false
case_ fail N12 true "review required" success '{"findings":[{"severity":"urgent","file":"a","summary":"b"}]}' true false
case_ fail N13 false "$tok" skipped "" false ""
case_ fail N14 true "review required" failure "" true false
# A review that ran: findings are report-only until enforced.
case_ pass R1 true "review required" success "$clean" false false
case_ pass R2 true "review required" success "$high" false false
case_ fail R3 true "review required" success "$high" true false
case_ pass R4 true "review required" success "$clean" true false

grep -qE '^          IS_FORK: \$\{\{ github.event.pull_request.head.repo.fork \}\}$' .github/workflows/ci.yml \
  || { echo "FAIL: the Gate step does not pass IS_FORK"; fail=1; }
[ "$fail" = 0 ] && echo "ai review gate: $n cases as expected; a review that did not run fails in report-only mode"
exit "$fail"
