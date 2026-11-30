# Meep-Directive-ORC_2026-11-29_2318-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-store-lock` off `main`: the one-running-copy lock (002:T045 tests, T047 code) |
| Expected head | `main` at `8f484de` (#64 merged). If `main` has moved, run `git diff --name-only 8f484de origin/main`. The T026/T027 guard PR and the SQL-wrapper PR edit `crates/meep-storage/src/lib.rs` (each adds one `pub mod` line elsewhere in the list) and `specs/002-foundation/tasks.md` (other lines); the OS key store PR (T046/T048) ticks the T046 and T048 lines, which sit between this PR's T045 and T047 lines. Continue unless `crates/meep-storage/src/lock.rs` or `crates/meep-storage/tests/lock.rs` exists on `main`, or the `pub mod keychain;` line or the T045 or T047 line is gone; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner gave the go for wave 1 on 2026-11-29 ("go wave"). This builds what the Confirmed records call for: FR-024, FR-035, SC-013, FOUND-04 and PLAN-19 (`File::try_lock` on `store.lock`, hold the handle for the life of the process, refuse with `store-already-open` on WouldBlock or any error, never read a marker's owner).

**Orchestrator choices, all reversible (H-01), told to the owner in the merge ask:**
1. **Scope:** the lock module and its tests only. It is not wired into `Store::open` or start-up; that is T051 and T052 in `startup.rs`, which map the refusal to the owner message, standard error and the non-zero exit (FR-035). This PR doesn't touch `store.rs`, `ci.yml` or meep-core.
2. **Shape:** `lock::acquire(dir) -> LockOutcome` with `Acquired(StoreLock)`, `Held` and `CannotTell(Cause)`, the three outcomes T047 names. `LockOutcome::refusal()` gives `MessageId::StoreAlreadyOpen` for both refusals. No new `Error` variant or diagnostic code yet: T052 decides how start-up reports it, which keeps this PR clear of `errors.rs`, which the guard PR edits.
3. **The second program** in the two-process tests is the test binary itself, started again with `MEEP_LOCK_CHILD_DIR` set to run only an ignored `lock_child` test. That needs no new binary and no test-only feature, so the tests run in every CI job: `unit` (Linux), `build-windows` and `build-macos`.
4. **Hard kill:** the test kills the child (`TerminateProcess` on Windows, `SIGKILL` on Linux and macOS) and then retries for up to 10 seconds, because Windows documents that releasing a dead process's lock may take a moment. Linux and macOS release it at once.
5. **Cannot tell:** the test makes `store.lock` a directory, which no OS lets Meep open as the lock file.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_2318-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it and keep both sides' lines.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the A6 report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text. Everything outside an EXACT block is instruction, not content.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). No local paths in any file, commit, PR title, PR body or comment; use `<repo>` instead. Make all PR body edits in one save.
- Don't install anything.

## Verified facts (orchestrator, `main` at `8f484de`, 2026-11-29 23:18 CT)

These were checked by the orchestrator in a prototype. If your work shows one is false, stop and report.

- F1. `crates/meep-storage/src/lib.rs` lists `pub mod keychain;`, `pub mod log_store;` and `pub mod store;`, in that order, and there is no `lock` module or `tests/lock.rs`.
- F2. `meep_core::messages::MessageId::StoreAlreadyOpen` exists, with the Fluent ID `store-already-open`; `meep_core::errors::Cause::Io(std::io::ErrorKind)` exists.
- F3. The toolchain is Rust 1.100 (`rust-version = "1.100"`), so `File::try_lock` and `std::fs::TryLockError` (stable since 1.89) are available. No crate is added.
- F4. Clippy denies `unwrap_used`, `expect_used` and `panic` in product code. Helper functions in integration tests need the file-level `#![allow(...)]` line that other test files use; `clippy::zombie_processes` is allowed there too, because `spawn_holder` returns the child to the caller, which waits for it.
- F5. `check-sec05.sh` check 5 bans `write!`, `writeln!`, `format!` and `.add(` in `crates/meep-storage/src`. `lock.rs` uses none of them; the test file may, since it is under `tests/`.
- F6. **Prototype result (Windows):** the tests-only tree fails to compile with one `E0432` (unresolved import `meep_storage::lock`); the full tree passes 5 of 5 lock tests (1 ignored, the child). With `try_lock` replaced by `Ok(())`, 4 of the 5 fail and only the cannot-tell test still passes, as it should.
- F7. **Prototype gates (Windows, full tree):** `cargo fmt --all --check` clean; `cargo clippy -D warnings` clean for the workspace and for meep-storage with no features, each test feature and all three together; `cargo test --workspace` 142 passed, 0 failed; meep-storage per feature: `plaintext-test-store` 45, `in-memory-key-store` 42, `failpoints` 40 passed, 0 failed; every `check-*.sh` and `guard.sh` exit 0.

---

## S0. Record

- **S0.1** Create branch `feat/002-store-lock` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_2318-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_2318-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T045), before the lock

- **S1.1** Create `crates/meep-storage/tests/lock.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! One running copy (spec 002 T045; FR-024, FR-035, SC-013, FOUND-04, PLAN-19).
  //! The second program is this test binary started again with `MEEP_LOCK_CHILD_DIR` set. It runs
  //! only the ignored `lock_child` test, which takes the lock, writes a ready line and holds the
  //! lock until its stdin closes. No test-only feature is needed, so every CI job runs these tests.
  // `spawn_holder` hands the child to its caller, which waits for it (or kills it and waits).
  #![allow(
      clippy::unwrap_used,
      clippy::expect_used,
      clippy::panic,
      clippy::zombie_processes
  )]

  use meep_core::messages::MessageId;
  use meep_storage::lock::{self, LOCK_FILE, LockOutcome};
  use std::io::{BufRead, BufReader, Read, Write};
  use std::path::Path;
  use std::process::{Child, ChildStdout, Command, Stdio};
  use std::time::{Duration, Instant};

  const CHILD_DIR_ENV: &str = "MEEP_LOCK_CHILD_DIR";
  const READY: &str = "meep-lock-child-ready";
  /// How long the operating system may take to release a killed holder's lock.
  const RELEASE_DEADLINE: Duration = Duration::from_secs(10);

  /// The child side: take the lock, say so, hold it until stdin closes.
  #[test]
  #[ignore = "runs only as the child process of the two-process tests"]
  fn lock_child() {
      let Some(dir) = std::env::var_os(CHILD_DIR_ENV) else {
          return;
      };
      let outcome = lock::acquire(Path::new(&dir));
      let LockOutcome::Acquired(held) = outcome else {
          panic!("the child could not take the lock: {outcome:?}");
      };
      let mut out = std::io::stdout();
      writeln!(out, "{READY}").expect("write the ready line");
      out.flush().expect("flush the ready line");
      let mut sink = Vec::new();
      let _ = std::io::stdin().read_to_end(&mut sink);
      drop(held);
  }

  /// Start a child that holds the lock on `dir`, and return once it holds it.
  fn spawn_holder(dir: &Path) -> (Child, BufReader<ChildStdout>) {
      let mut child = Command::new(std::env::current_exe().expect("the test binary path"))
          .args(["lock_child", "--exact", "--ignored", "--nocapture"])
          .env(CHILD_DIR_ENV, dir)
          .stdin(Stdio::piped())
          .stdout(Stdio::piped())
          .stderr(Stdio::null())
          .spawn()
          .expect("start the lock child");
      let mut out = BufReader::new(child.stdout.take().expect("the child's stdout"));
      let mut line = String::new();
      loop {
          line.clear();
          let read = out.read_line(&mut line).expect("read the child's stdout");
          assert!(read > 0, "the lock child ended before it took the lock");
          if line.trim() == READY {
              return (child, out);
          }
      }
  }

  #[test]
  fn a_second_program_is_refused_while_the_first_holds_the_store() {
      let dir = tempfile::tempdir().expect("temporary directory");
      let (mut child, _out) = spawn_holder(dir.path());

      let second = lock::acquire(dir.path());
      assert!(matches!(second, LockOutcome::Held), "{second:?}");
      assert_eq!(second.refusal(), Some(MessageId::StoreAlreadyOpen));
      assert_eq!(MessageId::StoreAlreadyOpen.as_str(), "store-already-open");

      drop(child.stdin.take());
      assert!(child.wait().expect("wait for the child").success());
  }

  #[test]
  fn the_first_program_keeps_the_store_and_is_never_asked_to_prove_ownership() {
      let dir = tempfile::tempdir().expect("temporary directory");
      let (mut child, mut out) = spawn_holder(dir.path());

      // Two refused attempts: the holder is not contacted and keeps the store.
      for _ in 0..2 {
          assert!(matches!(lock::acquire(dir.path()), LockOutcome::Held));
      }
      drop(child.stdin.take());
      let mut rest = String::new();
      out.read_to_string(&mut rest)
          .expect("read the rest of the child's stdout");
      assert!(child.wait().expect("wait for the child").success());
      assert!(
          !rest.contains(READY),
          "the child was asked to take the lock again"
      );

      // Once the first program has ended normally, the store is free.
      assert!(matches!(
          lock::acquire(dir.path()),
          LockOutcome::Acquired(_)
      ));
  }

  #[test]
  fn a_hard_killed_first_program_releases_the_store() {
      let dir = tempfile::tempdir().expect("temporary directory");
      let (mut child, _out) = spawn_holder(dir.path());
      assert!(matches!(lock::acquire(dir.path()), LockOutcome::Held));

      child.kill().expect("kill the child");
      let _ = child.wait();

      // No marker to remove by hand: the operating system releases the lock (SC-013).
      let start = Instant::now();
      loop {
          match lock::acquire(dir.path()) {
              LockOutcome::Acquired(_) => break,
              other => assert!(
                  start.elapsed() < RELEASE_DEADLINE,
                  "the lock was not released after a hard kill: {other:?}"
              ),
          }
          std::thread::sleep(Duration::from_millis(100));
      }
  }

  #[test]
  fn an_unreadable_lock_state_refuses_with_store_already_open() {
      let dir = tempfile::tempdir().expect("temporary directory");
      // A directory where the lock file belongs cannot be opened as the lock.
      std::fs::create_dir(dir.path().join(LOCK_FILE)).expect("make the lock path a directory");

      let outcome = lock::acquire(dir.path());
      assert!(matches!(outcome, LockOutcome::CannotTell(_)), "{outcome:?}");
      // Refused with the fixed message; there is no outcome that asks the owner to confirm.
      assert_eq!(outcome.refusal(), Some(MessageId::StoreAlreadyOpen));
  }

  #[test]
  fn a_second_attempt_in_the_same_program_is_refused_and_the_lock_file_stays_empty() {
      let dir = tempfile::tempdir().expect("temporary directory");
      let first = lock::acquire(dir.path());
      assert!(matches!(first, LockOutcome::Acquired(_)), "{first:?}");
      assert_eq!(first.refusal(), None);

      assert!(matches!(lock::acquire(dir.path()), LockOutcome::Held));
      let len = std::fs::metadata(dir.path().join(LOCK_FILE))
          .expect("the lock file exists")
          .len();
      assert_eq!(len, 0, "the lock file holds nothing");

      drop(first);
      assert!(matches!(
          lock::acquire(dir.path()),
          LockOutcome::Acquired(_)
      ));
  }
  ```
- **S1.2** Commit S1.1 alone. The message cites 002:T045, FR-024, FR-035, SC-013 and FOUND-04.
- **Accept when** (the tests fail because the lock doesn't exist yet):
  ```
  out=$(MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test lock 2>&1); rc=$?
  test $rc -ne 0 && printf '%s\n' "$out" | grep -q 'unresolved import `meep_storage::lock`'
  ```
  Report the error lines (`error[...]` only) in the PR body.

## S2. The lock (T047)

- **S2.1** Create `crates/meep-storage/src/lock.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! One running copy (spec 002 T047; FR-024, FR-035, PLAN-19, FOUND-04). The running Meep holds
  //! an operating-system lock on `store.lock` for the life of the process. The operating system
  //! releases it when the process ends, crash and power loss included, so there is no marker whose
  //! owner has to be guessed. Meep never reads, writes or removes anything in the file.
  //! Wiring the outcomes into start-up is T051 and T052 (`startup.rs`).

  use meep_core::errors::Cause;
  use meep_core::messages::MessageId;
  use std::fs::{File, OpenOptions, TryLockError};
  use std::path::Path;

  /// The lock file inside a store directory (data-model.md file names).
  pub const LOCK_FILE: &str = "store.lock";

  /// The held lock. Keep it for the life of the process; dropping it, or the process ending,
  /// releases the store.
  #[derive(Debug)]
  pub struct StoreLock {
      _file: File,
  }

  /// What one attempt to take the store found (PLAN-19).
  #[derive(Debug)]
  pub enum LockOutcome {
      /// This program now holds the store.
      Acquired(StoreLock),
      /// Another running program holds the store.
      Held,
      /// Meep cannot tell whether another program holds the store, so it refuses as if one does
      /// (FOUND-04 item 3). The cause is content-free and only for the diagnostic log.
      CannotTell(Cause),
  }

  impl LockOutcome {
      /// The owner message for a refusal: `store-already-open` for both `Held` and `CannotTell`.
      /// No outcome asks the owner to confirm anything (FR-035). `None` when the lock was taken.
      pub fn refusal(&self) -> Option<MessageId> {
          match self {
              LockOutcome::Acquired(_) => None,
              LockOutcome::Held | LockOutcome::CannotTell(_) => Some(MessageId::StoreAlreadyOpen),
          }
      }
  }

  /// Try once, without waiting, to take the store in `dir`. Creates an empty `store.lock` when
  /// there is none, and never truncates, reads or deletes an existing one.
  pub fn acquire(dir: &Path) -> LockOutcome {
      let opened = OpenOptions::new()
          .read(true)
          .write(true)
          .create(true)
          .truncate(false)
          .open(dir.join(LOCK_FILE));
      let file = match opened {
          Ok(file) => file,
          Err(e) => return LockOutcome::CannotTell(Cause::Io(e.kind())),
      };
      match file.try_lock() {
          Ok(()) => LockOutcome::Acquired(StoreLock { _file: file }),
          Err(TryLockError::WouldBlock) => LockOutcome::Held,
          Err(TryLockError::Error(e)) => LockOutcome::CannotTell(Cause::Io(e.kind())),
      }
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, insert the EXACT line as a new line right after the line `pub mod keychain;`. Change nothing else.

  EXACT:
  ```
  pub mod lock;
  ```
- **S2.3** In `specs/002-foundation/tasks.md`, change `- [ ] T045 ` to `- [x] T045 ` at the start of the T045 line, and `- [ ] T047 ` to `- [x] T047 ` at the start of the T047 line. Change nothing else.
- **S2.4** Commit S2 as one commit. The message cites 002:T047, FR-024, FR-035, PLAN-19 and FOUND-04.

## S3. Accept when

- **S3.1** Run from the repo root. `MEEP_ALLOW_TEST_FEATURES=1` is needed once the T026/T027 guard is on `main`, and is harmless before it.
  ```
  export MEEP_ALLOW_TEST_FEATURES=1
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && for f in "" plaintext-test-store in-memory-key-store failpoints "plaintext-test-store,in-memory-key-store,failpoints"; do cargo clippy -p meep-storage --all-targets ${f:+--features $f} -- -D warnings || exit 1; done \
  && cargo test -p meep-storage --test lock 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 5 passed; 0 failed; 1 ignored' \
  && cargo test --workspace \
  && for f in plaintext-test-store in-memory-key-store failpoints; do cargo test -p meep-storage --features $f || exit 1; done \
  && test "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-storage/src/lib.rs crates/meep-storage/src/lock.rs crates/meep-storage/tests/lock.rs docs/directives/Meep-Directive-ORC_2026-11-29_2318-CT.md specs/002-foundation/tasks.md " \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- **S3.2 Two-sided:** on `origin/main`, `test -f crates/meep-storage/src/lock.rs` fails and `grep -c '^- \[x\] T04[57] ' specs/002-foundation/tasks.md` prints `0`. On the branch the same `grep` prints `2`. Report all three results.
- **S3.3 CI:** in the `pull_request` run, the `lock` test target must report `5 passed; 0 failed; 1 ignored` in each of `unit` (Linux), `build-windows` and `build-macos`. Copy those three `test result` lines into the PR body.
- **Hint H1:** if `jq` is missing, `check-forbid-unsafe.sh` and `check-release-features.sh` pass locally without checking anything. Report that, and rely on the CI jobs. If the vendored OpenSSL release build fails under Git Bash's perl, put Strawberry Perl first on `PATH` or rely on the CI `release-features` job, and say which.
- **Hint H2:** if a build fails on path length on Windows, set a short `CARGO_TARGET_DIR`.
- **Stop if:** a lock test fails or hangs in CI on any OS. Don't loosen a test or lengthen the deadline; report the job, the test and its output.

## S4. Finish

- **S4.1** Push. Open a draft PR titled `Foundation: one running copy lock (002:T045, T047; FR-024, FR-035, PLAN-19)`. The body lists this directive's IDs with their output (S1 errors, S3.1 result, S3.2, S3.3) and the reversible choices above.
- **S4.2** Wait for `all-green`, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- Taking the lock in start-up, the owner message on standard error and the non-zero exit (T051, T052; FR-035).
- The start-up integrity and chain check after an unexpected stop (FOUND-04 item 2).
- Network drives and cloud-synced folders that may not honor locks (PLAN-19 note).
