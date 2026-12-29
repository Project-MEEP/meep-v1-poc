#!/usr/bin/env bash
# VZ-01 item 2: forbid unsafe code in every Meep crate. Run from the repository root.
# Fails closed (PL-56): a missing tool, a failed cargo or grep call, or a check that finds nothing
# to check is a failure, never a pass.
# VZ-03: one exception, by name: one private module of one crate. That crate must "deny" instead of
# "forbid" (only that can be allowed for one module), and part 4 pins where the one allowance stands.
set -euo pipefail
unsafe_crate="crates/meep-windows-access"
unsafe_module="system_calls"
bindings_version="0.61.2" # the four signatures in VZ-03 were compared with this version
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
  if [ "$manifest" -ef "$unsafe_crate/Cargo.toml" ]; then continue; fi # part 4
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
  if [ "$src" -ef "$unsafe_crate/src/lib.rs" ]; then continue; fi # part 4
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
grep -rEn 'allow\(unsafe_code\)|unsafe_code *= *"(allow|warn)"' --include='*.rs' --include='Cargo.toml' \
  --exclude-dir="${unsafe_crate##*/}" "${dirs[@]}" Cargo.toml || rc=$? # the excluded crate: part 4
case $rc in
  0) echo "FAIL: an unsafe_code override was found"; fail=1 ;;
  1) ;;
  *) echo "FAIL: the override search failed (grep exit $rc)"; fail=1 ;;
esac

# 4. The exception (VZ-03): the lint is named in exactly these three places of the crate, whatever the file,
# the allowance is for the one module, and that module makes the four calls and no other.
exception_fail() { echo "FAIL: $unsafe_crate: $1 (VZ-03)"; fail=1; }
# squeeze: Rust code on standard input as one line, without the lines that are only a comment.
squeeze() { sed '/^[[:space:]]*\/\//d' | tr -s '[:space:]' ' '; }

want="$unsafe_crate/Cargo.toml:unsafe_code = \"deny\"
$unsafe_crate/src/lib.rs:#![deny(unsafe_code)]
$unsafe_crate/src/lib.rs:#[allow(unsafe_code)]"
got=$(grep -r 'unsafe_code' "$unsafe_crate") || { echo "FAIL: $unsafe_crate cannot be read"; exit 1; }
if [ "$(sort <<<"$got")" != "$(sort <<<"$want")" ]; then
  echo "$got"; exception_fail "the unsafe_code lint is named elsewhere or otherwise than allowed"
fi
if ! grep -A1 -Fx '#[allow(unsafe_code)]' "$unsafe_crate/src/lib.rs" | grep -Fxq "mod $unsafe_module;"; then
  exception_fail "unsafe code is allowed for something other than the private module $unsafe_module"
fi

# What stands right after each "unsafe" in the module; the lint below keeps each block to that one call.
want="unsafe { CreateDirectoryW(
unsafe { GetFinalPathNameByHandleW(
unsafe { GetKernelObjectSecurity(
unsafe { GetTokenInformation("
code=$(squeeze < "$unsafe_crate/src/$unsafe_module.rs") || { echo "FAIL: $unsafe_module cannot be read"; exit 1; }
got=$(grep -oE '\bunsafe\b( \{ [A-Za-z0-9_:]+\()?' <<<"$code" | sort) || got=""
if [ "$got" != "$(sort <<<"$want")" ]; then
  echo "$got"; exception_fail "$unsafe_module must make the four calls, one per block, and no other"
fi
if grep -oE '\b(mod|include)\b|\*/|\b(as|fn|let|const|static) (CreateDirectoryW|GetFinalPathNameByHandleW|GetKernelObjectSecurity|GetTokenInformation)\b' <<<"$code"; then
  exception_fail "$unsafe_module must not open another file or give a call's name to something else"
fi

# The lints the exception rests on, and no exception from them but in tests.
for lint in unwrap_used expect_used panic todo unimplemented undocumented_unsafe_blocks \
  multiple_unsafe_ops_per_block indexing_slicing arithmetic_side_effects; do
  grep -Fxq "$lint = \"deny\"" "$unsafe_crate/Cargo.toml" || exception_fail "the lint $lint is not denied"
done
want="$unsafe_crate/src/lib.rs:#![cfg_attr(test, allow(clippy::indexing_slicing, clippy::arithmetic_side_effects))]
$unsafe_crate/src/lib.rs:#[allow(unsafe_code)]"
got=$(grep -rE '(^|[^.[:alnum:]_])(allow|expect|warn)[[:space:]]*\(' --include='*.rs' "$unsafe_crate") || got=""
if [ "$(sort <<<"$got")" != "$(sort <<<"$want")" ]; then
  echo "$got"; exception_fail "a lint is relaxed elsewhere or otherwise than allowed"
fi

# In the whole crate, comments included: no attribute gives a module another file, and no macro is defined,
# which could put code together that is not seen here. A variable called path may be set.
code=$(find "$unsafe_crate" -name '*.rs' -exec cat {} + | tr -s '[:space:]' ' ') || code=""
[ -n "$code" ] || { echo "FAIL: $unsafe_crate cannot be read"; exit 1; }
if grep -oE '(let (mut )?)?\bpath ?=' <<<"$code" | grep -v '^let '; then
  exception_fail "a module must not be given another file"
fi
if grep -oE '\bmacro_rules\b' <<<"$code"; then exception_fail "no macro may be defined"; fi

# The version of the bindings. Cargo.lock names it at the crate only while there is more than one.
locked=$(awk '/^\[\[package\]\]/ { ours = 0 } $0 == "name = \"meep-windows-access\"" { ours = 1 } ours' Cargo.lock \
  | grep -oE '"windows-sys( [^"]+)?"' | tr -d '"') || locked=""
if [ "$locked" = "windows-sys" ]; then
  locked="windows-sys $(grep -A1 -Fx 'name = "windows-sys"' Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')"
fi
if [ "$locked" != "windows-sys $bindings_version" ]; then
  exception_fail "Cargo.lock has '$locked', not windows-sys $bindings_version: compare the four signatures again, then change the version here and in the record"
fi

echo "forbid-unsafe: checked $nm manifests and $nr crate roots"
[ "$fail" -eq 0 ] && echo "forbid-unsafe: clean"
exit "$fail"
