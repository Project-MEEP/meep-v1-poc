#!/usr/bin/env bash
# LOG-01 item 6: the only way to log is crates/meep-core/src/log (typed API).
# Fails on print/println/eprint/eprintln/dbg and direct tracing or log macros elsewhere in library and binary code.
# Tests may print. Passes while no Rust exists.
# A check that cannot run fails, never passes (PL-56): a git or grep error is a FAIL.
set -uo pipefail

# grep_files ARGS: run grep ARGS over the newline-separated file list on standard input and print the
# matches. Returns 0 whether or not anything matched, and 2 when grep could not read a file or the
# pattern (grep exit 2 makes the wrapper exit 255, so xargs stops and exits 124).
grep_files() {
  local rc=0
  xargs -d '\n' sh -c 'grep "$@"; r=$?; [ "$r" -le 1 ] || exit 255; exit "$r"' grep "$@" || rc=$?
  case $rc in 0 | 123) return 0 ;; *) return 2 ;; esac
}

all=$(git ls-files '*.rs') || { echo "FAIL: git ls-files failed, so check-logging cannot list the Rust files"; exit 1; }
rs=$(grep -v '/tests/\|^tests/\|/benches/\|/fuzz/\|^crates/meep-core/src/log/' <<< "$all")
[ -z "$rs" ] && { echo "check-logging: no Rust yet"; exit 0; }
hits=$(printf '%s\n' "$rs" | grep_files -nE '\b(println|eprintln|print|eprint|dbg)!|\b(tracing|log)::(trace|debug|info|warn|error)!|use (tracing|log)\b') \
  || { echo "FAIL: grep could not read every Rust file, so check-logging did not run (LOG-01 item 6)"; exit 1; }
if [ -n "$hits" ]; then echo "FAIL: logging outside the typed log module (LOG-01 item 6):"; echo "$hits"; exit 1; fi
echo "check-logging: clean"
