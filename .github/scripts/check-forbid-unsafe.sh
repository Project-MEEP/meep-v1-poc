#!/usr/bin/env bash
# VZ-01 item 2: forbid unsafe code in every Meep crate. Run from the repository root.
# Fails closed (PL-56): a missing tool, a failed cargo or grep call, or a check that finds nothing
# to check is a failure, never a pass.
set -euo pipefail
if [ ! -f Cargo.toml ]; then
  echo "No Cargo.toml yet; unsafe-code check skipped."
  exit 0
fi

for tool in cargo jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "FAIL: $tool is required and was not found"
    exit 1
  fi
done

# Paths from cargo metadata are native; on Windows (Git Bash) they become POSIX paths.
native_to_posix() {
  if command -v cygpath >/dev/null 2>&1; then cygpath -u -f -; else cat; fi
}

fail=0

# 1. The workspace lint forbids unsafe code and every member inherits it (this covers tests too).
if ! grep -Eq '^unsafe_code *= *"forbid"' Cargo.toml; then
  echo 'FAIL: [workspace.lints.rust] must set unsafe_code = "forbid"'; fail=1
fi
meta=$(cargo metadata --format-version 1 --no-deps) || { echo "FAIL: cargo metadata failed"; exit 1; }
manifests=$(jq -r '.packages[].manifest_path' <<<"$meta" | native_to_posix) \
  || { echo "FAIL: could not read the package manifests"; exit 1; }
[ -n "$manifests" ] || { echo "FAIL: cargo metadata listed no packages"; exit 1; }
nm=0
while IFS= read -r manifest; do
  nm=$((nm + 1))
  [ -f "$manifest" ] || { echo "FAIL: $manifest cannot be read"; fail=1; continue; }
  if ! { grep -Eq '^\[lints\]' "$manifest" && grep -Eq '^workspace *= *true' "$manifest"; }; then
    echo "FAIL: $manifest does not inherit the workspace lints"; fail=1
  fi
done <<<"$manifests"

# 2. Every library and binary crate root declares #![forbid(unsafe_code)].
roots=$(jq -r '.packages[].targets[] | select(.kind | any(. == "lib" or . == "bin" or . == "proc-macro")) | .src_path' <<<"$meta" | native_to_posix) \
  || { echo "FAIL: could not read the crate roots"; exit 1; }
[ -n "$roots" ] || { echo "FAIL: cargo metadata listed no library or binary crate roots"; exit 1; }
nr=0
while IFS= read -r src; do
  nr=$((nr + 1))
  [ -f "$src" ] || { echo "FAIL: $src cannot be read"; fail=1; continue; }
  if ! grep -q '#!\[forbid(unsafe_code)\]' <<<"$(head -n 20 "$src")"; then
    echo "FAIL: $src lacks #![forbid(unsafe_code)]"; fail=1
  fi
done <<<"$roots"

# 3. No overrides of the lint. grep exits 0 on a hit, 1 on none and 2 on an error; only 1 passes.
dirs=()
for d in crates tests; do
  if [ -d "$d" ]; then dirs+=("$d"); fi
done
rc=0
grep -rEn 'allow\(unsafe_code\)|unsafe_code *= *"(allow|warn)"' --include='*.rs' --include='Cargo.toml' "${dirs[@]}" Cargo.toml || rc=$?
case $rc in
  0) echo "FAIL: an unsafe_code override was found"; fail=1 ;;
  1) ;;
  *) echo "FAIL: the override search failed (grep exit $rc)"; fail=1 ;;
esac

echo "forbid-unsafe: checked $nm manifests and $nr crate roots"
[ "$fail" -eq 0 ] && echo "forbid-unsafe: clean"
exit "$fail"
