#!/usr/bin/env bash
# FOUND-07, ERR-01: fail if a test-only cargo feature is enabled in a release build or shipped in an artifact.
# Run from the repository root. Spec 015's release and signed artifacts must run this too.
# Fails closed (PL-56): a missing tool, a failed cargo call or an empty artifact scan is a failure, never a pass.
set -euo pipefail
# ERR-01 item 9: the fault-injection (failpoints) and fake-store (testing) features are test-only too.
# meep-durable's flush probe is test-only too (review F33).
# browser-trial builds the trial program of the runs in real browsers (T139).
FEATURES="plaintext-test-store in-memory-key-store failpoints testing probe browser-trial"
MARKERS="MEEP_TEST_FEATURE_PLAINTEXT_STORE MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE MEEP_TEST_FEATURE_TESTING MEEP_TEST_FEATURE_FAILPOINTS MEEP_TEST_FEATURE_DURABLE_PROBE MEEP_TEST_FEATURE_BACKUP_FAILPOINTS MEEP_TEST_FEATURE_BROWSER_TRIAL"

if [ ! -f Cargo.toml ]; then
  echo "No Cargo.toml yet; release-feature check skipped."
  exit 0
fi

for tool in cargo jq; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "FAIL: $tool is required and was not found"
    exit 1
  fi
done

fail=0

metadata=$(cargo metadata --format-version 1 --no-deps) || { echo "FAIL: cargo metadata failed"; exit 1; }
# The real target folder: CARGO_TARGET_DIR and .cargo/config.toml are honoured, not assumed.
target_dir=$(jq -er '.target_directory' <<<"$metadata") || { echo "FAIL: cargo metadata gave no target directory"; exit 1; }
if command -v cygpath >/dev/null 2>&1; then
  target_dir=$(cygpath -u "$target_dir")
fi

# 1. Never in a default feature set of any workspace package.
defaults=$(jq -r '.packages[] | .features.default[]?' <<<"$metadata") || { echo "FAIL: could not read the default features"; exit 1; }
for f in $FEATURES; do
  if grep -qx "$f" <<<"$defaults"; then
    echo "FAIL: $f is in a default feature set"; fail=1
  fi
done

# 2. Not in the resolved feature tree of a normal release build.
tree=$(cargo tree --workspace --exclude meep-acceptance --edges normal,build -e features --prefix none) \
  || { echo "FAIL: cargo tree failed"; exit 1; }
if [ -z "$tree" ]; then
  echo "FAIL: cargo tree printed nothing"; exit 1
fi
for f in $FEATURES; do
  if grep -q "feature \"$f\"" <<<"$tree"; then
    echo "FAIL: $f is enabled in the release feature tree"; fail=1
  fi
done

# 3. Not in any built artifact: build in release mode and look for the marker strings.
cargo build --release --workspace --locked || { echo "FAIL: release build failed"; exit 1; }
release_dir="$target_dir/release"
scanned=0
while IFS= read -r a; do
  scanned=$((scanned + 1))
  for m in $MARKERS; do
    if grep -aq "$m" "$a"; then echo "FAIL: marker $m found in $a"; fail=1; fi
  done
done < <(find "$release_dir" -maxdepth 1 -type f \( -perm -u+x -o -name '*.rlib' -o -name '*.so' -o -name '*.dll' -o -name '*.dylib' \))
if [ "$scanned" -eq 0 ]; then
  echo "FAIL: no built artifacts found in $release_dir"; fail=1
fi
echo "release-features: scanned $scanned artifacts"

[ "$fail" -eq 0 ] && echo "release-features: clean"
exit "$fail"
