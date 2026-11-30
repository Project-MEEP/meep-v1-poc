# Meep-Directive-ORC_2026-11-30_0003-CT

| Field | Value |
|---|---|
| Targets | PR #66, branch `feat/002-store-lock`. Addendum to `Meep-Directive-ORC_2026-11-29_2318-CT`. |
| Expected head | `9e62269` (the merge of `main` at `442d02a` into the branch). Stop if the PR head differs. |
| Supersedes | The last statement of the S1 EXACT test `a_second_attempt_in_the_same_program_is_refused_and_the_lock_file_stays_empty` in `crates/meep-storage/tests/lock.rs`, only as changed below. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes an intermittent failure in the orchestrator's 2318 test. The owner gave the merge go for #66 before the failure showed; the orchestrator merges only after this fix is green.

**The failure:** the `unit` job (Linux) failed once, at `lock.rs:155`, the re-acquire right after `drop(first)`; a re-run of the same commit passed. On Linux `File::try_lock` is an `flock`, which belongs to the open file. When another test in the same binary starts its child process, the child gets a copy of every open file, this lock's included, until its `exec` closes them. A `drop` that lands in that window leaves the lock held for a moment, so an immediate re-acquire sees `Held`. The product is not affected: T051 takes the lock before Meep starts any child process.

## Standing rules

The 2318 standing rules apply unchanged.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_0003-CT.md`.

## S1. Wait for the release

- **S1.1** In `crates/meep-storage/tests/lock.rs`, in the test `a_second_attempt_in_the_same_program_is_refused_and_the_lock_file_stays_empty`, replace the statement that follows `drop(first);`, which is

  ```
      assert!(matches!(
          lock::acquire(dir.path()),
          LockOutcome::Acquired(_)
      ));
  ```

  with the EXACT text. Keep `drop(first);` and the closing `}` of the test. Change nothing else.

  EXACT:
  ```
      // Another test in this binary may be starting its child process at this moment. On Linux the
      // child gets a copy of every open file, this lock's included, until its exec closes them, so
      // the release can lag for a moment. Wait for it, as the hard-kill test does.
      let start = Instant::now();
      loop {
          match lock::acquire(dir.path()) {
              LockOutcome::Acquired(_) => break,
              other => assert!(start.elapsed() < RELEASE_DEADLINE, "{other:?}"),
          }
          std::thread::sleep(Duration::from_millis(20));
      }
  ```
- **Accept when:**
  ```
  grep -q 'the release can lag for a moment' crates/meep-storage/tests/lock.rs \
  && cargo fmt --all --check \
  && cargo clippy -p meep-storage --all-targets -- -D warnings \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
  && for i in 1 2 3 4 5; do cargo test -p meep-storage --test lock || exit 1; done \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- **Hint H1:** as in 2318. If `check-release-features.sh` fails locally on the vendored OpenSSL build under Git Bash's perl, report it and rely on the CI job.
- Commit as one commit citing 002:T045 and this directive. No trailers.

## S2. Finish

- **S2.1** Push. In one body save, add this directive's IDs with their output to the PR body.
- **S2.2** Wait for `all-green` on the latest run, keeping your turn going and polling every 60 seconds. Report the `unit`, `build-windows` and `build-macos` lock-test result lines, the new head SHA and any deviations to the orchestrator. Don't mark anything, and don't merge.
