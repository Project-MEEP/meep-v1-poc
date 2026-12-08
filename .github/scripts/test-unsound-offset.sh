#!/usr/bin/env bash
# Proves check-unsound-offset.sh fails on each planted flag and passes clean (WDP-7b 7b2b
# Revision 1, item 12). Each case plants the flag in a temporary folder; nothing in the repository
# is changed. Run from the repository root.
set -u
check="$(pwd)/.github/scripts/check-unsound-offset.sh"
flag='unsound_local_offset'
fail=0
n=0

expect() { # expect <pass|fail> <name> <setup>
  local want="$1" name="$2" setup="$3" dir got
  dir="$(mktemp -d)"
  ( cd "$dir" && eval "$setup" )
  if bash "$check" "$dir" > /dev/null 2>&1; then got=pass; else got=fail; fi
  n=$((n + 1))
  if [ "$got" != "$want" ]; then echo "FAIL: $name: expected $want, got $got"; fail=1; fi
  rm -rf "$dir"
}

expect pass "clean folder" "mkdir -p .github/workflows .cargo; echo 'env: {RUSTFLAGS: \"-D warnings\"}' > .github/workflows/ci.yml"
expect fail "workflow RUSTFLAGS" "mkdir -p .github/workflows; echo 'RUSTFLAGS: --cfg $flag' > .github/workflows/ci.yml"
expect pass "workflow mention outside rustflags" "mkdir -p .github/workflows; echo '# about $flag' > .github/workflows/ci.yml"
expect fail ".cargo/config.toml" "mkdir -p .cargo; printf '[build]\nrustflags = [\"--cfg\", \"$flag\"]\n' > .cargo/config.toml"
expect fail ".cargo/config" "mkdir -p .cargo; echo '$flag' > .cargo/config"
expect fail "build.rs" "mkdir -p crates/x; echo 'println!(\"cargo:rustc-cfg=$flag\");' > crates/x/build.rs"
expect pass "build.rs under target/" "mkdir -p target/x; echo '$flag' > target/x/build.rs"

[ "$fail" = 0 ] && echo "unsound offset check: $n cases as expected"
exit "$fail"
