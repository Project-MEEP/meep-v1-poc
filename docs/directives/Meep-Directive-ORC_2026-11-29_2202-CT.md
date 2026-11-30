# Meep-Directive-ORC_2026-11-29_2202-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-test-features-guard` off `main`: spec 002 T026 (failing tests for the start-up guard) and T027 (the guard), plus the D13 records |
| Expected head | `main` at `139d359` (#62 merged; it touched only `PLAN-14.md`, `PLAN-15.md` and its directive). If `main` has moved, run `git diff --name-only 139d359 origin/main`. The T035 PR (keyring spike) and the T038 PR (`build-macos`) may merge first; they touch `ci.yml` (T038 only), `tasks.md` (other lines) and `research.md`, `PLAN-14.md`, `PLAN-15.md` and meep-storage's `Cargo.toml` (not touched here). Continue unless a file this directive names changed in a line this directive edits; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner answered `D13-ok` on 2026-11-29 (about 22:00 CT), accepting all three items:
- **D13a, fail closed.** `Store::create` and `Store::open` call the guard, which returns an error, and nothing is created or opened. Nothing is printed until the boot log and owner screens exist. `meep-web`'s `main` exits non-zero on that error once its start-up exists; that wiring is a task note, not built here.
- **D13b, code.** A new variant `TestBuildRefused` with the permanent code `E-BUILD-TEST-FEATURES`, shown through the existing `internal-error` message. No new owner wording.
- **D13c, scope.** The guard also refuses meep-core's `failpoints` and `testing` features (and meep-storage's `failpoints`). CI sets `MEEP_ALLOW_TEST_FEATURES: "1"` at step level, only on the test steps that compile a test-only feature in.

The orchestrator made these reversible choices (H-01); the owner sees them in the merge ask:
- **The profile is injectable.** `BuildProfile { release, test_features, allow_var }` and `check(&BuildProfile)` are what T026 tests. Tests can't set or remove the variable in-process: edition 2024 makes `set_var` unsafe, and unsafe code is forbidden.
- **Feature names** are reported as `crate/feature`. meep-core reports its own through a new `meep_core::compiled_test_features()` (a function, not a `const`, because `cfg!` can't build a conditional slice).
- **Only the value `1`** allows a debug build. A release build is refused whatever the variable says.
- **The guard runs first** in `create_with` and `open_with`, so it covers `create`, `open`, `create_plaintext` and `open_plaintext` before any path or file is touched.
- **Workspace runs need the variable.** `cargo test --workspace` unifies meep-core's `testing` feature (its own dev-dependency) into every crate, so on the workspace runs the store tests are refused without the variable. The prototype measured this (F6). So the variable also goes on the two `cargo test --workspace` steps, and the quickstart says so.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_2202-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green` on the latest run, then **stop and report to the orchestrator** without marking it ready. While you wait, keep your turn going: poll every 60 seconds for up to 40 minutes, and never end your turn while saying you are waiting.
- After the orchestrator marks the PR ready, handle Codex: fix a finding only if the fix is under 20 lines and has a test; otherwise answer the thread and stop. Every thread must end fixed or answered (CLAUDE.md rule 11). Confirm with the GraphQL `reviewThreads` count, and report it. Then send the A6 report.
- Tests first: the S1 test commit comes before the S2 implementation, and its message says it fails to compile.
- **EXACT** blocks land verbatim, written with the Write or Edit tool, never through shell command text.
- Before using any new name, check that it isn't already taken. Pair every test-name check with `cargo test`, because `cargo test` passes when no test matches.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing, and on any Stop-if. Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). Synthetic data only.
- No local paths in any file, commit, PR title, PR body or comment; use `<repo>`. CI's guard (SEC-06) scans the PR title and body, and each body edit re-runs CI, so make all body edits in one save.
- Don't install anything. Windows builds are slow (SQLCipher with vendored OpenSSL): use the repository's own `target` folder.
- From S2 on, every local `cargo test` that compiles a test-only feature in needs `MEEP_ALLOW_TEST_FEATURES=1`, including `cargo test --workspace`. The Accept-when commands set it where it is needed.

## Verified facts (orchestrator, `main` at `302ec3d`, rechecked at `139d359`, 2026-11-29 22:02 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `crates/meep-storage/src/` has no `test_features.rs`, and nothing in the repository outside `docs/` and `specs/` names `MEEP_ALLOW_TEST_FEATURES`, `TestBuildRefused`, `E-BUILD-TEST-FEATURES`, `BuildProfile` or `compiled_test_features`.
- F2. `meep_core::errors::Error` ends with the variant `StoreOpenFailed { cause: Cause }`. Its `message`, `diagnostic_code`, `detail_key` and `cause` methods each match every variant with no wildcard. `crates/meep-core/tests/errors.rs` numbers every variant (`ordinal`), lists every code (`expected_code`), samples every variant (`every_error`) and checks that each code appears once in `specs/002-foundation/contracts/diagnostic-codes.md`.
- F3. `Store::create`, `Store::open`, `Store::create_plaintext` and `Store::open_plaintext` all go through the private `create_with` or `open_with`, and each of those starts with `require_absolute(dir)?;`.
- F4. `ci.yml` has exactly five steps whose `run:` line is `cargo test --workspace` (jobs `unit` and `build-windows`) or `cargo test -p meep-storage --features <one feature>` (job `unit`). None has an `env:` block. `acceptance-domain` (`cargo test -p meep-acceptance ...`) doesn't need the variable (F6).
- F5. `check-logging.sh` bans printing outside the log module; this directive prints nothing. `check-sec05.sh` check 5 doesn't apply: no SQL changes.
- F6. **Prototype (orchestrator, Windows, on a scratch copy of `302ec3d`):**
  - S1 alone: `cargo test -p meep-storage --test test_features_guard` fails to compile on the unresolved `meep_storage::test_features`, the missing `meep_core::compiled_test_features` and the missing `Error::TestBuildRefused`. `cargo test -p meep-core --test errors` fails to compile on the missing `Error::TestBuildRefused` (3 errors).
  - S1 plus S2 plus S3:
    - `cargo fmt --all --check` clean
    - clippy `-D warnings` clean: the workspace; meep-storage with no features, each of the three features and all three; meep-core with `failpoints`
    - `--test test_features_guard`: 8 passed with no features, 8 passed with `plaintext-test-store` and the variable, 8 passed with `plaintext-test-store` and **no** variable (the refusal path); `-p meep-core --test errors`: 13 passed
    - with the variable: `cargo test --workspace` 143 passed, 0 failed; meep-storage alone 36 passed, with `plaintext-test-store` 46, with `in-memory-key-store` 43, with `failpoints` 41 (the crash child inherits the variable)
    - **without** the variable: `cargo test --workspace` fails in meep-storage's unit tests, `engine_behavior` and `store_core` (the measured reason for the variable on the workspace steps); meep-storage with `plaintext-test-store` fails 28, `in-memory-key-store` 18, `failpoints` 22; meep-storage with no features still passes 36
    - every `.github/scripts/check-*.sh` and `guard.sh` is clean (H2 for the two that need tools)

**Hints to check, not facts:**
- H1. F6 was measured on Windows. Linux (`unit`) should behave the same; report any difference.
- H2. Locally, `check-release-features.sh` needs a Perl that can build vendored OpenSSL in release mode first on `PATH`; Git Bash's own Perl can't. If `jq` is missing, `check-forbid-unsafe.sh` and `check-release-features.sh` print `jq: command not found` and still report clean without checking anything. Report both, and rely on the CI jobs.
- H3. **The T038 PR adds a `build-macos` job whose last test step is `run: cargo test --workspace`.** If T038 merged before you start or before you finish (it is on `main`), S3.1 covers that step too (six steps, not five). If this PR merges first, T038's `build-macos` will fail until its builder merges `main` and adds the same block; the orchestrator handles that, not you.

---

## S0. Record

- **S0.1** Create branch `feat/002-test-features-guard` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_2202-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_2202-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T026), before the guard

- **S1.1** Create `crates/meep-storage/tests/test_features_guard.rs` with exactly this text.

  EXACT:
  ```rust
  //! The start-up guard against test-only features outside tests (spec 002 T026; FOUND-07 item 3,
  //! owner decision D13). The guard is tested through `check` with an injected `BuildProfile`:
  //! tests cannot set or remove the test variable in-process (edition 2024 makes `set_var`
  //! unsafe, and unsafe code is forbidden).

  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::clock::{FixedClock, parse_rfc3339};
  use meep_core::errors::Error;
  use meep_core::messages::MessageId;
  use meep_storage::store::{DbKey, Store};
  use meep_storage::test_features::{ALLOW_VAR, BuildProfile, check};

  fn profile(release: bool, test_features: &[&'static str], allow_var: bool) -> BuildProfile {
      BuildProfile {
          release,
          test_features: test_features.to_vec(),
          allow_var,
      }
  }

  const STORAGE_TEST_FEATURES: [&str; 3] = [
      "meep-storage/plaintext-test-store",
      "meep-storage/in-memory-key-store",
      "meep-storage/failpoints",
  ];
  const CORE_TEST_FEATURES: [&str; 2] = ["meep-core/testing", "meep-core/failpoints"];

  /// D13a: with no test-only feature compiled in, the guard passes, release or not, variable or not.
  #[test]
  fn a_build_without_test_features_passes() {
      for release in [false, true] {
          for allow_var in [false, true] {
              assert_eq!(check(&profile(release, &[], allow_var)), Ok(()));
          }
      }
  }

  /// FOUND-07 item 3: a test-only feature in a release build is refused, even with the variable.
  #[test]
  fn a_release_build_with_any_test_feature_is_refused() {
      for feature in STORAGE_TEST_FEATURES
          .iter()
          .chain(CORE_TEST_FEATURES.iter())
      {
          for allow_var in [false, true] {
              assert_eq!(
                  check(&profile(true, &[feature], allow_var)),
                  Err(Error::TestBuildRefused),
                  "{feature}"
              );
          }
      }
  }

  /// FOUND-07 item 3: a debug build with a test-only feature is refused without the variable.
  #[test]
  fn a_debug_build_with_a_test_feature_and_no_variable_is_refused() {
      for feature in STORAGE_TEST_FEATURES
          .iter()
          .chain(CORE_TEST_FEATURES.iter())
      {
          assert_eq!(
              check(&profile(false, &[feature], false)),
              Err(Error::TestBuildRefused),
              "{feature}"
          );
      }
  }

  /// The test configuration: a debug build with the variable set passes.
  #[test]
  fn a_debug_build_with_the_variable_passes() {
      let all: Vec<&'static str> = STORAGE_TEST_FEATURES
          .iter()
          .chain(CORE_TEST_FEATURES.iter())
          .copied()
          .collect();
      assert_eq!(check(&profile(false, &all, true)), Ok(()));
  }

  /// D13b: the refusal has its own permanent code and the generic `internal-error` message.
  #[test]
  fn the_refusal_has_its_code_and_the_internal_error_message() {
      let e = check(&profile(
          true,
          &["meep-storage/plaintext-test-store"],
          false,
      ))
      .unwrap_err();
      assert_eq!(e.diagnostic_code(), "E-BUILD-TEST-FEATURES");
      let m = e.message().unwrap();
      assert_eq!(m.id, MessageId::InternalError);
      assert_eq!(m.args, vec![("code", "E-BUILD-TEST-FEATURES".to_string())]);
  }

  /// The variable is exactly `MEEP_ALLOW_TEST_FEATURES` (FOUND-07 item 3).
  #[test]
  fn the_test_variable_is_named_as_recorded() {
      assert_eq!(ALLOW_VAR, "MEEP_ALLOW_TEST_FEATURES");
  }

  /// `BuildProfile::current` reports this build: release or debug, and exactly the test-only
  /// features of this crate that are compiled in, plus meep-core's (D13c).
  #[test]
  fn the_current_profile_matches_this_build() {
      let p = BuildProfile::current();
      assert_eq!(p.release, !cfg!(debug_assertions));
      let compiled = [
          cfg!(feature = "plaintext-test-store"),
          cfg!(feature = "in-memory-key-store"),
          cfg!(feature = "failpoints"),
      ];
      for (feature, on) in STORAGE_TEST_FEATURES.iter().zip(compiled) {
          assert_eq!(p.test_features.contains(feature), on, "{feature}");
      }
      for feature in meep_core::compiled_test_features() {
          assert!(p.test_features.contains(&feature), "{feature}");
      }
      assert_eq!(
          p.allow_var,
          std::env::var_os(ALLOW_VAR).is_some_and(|v| v == "1")
      );
  }

  /// D13a: when this run's own profile would be refused, `Store::create` refuses before it writes
  /// anything. When the profile passes (no test feature, or the variable is set as CI sets it),
  /// there is nothing to refuse and the test only checks that the store is created.
  #[test]
  fn store_create_follows_the_current_profile() {
      let dir = tempfile::tempdir().unwrap();
      let clock = FixedClock::new(parse_rfc3339("2026-11-29T22:00:00Z").unwrap());
      let result = Store::create(dir.path(), &DbKey::from_bytes([7; 32]), &clock);
      match check(&BuildProfile::current()) {
          Ok(()) => assert!(result.is_ok()),
          Err(refused) => {
              assert_eq!(result.err(), Some(refused));
              assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
          }
      }
  }
  ```
- **S1.2** In `crates/meep-core/tests/errors.rs`, make exactly these three insertions. Change nothing else.
  1. In `fn ordinal`, right after the line `        Error::StoreOpenFailed { .. } => 14,`, insert:

     EXACT:
     ```
             Error::TestBuildRefused => 15,
     ```
  2. In `fn expected_code`, right after the line `        Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",`, insert:

     EXACT:
     ```
             Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
     ```
  3. In `fn every_error`, right after the line `        Error::StoreOpenFailed { cause: Cause::None },`, insert:

     EXACT:
     ```
             Error::TestBuildRefused,
     ```
- Commit S1 alone. The message cites 002:T026, FOUND-07 and D13, and says the tests fail to compile until S2.
- **Accept when** (on the S1 commit):
  ```
  ! cargo test -p meep-storage --test test_features_guard 2>&1 | tee /dev/stderr | grep -q 'test result' \
  && ! cargo test -p meep-core --test errors 2>&1 | tee /dev/stderr | grep -q 'test result'
  ```
  Report the compile errors. They must be only the missing `meep_storage::test_features`, `meep_core::compiled_test_features` and `Error::TestBuildRefused` (F6).

## S2. The guard (T027)

- **S2.1** Create `crates/meep-storage/src/test_features.rs` with exactly this text.

  EXACT:
  ```rust
  //! The start-up guard against test-only features outside tests (spec 002 T027; FOUND-07 item 3,
  //! owner decision D13). `Store::create` and `Store::open` call it before they touch any file, so
  //! a build with a test-only feature opens nothing unless it is a debug build run with the test
  //! variable. It fails closed with `Error::TestBuildRefused` and prints nothing (D13a).

  use meep_core::errors::Error;

  /// The explicit test variable; only the value `1` allows a debug build with test-only features.
  pub const ALLOW_VAR: &str = "MEEP_ALLOW_TEST_FEATURES";

  /// The build facts the guard decides on. `current()` reads this build; tests inject their own.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct BuildProfile {
      /// A release build (`debug_assertions` off).
      pub release: bool,
      /// The test-only cargo features compiled in, as `crate/feature`.
      pub test_features: Vec<&'static str>,
      /// `MEEP_ALLOW_TEST_FEATURES` is set to `1`.
      pub allow_var: bool,
  }

  impl BuildProfile {
      /// This build: its profile, the test-only features of meep-storage and meep-core that are
      /// compiled in (D13c), and the test variable.
      pub fn current() -> BuildProfile {
          let mut test_features = meep_core::compiled_test_features();
          if cfg!(feature = "plaintext-test-store") {
              test_features.push("meep-storage/plaintext-test-store");
          }
          if cfg!(feature = "in-memory-key-store") {
              test_features.push("meep-storage/in-memory-key-store");
          }
          if cfg!(feature = "failpoints") {
              test_features.push("meep-storage/failpoints");
          }
          BuildProfile {
              release: !cfg!(debug_assertions),
              test_features,
              allow_var: std::env::var_os(ALLOW_VAR).is_some_and(|v| v == "1"),
          }
      }
  }

  /// Refuse a build that has a test-only feature compiled in, unless it is a debug build run with
  /// the test variable. A release build is always refused, whatever the variable says.
  pub fn check(profile: &BuildProfile) -> Result<(), Error> {
      if profile.test_features.is_empty() || (!profile.release && profile.allow_var) {
          Ok(())
      } else {
          Err(Error::TestBuildRefused)
      }
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, insert the EXACT line right after the line `pub mod store;`.

  EXACT:
  ```
  pub mod test_features;
  ```
- **S2.3** In `crates/meep-storage/src/store.rs`, insert the EXACT two lines in two places: right after the line `    fn create_with(dir: &Path, key: Option<&DbKey>, clock: &dyn Clock) -> Result<Store, Error> {`, and right after the line `    fn open_with(dir: &Path, key: Option<&DbKey>) -> Result<Store, Error> {`. In both places they come before `        require_absolute(dir)?;`. Change nothing else.

  EXACT:
  ```
          // FOUND-07 item 3, D13a: a build with a test-only feature opens nothing outside tests.
          crate::test_features::check(&crate::test_features::BuildProfile::current())?;
  ```
- **S2.4** At the end of `crates/meep-core/src/lib.rs`, after its last line (`pub mod testing;`), add one blank line and then exactly this text.

  EXACT:
  ```rust
  /// The test-only cargo features of meep-core that are compiled in, as `crate/feature`, for the
  /// start-up guard in meep-storage (FOUND-07 item 3, D13c). Empty in a product build.
  pub fn compiled_test_features() -> Vec<&'static str> {
      let mut features = Vec::new();
      if cfg!(feature = "testing") {
          features.push("meep-core/testing");
      }
      if cfg!(feature = "failpoints") {
          features.push("meep-core/failpoints");
      }
      features
  }
  ```
- **S2.5** In `crates/meep-core/src/errors.rs`, make exactly these five edits. Change nothing else.
  1. In `pub enum Error`, right after the lines `    StoreOpenFailed {`, `        cause: Cause,`, `    },` that close the enum's last variant, and before the enum's closing `}`, insert:

     EXACT:
     ```
         /// A test-only cargo feature is compiled in outside a test run, so no store is created or
         /// opened (FOUND-07 item 3, D13). A build error, shown with `internal-error`.
         TestBuildRefused,
     ```
  2. In `fn message`, the arm that starts `            Error::KindExists` ends with the line `            | Error::StoreExists => (`. Replace that one line with:

     EXACT:
     ```
                 | Error::StoreExists
                 | Error::TestBuildRefused => (
     ```
  3. In `fn diagnostic_code`, right after the line `            Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",`, insert:

     EXACT:
     ```
                 Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
     ```
  4. In `fn detail_key`, replace the line `            | Error::StoreOpenFailed { .. } => None,` with:

     EXACT:
     ```
                 | Error::StoreOpenFailed { .. }
                 | Error::TestBuildRefused => None,
     ```
  5. In `fn cause`, replace the line `            | Error::StoreExists => Cause::None,` with:

     EXACT:
     ```
                 | Error::StoreExists
                 | Error::TestBuildRefused => Cause::None,
     ```
- **S2.6** In `specs/002-foundation/contracts/diagnostic-codes.md`, insert the EXACT row right after the table row that starts ``| `E-STORE-OPEN-FAILED` |``.

  EXACT:
  ```
  | `E-BUILD-TEST-FEATURES` | `TestBuildRefused` | A test-only cargo feature is compiled in (meep-storage `plaintext-test-store`, `in-memory-key-store` or `failpoints`; meep-core `testing` or `failpoints`) and the build is a release build or runs without `MEEP_ALLOW_TEST_FEATURES=1`, so no store is created or opened (FOUND-07 item 3, D13) | `internal-error` |
  ```
- Commit S2. The message cites 002:T027, FOUND-07, D13 and ERR-01.
- No `unwrap`, `expect`, `panic!`, logging or printing in `src/`.
- **Stop if:**
  - a test fails after S2 with the variable set (report its output)
  - any existing test fails with the variable set, or `cargo test -p meep-storage` with no features fails without it (F6)
  - another `match` on `Error` without a wildcard, outside the four methods and `tests/errors.rs`, fails to compile. Report where instead of adding a wildcard arm.

## S3. CI and the records

- **S3.1** In `.github/workflows/ci.yml`, right after each step line whose whole text is `        run: cargo test --workspace` or `        run: cargo test -p meep-storage --features ` followed by one feature name, insert the EXACT block as the step's next lines. There are five such steps on `139d359` (F4); there are six if T038's `build-macos` job is on `main` (H3). Change nothing else.

  EXACT:
  ```
          env:
            # FOUND-07 item 3 (D13): runs with a test-only feature compiled in need the test variable.
            MEEP_ALLOW_TEST_FEATURES: "1"
  ```
- **S3.2** In `docs/decisions/FOUND-07.md`, insert the EXACT line right after line 6 (`- **Owner:** Owner decision (spec 002 analysis fixes, findings I2 and I4)`), before the blank line.

  EXACT:
  ```
  - **Update 2026-11-29 (owner, D13-ok: D13a, D13b and D13c):** item 3's start-up check fails closed and prints nothing. `Store::create` and `Store::open` call `meep_storage::test_features::check` before they touch any file; it returns `Error::TestBuildRefused` (code `E-BUILD-TEST-FEATURES`, shown with the `internal-error` message), so nothing is created or opened. Printing waits for the boot log and the owner screens; `meep-web`'s `main` exits non-zero on that error once its start-up exists (task note on T027). The check also covers meep-storage's `failpoints` and meep-core's `testing` and `failpoints`. Because `cargo test --workspace` unifies meep-core's `testing` feature into every crate, workspace test runs need `MEEP_ALLOW_TEST_FEATURES=1` too; CI sets it on the test steps only (T026, T027).
  ```
- **S3.3** In `specs/002-foundation/tasks.md`:
  1. Change `- [ ] T026 ` to `- [x] T026 ` and `- [ ] T027 ` to `- [x] T027 ` at the starts of those lines.
  2. Insert the EXACT line as a new line right after the T027 line.

     EXACT:
     ```
       - **Note 2026-11-29 (owner, D13):** the guard returns `Error::TestBuildRefused` (`E-BUILD-TEST-FEATURES`) and creates or opens nothing, instead of printing a message: printing waits for the boot log (T133). It also refuses meep-core's `testing` and `failpoints`. The call from `meep-web`'s `main` is not built yet because that `main` is still empty; when the server start-up lands, it calls `meep_storage::test_features::check` and exits non-zero on the error.
     ```
  Change no other line: the T035 and T038 PRs tick their own lines.
- **S3.4** In `specs/002-foundation/quickstart.md`, after the line that starts `CI runs the same checks on every pull request;`, add one blank line and then the EXACT line.

  EXACT:
  ```
  Test runs that compile a test-only feature in (`cargo test --workspace`, the meep-storage `--features` runs and the crash tests) need `MEEP_ALLOW_TEST_FEATURES=1` set; without it the store refuses to create or open with `E-BUILD-TEST-FEATURES` (FOUND-07 item 3, D13).
  ```
- Commit S3. The message cites FOUND-07, D13, 002:T026 and T027.

## S4. Accept when

Run from the repository root. Put the raw output in the PR body, with build lines cut to `Compiling`, `Finished` and test results, and any local path replaced by `<repo>`.

- **S4.1** Tests, names paired with runs:
  ```
  for t in a_build_without_test_features_passes a_release_build_with_any_test_feature_is_refused a_debug_build_with_a_test_feature_and_no_variable_is_refused a_debug_build_with_the_variable_passes the_refusal_has_its_code_and_the_internal_error_message the_test_variable_is_named_as_recorded the_current_profile_matches_this_build store_create_follows_the_current_profile; do grep -q "fn $t" crates/meep-storage/tests/test_features_guard.rs || { echo "missing $t"; exit 1; }; done \
  && cargo test -p meep-storage --test test_features_guard 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 8 passed' \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features plaintext-test-store --test test_features_guard 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 8 passed' \
  && env -u MEEP_ALLOW_TEST_FEATURES cargo test -p meep-storage --features plaintext-test-store --test test_features_guard 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 8 passed' \
  && cargo test -p meep-core --test errors 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 13 passed'
  ```
- **S4.2** Gates. Run every check script, not only the ones this directive names (PL-23):
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features failpoints -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features plaintext-test-store -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features plaintext-test-store,in-memory-key-store,failpoints -- -D warnings \
  && cargo clippy -p meep-core --all-targets --features failpoints -- -D warnings \
  && env -u MEEP_ALLOW_TEST_FEATURES cargo test -p meep-storage \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features plaintext-test-store \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features failpoints \
  && for s in .github/scripts/check-*.sh .github/scripts/guard.sh; do echo "== $s"; bash "$s" || { echo "FAILED $s"; exit 1; }; done
  ```
- **S4.3** Records and CI:
  ```
  n=$(grep -cE '^        run: cargo test (--workspace|-p meep-storage --features [a-z-]+)$' .github/workflows/ci.yml) \
  && m=$(grep -c '^          MEEP_ALLOW_TEST_FEATURES: "1"$' .github/workflows/ci.yml) \
  && echo "test steps=$n env=$m" && [ "$n" = "$m" ] && { [ "$n" = 5 ] || [ "$n" = 6 ]; } \
  && sed -n 7p docs/decisions/FOUND-07.md | grep -q '^- \*\*Update 2026-11-29 (owner, D13-ok' \
  && grep -qE '^- \[x\] T026 ' specs/002-foundation/tasks.md && grep -qE '^- \[x\] T027 ' specs/002-foundation/tasks.md \
  && grep -q '^  - \*\*Note 2026-11-29 (owner, D13):\*\*' specs/002-foundation/tasks.md \
  && grep -q '^Test runs that compile a test-only feature in' specs/002-foundation/quickstart.md \
  && grep -c '`E-BUILD-TEST-FEATURES`' specs/002-foundation/contracts/diagnostic-codes.md | grep -qx 1
  ```
- **S4.4 Two-sided:** on `origin/main`, the S4.3 checks for FOUND-07, the T026 tick and the registry fail, and `grep -c MEEP_ALLOW_TEST_FEATURES .github/workflows/ci.yml` prints `0`. Report those results.

## S5. Finish

- **S5.1** Whole-PR check on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".github/workflows/ci.yml crates/meep-core/src/errors.rs crates/meep-core/src/lib.rs crates/meep-core/tests/errors.rs crates/meep-storage/src/lib.rs crates/meep-storage/src/store.rs crates/meep-storage/src/test_features.rs crates/meep-storage/tests/test_features_guard.rs docs/decisions/FOUND-07.md docs/directives/Meep-Directive-ORC_2026-11-29_2202-CT.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/quickstart.md specs/002-foundation/tasks.md " ] \
  && bash .github/scripts/guard.sh
  ```
- **S5.2** Open the PR as a draft, titled `Foundation: start-up guard against test-only features (002:T026, T027; FOUND-07, D13)`. Its body lists:
  - every instruction ID with its Accept-when command and raw output
  - the Linux results of `--test test_features_guard` and the four meep-storage test steps from the CI `unit` log (H1)
  - whether `build-macos` was on `main` and how many steps S3.1 changed (H3)
  - every Deviation
- **S5.3** Wait for `all-green` on the latest run. Then **stop and report to the orchestrator** (stop point). Don't mark it ready.
- **S5.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report with the thread count. Don't merge.

## Out of scope (not this PR)

- `meep-web`'s `main` calling the guard (its start-up doesn't exist; task note on T027).
- Printing a plain message (waits for the boot log, T133, and the Fluent screens).
- The `release-features` check itself (FOUND-07 item 2) is unchanged.
