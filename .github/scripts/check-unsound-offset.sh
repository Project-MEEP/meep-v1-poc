#!/usr/bin/env bash
# The `time` crate's local-offset lookup is sound only without `--cfg unsound_local_offset` (D99-A;
# WDP-7b, the 7b1 fact). This fails if that flag appears where it would reach a build: a RUSTFLAGS
# or rustflags line in a workflow, a Cargo config file, or a build script (WDP-7b 7b2b Revision 1,
# item 12). Usage: check-unsound-offset.sh [root], default the current folder. This script names
# the flag only in comments and in the pattern below, and it is not in any scanned place.
set -u
root="${1:-.}"
[ -d "$root" ] || { echo "FAIL: $root is not a folder, so the check cannot run"; exit 1; }
flag='unsound_local_offset'
found=0

report() { echo "FAIL: $1 sets $flag (time's local offset is then unsound)"; found=1; }

if [ -d "$root/.github/workflows" ]; then
  while IFS= read -r -d '' f; do
    if grep -iE 'rustflags' "$f" | grep -q "$flag"; then report "${f#"$root"/}"; fi
  done < <(find "$root/.github/workflows" -type f \( -name '*.yml' -o -name '*.yaml' \) -print0)
fi
for f in "$root/.cargo/config" "$root/.cargo/config.toml"; do
  if [ -f "$f" ] && grep -q "$flag" "$f"; then report "${f#"$root"/}"; fi
done
while IFS= read -r -d '' f; do
  if grep -q "$flag" "$f"; then report "${f#"$root"/}"; fi
done < <(find "$root" -path "$root/target" -prune -o -path "$root/.git" -prune -o -type f -name 'build.rs' -print0)

[ "$found" -eq 0 ] && echo "check-unsound-offset: clean"
exit "$found"
