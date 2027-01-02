# Developer setup

Status: Reference. It records how to build and check Meep on a developer machine; it decides nothing. The decisions it points to are in `docs/decisions/`.

## Every platform

- **Rust:** the stable toolchain, as CI uses (`dtolnay/rust-toolchain`, `stable`).
- **jq:** `.github/scripts/check-release-features.sh` (FOUND-07) and `check-forbid-unsafe.sh` read `cargo metadata` with `jq`. The release check stops with `FAIL: jq is required and was not found` when it is missing (PL-56). The CI runners have it. On a developer machine it must be installed separately.
- **Test runs:** set `MEEP_ALLOW_TEST_FEATURES=1` for `cargo test --workspace`. The test-only features are compiled into test builds, and the start-up guard refuses them without this variable (FOUND-07 item 3, D13). CI sets it on the test steps only.
- **Node.js (optional, tests only):** `node --test crates/meep-web/tests/launch_page.test.mjs` runs the scripts of Meep's pages, the launch file's among them (SEC-08, 010:FR-040). CI does so in its job `page-script`, with the version named there. No package is installed, and Meep itself never uses Node.
- **Stores made before the record store:** a development store created before the `records` and `record_keys` tables existed (directive `Meep-Directive-ORC_2026-12-04_1924-CT`, T062) has none, and every record operation on it fails with `E-STORE-WRITE-FAILED`. Delete its folder and start again. There is no migration, and `format_version` stays 1, because no such store left a developer machine (owner decision D53-A).
- **Pre-commit hook (SEC-07):** once per clone, run `git config core.hooksPath scripts/hooks`. Worktrees share it. The hook blocks a commit that adds an email address, a phone-shaped number or a key-shaped string, and names only the kind it found. CI's `guard` job is the check of record; the hook catches it earlier.
- **Checks before a pull request:** `for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done && bash .github/scripts/guard.sh`.

## Windows

- **Prerequisites:** the Visual Studio C++ build tools, Strawberry Perl and a short target folder path (121 characters or fewer). `scripts/check-windows-prereqs.ps1` reports each one (PLAN-14).
- **Perl in Git Bash (hint H1):** the vendored OpenSSL build runs `perl ./Configure`. Git Bash puts its own Perl (`/usr/bin/perl`) first on `PATH`, and that Perl has no `Locale::Maketext::Simple`. The build then stops with `Can't locate Locale/Maketext/Simple.pm in @INC` and `failed to build OpenSSL from source`. Use either fix:
  - put Strawberry Perl first: `export PATH=/c/Strawberry/perl/bin:$PATH`; or
  - name it for the OpenSSL build only: `export OPENSSL_SRC_PERL=C:/Strawberry/perl/bin/perl.exe`. The `openssl-src` crate (300.6.1+3.6.3, `src/lib.rs` line 158) runs `OPENSSL_SRC_PERL`, then `PERL`, then `perl` from `PATH`.
- **A custom target folder:** keep `CARGO_TARGET_DIR` short (see above). The release check reads the real target folder from `cargo metadata`, so it works with any value.
