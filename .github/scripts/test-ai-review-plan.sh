#!/usr/bin/env bash
# VZ-02, M-S2b: the review plan reads every changed name unquoted and both sides of a rename, so a
# pull request made only of a non-ASCII path or a rename is reviewed, not read as "nothing changed".
# Runs the real plan script against a scratch repository. Run from the repository root.
set -u
plan="$PWD/.github/scripts/ai-review-plan.sh"
fail=0; n=0
[ -f "$plan" ] || { echo "FAIL: .github/scripts/ai-review-plan.sh is missing"; exit 1; }
tmp=$(mktemp -d) || { echo "FAIL: no temporary directory"; exit 1; }
trap 'rm -rf "$tmp"' EXIT
r="$tmp/repo"; mkdir -p "$r/.github/ai-review" "$r/src"
g() { git -C "$r" -c core.autocrlf=false -c user.name=t -c user.email=t@example.com "$@"; }
g init -q
echo prompt > "$r/.github/ai-review/security-review-prompt.md"
echo code > "$r/src/x.rs"
echo text > "$r/notes.txt"
g add -A; g commit -qm base; base=$(g rev-parse HEAD)

# case_ expect-run id change
case_() {
  local want=$1 id=$2 change=$3 head got
  g checkout -q --detach "$base"
  (cd "$r" && eval "$change") && g add -A && g commit -qm "$id"
  head=$(g rev-parse HEAD)
  got=$(cd "$r" && BASE_SHA="$base" HEAD_SHA="$head" HAS_TOKEN=yes GITHUB_OUTPUT="$tmp/out" RUNNER_TEMP="$tmp" bash "$plan" | sed -n 's/^plan: run=\([a-z]*\).*/\1/p')
  n=$((n + 1))
  [ "$got" = "$want" ] || { echo "FAIL: $id expected run=$want, the plan said run=${got:-nothing}"; fail=1; }
}
case_ false P1 'echo more >> notes.txt'
case_ true P2 'echo more >> src/x.rs'
# A non-ASCII name: quoted by default, which once hid its .rs ending from the pattern.
case_ true P3 'echo new > "src/$(printf "\303\251").rs"'
# A rename from a reviewed type to an unreviewed one: only both sides show the .rs file left.
case_ true P4 'git mv src/x.rs src/x.txt'

[ "$fail" = 0 ] && echo "ai review plan: $n cases as expected; non-ASCII names and renames are reviewed"
exit "$fail"
