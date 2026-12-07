#!/usr/bin/env bash
# SEC-07 (item 3): the versioned pre-commit hook blocks a staged key-shaped string, and says only
# its kind; a clean change passes. Runs in a temporary repository. The key-shaped value is built at
# run time from pieces, so no key-shaped string is committed here.
set -u
hook="$PWD/scripts/hooks/pre-commit"
[ -f "$hook" ] || { echo "FAIL: scripts/hooks/pre-commit is missing"; exit 1; }
tmp=$(mktemp -d) || { echo "FAIL: no temporary directory"; exit 1; }
trap 'rm -rf "$tmp"' EXIT
fail=0
git -C "$tmp" init -q || { echo "FAIL: git init failed"; exit 1; }

dummy="sk-""test""$(printf 'x%.0s' $(seq 1 24))"
printf 'token = "%s"\n' "$dummy" > "$tmp/leak.txt"
git -C "$tmp" add leak.txt
out=$(cd "$tmp" && sh "$hook" 2>&1); rc=$?
[ "$rc" = 1 ] || { echo "FAIL: a key-shaped string was not blocked (exit $rc)"; fail=1; }
printf '%s' "$out" | grep -qF 'key-shaped-string' || { echo "FAIL: the block does not name the kind"; fail=1; }
if printf '%s' "$out" | grep -qF "$dummy"; then echo "FAIL: the hook printed the matched value"; fail=1; fi
git -C "$tmp" rm -q --cached leak.txt

# An added line that itself starts with "++" is still read (only the "+++ b/" header is dropped).
printf '++ %s\n' "$dummy" > "$tmp/plus.txt"
git -C "$tmp" add plus.txt
(cd "$tmp" && sh "$hook" > /dev/null 2>&1) && { echo "FAIL: a key-shaped string on a line starting with ++ was not blocked"; fail=1; }
git -C "$tmp" rm -q --cached plus.txt

# Fix round 2 (Codex on #121): a staged file with a NUL byte (git calls it binary) is still read.
printf 'bin\000ary %s\n' "$dummy" > "$tmp/zero-byte.dat"
git -C "$tmp" add zero-byte.dat
(cd "$tmp" && sh "$hook" > /dev/null 2>&1) && { echo "FAIL: a key-shaped string in a file with a NUL byte was not blocked"; fail=1; }
git -C "$tmp" rm -q --cached zero-byte.dat

printf 'nothing to see\n' > "$tmp/clean.txt"
git -C "$tmp" add clean.txt
(cd "$tmp" && sh "$hook" > /dev/null 2>&1) || { echo "FAIL: a clean change was blocked"; fail=1; }

[ "$fail" = 0 ] && echo "pre-commit hook: blocks a key-shaped string by kind, passes a clean change"
exit "$fail"
