# Meep-Directive-ORC_2026-11-30_2351-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-acceptance-store-keys` from `origin/main`. Wave 3d-1 of spec 002: T053, the Story 1 acceptance feature. |
| Expected head | `main` after the 3c-2 PR (#79, directive `Meep-Directive-ORC_2026-11-30_2253-CT`) has merged as `f50e3b5`. Check F1 to F8 first; stop if any is false. |
| Not in this directive | 3d-2: T151 and T152 (the recovery prompt and its key ID, the mistyped-group message). They wait on owner questions D37 to D39 below; S5 outlines them. |
| Standard | STD-02 |

**Owner confirmation:** none needed for 3d-1. It adds tests only, runs behavior the owner already decided, and changes no product code. D37 to D39 below are for 3d-2.

## Why split

T053 (an acceptance feature and its steps) is buildable now. What T151 and T152 still lack depends on answers the spec does not give (D37 to D39). Most of T151 is already built and tested by #70 and #71:
- `tests/recovery_key.rs`: the PLAN-29 printed form, every single-digit mistake and adjacent swap flagged with its group named, several mistyped groups all named, a wrong length or other characters refused, the 8-digit key ID printed as two groups of 4.
- `tests/key_slots.rs` and `tests/lost_keys.rs`: a key that passes every check digit but is not the store's fails to unwrap and is refused (`StoreKeyRejected`, `Refusal::WrongKey`).

What is missing is the owner-facing part: turning a `FormatError` into messages, and listing the key ID at the recovery prompt. That is 3d-2.

## Owner questions (open; they block 3d-2, not 3d-1)

- **D37. What "the store has several recovery keys" means in T151.** In v1.0 a store has exactly one `recovery` slot (`slot_id` 2), and no operation adds or replaces one (FOUND-02 item 3, T149). The owner can still hold several printed keys: an old one stops working after a restore into a new store (FR-032, quickstart 23).
  - A: the recovery prompt lists the key ID of every `recovery` slot the store has (in v1.0, one), so an owner holding several printed keys can tell which one fits. The test covers one slot; "several" is met by listing all, and a test with two slots comes with any future way to add one.
  - B: v1.0 adds support for several recovery slots now. This changes FOUND-02 item 3 and the slot file (owner decision).
  - C: drop "including when the store has several recovery keys" from T151 for v1.0.

  **Recommendation: A.** It needs no change to the slot file or to FOUND-02, and it is right for the case the owner can actually meet (old keys after a restore).
- **D38. Which message a typed recovery key gets when it is the wrong length, holds other characters, or is too large** (`FormatError::WrongLength`, `NotDigits`, `OutOfRange`). The catalog has `recovery-key-group-mistyped` for a group and `store-wrong-key` ("That key does not open this store. Check it and try again.") for a key that does not fit. No message covers a key that is not 91 digits.
  - A: use `store-wrong-key` for all three. No new wording.
  - B: a new message, for example "A recovery key has 91 digits in 13 groups. Check what you typed and try again." (needs owner wording, a new ID and a catalog line).

  **Recommendation: B**, because "does not open this store" is misleading when the key was never read. A is acceptable if the owner prefers no new text.
- **D39. How several mistyped groups are shown.** `recovery-key-group-mistyped` names one group ("Group { $group } of your recovery key has a typing mistake.").
  - A: one `recovery-key-group-mistyped` line per mistyped group, in group order. Uses the approved text as it is.
  - B: one line naming every group (needs new wording or a list value).
  - C: only the first mistyped group.

  **Recommendation: A.**

## Standing rules

As in 2253-CT:
- Copy EXACT blocks byte for byte. Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs: the acceptance crate compiles the test-only `in-memory-key-store` feature in.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies.
- No formatting macro in `crates/meep-storage/src` outside the D11 marker (PL-31). Fluent isolation stays on (SEC-05 item 5).
- No product code changes in this directive. No new crate: `Cargo.lock` gains no `[[package]]`.
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. 3c-2 is merged: `crates/meep-web/src/refusal.rs` and `crates/meep-web/src/store_dir.rs` exist, and the line starting `- [ ] T161 [US1] Show ` occurs once in `specs/002-foundation/tasks.md`.
- F2. `tests/acceptance/tests/acceptance.rs` is exactly these four lines: `#![forbid(unsafe_code)]`, an empty line, `// Cucumber features arrive with the stories (spec 002 T053 and later).`, `fn main() {}`.
- F3. `tests/acceptance/features/` does not exist.
- F4. `tests/acceptance/Cargo.toml` has `cucumber = "0.23.0"` and a `[[test]]` named `acceptance` with `harness = false`, and its `meep-storage` line has no `features`.
- F5. In `crates/meep-storage/src`: `lock::LOCK_FILE`; `keychain::InMemoryKeyStore` behind the `in-memory-key-store` feature, with `new()`; `KeyStore::delete`; `slots::read` returning `Slots` with `store_id`; `startup::start(dir, key_store, recovery, clock)`, `Started::message`, `Refusal::message`, and `Recovery::{NotGiven, Key, Lost}`. `meep_web::i18n::render` exists.
- F6. In `.github/workflows/ci.yml`, the `acceptance-domain` job has the line `      # Given/When/Then tests from the AT list; wired up once the first feature lands.` once, followed by the `cargo test -p meep-acceptance --test acceptance --no-fail-fast` step with no `env:`.
- F7. `Cargo.lock` has `[[package]]` entries named `tempfile` and `meep-web`, and the `meep-acceptance` entry's dependencies list neither.
- F8. In `specs/002-foundation/tasks.md` the line starting `- [ ] T053 [US1] Run the acceptance feature` occurs once.

---

## S0. Record

- **S0.1** Create branch `feat/002-acceptance-store-keys` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_2351-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_2351-CT.md && bash .github/scripts/guard.sh`

## S1. The Story 1 acceptance feature (T053; ENG-02)

- **S1.1** Create `tests/acceptance/features/store_and_keys.feature` with exactly the EXACT text.

  EXACT:
  ```
  # Spec 002 Story 1: the encrypted store only the owner can open (T053; Story 1 scenarios 1 to 6,
  # 11 and 12; quickstart scenarios 1 to 4 and 19). Each start runs `startup::start` against a
  # synthetic store in a temporary folder, with an in-memory key store standing in for the keychain.
  # Scenarios tagged @needs-first-run-page need the shell's first-run page (T161) and are not run
  # until it exists.
  Feature: The encrypted store only the owner can open

    Scenario: The first run creates the store and gives the recovery key once
      # Story 1 scenario 1, quickstart 1 (FR-002, FR-003)
      Given a computer where Meep has never run
      When Meep starts
      Then a new store is created and its recovery key is given once
      And the start shows the message "store-created-recovery-key"
      When Meep starts again
      Then the store opens with no typing and no message

    @needs-first-run-page
    Scenario: The first-run page shows the recovery key once
      # Story 1 scenario 1 (FR-002, PLAN-29, D28-C); waits on T161
      Given a computer where Meep has never run
      When the owner opens Meep for the first time
      Then the first-run page shows the recovery key and its key ID once, with the instruction to print it or keep it offline

    Scenario: No key or a wrong key is refused and reveals nothing
      # Story 1 scenario 2, quickstart 2 (FR-003)
      Given a store Meep has made
      And the key on this computer is lost
      When Meep starts without the recovery key
      Then the start is refused with "store-needs-recovery-key" and nothing from the store
      When Meep starts with the recovery key of another store
      Then the start is refused with "store-wrong-key" and nothing from the store

    Scenario: The normal key opens the store with no typing
      # Story 1 scenario 3, quickstart 2 (FR-003)
      Given a store Meep has made
      When Meep starts
      Then the store opens with no typing and no message

    Scenario: The recovery key opens the store and a fresh normal key is stored
      # Story 1 scenario 4, quickstart 2 (FR-004, D27-A)
      Given a store Meep has made
      And the key on this computer is lost
      When Meep starts with the store's recovery key
      Then the store opens and the start shows the message "store-recovered-new-key"
      When Meep starts again
      Then the store opens with no typing and no message

    Scenario: With both keys lost the store stays closed
      # Story 1 scenario 5, quickstart 4 (FR-004)
      Given a store Meep has made
      And the key on this computer is lost
      When Meep starts and the owner says the recovery key is lost too
      Then the start is refused with "store-lost-both-keys" and nothing from the store
      And the store's files are unchanged

    Scenario: A copy of the store on another computer cannot be read
      # Story 1 scenario 6, quickstart 3 (FR-001)
      Given a store Meep has made
      When its folder is copied to another computer
      Then the copied store file does not start with the plain SQLite header
      And Meep on the other computer refuses with "store-needs-recovery-key" and nothing from the store

    Scenario: A second Meep is refused and the store is untouched
      # Story 1 scenario 11, quickstart 19 (FR-024, SC-013); the two-process proof is in
      # crates/meep-storage/tests/startup_lock.rs
      Given a store Meep has made
      And Meep is running with the store open
      When a second Meep starts
      Then the start is refused with "store-already-open" and nothing from the store
      And the store's files are unchanged

    Scenario: When Meep cannot tell whether another copy holds the store, it refuses without asking
      # Story 1 scenario 12 (FR-035)
      Given a store Meep has made
      And the lock state cannot be read
      When Meep starts
      Then the start is refused with "store-already-open" and nothing from the store
      And the refusal reads "Meep may already be open. If it isn't, restart your computer and try again."
      And the store's files are unchanged
  ```
- **S1.2** Replace the whole of `tests/acceptance/tests/acceptance.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Given/When/Then acceptance tests (spec 002 T053 and later; ENG-02). Each feature file in
  //! `features/` runs against synthetic stores in temporary folders, with an in-memory key store
  //! standing in for the keychain. Scenarios tagged `@needs-first-run-page` wait on the shell's
  //! first-run page (T161) and are not run yet.
  #![forbid(unsafe_code)]
  // ERR-01: this is test code. With `harness = false` it is not built with `cfg(test)`, so the
  // test-code allowances of clippy.toml do not reach it on their own.
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  use cucumber::{World, given, then, when};
  use meep_core::clock::{FixedClock, parse_rfc3339};
  use meep_core::ids::StoreId;
  use meep_core::messages::{MessageId, OwnerMessage};
  use meep_storage::keychain::{InMemoryKeyStore, KeyStore};
  use meep_storage::lock::LOCK_FILE;
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::startup::{self, OpenStore, Recovery, Refusal, Started};
  use std::fmt;
  use std::future::Future;
  use std::path::{Path, PathBuf};
  use std::pin::pin;
  use std::sync::Arc;
  use std::task::{Context, Poll, Wake};
  use tempfile::TempDir;

  /// The tag of scenarios that need the shell's first-run page (T161).
  const NEEDS_FIRST_RUN_PAGE: &str = "needs-first-run-page";
  /// The first 16 bytes of every unencrypted SQLite file.
  const PLAIN_SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";

  /// What a start gave.
  enum Outcome {
      Created,
      Opened,
      Recovered { keychain_key_stored: bool },
      Refused,
  }

  /// One scenario's computer: a store folder, its key store, and what Meep has done so far.
  #[derive(World)]
  #[world(init = Self::new)]
  struct Computer {
      folder: TempDir,
      keys: InMemoryKeyStore,
      /// The store's recovery key, as the first run gave it.
      recovery_key: Option<RecoveryKey>,
      /// The program running with the store open, if any. It holds the store's lock.
      running: Option<OpenStore>,
      /// Every file in the store folder but the lock, as the last Given step left them.
      files_before: Vec<(PathBuf, Vec<u8>)>,
      outcome: Option<Outcome>,
      message: Option<OwnerMessage>,
      /// The other computer a copy of the store was taken to.
      other: Option<(TempDir, InMemoryKeyStore)>,
  }

  impl fmt::Debug for Computer {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("Computer")
      }
  }

  impl Computer {
      fn new() -> Computer {
          Computer {
              folder: tempfile::tempdir().expect("temporary folder"),
              keys: InMemoryKeyStore::new(),
              recovery_key: None,
              running: None,
              files_before: Vec::new(),
              outcome: None,
              message: None,
              other: None,
          }
      }

      fn dir(&self) -> PathBuf {
          self.folder.path().join("store")
      }

      /// A new run of Meep: the program before it, if any, has ended.
      fn start(&mut self, recovery: Recovery<'_>) {
          self.running = None;
          self.start_beside_the_running_one(recovery);
      }

      /// A run of Meep while the program before it may still hold the store.
      fn start_beside_the_running_one(&mut self, recovery: Recovery<'_>) {
          let result = startup::start(&self.dir(), &self.keys, recovery, &clock());
          let (outcome, message, open, key) = take_apart(result);
          if open.is_some() {
              self.running = open;
          }
          if key.is_some() {
              self.recovery_key = key;
          }
          self.outcome = Some(outcome);
          self.message = message;
      }

      fn snapshot(&mut self) {
          self.files_before = files_but_the_lock(&self.dir());
      }

      fn store_id(&self) -> StoreId {
          meep_storage::slots::read(&self.dir())
              .expect("store.keys")
              .store_id
      }
  }

  /// A start's outcome, its message, the open store and the first run's recovery key.
  fn take_apart(
      result: Result<Started, Refusal>,
  ) -> (
      Outcome,
      Option<OwnerMessage>,
      Option<OpenStore>,
      Option<RecoveryKey>,
  ) {
      match result {
          Ok(started) => {
              let message = started.message();
              match started {
                  Started::Created { open, recovery_key } => {
                      (Outcome::Created, message, Some(open), Some(recovery_key))
                  }
                  Started::Opened(open) => (Outcome::Opened, message, Some(open), None),
                  Started::Recovered {
                      open,
                      keychain_key_stored,
                  } => (
                      Outcome::Recovered {
                          keychain_key_stored,
                      },
                      message,
                      Some(open),
                      None,
                  ),
              }
          }
          Err(refusal) => (Outcome::Refused, Some(refusal.message()), None, None),
      }
  }

  fn clock() -> FixedClock {
      FixedClock::new(parse_rfc3339("2026-11-30T09:00:00Z").unwrap())
  }

  /// Every file in `dir` but the lock, with its bytes, in a fixed order.
  fn files_but_the_lock(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
      let mut files: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(dir)
          .expect("store folder")
          .map(|entry| entry.expect("folder entry").path())
          .filter(|path| path.is_file() && path.file_name() != Some(LOCK_FILE.as_ref()))
          .map(|path| {
              let bytes = std::fs::read(&path).expect("read a store file");
              (path, bytes)
          })
          .collect();
      files.sort();
      files
  }

  fn message_id(text: &str) -> MessageId {
      *MessageId::ALL
          .iter()
          .find(|id| id.as_str() == text)
          .unwrap_or_else(|| panic!("no message ID {text}"))
  }

  // Given

  #[given("a computer where Meep has never run")]
  fn never_run(_computer: &mut Computer) {}

  #[given("a store Meep has made")]
  fn a_made_store(computer: &mut Computer) {
      computer.start(Recovery::NotGiven);
      assert!(matches!(computer.outcome, Some(Outcome::Created)));
      computer.running = None;
      computer.snapshot();
  }

  #[given("the key on this computer is lost")]
  fn keychain_key_lost(computer: &mut Computer) {
      let store_id = computer.store_id();
      computer.keys.delete(&store_id).unwrap();
      computer.snapshot();
  }

  #[given("Meep is running with the store open")]
  fn meep_is_running(computer: &mut Computer) {
      computer.start(Recovery::NotGiven);
      assert!(matches!(computer.outcome, Some(Outcome::Opened)));
      computer.snapshot();
  }

  #[given("the lock state cannot be read")]
  fn lock_state_unreadable(computer: &mut Computer) {
      // A folder where the lock file belongs cannot be opened as the lock (as in tests/lock.rs).
      let lock = computer.dir().join(LOCK_FILE);
      std::fs::remove_file(&lock).unwrap();
      std::fs::create_dir(&lock).unwrap();
      computer.snapshot();
  }

  // When

  #[when("Meep starts")]
  fn meep_starts(computer: &mut Computer) {
      computer.start(Recovery::NotGiven);
  }

  #[when("Meep starts again")]
  fn meep_starts_again(computer: &mut Computer) {
      computer.start(Recovery::NotGiven);
  }

  #[when("Meep starts without the recovery key")]
  fn starts_without_recovery_key(computer: &mut Computer) {
      computer.start(Recovery::NotGiven);
  }

  #[when("a second Meep starts")]
  fn a_second_meep_starts(computer: &mut Computer) {
      assert!(computer.running.is_some(), "the first Meep holds the store");
      computer.start_beside_the_running_one(Recovery::NotGiven);
  }

  #[when("Meep starts with the store's recovery key")]
  fn starts_with_recovery_key(computer: &mut Computer) {
      let key = computer
          .recovery_key
          .take()
          .expect("the first run's recovery key");
      computer.start(Recovery::Key(&key));
      computer.recovery_key = Some(key);
  }

  #[when("Meep starts with the recovery key of another store")]
  fn starts_with_other_key(computer: &mut Computer) {
      let other = RecoveryKey::generate();
      computer.start(Recovery::Key(&other));
  }

  #[when("Meep starts and the owner says the recovery key is lost too")]
  fn starts_with_both_lost(computer: &mut Computer) {
      computer.start(Recovery::Lost);
  }

  #[when("its folder is copied to another computer")]
  fn copied_to_another_computer(computer: &mut Computer) {
      let other = tempfile::tempdir().expect("temporary folder");
      let copy = other.path().join("store");
      std::fs::create_dir(&copy).unwrap();
      for (path, bytes) in files_but_the_lock(&computer.dir()) {
          std::fs::write(copy.join(path.file_name().unwrap()), bytes).unwrap();
      }
      computer.other = Some((other, InMemoryKeyStore::new()));
  }

  // Then

  #[then("a new store is created and its recovery key is given once")]
  fn created_with_recovery_key(computer: &mut Computer) {
      assert!(matches!(computer.outcome, Some(Outcome::Created)));
      assert!(computer.recovery_key.is_some());
      assert!(computer.dir().join("store.db").is_file());
  }

  #[then(expr = "the start shows the message {string}")]
  fn shows_message(computer: &mut Computer, id: String) {
      let message = computer.message.as_ref().expect("a message");
      assert_eq!(message.id, message_id(&id));
  }

  #[then("the store opens with no typing and no message")]
  fn opens_silently(computer: &mut Computer) {
      assert!(matches!(computer.outcome, Some(Outcome::Opened)));
      assert!(computer.message.is_none());
  }

  #[then(expr = "the store opens and the start shows the message {string}")]
  fn opens_with_message(computer: &mut Computer, id: String) {
      assert!(matches!(
          computer.outcome,
          Some(Outcome::Recovered {
              keychain_key_stored: true
          })
      ));
      shows_message(computer, id);
  }

  #[then(expr = "the start is refused with {string} and nothing from the store")]
  fn refused_with(computer: &mut Computer, id: String) {
      assert!(matches!(computer.outcome, Some(Outcome::Refused)));
      let message = computer.message.as_ref().expect("a refusal message");
      assert_eq!(message.id, message_id(&id));
      // A refusal carries nothing from the store (FR-003).
      assert!(message.args.is_empty());
  }

  #[then(expr = "the refusal reads {string}")]
  fn refusal_reads(computer: &mut Computer, text: String) {
      let message = computer.message.as_ref().expect("a refusal message");
      assert_eq!(
          meep_web::i18n::render(message).as_deref(),
          Some(text.as_str())
      );
  }

  #[then("the store's files are unchanged")]
  fn files_unchanged(computer: &mut Computer) {
      assert_eq!(files_but_the_lock(&computer.dir()), computer.files_before);
  }

  #[then("the copied store file does not start with the plain SQLite header")]
  fn copy_is_encrypted(computer: &mut Computer) {
      let (other, _) = computer.other.as_ref().expect("the copy");
      let bytes = std::fs::read(other.path().join("store").join("store.db")).unwrap();
      assert!(bytes.len() >= PLAIN_SQLITE_HEADER.len());
      assert_ne!(&bytes[..PLAIN_SQLITE_HEADER.len()], PLAIN_SQLITE_HEADER);
  }

  #[then(expr = "Meep on the other computer refuses with {string} and nothing from the store")]
  fn other_computer_refuses(computer: &mut Computer, id: String) {
      let (other, keys) = computer.other.take().expect("the copy");
      let result = startup::start(
          &other.path().join("store"),
          &keys,
          Recovery::NotGiven,
          &clock(),
      );
      let (outcome, message, _, _) = take_apart(result);
      computer.outcome = Some(outcome);
      computer.message = message;
      computer.other = Some((other, keys));
      refused_with(computer, id);
  }

  /// Runs a future to completion on this thread. Every step is synchronous, so no async runtime is
  /// needed and none is added (no new crate).
  fn block_on<F: Future>(future: F) -> F::Output {
      struct Unpark(std::thread::Thread);
      impl Wake for Unpark {
          fn wake(self: Arc<Self>) {
              self.0.unpark();
          }
      }
      let waker = Arc::new(Unpark(std::thread::current())).into();
      let mut context = Context::from_waker(&waker);
      let mut future = pin!(future);
      loop {
          if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
              return output;
          }
          std::thread::park();
      }
  }

  fn main() {
      let features = concat!(env!("CARGO_MANIFEST_DIR"), "/features");
      block_on(
          Computer::cucumber()
              .fail_on_skipped()
              .filter_run_and_exit(features, |_, _, scenario| {
                  !scenario.tags.iter().any(|tag| tag == NEEDS_FIRST_RUN_PAGE)
              }),
      );
  }
  ```
- **S1.3** Replace the whole of `tests/acceptance/Cargo.toml` with exactly the EXACT text. Then run `cargo build -p meep-acceptance --tests` (hint H1), which updates `Cargo.lock`.

  EXACT:
  ```
  [package]
  name = "meep-acceptance"
  version = "0.0.0"
  edition.workspace = true
  rust-version.workspace = true
  license.workspace = true
  publish.workspace = true

  [lints]
  workspace = true

  [dev-dependencies]
  meep-core = { path = "../../crates/meep-core", version = "0.0.0" }
  # The test-only in-memory key store stands in for the keychain (FOUND-07): this crate is never
  # built into a release, and check-release-features.sh leaves it out of the release feature tree.
  meep-storage = { path = "../../crates/meep-storage", version = "0.0.0", features = ["in-memory-key-store"] }
  meep-backup = { path = "../../crates/meep-backup", version = "0.0.0" }
  meep-web = { path = "../../crates/meep-web", version = "0.0.0" }
  cucumber = "0.23.0"
  proptest = "1.12.0"
  tempfile = "3"

  [[test]]
  name = "acceptance"
  harness = false
  ```
  - **Accept when:** `git diff Cargo.lock | grep -c '^+name = '` prints `0`, and `git diff Cargo.lock | grep -E '^[+-] '` prints exactly two lines, `+ "meep-web",` and `+ "tempfile",`.
- **S1.4** In `.github/workflows/ci.yml`, in the `acceptance-domain` job, replace the line

  ```
        # Given/When/Then tests from the AT list; wired up once the first feature lands.
  ```

  with the EXACT line:

  EXACT:
  ```
        # Given/When/Then tests (spec 002 T053 onward). The steps use the test-only in-memory key store.
  ```

  Directly after the line `        run: cargo test -p meep-acceptance --test acceptance --no-fail-fast` in the same job, insert the EXACT lines. Change nothing else.

  EXACT:
  ```
          env:
            # FOUND-07 item 3 (D13): runs with a test-only feature compiled in need the test variable.
            MEEP_ALLOW_TEST_FEATURES: "1"
  ```
- **S1.5** Run `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance`. It must end with `8 scenarios (8 passed)` and `41 steps (41 passed)`.
- **S1.6** Three checks that the feature has teeth. None is committed. After each, `git checkout --` the file you changed and check that `git status --short` shows only S1's changes. Report the quoted lines.
  - **M1.** In `crates/meep-storage/src/startup.rs`, change `Refusal::LostBothKeys => MessageId::StoreLostBothKeys,` to `Refusal::LostBothKeys => MessageId::StoreWrongKey,`. S1.5 must show `8 scenarios (7 passed, 1 failed)`, with the failed step `Then the start is refused with "store-lost-both-keys" and nothing from the store` and `left: StoreWrongKey`.
  - **M2.** In `tests/acceptance/tests/acceptance.rs`, change `                !scenario.tags.iter().any(|tag| tag == NEEDS_FIRST_RUN_PAGE)` to `                true || !scenario.tags.iter().any(|tag| tag == NEEDS_FIRST_RUN_PAGE)`. S1.5 must show `9 scenarios (8 passed, 1 failed)`: the `@needs-first-run-page` scenario's steps are not defined, and `fail_on_skipped` fails it. So the tag, not a missing step, keeps it out.
  - **M3.** Run S1.5 without `MEEP_ALLOW_TEST_FEATURES`. Steps must fail with `assertion failed: matches!(computer.outcome, Some(Outcome::Created))`: the start refuses with `E-BUILD-TEST-FEATURES` (FOUND-07 item 3). This is why S1.4 sets the variable in CI.
- Commit S1 as one commit citing 002:T053, ENG-02, FR-001 to FR-004, FR-024, FR-035 and this directive. No trailers.

## S2. Records

- **S2.1** In `specs/002-foundation/tasks.md`, directly under the T053 line, insert the EXACT line. Leave T053 unticked.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** `tests/acceptance/features/store_and_keys.feature` runs Story 1 scenarios 1 to 6, 11 and 12 and quickstart scenarios 1 to 4 and 19 against `startup::start`, with the test-only in-memory key store standing in for the keychain; all pass, and the CI `acceptance-domain` job runs them. The scenario where the first-run page shows the recovery key is tagged `@needs-first-run-page` and is not run until T161 builds that page, so T053 stays open until then (D28-C, D34-A).
  ```
- Commit S2 as one commit citing 002:T053 and this directive. No trailers.

## S3. Accept when (the final tree)

```
test -f tests/acceptance/features/store_and_keys.feature \
&& git diff --quiet origin/main -- crates \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

- `git diff --quiet origin/main -- crates` proves no product code changed.
- `cargo test --workspace` passes more tests than on `main` (228 against 192 in the orchestrator's run). That is expected: the acceptance crate's dev-dependency turns `in-memory-key-store` on for the whole workspace test build, so meep-storage's feature-gated test targets run too. CI's `unit` job already sets `MEEP_ALLOW_TEST_FEATURES`.
- Clippy prints the existing "unused dependency" manifest warnings for `meep-backup` and `meep-web`. They are not errors.
- jq is missing on some local machines, so `check-forbid-unsafe.sh` and `check-release-features.sh` may prove little there; CI decides.

## S4. Dry run

The orchestrator's prototype on 3c-2's head `27b20e0`, with S0 to S2 applied:
- S1.5: `8 scenarios (8 passed)`, `41 steps (41 passed)`.
- M1: `8 scenarios (7 passed, 1 failed)`, `left: StoreWrongKey`, `right: StoreLostBothKeys`.
- M2: `9 scenarios (8 passed, 1 failed)`.
- M3: `assertion failed: matches!(computer.outcome, Some(Outcome::Created))`.
- S3: fmt and clippy clean; `cargo test --workspace` 228 passed, 0 failed (192 on `main`); every `check-*.sh` ok; guard ok; `Cargo.lock` gains no package.

## S5. 3d-2 outline (do not build; waits on D37 to D39)

- `slots::recovery_key_ids(dir) -> Result<Vec<KeyId>, Error>`: the key ID of every `recovery` slot, read from `store.keys` without any key (D37-A).
- `startup::recovery_prompt(dir) -> Result<Vec<OwnerMessage>, Refusal>`: `store-needs-recovery-key`, then one `recovery-key-id` per recovery slot, so the key ID shows at every recovery prompt (FR-056, T152).
- `FormatError::messages(&self) -> Vec<OwnerMessage>`: one `recovery-key-group-mistyped` per group (D39-A), and the D38 message for the other three cases.
- Tests in `crates/meep-storage/tests/recovery_format.rs` (T151's file), and a quickstart 35 scenario added to the feature file.
- T151 and T152 ticked. The shell's showing of the prompt stays with T161 and spec 010.

## S6. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the S1.5 output, the M1 to M3 lines and the S3 output;
   - that no product code changed, and `Cargo.lock` gains no package;
   - that T053 stays open until T161 (the `@needs-first-run-page` scenario);
   - that D37 to D39 are open and 3d-2 (T151, T152) is not built.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
