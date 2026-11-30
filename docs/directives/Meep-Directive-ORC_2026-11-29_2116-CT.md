# Meep-Directive-ORC_2026-11-29_2116-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `ci/build-macos` off `main`: spec 002 T038. Adds a `build-macos` (macos-latest) CI job to the `all-green` gate, confirms the Linux build through the existing `unit` job, adds a test that checks the SQLCipher version and crypto provider on every platform, and records the macOS and Linux results in `docs/decisions/PLAN-14.md` and research.md. |
| Expected head | `main` at `302ec3d` (#61 merged). If `main` has moved, run `git diff --name-only 302ec3d origin/main`. Continue only if none of `.github/workflows/ci.yml`, `crates/meep-storage/Cargo.toml` or `docs/decisions/PLAN-14.md` changed; otherwise stop and report. A change to `specs/002-foundation/research.md` or `tasks.md` is fine as long as the S3 anchor lines are still there. |
| Supersedes | Nothing. Closes research.md open item 1. |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner gave the go for T038 on 2026-11-29. PLAN-14 is Confirmed and this PR doesn't change it: `rusqlite` keeps `bundled-sqlcipher-vendored-openssl` on Windows and `bundled-sqlcipher` elsewhere. The orchestrator's reversible choices (H-01), told to the owner in the merge ask:
- **A provider test.** `crates/meep-storage/tests/cipher_build.rs` asserts SQLCipher 4.20 and the provider each platform is expected to get, so the record rests on a check that fails if the build ever changes provider, not on a log line.
- **`build-macos` mirrors `build-windows`:** `cargo build --workspace --all-targets`, then `cargo test --workspace`. The test-only feature sets stay on the Linux `unit` job, as they do today for Windows.
- **The provider difference is recorded as open, not decided.** See the PLAN-14 update text in S3.1.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_2116-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex:
  - Fix a finding only if the fix is under 20 lines and stays inside this directive's files. Otherwise answer the thread and stop.
  - Every thread must end up fixed or answered (CLAUDE.md rule 11).
  - Confirm that with the GraphQL `reviewThreads` count, and put the count in your report.
- **Keep your turn going while you wait** for CI or Codex: poll every 60 seconds. Never end a turn while saying you are waiting.
- **EXACT** blocks land with the Write or Edit tool, never through shell command text.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- **A parallel builder (T035, the `keyring` spike) may also edit `specs/002-foundation/tasks.md` and the research.md verification log.** Tick only the T038 line and add only the rows and text S3 names, so a merge conflict there stays a one-line fix. Never edit the T035 line or the keychain row.
- No commit message and no line of the PR body may start with a co-author trailer or name an AI tool in a "Generated with" line (owner D2-A; the `commit-identity` job checks it).
- Synthetic data only. **Never write a real local path, a real email address or a secret-looking value** in any file, commit, PR title, PR body or comment; use `<repo>`. CI scans the PR title and body, and each body edit re-runs CI, so make body edits in one save.
- Don't install anything.

## Verified facts (orchestrator, `main` at `302ec3d`, 2026-11-29 21:00 CT)

- F1. `crates/meep-storage/Cargo.toml` picks `rusqlite` by target: `bundled-sqlcipher-vendored-openssl` under `cfg(windows)`, `bundled-sqlcipher` under `cfg(not(windows))`. The comment above them ends `pending the macOS and Linux check (T038).`
- F2. The build script of `libsqlite3-sys` 0.40.0 (`build.rs`, the `bundled-sqlcipher` branch), read from the cargo registry: with the vendored feature it uses the vendored OpenSSL. Otherwise, if `OPENSSL_DIR` or both `OPENSSL_LIB_DIR` and `OPENSSL_INCLUDE_DIR` are set, it links that OpenSSL. If none is set, it defines `SQLCIPHER_CRYPTO_CC` and links the Security and CoreFoundation frameworks on Apple targets, and links the system `crypto` library elsewhere. So with no OpenSSL variables, macOS gets Apple CommonCrypto and Linux gets the system OpenSSL.
- F3. `.github/workflows/ci.yml`:
  - The `build-windows` job ends with the line `        run: echo "No Cargo.toml yet; Windows build skipped."`, then one blank line, then `  release-features:`.
  - The `all-green` `needs:` list holds `build-windows, release-features`.
  - Its pinned action hashes: checkout `3d3c42e5…` (v7.0.1), rust-toolchain `683b588c…` (v1), rust-cache `d1527c8f…` (v2.9.3). S1.1 reuses them unchanged.
  - The `unit` job runs on ubuntu-latest and runs `cargo test --workspace` plus the three test-only feature sets, so it covers the Linux build.
- F4. GitHub billing docs ("GitHub Actions billing", read 2026-11-29): standard GitHub-hosted runners in public repositories are free, and `macos-latest` is a standard runner. Larger runners are billed. So the job costs no minutes.
- F5. No `.github/scripts` file lists job names or the `all-green` needs, so no check script needs a change for the new job.
- F6. Measured by the orchestrator in a scratch worktree at `302ec3d` on Windows, with S1 to S3 applied and staged:
  - `cargo fmt --all --check` passes.
  - `cargo clippy --workspace --all-targets -- -D warnings` passes; `cargo test --workspace` gives 23 result lines, 137 passed, 0 failed; `cargo test -p meep-storage --test cipher_build` passes 2 of 2. With the expected Windows provider changed to a wrong value, the provider test fails (1 passed, 1 failed), so it does read the real provider.
  - A YAML parse of `ci.yml` (Perl `YAML::XS`) finds the `build-macos` job (macos-latest, 6 steps) and no job missing from `all-green`'s needs. On `302ec3d` the same parse finds no `build-macos` job (two-sided, PL-18).
  - `guard.sh`, `check-agent-rules-sync.sh`, `check-commit-identity.sh`, `check-forbid-unsafe.sh`, `check-logging.sh` and `check-sec05.sh` print clean. `check-release-features.sh` prints `release-features: clean` with Strawberry Perl first on PATH (H1).

**Hints to check, not facts:**

- H1. Locally, the vendored OpenSSL build fails under Git Bash's own perl. Put Strawberry Perl first on PATH for local cargo commands; if your shell has none, report the local cargo steps as not run and rely on the CI `unit`, `build-windows` and `lint` jobs. `check-forbid-unsafe.sh` calls `jq`; in a shell without `jq` it prints `jq: command not found` and still says `clean`, so report it as not run locally and rely on the CI `forbid-unsafe` job.
- H2. `macos-latest` runners are not known to set `OPENSSL_DIR`. If they do, the provider test fails with `openssl` on macOS; that's a Stop-if, not something to fix by changing the expected value.
- H3. A cold macOS build compiles SQLCipher but not OpenSSL, so it should be faster than the Windows job.

---

## S0. Record

- **S0.1** Create branch `ci/build-macos` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_2116-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_2116-CT.md && bash .github/scripts/guard.sh`

## S1. The CI job

- **S1.1** In `.github/workflows/ci.yml`, insert the EXACT block right after the blank line that follows the `build-windows` job's last line (`        run: echo "No Cargo.toml yet; Windows build skipped."`), before `  release-features:`. The block ends with one blank line. Change nothing else in the job list.

  EXACT:
  ```
    build-macos:
      name: build-macos
      runs-on: macos-latest
      # PLAN-14, T038: the SQLCipher build on macOS. With no OPENSSL_DIR set, `bundled-sqlcipher`
      # uses Apple CommonCrypto; `tests/cipher_build.rs` checks the provider each platform gets.
      steps:
        - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        - if: hashFiles('Cargo.toml') != ''
          uses: dtolnay/rust-toolchain@683b588c487a69d01f6c6ddf40f036ff682cc2c8 # v1
          with:
            toolchain: stable
        - if: hashFiles('Cargo.toml') != ''
          uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3
        - if: hashFiles('Cargo.toml') != ''
          run: cargo build --workspace --all-targets
        - if: hashFiles('Cargo.toml') != ''
          run: cargo test --workspace
        - if: hashFiles('Cargo.toml') == ''
          run: echo "No Cargo.toml yet; macOS build skipped."

  ```
- **S1.2** In the `all-green` job, replace the `needs:` line with the EXACT line. The only change is that `build-macos` is added after `build-windows`.

  EXACT:
  ```
      needs: [guard, lint, deps, unit, build-windows, build-macos, release-features, forbid-unsafe, ai-security-review, agent-rules, commit-identity, codeql, acceptance-domain, acceptance-web]
  ```

## S2. The provider test

- **S2.1** Create `crates/meep-storage/tests/cipher_build.rs` with the EXACT content, using the Write tool.

  EXACT:
  ```
  //! The SQLCipher build each platform gets (spec 002 T038; PLAN-14, research.md open item 1).
  //! A raw keyed connection on a synthetic store reports its SQLCipher version and crypto provider.
  //! The build script of `libsqlite3-sys` 0.40.0 picks the provider: the vendored OpenSSL on
  //! Windows, the system OpenSSL on Linux, and Apple CommonCrypto on macOS.

  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use rusqlite::Connection;
  use tempfile::TempDir;

  /// A keyed store with one synthetic row, so the cipher is in use. The connection comes first
  /// so it closes before the folder is removed.
  fn keyed_store() -> (Connection, TempDir) {
      let dir = tempfile::tempdir().unwrap();
      let conn = Connection::open(dir.path().join("store.db")).unwrap();
      conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "5a".repeat(32)))
          .unwrap();
      conn.execute_batch("PRAGMA cipher_compatibility = 4;")
          .unwrap();
      conn.execute_batch("CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('synthetic');")
          .unwrap();
      (conn, dir)
  }

  fn pragma(conn: &Connection, name: &str) -> String {
      conn.query_row(&format!("PRAGMA {name};"), [], |row| row.get(0))
          .unwrap()
  }

  #[test]
  fn the_build_is_sqlcipher_4_20() {
      let (conn, _dir) = keyed_store();
      let version = pragma(&conn, "cipher_version");
      assert!(version.starts_with("4.20."), "cipher_version was {version}");
  }

  #[test]
  fn the_crypto_provider_is_the_one_this_platform_expects() {
      let (conn, _dir) = keyed_store();
      let expected = if cfg!(target_os = "macos") {
          "commoncrypto"
      } else {
          "openssl"
      };
      assert_eq!(pragma(&conn, "cipher_provider"), expected);
  }
  ```
- **S2.2** In `crates/meep-storage/Cargo.toml`, replace the single comment line `# SQLCipher: vendored OpenSSL on Windows, bundled elsewhere pending the macOS and Linux check (T038).` with the EXACT two lines. Change nothing else; `Cargo.lock` must not change.

  EXACT:
  ```
  # SQLCipher: vendored OpenSSL on Windows; bundled elsewhere, which uses the system OpenSSL on Linux
  # and Apple CommonCrypto on macOS (T038, PLAN-14; checked by tests/cipher_build.rs).
  ```

## S3. The records

- **S3.1** At the end of `docs/decisions/PLAN-14.md`, after the last line (the implementation note of 2026-11-28 that ends `refuses the open.`), add the EXACT line. Change nothing else.

  EXACT:
  ```
  - **Update 2026-11-29 (T038, verified in CI):** macOS and Linux build with no extra setup. The `build-macos` job (macos-latest) builds the workspace and runs its tests, and the `unit` job (ubuntu-latest) covers Linux. When `OPENSSL_DIR` is not set, the build script of `libsqlite3-sys` 0.40.0 picks the crypto provider, so it differs by platform: the vendored OpenSSL, linked statically, on Windows; the system OpenSSL (`libcrypto`, a runtime dependency) on Linux; Apple CommonCrypto (the Security framework) on macOS. `crates/meep-storage/tests/cipher_build.rs` checks SQLCipher 4.20 and the expected provider on every platform. Not yet verified: that a store written with one provider opens with another (SQLCipher documents the same file format for the same settings). Open for the owner: whether CommonCrypto on macOS and the system OpenSSL on Linux are accepted, or every platform uses the vendored OpenSSL.
  ```
- **S3.2** In `specs/002-foundation/research.md`, insert the EXACT row right after the verification-log row that starts ``| `secure_delete` (T028 c, 2026-11-28) |``.

  EXACT:
  ```
  | macOS and Linux SQLCipher builds (T038, 2026-11-29) | CI jobs `build-macos` (macos-latest) and `unit` (ubuntu-latest), with `crates/meep-storage/tests/cipher_build.rs` | **Both build and pass.** SQLCipher 4.20 on each. Crypto provider: `openssl` (vendored) on Windows, `openssl` (system) on Linux, `commoncrypto` on macOS. |
  ```
- **S3.3** In the same file, under "Remaining open items", append the EXACT text to the end of item 1 (the line that starts `1. The macOS and Linux SQLCipher builds.`), after one space, on the same line.

  EXACT:
  ```
  **Closed 2026-11-29 (T038):** both build in CI with no extra setup; the crypto provider differs by platform (PLAN-14 update 2026-11-29).
  ```
- **S3.4** In `specs/002-foundation/tasks.md`, change `- [ ] T038 ` to `- [x] T038 ` at the start of the T038 line. Change nothing else.

## S4. Accept when

- **S4.1** Run, from the repository root (H1 for the local cargo and `jq` gaps):
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo test -p meep-storage --test cipher_build \
  && [ "$(grep -c '^  build-macos:$' .github/workflows/ci.yml)" -eq 1 ] \
  && [ "$(grep -c 'runs-on: macos-latest' .github/workflows/ci.yml)" -eq 1 ] \
  && grep -qF 'build-windows, build-macos, release-features' .github/workflows/ci.yml \
  && [ "$(grep -c '@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1' .github/workflows/ci.yml)" -eq "$(( $(MSYS_NO_PATHCONV=1 git show origin/main:.github/workflows/ci.yml | grep -c '@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1') + 1 ))" ] \
  && ! grep -nE 'uses: [^ ]+@(v[0-9]|main|master)' .github/workflows/ci.yml \
  && git diff --quiet origin/main -- Cargo.lock \
  && grep -q '^- \*\*Update 2026-11-29 (T038, verified in CI):\*\*' docs/decisions/PLAN-14.md \
  && grep -q '^| macOS and Linux SQLCipher builds (T038, 2026-11-29) |' specs/002-foundation/research.md \
  && grep -q '^- \[x\] T038 ' specs/002-foundation/tasks.md \
  && for f in .github/scripts/check-*.sh .github/scripts/guard.sh; do echo "== $f"; bash "$f" || exit 1; done \
  && [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".github/workflows/ci.yml crates/meep-storage/Cargo.toml crates/meep-storage/tests/cipher_build.rs docs/decisions/PLAN-14.md docs/directives/Meep-Directive-ORC_2026-11-29_2116-CT.md specs/002-foundation/research.md specs/002-foundation/tasks.md " ]
  ```
  `check-release-features.sh` builds release binaries with the vendored OpenSSL; if it fails only on the local OpenSSL build, report it as not run locally and rely on the CI `release-features` job.
- **S4.2** Two-sided (PL-18): `MSYS_NO_PATHCONV=1 git show origin/main:.github/workflows/ci.yml | grep -c '^  build-macos:$'` must print `0`, and `git show origin/main:crates/meep-storage/tests/cipher_build.rs` must fail (the file doesn't exist on `main`). Put both results, with the branch's count of 1, in the PR body.
- **S4.3** After the push, on the `pull_request` run:
  - `build-macos` passes, and its log shows `cipher_build` with 2 passed tests.
  - `unit` passes, and its log shows `cipher_build` with 2 passed tests (the Linux check).
  - `build-windows` passes with the same 2 tests.
  - Put the three `test result:` lines for `cipher_build` in the PR body.
- **Stop if:**
  - The provider test fails on any platform. Report the actual `cipher_provider` value and don't change the expected value or the `rusqlite` features (that's an owner decision under PLAN-14).
  - `build-macos` fails twice for a reason outside this directive (a runner, cache or network failure). Report both run IDs and the failing step.
  - `build-macos` fails because the build needs a tool or variable the job doesn't set. Report the error; don't add setup steps.

## S5. Finish

- **S5.1** Open the PR as a draft, titled `CI: macOS build and SQLCipher provider check (002:T038; PLAN-14)`. Its body lists every instruction ID with its Accept-when command and raw output, the three `cipher_build` result lines from S4.3, every Deviation, and the orchestrator's choices from the header. Make it one save.
- **S5.2** Wait for `all-green` on the latest run, keeping your turn going. Then **stop and report to the orchestrator** (the stop point). Don't mark the PR ready.
- **S5.3** When the orchestrator says the PR is ready, wait for both Codex reviews (poll every 60 seconds, up to 30 minutes, keeping your turn going). Handle each thread under the standing rules. Then send the A6 report with the thread count. Don't merge.

## Out of scope (not this PR)

- Any change to the `rusqlite` features or the crypto provider on any platform (owner decision, see the PLAN-14 update).
- A cross-provider test: a store written on one platform opened on another.
- macOS or Linux release builds and packaging (the system `libcrypto` runtime dependency on Linux).
