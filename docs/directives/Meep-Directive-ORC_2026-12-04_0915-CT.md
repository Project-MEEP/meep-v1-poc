# Meep-Directive-ORC_2026-12-04_0915-CT

| Field | Value |
|---|---|
| Targets | New branch `ci/found-07-release-check` from `origin/main`. Hardens `.github/scripts/check-release-features.sh` (FOUND-07, ERR-01) after PL-56. |
| Expected head | `main` at `079cbb8` or later. Check F1 to F6 first; stop if any is false. |
| Not in this directive | `check-forbid-unsafe.sh` (VZ-01). It has the same fault: without a working `jq` it prints `forbid-unsafe: clean` and exits 0. It gets its own directive. Installing `jq` on a developer machine is the owner's call. |
| Standard | STD-02 |

**Owner confirmation:**
- **The owner asked for this directive on 2026-12-04 ("Release check directive"),** after the orchestrator reported PL-56:
  - The script passes without checking anything in three cases: `jq` is missing, `cargo tree` fails, or the target folder is not the literal `target/`.
  - It runs only on Ubuntu.
  - Two of the four test-only features have no marker string.
- **D46-A (owner, 2026-12-04): the release check runs as a step at the end of the existing `build-windows` and `build-macos` jobs.** It is not a separate job, so it needs no extra macOS runner (GitHub's macOS arm64 capacity already cancels runs) and no change to `all-green`. The Ubuntu `release-features` job stays as it is.

Everything else is in the spec as written:
- FOUND-07 item 2 says the check fails on a test feature in a default set or a release build, or on its marker in a built artifact.
- ERR-01 item 9 makes `failpoints` and `testing` test-only too.
- FOUND-07 item 4 says spec 015's release artifacts must run the same check.

A check that cannot run must fail, not pass. The new markers copy the existing pattern exactly (`store.rs`, `keychain.rs`): a `#[cfg(feature = ...)] #[used] static` holding `MEEP_TEST_FEATURE_<NAME>`.

`OPENSSL_SRC_PERL` is read by `openssl-src` 300.6.1+3.6.3 (the version in `Cargo.lock`), at `src/lib.rs` line 158:

```
env::var("OPENSSL_SRC_PERL").unwrap_or(env::var("PERL").unwrap_or("perl".to_string()))
```

The orchestrator confirmed it. With Git Bash's `/usr/bin/perl` first on `PATH` and `OPENSSL_SRC_PERL=C:/Strawberry/perl/bin/perl.exe`, `cargo build --release -p meep-storage --locked` finished, including `openssl-src`.

No new crate, and `Cargo.lock` does not change.

## Standing rules

- Copy EXACT blocks byte for byte. Change nothing else.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies. Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs.
- Don't install anything. If `jq` is missing, use the S1.1 test shim only where a step says so. Never put a shim in the repository.
- Mutants are never committed. After each one, `git status --short` must print nothing beyond the step's own uncommitted files.
- No trailers. No local paths or account names in commits or PR text. The FAIL lines the script prints contain the target folder path, so replace it with `<target>` before you paste them into the PR.

## Stop-if facts (check before S1)

- F1. `.github/scripts/check-release-features.sh` has the line `MARKERS="MEEP_TEST_FEATURE_PLAINTEXT_STORE MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE"` once, and the line `done < <(find target/release -maxdepth 1 -type f \( -perm -u+x -o -name '*.rlib' -o -name '*.so' -o -name '*.dll' -o -name '*.dylib' \) 2>/dev/null)` once.
- F2. `crates/meep-core/src/lib.rs` has the lines `#[cfg(feature = "testing")]` and `pub mod testing;` next to each other, and no `MEEP_TEST_FEATURE_` string.
- F3. `crates/meep-core/Cargo.toml` has the lines `testing = []` and `failpoints = []` under `[features]`, and no `default` line.
- F4. In `.github/workflows/ci.yml`, the lines `        run: echo "No Cargo.toml yet; Windows build skipped."` and `        run: echo "No Cargo.toml yet; macOS build skipped."` each occur once, each directly after `      - if: hashFiles('Cargo.toml') == ''`.
- F5. `docs/standards/DEV-SETUP.md` does not exist, and `scripts/check-windows-prereqs.ps1` does.
- F6. `grep -c 'name = "openssl-src"' Cargo.lock` prints `1`, and the next line is `version = "300.6.1+3.6.3"`.

---

## S0. Record

- **S0.1** Create branch `ci/found-07-release-check` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_0915-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-12-04_0915-CT.md && bash .github/scripts/guard.sh`

## S1. First side: the current script passes when it should fail (PL-56)

- **S1.1** Outside the repository, make a folder `$SHIMS` (for example `${TMPDIR:-/tmp}/meep-shims`) with two subfolders, `treefail` and `jqshim`. Put the three files below in them, and make `treefail/cargo` and `jqshim/jq` executable. Then `export REAL_CARGO="$(command -v cargo)"`.
  - **`treefail/cargo`** is a test shim: `cargo tree` fails, and every other command goes to the real cargo.

    EXACT:
    ```
    #!/usr/bin/env bash
    # Test shim: `cargo tree` fails; every other cargo command goes to the real cargo.
    if [ "${1:-}" = tree ]; then echo "error: injected cargo tree failure" >&2; exit 101; fi
    exec "$REAL_CARGO" "$@"
    ```
  - **`jqshim/jq`** and **`jqshim/jq.js`** are a test shim for machines without `jq`. It answers only the two filters the new script uses and refuses everything else, so it cannot make an untested query look like it passed. Skip both files if `command -v jq` finds a real `jq`.

    EXACT (`jqshim/jq`):
    ```
    #!/usr/bin/env bash
    exec node "$(dirname "$0")/jq.js" "$@"
    ```

    EXACT (`jqshim/jq.js`):
    ```
    // Test shim, not jq: supports only the two filters check-release-features.sh uses, with -r or -er.
    // Any other filter or flag exits 2, so it cannot make an untested query look like it passed.
    const args = process.argv.slice(2);
    const flags = args.filter(a => a.startsWith('-'));
    const filters = args.filter(a => !a.startsWith('-'));
    if (filters.length !== 1 || flags.some(f => f !== '-r' && f !== '-er')) { console.error('jq shim: unsupported args ' + args.join(' ')); process.exit(2); }
    const strict = flags.includes('-er');
    let input = '';
    process.stdin.on('data', d => input += d);
    process.stdin.on('end', () => {
      let doc;
      try { doc = JSON.parse(input); } catch (e) { console.error('jq shim: invalid JSON'); process.exit(2); }
      const f = filters[0];
      let out;
      if (f === '.target_directory') out = [doc.target_directory];
      else if (f === '.packages[] | .features.default[]?') out = doc.packages.flatMap(p => (p.features && p.features.default) || []);
      else { console.error('jq shim: unsupported filter ' + f); process.exit(2); }
      if (strict && (out.length === 0 || out[out.length - 1] == null || out[out.length - 1] === false)) { if (out.length) process.stdout.write(String(out[out.length-1]) + '\n'); process.exit(1); }
      for (const v of out) process.stdout.write((v === null ? 'null' : String(v)) + '\n');
    });
    ```
- **S1.2** Mutant M0, on the S0 commit, not committed:
  1. In `crates/meep-core/Cargo.toml`, directly before the line `testing = []`, insert the line `default = ["testing"]`.
  2. Run the current script with `jq` unavailable and `cargo tree` failing, with a custom `CARGO_TARGET_DIR`. To make `jq` unavailable on a machine that has it, put first on `PATH` a folder whose `jq` is `#!/usr/bin/env bash` plus `exit 127`. Command: `PATH="$SHIMS/treefail:$PATH" bash .github/scripts/check-release-features.sh; echo "exit=$?"`.
  3. It must end with `release-features: clean` and `exit=0`, even though `testing` is now a default feature.
  4. Report the `jq: command not found` line, the last two lines and the exit code.
  5. Run `git checkout -- crates/meep-core/Cargo.toml`.

## S2. The script fails closed (FOUND-07, ERR-01, PL-56)

- **S2.1** Replace the whole of `.github/scripts/check-release-features.sh` with the EXACT text. Keep the file mode.

  EXACT:
  ```
  #!/usr/bin/env bash
  # FOUND-07, ERR-01: fail if a test-only cargo feature is enabled in a release build or shipped in an artifact.
  # Run from the repository root. Spec 015's release and signed artifacts must run this too.
  # Fails closed (PL-56): a missing tool, a failed cargo call or an empty artifact scan is a failure, never a pass.
  set -euo pipefail
  # ERR-01 item 9: the fault-injection (failpoints) and fake-store (testing) features are test-only too.
  FEATURES="plaintext-test-store in-memory-key-store failpoints testing"
  MARKERS="MEEP_TEST_FEATURE_PLAINTEXT_STORE MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE MEEP_TEST_FEATURE_TESTING MEEP_TEST_FEATURE_FAILPOINTS"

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
  ```

  The searches use here-strings (`<<<`), not `printf | grep -q`. Under `pipefail`, `grep -q` can exit before `printf` has finished writing a large tree. The pipeline would then fail, and the `if` would miss a match.
- **S2.2** In `crates/meep-core/src/lib.rs`, directly after the line `pub mod testing;`, insert the EXACT text: one empty line, then the eight lines below.

  EXACT:
  ```

  /// Test-only markers the release check looks for (FOUND-07, ERR-01 item 9). Each is present only
  /// with its feature.
  #[cfg(feature = "testing")]
  #[used]
  static TESTING_MARKER: &str = "MEEP_TEST_FEATURE_TESTING";
  #[cfg(feature = "failpoints")]
  #[used]
  static FAILPOINTS_MARKER: &str = "MEEP_TEST_FEATURE_FAILPOINTS";
  ```
- **S2.3** Commit S2.1 and S2.2 as one commit citing FOUND-07, ERR-01, PL-56 and this directive. No trailers.
- **S2.4** Second side, on that commit. Each run must give the listed `FAIL:` lines and a non-zero exit. Report every `FAIL:` line, the `scanned` line and the exit code, with the target folder replaced by `<target>`. Use hint H1 and a custom `CARGO_TARGET_DIR`. Put `$SHIMS/jqshim` first on `PATH` for N2 to N6 only if the machine has no `jq`.
  - **N1 (no jq):** run with `jq` unavailable, as in S1.2. Expect exactly `FAIL: jq is required and was not found`, exit 1, and no build.
  - **N2 (cargo tree fails):** `PATH="$SHIMS/treefail:$PATH"`. Expect `FAIL: cargo tree failed`, exit 1, and no build.
  - **N3 (testing on by default):** apply M0's one-line change again. Expect, in this order:
    - `FAIL: testing is in a default feature set`
    - `FAIL: testing is enabled in the release feature tree`
    - `FAIL: marker MEEP_TEST_FEATURE_TESTING found in <target>/release/libmeep_core.rlib`

    Then revert.
  - **N4 (failpoints on by default):** in `crates/meep-core/Cargo.toml`, directly before `failpoints = []`, insert `default = ["failpoints"]`. Expect the same three lines with `failpoints` and `MEEP_TEST_FEATURE_FAILPOINTS`. Then revert.
  - **N5 (wrong folder, a mutant of the script):** change the line `release_dir="$target_dir/release"` to `release_dir="target/release"`, and run with a custom `CARGO_TARGET_DIR`. Expect `FAIL: no built artifacts found in target/release` and `release-features: scanned 0 artifacts`, exit 1. Then restore the script with `git checkout -- .github/scripts/check-release-features.sh`.
  - **N6 (clean):** expect `release-features: scanned 5 artifacts` on Windows (4 `.rlib` and `meep-web.exe`), then `release-features: clean`, and exit 0. Elsewhere, report the count; it must be at least 1.

  After N6, `git status --short` prints nothing.

## S3. Run the check where Meep ships (D46-A)

- **S3.1** In `.github/workflows/ci.yml`, in job `build-windows`, directly before the line `      - if: hashFiles('Cargo.toml') == ''` that is followed by `        run: echo "No Cargo.toml yet; Windows build skipped."`, insert the EXACT text.

  EXACT:
  ```
        - if: hashFiles('Cargo.toml') != ''
          # FOUND-07, PL-56: the release-feature check on a platform Meep ships on.
          shell: bash
          run: bash .github/scripts/check-release-features.sh
          env:
            # Git Bash puts its own Perl first; the vendored OpenSSL build needs Strawberry Perl (DEV-SETUP).
            OPENSSL_SRC_PERL: C:/Strawberry/perl/bin/perl.exe
  ```
- **S3.2** In the same file, in job `build-macos`, directly before the line `      - if: hashFiles('Cargo.toml') == ''` that is followed by `        run: echo "No Cargo.toml yet; macOS build skipped."`, insert the EXACT text. macOS uses Apple CommonCrypto, not OpenSSL (PLAN-14), so it needs no Perl setting.

  EXACT:
  ```
        - if: hashFiles('Cargo.toml') != ''
          # FOUND-07, PL-56: the release-feature check on a platform Meep ships on.
          shell: bash
          run: bash .github/scripts/check-release-features.sh
  ```
- **S3.3** Change nothing else in `ci.yml`. The `release-features` job and `all-green`'s `needs` stay as they are.
  - **Accept when:** `[ "$(git diff origin/main -- .github/workflows/ci.yml | grep -c '^+')" = 12 ] && [ "$(git diff origin/main -- .github/workflows/ci.yml | grep -c '^-')" = 1 ]`. The counts include the `+++` and `---` header lines.
- **S3.4** Commit S3 as one commit citing FOUND-07, PL-56, D46-A and this directive. No trailers.

## S4. Developer setup (PL-56)

- **S4.1** Create `docs/standards/DEV-SETUP.md` with exactly the EXACT text. It is a standing document, so it goes in `docs/standards/` with an upper-case name and no date (NAMING section 3).

  EXACT:
  ```
  # Developer setup

  Status: Reference. It records how to build and check Meep on a developer machine; it decides nothing. The decisions it points to are in `docs/decisions/`.

  ## Every platform

  - **Rust:** the stable toolchain, as CI uses (`dtolnay/rust-toolchain`, `stable`).
  - **jq:** `.github/scripts/check-release-features.sh` (FOUND-07) and `check-forbid-unsafe.sh` read `cargo metadata` with `jq`. The release check stops with `FAIL: jq is required and was not found` when it is missing (PL-56). The CI runners have it. On a developer machine it must be installed separately.
  - **Test runs:** set `MEEP_ALLOW_TEST_FEATURES=1` for `cargo test --workspace`. The test-only features are compiled into test builds, and the start-up guard refuses them without this variable (FOUND-07 item 3, D13). CI sets it on the test steps only.
  - **Checks before a pull request:** `for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done && bash .github/scripts/guard.sh`.

  ## Windows

  - **Prerequisites:** the Visual Studio C++ build tools, Strawberry Perl and a short target folder path (121 characters or fewer). `scripts/check-windows-prereqs.ps1` reports each one (PLAN-14).
  - **Perl in Git Bash (hint H1):** the vendored OpenSSL build runs `perl ./Configure`. Git Bash puts its own Perl (`/usr/bin/perl`) first on `PATH`, and that Perl has no `Locale::Maketext::Simple`. The build then stops with `Can't locate Locale/Maketext/Simple.pm in @INC` and `failed to build OpenSSL from source`. Use either fix:
    - put Strawberry Perl first: `export PATH=/c/Strawberry/perl/bin:$PATH`; or
    - name it for the OpenSSL build only: `export OPENSSL_SRC_PERL=C:/Strawberry/perl/bin/perl.exe`. The `openssl-src` crate (300.6.1+3.6.3, `src/lib.rs` line 158) runs `OPENSSL_SRC_PERL`, then `PERL`, then `perl` from `PATH`.
  - **A custom target folder:** keep `CARGO_TARGET_DIR` short (see above). The release check reads the real target folder from `cargo metadata`, so it works with any value.
  ```
- **S4.2** Commit S4 as one commit citing PL-56, FOUND-07 and this directive. No trailers.

## S5. Accept when (the final tree)

Run with hint H1 and a custom `CARGO_TARGET_DIR`. Put `$SHIMS/jqshim` first on `PATH` only if the machine has no `jq`.

```
[ "$(grep -c 'MEEP_TEST_FEATURE_' crates/meep-core/src/lib.rs)" = 2 ] \
&& [ "$(grep -c 'check-release-features.sh' .github/workflows/ci.yml)" = 3 ] \
&& test -f docs/standards/DEV-SETUP.md \
&& git diff --quiet origin/main -- Cargo.lock crates/meep-core/Cargo.toml crates/meep-storage crates/meep-web crates/meep-backup tests \
&& [ -z "$(git status --short)" ] \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

The orchestrator's dry run on `079cbb8` (Windows, Git Bash, no real `jq`, so the S1.1 shim was used):
- **S1.2:** `.github/scripts/check-release-features.sh: line 17: jq: command not found`, then the release build, then `release-features: clean`, exit 0, with `testing` a default feature.
- **N1:** `FAIL: jq is required and was not found`, exit 1.
- **N2:** `FAIL: cargo tree failed`, exit 1.
- **N3 and N4:** each gave its three `FAIL:` lines as listed, the marker found in `libmeep_core.rlib`, 5 artifacts scanned, exit 1.
- **N5:** `FAIL: no built artifacts found in target/release`, `scanned 0 artifacts`, exit 1.
- **N6:** `scanned 5 artifacts`, `release-features: clean`, exit 0.
- **S5:**
  - fmt and clippy were clean.
  - `cargo test --workspace` gave 250 passed and 0 failed.
  - Acceptance gave 8 scenarios and 41 steps passed.
  - Every `check-*.sh` and `guard.sh` was clean.
  - `Cargo.lock` was unchanged.
- **Not run locally:**
  - the CI steps themselves (S3);
  - `jq` being present on the Windows and macOS runners;
  - Strawberry Perl at `C:/Strawberry/perl/bin/perl.exe` on `windows-latest`.

  The new script fails closed on each of these, so CI shows any gap as a red check, not a silent pass.

`cargo clippy` also prints the existing `unused dependency` manifest warnings for `meep-backup` and `meep-web`. They are not errors, and this directive leaves them alone.

## S6. Finish

1. Push and open a draft PR (`gh pr create --draft`). Title: `CI: release-feature check fails closed and runs on Windows and macOS (FOUND-07, ERR-01, PL-56)`. The body has NAMING's sections: what changed, verified, not verified, conflicts, owner questions. It lists:
   - the S1.2 lines;
   - the N1 to N6 lines, with `<target>` for the target folder;
   - the S5 output;
   - D46-A as the owner's answer;
   - that `check-forbid-unsafe.sh` has the same fault and is left for its own directive.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds.
   - If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code. Report it and leave the rerun to the orchestrator.
   - If the new step fails on a runner because `jq` or Strawberry Perl is missing there, stop and report the exact lines. Don't add an install step; that is an owner question.
3. Report to the orchestrator:
   - the head SHA and the PR number;
   - each job's time, and the new step's time on Windows and macOS;
   - the check results;
   - the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
