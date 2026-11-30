# Meep-Directive-ORC_2026-11-30_1346-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-startup-messages` from `origin/main`. Wave 3c of spec 002 (T052, T145, T146). |
| Expected head | `main` after the wave 3b PR (#75, directive `Meep-Directive-ORC_2026-11-30_0244-CT`, start-up) has merged as `a5d761e`, with its Codex-fix addendum `1344-CT` squashed in (F6). Check F1 to F6 first; stop if any is false. |
| Status | **Partial.** Only S1 (T145's lock part, CHK044) is ready to build. S2 to S4 wait for owner decisions D28 to D32 and are outlines, not EXACT text. Do not build S2 to S4 from this file; the orchestrator writes an addendum once the owner answers. |
| Standard | STD-02 |

## Why this is partial

3b already maps every start-up refusal to its message ID (`Refusal::message`). Its tests cover `store-already-open`, `store-needs-recovery-key`, `store-lost-both-keys`, `store-wrong-key` and `store-version-too-new`. What is left of T052, T145 and T146 needs answers the spec does not give:

- **T052's "one-time display element"**: `crates/meep-web/src/main.rs` is `fn main() {}`, with no screens. Screens come with specs 010 and 001 (T005). The Fluent loader (T115) waits on PLAN-08, which is still Proposed.
- **T145's "written to standard error, exit non-zero"**: there is no program yet that starts the store, and no loader to turn a message ID into its text. The spec doesn't say where the store folder is or what the exit code is.
- **T146's four lines**: the spec names them but gives no wording. Owner messages have exact, owner-approved text (contracts/owner-messages.md).

## Owner questions

- **D28. The one-time recovery-key display in v1.0.**
  - A: the first-run page of the web shell shows `store-created-recovery-key` with the printed key and its key ID in a separate element, once, and the page is never served again.
  - B: A, plus printing the key to the terminal.
  - C: storage only for now: tick T052's storage part, and move the display element to the shell task that builds the first-run page.

  **Recommendation: C now, then A.** 3b's `Started::Created` already hands the key back once and keeps it nowhere (FR-002). B leaves the key in terminal scrollback, which FR-002's "not readable anywhere afterwards" rules out.
- **D29. T146 wording**, four new message IDs, proposed text:
  - `record-delete-backups-note`: "Backups you made before this deletion still contain this item until you delete those backups." (FR-010, CHK009)
  - `store-recovered-new-key`: "Your data is open. Meep has stored a new key on this computer, so next time it opens without your recovery key." (FR-004, CHK004)
  - `recovery-key-group-mistyped`: "Group { $group } of your recovery key has a typing mistake. Check that group and try again." (FR-056)
  - `recovery-key-id`: "Recovery key ID: { $key_id }" (FR-056, shown at every recovery prompt)
  - plus D29e, for when the new key could not be stored (`keychain_key_stored == false`), `store-recovered-key-not-stored`: "Your data is open, but Meep could not store a new key on this computer. You will be asked for your recovery key next time."

  **Recommendation: approve as written, or edit the wording.** The tests will assert the text exactly.
- **D30. Which program refuses on standard error, and with which exit code.** v1.0 has one program, `meep-web`. Options for the exit code:
  - A: 1 for every refusal.
  - B: a different code for each refusal, for example 2 for already-open.

  **Recommendation: A.** FR-035 asks only for "non-zero", and one code keeps the contract small.
- **D31. Turning a message ID into text for standard error.**
  - A: confirm PLAN-08 (`fluent-templates`) and build T115's loader first, then use it for standard error.
  - B: a small catalog reader just for standard error.
  - C: write the message ID only.

  **Recommendation: A.** B duplicates T115, and C fails FR-035, which requires the fixed text.
- **D32. Where the store folder is, and which key store `main` uses.** The spec says only "a local application-data folder" (research.md D9 limit).

  **Recommendation:**
  - The store folder: `%LOCALAPPDATA%\Meep\store` on Windows, the platform's data directory plus `Meep/store` on macOS and Linux.
  - The key store: `OsKeyStore` (D21-A, D22).
  - No environment variable to override either, in line with FR-004's "no environment override that opens a store without a key".

## Standing rules

As in 0244-CT:
- Copy EXACT blocks byte for byte. Tests are committed before the code.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test-feature runs.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies.
- No formatting macro in `crates/meep-storage/src` outside the D11 marker (PL-31). Secrets in fixed-size buffers (PL-32). Random keys in `src/` unit tests (PL-34).
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `crates/meep-storage/src/startup.rs` exists with:
  - `pub const CREATING_FILE: &str = "store.creating";`
  - `pub enum Recovery<'a>` with `NotGiven`, `Key(&'a RecoveryKey)` and `Lost`
  - `pub enum Refusal` with `AlreadyOpen`, `NeedsRecoveryKey`, `LostBothKeys`, `WrongKey` and `Failed(Error)`
  - `Refusal::message(&self) -> OwnerMessage`
  - `pub fn start(dir, key_store: &dyn KeyStore, recovery: Recovery<'_>, clock: &dyn Clock) -> Result<Started, Refusal>`
- F2. Inside `pub fn start`, the statement that calls `lock::acquire(dir)` comes before the statement that checks `dir.join(CREATING_FILE)`. Check it by reading the function, not by line number: the 0244-CT addendum adds lines above both statements.
- F3. `crates/meep-storage/tests/support/startup_kit.rs` exists, behind `#[cfg(feature = "in-memory-key-store")]` in `tests/support/mod.rs`, and exports `Keys`, `start`, `made_store` and `files` with the signatures 0244-CT gave them, as changed by its addendum `Meep-Directive-ORC_2026-11-30_1344-CT` (`Keys`).
- F4. `crates/meep-storage/tests/startup_lock.rs` does not exist.
- F5. In `specs/002-foundation/tasks.md` the line starting `- [ ] T145 ` exists.
- F6. `origin/main` contains `a5d761e`, the squash merge of #75, which carries 0244-CT and its Codex-fix addendum `Meep-Directive-ORC_2026-11-30_1344-CT` (`git merge-base --is-ancestor a5d761e origin/main`). `docs/directives/Meep-Directive-ORC_2026-11-30_1344-CT.md` exists, and `startup::start` has the test-feature check, the stray `store.db-wal` / `store.db-shm` refusal, and `store.rs` `prove_read_only` returns `StoreTooNew`. This directive's only edit to `src/` is the uncommitted S1.3 mutant, and it anchors on no line the addendum changed.

---

## S0. Record

- **S0.1** Create branch `feat/002-startup-messages` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_1346-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_1346-CT.md && bash .github/scripts/guard.sh`

## S1. A start while another program holds the store (T145's lock part; FR-024, FR-035, CHK044, D26)

These tests pin down that start-up takes the lock before anything else. A second program must not refuse after changing something, and it must not clean up a first run that the holding program is still making. That would delete that program's keychain entry and its store before its owner has seen the recovery key. 3b already behaves this way, so S1 passes on the 3b code. The two-sided check is a mutant (S1.3), not a missing feature.

- **S1.1** Create `crates/meep-storage/tests/startup_lock.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Start-up and the one-running-copy lock (spec 002 T145; FR-024, FR-035, CHK044, owner decision
  //! D26). A running Meep program is any program that has opened the store through the lock
  //! (CHK044). The second program here is this test binary started again with
  //! `MEEP_STARTUP_LOCK_CHILD_DIR` set; it runs only the ignored `startup_lock_child` test, which
  //! takes the lock, writes a ready line and holds the lock until its stdin closes. While it holds
  //! the lock, a start is refused with `store-already-open` and changes nothing, not even a first
  //! run that the other program has not finished.
  #![cfg(feature = "in-memory-key-store")]
  // `spawn_holder` hands the child to its caller, which waits for it.
  #![allow(
      clippy::unwrap_used,
      clippy::expect_used,
      clippy::panic,
      clippy::zombie_processes
  )]

  mod support;

  use meep_core::messages::MessageId;
  use meep_storage::keychain::KeyStore;
  use meep_storage::lock::{self, LOCK_FILE, LockOutcome};
  use meep_storage::startup::{CREATING_FILE, Recovery, Refusal};
  use std::io::{BufRead, BufReader, Read, Write};
  use std::path::{Path, PathBuf};
  use std::process::{Child, ChildStdout, Command, Stdio};
  use support::startup_kit::*;

  const CHILD_DIR_ENV: &str = "MEEP_STARTUP_LOCK_CHILD_DIR";
  const READY: &str = "meep-startup-lock-child-ready";

  /// The child side: take the lock, say so, hold it until stdin closes.
  #[test]
  #[ignore = "runs only as the child process of the two-process tests"]
  fn startup_lock_child() {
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
          .args(["startup_lock_child", "--exact", "--ignored", "--nocapture"])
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

  /// FR-024, FR-035, CHK044: another program that opened the store through the lock holds it; a
  /// start is refused with `store-already-open`, and every file is left byte for byte as it was.
  #[test]
  fn a_start_while_another_program_holds_the_store_is_refused_and_changes_nothing() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      let before = files_but_the_lock(dir.path());
      let (mut child, _out) = spawn_holder(dir.path());

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::AlreadyOpen);
      assert_eq!(refusal.message().id, MessageId::StoreAlreadyOpen);
      assert_eq!(files_but_the_lock(dir.path()), before);
      assert!(keys.get(&store_id).unwrap().is_some());

      drop(child.stdin.take());
      assert!(child.wait().expect("wait for the child").success());
  }

  /// D26, CHK044: a first run still being made by another program (its marker is there and it
  /// holds the lock) is not this start's to clean up. The start is refused, and the marker, the
  /// files and the keychain entry are all left as they were.
  #[test]
  fn a_first_run_another_program_is_still_making_is_left_alone() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
      let before = files_but_the_lock(dir.path());
      let (mut child, _out) = spawn_holder(dir.path());

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::AlreadyOpen);
      assert_eq!(files_but_the_lock(dir.path()), before);
      assert!(dir.path().join(CREATING_FILE).exists());
      assert!(
          keys.get(&store_id).unwrap().is_some(),
          "the other program's keychain entry is kept"
      );

      drop(child.stdin.take());
      assert!(child.wait().expect("wait for the child").success());
  }

  /// The bytes of every file in `dir` but the lock file, sorted by name. On Windows the lock file
  /// cannot be read while another program holds it, so only its presence is checked.
  fn files_but_the_lock(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
      assert!(dir.join(LOCK_FILE).exists(), "the lock file is there");
      let mut out: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(dir)
          .unwrap()
          .map(|e| e.unwrap().path())
          .filter(|p| p.is_file() && p.file_name() != Some(LOCK_FILE.as_ref()))
          .map(|p| {
              let bytes = std::fs::read(&p).unwrap();
              (p, bytes)
          })
          .collect();
      out.sort();
      out
  }
  ```
- **S1.2** Run it.
  - **Accept when:** `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --test startup_lock` reports `2 passed; 0 failed; 1 ignored`.
- **S1.3** Two-sided check, which is not committed. In `crates/meep-storage/src/startup.rs`, inside `start`, temporarily move the whole `if` statement that checks `dir.join(CREATING_FILE)` (the statement that calls `clean_up_first_run`) up to just above the statement that calls `lock::acquire(dir)`. Leave every other line where it is. Run S1.2 again: `a_first_run_another_program_is_still_making_is_left_alone` must fail. Then `git checkout -- crates/meep-storage/src/startup.rs`, and check that `git status --short` shows only the new test file. Report the failing assertion line.
- **S1.4** In `specs/002-foundation/tasks.md`, under the T145 line, insert the EXACT line. Leave T145 unticked: its standard-error part waits on D30 and D31.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** lock part done: `crates/meep-storage/tests/startup_lock.rs` shows a start refused with `store-already-open` while another program holds the store through the lock, changing nothing, not even that program's unfinished first run (CHK044, D26). The standard-error line and the non-zero exit wait on owner decisions D30 and D31.
  ```
- **Accept when** (the final tree):
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --test startup_lock \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- Commit S1.1 alone first (test), then S1.4, each citing 002:T145, CHK044 and this directive. No trailers.

## S2 to S4. Outlines, waiting on D28 to D32 (do not build)

- **S2 (T052, after D28 and D29).** In `startup.rs`, add `Started::message(&self) -> Option<OwnerMessage>`:
  - `Created` maps to `store-created-recovery-key`.
  - `Opened` maps to `None`.
  - `Recovered { keychain_key_stored: true }` maps to `store-recovered-new-key`.
  - `Recovered { keychain_key_stored: false }` maps to `store-recovered-key-not-stored`.

  It needs a test for each. Under D28-C, tick T052 with a note that the display element moves to the shell's first-run page.
- **S3 (T146, after D29).** Add the five IDs to `MessageId`, `foundation.ftl` and contracts/owner-messages.md. Update `MessageId::ALL.len()`. Tests assert the text exactly.
- **S4 (T145's standard-error part, after D30, D31 and D32, and after T115).** `meep-web`'s `main` calls `startup::start` on the D32 folder with `OsKeyStore`. On a `Refusal`, it writes the rendered message as one line to standard error and returns `ExitCode::from(1)` (D30-A). An integration test runs the built binary against a folder held by a lock child and asserts the exit code and the exact `store-already-open` text on standard error.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the S1 Accept-when output, the S1.3 mutant failure line, and "D28 to D32 open; S2 to S4 not built".
2. Wait for `all-green` and the separate `CodeQL` check, keeping your turn going and polling every 60 seconds.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
