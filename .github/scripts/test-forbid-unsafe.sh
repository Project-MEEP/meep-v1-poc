#!/usr/bin/env bash
# Proves check-forbid-unsafe.sh lets exactly the one module of VZ-03 through and fails on every other place.
# Each case plants one change in a small copy of the workspace in a temporary folder: the real exception crate
# and one plain crate. Nothing in the repository is changed. Run from the repository root.
set -u
root="$(pwd)"
check="$root/.github/scripts/check-forbid-unsafe.sh"
fail=0
n=0

workspace() { # a clean copy in the current folder
  mkdir -p crates/plain/src
  cp -r "$root/crates/meep-windows-access" crates/
  cp "$root/Cargo.lock" .
  sed '/^members = \[/,/^\]/c members = ["crates/plain", "crates/meep-windows-access"]' "$root/Cargo.toml" > Cargo.toml
  printf '[package]\nname = "plain"\nversion = "0.0.0"\nedition = "2024"\n\n[lints]\nworkspace = true\n' > crates/plain/Cargo.toml
  printf '#![forbid(unsafe_code)]\n' > crates/plain/src/lib.rs
}

expect() { # expect <pass|fail> <name> <change> [<words the check must say>]
  local want="$1" name="$2" change="$3" says="${4:-}" dir got out
  dir="$(mktemp -d)"
  out=$(cd "$dir" && workspace && cp -r . "$dir.clean" && eval "$change" \
    && { [ "$want" = pass ] || ! diff -r . "$dir.clean" > /dev/null; } && bash "$check" 2>&1; echo "exit $?")
  case "$out" in *"exit 0") got=pass ;; *) got=fail ;; esac
  n=$((n + 1))
  if [ "$got" != "$want" ] || [[ "$out" != *"$says"* ]]; then
    echo "FAIL: $name: expected $want ($says), got $got:"; echo "$out"; fail=1
  fi
  rm -rf "$dir" "$dir.clean"
}

x=crates/meep-windows-access
allow='#[allow(unsafe_code)]'

expect pass "the workspace as it is" ":" "forbid-unsafe: clean"

# Another crate.
expect fail "a plain crate that only denies" "sed -i 's/forbid/deny/' crates/plain/src/lib.rs" "plain/src/lib.rs lacks"
expect fail "a plain crate with an allowance" "echo '$allow mod a {}' >> crates/plain/src/lib.rs" "override was found"
expect fail "a plain crate without the workspace lints" "sed -i '/^\[lints\]/,\$d' crates/plain/Cargo.toml" "does not inherit"
expect fail "a second crate built like the exception" \
  "cp -r $x crates/second; sed -i 's/meep-windows-access/second/' crates/second/Cargo.toml; sed -i 's/\"crates\/plain\"/&, \"crates\/second\"/' Cargo.toml" "does not inherit"
expect fail "the workspace lint is weaker" "sed -i 's/^unsafe_code = \"forbid\"/unsafe_code = \"deny\"/' Cargo.toml" "must set"

# Another place in the exception's crate.
lib="$x/src/lib.rs"
expect fail "a second module" "printf '%s\nmod more;\n' '$allow' >> $lib" "named elsewhere"
expect fail "an allowance inside a safe module" "echo '$allow fn f() {}' >> $x/src/judge.rs" "named elsewhere"
expect fail "an expectation instead of an allowance" "echo '#[expect(unsafe_code)] fn f() {}' >> $x/src/judge.rs" "named elsewhere"
expect fail "an allowance among others" "echo '#[allow(dead_code, unsafe_code)] fn f() {}' >> $x/src/judge.rs" "named elsewhere"
expect fail "an allowance in a test of the crate" "mkdir $x/tests; echo '#![allow(unsafe_code)]' > $x/tests/t.rs" "named elsewhere"
expect fail "an allowance in a file of another type" "echo '$allow fn f() {}' > $x/src/more.txt" "named elsewhere"
expect fail "the whole crate allowed" "sed -i 's/^#!\[deny(/#![allow(/' $lib" "named elsewhere"
expect fail "the crate root denies nothing" "sed -i '/^#!\[deny(/d' $lib" "named elsewhere"
expect fail "the manifest denies nothing" "sed -i 's/^unsafe_code = \"deny\"/unsafe_code = \"allow\"/' $x/Cargo.toml" "named elsewhere"
expect fail "the allowance moved to another module" "sed -i 's/^mod system_calls;/mod system;/' $lib" "something other than"
expect fail "the module is not private" "sed -i 's/^mod system_calls;/pub mod system_calls;/' $lib" "something other than"
expect fail "a module inside the module" "echo 'mod deeper;' >> $x/src/system_calls.rs" "not open another file"
expect fail "a file taken into the module" "echo 'include!(\"deeper.txt\");' >> $x/src/system_calls.rs" "not open another file"
expect fail "the module's code in another file" "sed -i 's/^#\[allow(unsafe/#[path = \"deeper.rs\"]\n&/' $lib" "given another file"
expect fail "the same with a raw string" "sed -i 's/^#\[allow(unsafe/#[path = r\"deeper.rs\"]\n&/' $lib" "given another file"
expect fail "the same over two lines" "sed -i 's/^#\[allow(unsafe/#[path\n= \"deeper.rs\"]\n&/' $lib" "given another file"
expect fail "the same after a variable called path" \
  "echo 'fn f() { let path = 1; } #[path = \"x.rs\"] mod x;' >> $x/src/judge.rs" "given another file"
expect fail "a macro in a safe module" "echo 'macro_rules! m { () => {} }' >> $x/src/judge.rs" "no macro"

# Other bindings than the four signatures were compared with.
lock_entry='/^name = \"meep-windows-access\"/,/^\]/'
expect fail "another version of the bindings" \
  "sed -i \"$lock_entry s/windows-sys 0.61.2/windows-sys 0.61.3/\" Cargo.lock" "compare the four signatures again"
expect fail "no bindings in the lock entry" "sed -i \"$lock_entry { /windows-sys/d }\" Cargo.lock" "compare the four signatures again"
only="sed -i -e \"$lock_entry s/windows-sys 0.61.2/windows-sys/\" -e '/^name = \"windows-sys\"/ { N; /0.61.2/! s/windows-sys/other/ }' Cargo.lock"
expect pass "the only version in the lock is the right one" "$only" "forbid-unsafe: clean"
expect fail "the only version in the lock is another one" \
  "$only; sed -i '/^name = \"windows-sys\"/ { n; s/0.61.2/0.61.3/ }' Cargo.lock" "compare the four signatures again"

# Another call, or a weaker lint.
calls="$x/src/system_calls.rs"
expect fail "a fifth call" "echo 'fn f() { unsafe { DeleteFileW(p) }; }' >> $calls" "no other"
expect fail "a fifth call that is one of the four" "echo 'fn f() { unsafe { CreateDirectoryW(p, a) }; }' >> $calls" "no other"
expect fail "another call in place of one" "sed -i 's/GetTokenInformation(/SetTokenInformation(/' $calls" "no other"
expect fail "an unsafe function" "echo 'unsafe fn f() {}' >> $calls" "no other"
expect fail "another function under a call's name" "sed -i 's/ CreateDirectoryW,/ RemoveDirectoryW as CreateDirectoryW,/' $calls" "something else"
for lint in undocumented_unsafe_blocks multiple_unsafe_ops_per_block indexing_slicing arithmetic_side_effects unwrap_used; do
  expect fail "the lint $lint is gone" "sed -i '/^$lint = /d' $x/Cargo.toml" "the lint $lint is not denied"
done
expect fail "a lint relaxed in the module" "echo '#![allow(clippy::multiple_unsafe_ops_per_block)]' >> $calls" "relaxed elsewhere"
expect fail "a lint expected in a safe module" "echo '#[expect(clippy::indexing_slicing)] fn f() {}' >> $x/src/judge.rs" "relaxed elsewhere"
expect fail "the exception's crate is gone" "rm -r $x; sed -i 's/, \"crates\/meep-windows-access\"//' Cargo.toml" "cannot be read"

[ "$fail" = 0 ] && echo "forbid-unsafe check: $n cases as expected"
exit "$fail"
