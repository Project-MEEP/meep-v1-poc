# Meep-Directive-ORC_2026-11-30_0244-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-startup` off `main`: wave 3b. 002:T039, T040, T041, T042 and T044's format-version part (failing tests), and T051 (`crates/meep-storage/src/startup.rs`) |
| Expected head | `main` after the wave 3a PR (directive `Meep-Directive-ORC_2026-11-30_0213-CT`, key slots) has merged. Check F1 to F4 first; stop if any is false. Then run `git diff --name-only <3a merge commit> origin/main`, and continue only if none of the files S4.1 lists changed after 3a. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation needed before this is sent: D26.** The spec does not say what happens when a first run stops part way, for example on a crash or power loss after `store.db` is written but before the owner has seen the recovery key. Such a store can only ever be opened with the keychain key, and the owner never got its recovery key, which breaks FR-002's one-time display; a store file without `store.keys` cannot be opened by anyone. Both are one-way behaviours once a real store exists.
- **D26 (recommended: as below).** A first run writes an empty `store.creating` before it makes anything and removes it, durably, before it returns the recovery key. A start that finds `store.creating` removes what that unfinished run made (`store.db`, its `-wal` and `-shm`, `store.keys`, and the keychain entry named by the `store_id` in `store.keys` when that file can be read) and makes the store again. Nothing in such a store is data: data can only be written after a first run has returned. A `store.db` without `store.keys` and without the marker is not a first run: it is kept exactly as it is and refused with `store-unreadable`.
- The alternative is to refuse every partial store and leave the owner to remove the files by hand.

The S3 records state D26 as answered as recommended. If the owner picks differently, the orchestrator revises this directive before sending it.

**Owner decisions already in force:** D24-ok (2026-11-30): a new message `store-version-too-new`, text "This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed." D25-A (slots in `store.keys`), D23-A, D21-A, D13.

**The split with wave 3c (T052, T145, T146), chosen here and reversible (H-01):**
- This PR returns typed outcomes and maps each refusal to its existing message ID in `Refusal::message`, because T042's test asserts `store-lost-both-keys`. It also adds the new variant `Error::StoreTooNew` (`E-STORE-TOO-NEW`) with the D24 message, because the T044 refusal needs a message to map to.
- Left for 3c: the one-time display of the recovery key and the `store-created-recovery-key` screen (T052), the T146 lines (the fresh-normal-key line after a recovery open, the mistyped-group message, the key ID at every recovery prompt), and T145 (the refusal on standard error and the non-zero exit). `Started::Recovered { keychain_key_stored }` gives 3c what the T146 line needs.

**Orchestrator choices, reversible (H-01), for the merge ask:**
- `startup::start(dir, key_store, recovery, clock)` is the one entry point. It creates `dir` (owner-only on Unix) when missing, then takes the lock before it reads or writes anything else.
- `Recovery` is `NotGiven`, `Key(&RecoveryKey)` or `Lost`. `NotGiven` with no usable keychain key is `NeedsRecoveryKey`; `Lost` is `LostBothKeys`. No other input opens a store whose normal key is gone (FR-004).
- A key on this computer that does not open the keychain slot counts as lost, so the owner is asked for the recovery key (FR-004: "losing the normal key for any reason").
- After a recovery open, a fresh random keychain key rewraps the keychain slot (`slots::replace`) and is stored. If that fails, the store stays open and `keychain_key_stored` is `false`: the owner keeps working and is asked again next time (principle 26, warn never block).
- A slot that opens but whose database refuses the key, or whose header's `store_id` differs from `store.keys`, is `StoreOpenFailed` (`store-unreadable`), not `store-wrong-key`: the key given was right for the slot file.
- `slots::read` now returns `StoreTooNew` for a `store.keys` whose `format_version` is newer than 1, instead of `StoreOpenFailed` (3a noted this for 3b).
- `store::FORMAT_VERSION` becomes `pub`, so the check compares against the one constant the store is created with.
- The tests use the test-only `in-memory-key-store` feature (each file starts `#![cfg(feature = "in-memory-key-store")]`), because start-up writes a keychain key it made itself. CI runs them in the `unit` job (Linux); no CI file changes. They passed on Windows in the orchestrator's prototype. Running them in `build-windows` and `build-macos` would need a `ci.yml` step with `MEEP_ALLOW_TEST_FEATURES`, left for later.
- The interrupted-first-run tests simulate the stop with the marker file and a store made by hand, rather than killing a process at a failpoint: the outcome is the same files on disk, and it runs in every job.
- T041's "absent from the keychain": the recovery key's bytes are crate-private, so the test checks that the keychain is written once, with the keychain slot's key, and that the recovery key still opens the store after that entry is deleted. The files are scanned for the printed key, its digit run and its first group.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-30_0244-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text. Everything outside an EXACT block is instruction, not content.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). No local paths in any file, commit, PR title, PR body or comment. Make all PR body edits in one save.
- `crates/meep-storage/src` takes no formatting macro (`format!`, `write!` and the rest) and no direct SQL call outside `sql.rs` (SEC-05 check 5, PL-31). Run `check-sec05.sh` after the last edit.
- Test runs that compile a test-only feature need `MEEP_ALLOW_TEST_FEATURES=1` (D13).
- Don't install anything.

## Verified facts (orchestrator, prototype on `main` at `84cf994` plus 0213's code, 2026-11-30 02:44 CT)

These hold on `main` once the 3a PR has merged. If your check shows one is false, stop and report.

- F1. `crates/meep-storage/src/slots.rs` exists and defines, as 0213 wrote them: `pub const SLOTS_FILE: &str = "store.keys";`, `pub const SLOTS_FORMAT_VERSION: u64 = 1;`, `pub enum Method` with `Keychain` and `Recovery`, `pub fn create(dir, store_id, data_key, keychain_key, recovery_key, clock)`, `pub fn read(dir: &Path) -> Result<Slots, Error>`, `pub fn unwrap_with_keychain(dir, key_store) -> Result<Option<DataKey>, Error>`, `pub fn unwrap_with_recovery(dir, recovery_key) -> Result<DataKey, Error>` and `pub(crate) fn replace(dir, data_key, method, wrapping_key: &[u8; 32], key_id, clock)`. Its `read` function, with its two doc lines, is exactly the S2.8 "before" text.
- F2. `crates/meep-storage/src/keychain.rs` has `pub(crate) fn expose(&self) -> &[u8; 32]` on `KeychainKey`.
- F3. `crates/meep-storage/src/lib.rs` has `pub mod slots;` followed by `pub mod sql;` and then `pub mod store;`.
- F4. `crates/meep-storage/src/startup.rs` and the five test files S1 creates do not exist; `grep -c StoreTooNew crates/meep-core/src/errors.rs` prints `0`.
- F5. Each anchor line a step names occurs exactly once in its file (the orchestrator counted every one with `grep -cxF`).
- F6. In `specs/002-foundation/tasks.md`, the lines starting `- [ ] T039 `, `- [ ] T040 `, `- [ ] T041 `, `- [ ] T042 `, `- [ ] T044 ` and `- [ ] T051 ` exist. 3a left T044 unticked with a note under it.

---

## S0. Record

- **S0.1** Create branch `feat/002-startup` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_0244-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_0244-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T039, T040, T041, T042, T044's format-version part; the D24 variant's tests)

- **S1.1** Create `crates/meep-storage/tests/support/startup_kit.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Helpers for the start-up tests (spec 002 T039 to T042, T044, T051). They need the test-only
  //! `in-memory-key-store` feature, because start-up writes a key it made itself.

  use super::clock;
  use meep_core::errors::{Cause, Error};
  use meep_core::ids::StoreId;
  use meep_storage::keychain::{InMemoryKeyStore, KeyStore, KeychainKey};
  use meep_storage::keys::DataKey;
  use meep_storage::lock::LOCK_FILE;
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::slots;
  use meep_storage::startup::{self, OpenStore, Recovery, Refusal, Started};
  use meep_storage::store::Store;
  use std::cell::Cell;
  use std::path::{Path, PathBuf};

  /// The synthetic keys of a store made by `made_store`.
  pub const DATA_KEY: [u8; 32] = [0x5A; 32];
  pub const KEYCHAIN_KEY: [u8; 32] = [0xC3; 32];
  pub const RECOVERY_KEY: [u8; 32] = [0x17; 32];

  /// A key store in memory that counts its writes and can be told to refuse them.
  #[derive(Default)]
  pub struct Keys {
      inner: InMemoryKeyStore,
      pub refuse_set: Cell<bool>,
      pub sets: Cell<usize>,
  }

  impl Keys {
      pub fn new() -> Keys {
          Keys::default()
      }
  }

  impl KeyStore for Keys {
      fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
          self.inner.get(store_id)
      }

      fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
          if self.refuse_set.get() {
              return Err(Error::StoreOpenFailed { cause: Cause::None });
          }
          self.sets.set(self.sets.get() + 1);
          self.inner.set(store_id, key)
      }

      fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
          self.inner.delete(store_id)
      }
  }

  /// Start the store in `dir`.
  pub fn start(dir: &Path, keys: &Keys, recovery: Recovery<'_>) -> Result<Started, Refusal> {
      startup::start(dir, keys, recovery, &clock())
  }

  /// The open store from any successful start.
  pub fn open_store(started: Started) -> OpenStore {
      match started {
          Started::Created { open, .. } | Started::Opened(open) | Started::Recovered { open, .. } => {
              open
          }
      }
  }

  /// A store laid out exactly as a first run leaves it, but with the synthetic keys above, so a
  /// test can reach inside it. Returns the store id.
  pub fn made_store(dir: &Path, keys: &Keys) -> StoreId {
      let data_key = DataKey::from_bytes(DATA_KEY);
      let store = Store::create(dir, &data_key.db_key().unwrap(), &clock()).unwrap();
      let store_id = store.header().unwrap().store_id;
      drop(store);
      slots::create(
          dir,
          &store_id,
          &data_key,
          &KeychainKey::from_bytes(KEYCHAIN_KEY),
          &RecoveryKey::from_bytes(RECOVERY_KEY),
          &clock(),
      )
      .unwrap();
      keys.set(&store_id, &KeychainKey::from_bytes(KEYCHAIN_KEY))
          .unwrap();
      // A first run leaves the empty lock file behind too.
      drop(std::fs::File::create(dir.join(LOCK_FILE)).unwrap());
      store_id
  }

  /// The bytes of every file in `dir`, by name, sorted.
  pub fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
      let mut out: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(dir)
          .unwrap()
          .map(|e| e.unwrap().path())
          .filter(|p| p.is_file())
          .map(|p| {
              let bytes = std::fs::read(&p).unwrap();
              (p, bytes)
          })
          .collect();
      out.sort();
      out
  }

  /// The names of the files in `dir`, sorted.
  pub fn names(dir: &Path) -> Vec<String> {
      let mut out: Vec<String> = std::fs::read_dir(dir)
          .unwrap()
          .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
          .collect();
      out.sort();
      out
  }
  ```
- **S1.2** In `crates/meep-storage/tests/support/mod.rs`, insert the EXACT lines right after the line `pub mod scan;`.

  EXACT:
  ```
  #[cfg(feature = "in-memory-key-store")]
  pub mod startup_kit;
  ```
- **S1.3** Create `crates/meep-storage/tests/open_keys.rs` (T039) with exactly the EXACT text.

  EXACT:
  ```
  //! Opening with and without a key (spec 002 T039; FR-001, FR-003, FR-004, SC-001, R2). Start-up
  //! opens a store with the key kept on this computer or with the recovery key, and refuses it with
  //! no key and with a wrong key without revealing anything about its contents.
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_core::messages::MessageId;
  use meep_storage::keychain::{KeyStore, KeychainKey};
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::startup::{Recovery, Refusal, Started};
  use support::startup_kit::*;

  /// FR-003, FR-004, SC-001: the normal key opens with no typing; the recovery key opens too.
  #[test]
  fn the_store_opens_with_the_normal_key_and_with_the_recovery_key() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);

      let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
      assert!(matches!(started, Started::Opened(_)));
      let open = open_store(started);
      assert_eq!(open.store().header().unwrap().store_id, store_id);
      drop(open);

      keys.delete(&store_id).unwrap();
      let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
      let started = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap();
      assert!(matches!(started, Started::Recovered { .. }));
      assert_eq!(
          open_store(started).store().header().unwrap().store_id,
          store_id
      );
  }

  /// FR-003, R2: with no key the owner is asked for the recovery key, and a wrong key is refused.
  /// Neither refusal carries anything from the store, and neither changes a file.
  #[test]
  fn no_key_and_a_wrong_key_are_refused_and_reveal_nothing() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      keys.delete(&store_id).unwrap();
      let before = files(dir.path());

      let no_key = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(no_key, Refusal::NeedsRecoveryKey);
      let wrong = RecoveryKey::from_bytes([0x18; 32]);
      let wrong_key = start(dir.path(), &keys, Recovery::Key(&wrong))
          .err()
          .unwrap();
      assert_eq!(wrong_key, Refusal::WrongKey);
      assert_eq!(wrong_key.message().id, MessageId::StoreWrongKey);

      for refusal in [&no_key, &wrong_key] {
          assert!(refusal.message().args.is_empty());
          let shown = format!("{refusal:?}");
          assert!(!shown.contains(&store_id.to_string()), "{shown}");
      }
      let after = files(dir.path());
      assert_eq!(before, after, "a refused start changes no file");
  }

  /// FR-004: a key on this computer that does not open the slot counts as lost, so the owner is
  /// asked for the recovery key rather than told the store is broken.
  #[test]
  fn a_wrong_key_on_this_computer_asks_for_the_recovery_key() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      keys.set(&store_id, &KeychainKey::from_bytes([0x3C; 32]))
          .unwrap();

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::NeedsRecoveryKey);
      assert_eq!(refusal.message().id, MessageId::StoreNeedsRecoveryKey);
  }
  ```
- **S1.4** Create `crates/meep-storage/tests/file_unreadable.rs` (T040) with exactly the EXACT text.

  EXACT:
  ```
  //! The store file cannot be read without the key (spec 002 T040; FR-001, R2). The raw bytes of a
  //! store made by start-up hold none of its content, and a copy of its files in another folder does
  //! not open without a key.
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_core::errors::Error;
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::slots::SLOTS_FILE;
  use meep_storage::startup::{Recovery, Refusal};
  use meep_storage::store::{DbKey, Store};
  use support::startup_kit::*;
  use support::{STORE_FILE, WAL_FILE, contains};

  /// FR-001, R2: none of the store's content is in the database file or its log in the clear: not
  /// its ids, not its table names, not the SQLite file header and not the first history entry.
  #[test]
  fn the_raw_bytes_of_the_store_file_hold_none_of_its_content() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
      let header = open.store().header().unwrap();
      drop(open);

      let store_id = header.store_id.to_string();
      let account_id = header.account_id.to_string();
      let needles: [&[u8]; 6] = [
          store_id.as_bytes(),
          account_id.as_bytes(),
          b"store_header",
          b"change_log",
          b"SQLite format 3",
          b"store_created",
      ];
      for name in [STORE_FILE, WAL_FILE, "store.db-shm"] {
          let Ok(bytes) = std::fs::read(dir.path().join(name)) else {
              continue;
          };
          for needle in needles {
              assert!(
                  !contains(&bytes, needle),
                  "{name} holds {:?} in the clear",
                  String::from_utf8_lossy(needle)
              );
          }
      }
  }

  /// FR-001, R2: copied to another folder, the files open neither through start-up without a key
  /// nor through the database with a guessed key.
  #[test]
  fn a_copy_of_the_files_in_another_folder_does_not_open_without_a_key() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      drop(open_store(
          start(dir.path(), &keys, Recovery::NotGiven).unwrap(),
      ));
      let copy = tempfile::tempdir().unwrap();
      for name in [STORE_FILE, SLOTS_FILE] {
          std::fs::copy(dir.path().join(name), copy.path().join(name)).unwrap();
      }

      let elsewhere = Keys::new();
      let refusal = start(copy.path(), &elsewhere, Recovery::NotGiven)
          .err()
          .unwrap();
      assert_eq!(refusal, Refusal::NeedsRecoveryKey);
      let guess = RecoveryKey::from_bytes([0x18; 32]);
      let refusal = start(copy.path(), &elsewhere, Recovery::Key(&guess))
          .err()
          .unwrap();
      assert_eq!(refusal, Refusal::WrongKey);
      assert!(matches!(
          Store::open(copy.path(), &DbKey::from_bytes([0x00; 32])),
          Err(Error::StoreKeyRejected)
      ));
  }
  ```
- **S1.5** Create `crates/meep-storage/tests/first_run.rs` (T041, D26) with exactly the EXACT text.

  EXACT:
  ```
  //! First run (spec 002 T041; FR-002, FR-003, R5, R7, FOUND-02, owner decision D26). The first start
  //! creates the store and returns the recovery key once; the key is then in no file Meep keeps and
  //! not in the keychain; the next start opens with no typing. A first run that fails or stops
  //! before the owner sees the recovery key leaves nothing behind.
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_core::errors::Error;
  use meep_core::messages::MessageId;
  use meep_storage::keychain::KeyStore;
  use meep_storage::keys::DataKey;
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::slots::{self, SLOTS_FILE};
  use meep_storage::startup::{CREATING_FILE, Recovery, Refusal, Started};
  use meep_storage::store::Store;
  use support::startup_kit::*;
  use support::{STORE_FILE, clock, contains};

  /// FR-002, FR-003: the first start makes the store and returns the recovery key; the next start
  /// opens it with no typing and returns no key.
  #[test]
  fn the_first_run_creates_the_store_and_returns_the_recovery_key_once() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();

      let Started::Created { open, recovery_key } =
          start(dir.path(), &keys, Recovery::NotGiven).unwrap()
      else {
          panic!("the first start creates the store");
      };
      let header = open.store().header().unwrap();
      assert_eq!(header.format_version, 1);
      assert_eq!(recovery_key.printed().len(), 91 + 12);
      drop(recovery_key);
      drop(open);
      assert_eq!(
          names(dir.path()),
          vec![STORE_FILE, SLOTS_FILE, "store.lock"],
          "the marker is gone"
      );

      let Started::Opened(open) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
          panic!("the next start opens with no typing");
      };
      assert_eq!(open.store().header().unwrap().store_id, header.store_id);
  }

  /// FR-002, R7: after the key is shown it is in no file Meep keeps, in its printed form or as one
  /// run of digits, and the keychain was written once, with the keychain slot's own key.
  #[test]
  fn the_recovery_key_is_in_no_file_and_not_in_the_keychain() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let Started::Created { open, recovery_key } =
          start(dir.path(), &keys, Recovery::NotGiven).unwrap()
      else {
          panic!("the first start creates the store");
      };
      let store_id = open.store().header().unwrap().store_id;
      let printed = recovery_key.printed().to_string();
      let digits: String = printed.chars().filter(char::is_ascii_digit).collect();
      let first_group = printed.split(' ').next().unwrap().to_string();
      drop(open);

      for (path, bytes) in files(dir.path()) {
          for needle in [&printed, &digits, &first_group] {
              assert!(
                  !contains(&bytes, needle.as_bytes()),
                  "{} holds the recovery key",
                  path.display()
              );
          }
      }
      assert_eq!(keys.sets.get(), 1, "one keychain write");
      // The keychain holds the keychain slot's key: deleting it leaves only the recovery key, which
      // opens the store; nothing else in the keychain is needed or used.
      assert!(keys.get(&store_id).unwrap().is_some());
      keys.delete(&store_id).unwrap();
      let started = start(dir.path(), &keys, Recovery::Key(&recovery_key)).unwrap();
      assert!(matches!(started, Started::Recovered { .. }));
  }

  /// D26: a first run whose keychain write fails removes everything it made, and the next start
  /// makes the store from the beginning.
  #[test]
  fn a_failed_first_run_leaves_nothing_behind() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      keys.refuse_set.set(true);

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert!(matches!(refusal, Refusal::Failed(_)), "{refusal:?}");
      assert_eq!(names(dir.path()), vec!["store.lock"]);

      keys.refuse_set.set(false);
      let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
      assert!(matches!(started, Started::Created { .. }));
  }

  /// D26: a first run that stopped before the owner saw the recovery key (its marker is still
  /// there) is removed, keychain entry included, and the store is made again with a new id.
  #[test]
  fn an_interrupted_first_run_is_removed_and_made_again() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let old_id = made_store(dir.path(), &keys);
      std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();

      let Started::Created { open, .. } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
      else {
          panic!("the unfinished store is made again");
      };
      let new_id = open.store().header().unwrap().store_id;
      assert_ne!(new_id, old_id);
      assert!(
          keys.get(&old_id).unwrap().is_none(),
          "the old entry is gone"
      );
      assert!(keys.get(&new_id).unwrap().is_some());
      assert!(!dir.path().join(CREATING_FILE).exists());
  }

  /// D26: a store file without its slot file and without the marker is not a first run. It cannot
  /// be opened, and it is kept exactly as it is.
  #[test]
  fn a_store_without_its_slot_file_is_refused_and_kept() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let data_key = DataKey::from_bytes(DATA_KEY);
      drop(Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap());
      let before = std::fs::read(dir.path().join(STORE_FILE)).unwrap();

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert!(matches!(
          refusal,
          Refusal::Failed(Error::StoreOpenFailed { .. })
      ));
      assert_eq!(refusal.message().id, MessageId::StoreUnreadable);
      assert_eq!(std::fs::read(dir.path().join(STORE_FILE)).unwrap(), before);
      assert!(!dir.path().join(SLOTS_FILE).exists());
  }

  /// FR-024, FR-035: while one start holds the store, a second is refused with
  /// `store-already-open`, and nothing is created or opened.
  #[test]
  fn a_second_start_while_the_first_holds_the_store_is_refused() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let first = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::AlreadyOpen);
      assert_eq!(refusal.message().id, MessageId::StoreAlreadyOpen);
      drop(first);
  }

  /// FOUND-02: the store's slots are the two of v1.0, and the recovery slot is the one the printed
  /// key opens; a key of the same form that is not this store's does not.
  #[test]
  fn the_returned_key_opens_this_store_and_no_other_key_does() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let Started::Created { open, recovery_key } =
          start(dir.path(), &keys, Recovery::NotGiven).unwrap()
      else {
          panic!("the first start creates the store");
      };
      drop(open);
      let read_back = RecoveryKey::parse(&recovery_key.printed()).unwrap();
      assert!(slots::unwrap_with_recovery(dir.path(), &read_back).is_ok());
      assert!(matches!(
          slots::unwrap_with_recovery(dir.path(), &RecoveryKey::from_bytes([0x18; 32])),
          Err(Error::StoreKeyRejected)
      ));
      assert_eq!(slots::read(dir.path()).unwrap().slots.len(), 2);
  }
  ```
- **S1.6** Create `crates/meep-storage/tests/lost_keys.rs` (T042) with exactly the EXACT text.

  EXACT:
  ```
  //! Lost keys (spec 002 T042; FR-004, R7). With the normal key missing the recovery key opens the
  //! store and a fresh normal key is put back; with both missing the store stays closed with
  //! `store-lost-both-keys`, and no input of any kind opens it.
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_core::messages::MessageId;
  use meep_storage::keychain::{KeyStore, KeychainKey};
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::startup::{Recovery, Refusal, Started};
  use support::startup_kit::*;

  /// FR-004: the recovery key opens the store when the normal key is missing, a fresh normal key is
  /// stored, the next start needs no typing, and the old normal key no longer opens it.
  #[test]
  fn with_the_normal_key_missing_the_recovery_key_opens_and_a_fresh_key_is_stored() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      keys.delete(&store_id).unwrap();

      let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
      let Started::Recovered {
          open,
          keychain_key_stored,
      } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
      else {
          panic!("the recovery key opens the store");
      };
      assert!(keychain_key_stored);
      drop(open);
      let fresh = keys.get(&store_id).unwrap().unwrap();
      assert!(!fresh.ct_eq(&KeychainKey::from_bytes(KEYCHAIN_KEY)));

      let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
      assert!(matches!(started, Started::Opened(_)));
      drop(started);

      keys.set(&store_id, &KeychainKey::from_bytes(KEYCHAIN_KEY))
          .unwrap();
      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::NeedsRecoveryKey, "the old key is retired");
  }

  /// FR-004, R7: with both keys missing the store stays closed, the owner is told plainly, and no
  /// file changes.
  #[test]
  fn with_both_keys_missing_the_store_stays_closed_with_store_lost_both_keys() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      keys.delete(&store_id).unwrap();
      let before = files(dir.path());

      let refusal = start(dir.path(), &keys, Recovery::Lost).err().unwrap();
      assert_eq!(refusal, Refusal::LostBothKeys);
      let message = refusal.message();
      assert_eq!(message.id, MessageId::StoreLostBothKeys);
      assert!(message.args.is_empty());
      assert_eq!(files(dir.path()), before);
  }

  /// FR-004: no bypass. With the normal key missing, every input but the store's own recovery key
  /// leaves the store closed: no key, "lost", a wrong key, and the recovery key of another store.
  #[test]
  fn no_input_but_the_recovery_key_opens_a_store_whose_normal_key_is_lost() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      keys.delete(&store_id).unwrap();

      let other_dir = tempfile::tempdir().unwrap();
      let Started::Created {
          recovery_key: other_key,
          ..
      } = start(other_dir.path(), &Keys::new(), Recovery::NotGiven).unwrap()
      else {
          panic!("the other store is created");
      };
      let wrong = RecoveryKey::from_bytes([0x18; 32]);
      let attempts = [
          (Recovery::NotGiven, Refusal::NeedsRecoveryKey),
          (Recovery::Lost, Refusal::LostBothKeys),
          (Recovery::Key(&wrong), Refusal::WrongKey),
          (Recovery::Key(&other_key), Refusal::WrongKey),
      ];
      for (input, expected) in attempts {
          assert_eq!(start(dir.path(), &keys, input).err().unwrap(), expected);
      }
      assert!(keys.get(&store_id).unwrap().is_none(), "nothing was stored");
  }
  ```
- **S1.7** Create `crates/meep-storage/tests/store_header.rs` (T044's format-version part) with exactly the EXACT text.

  EXACT:
  ```
  //! A store made by a newer Meep is refused (spec 002 T044's format-version part, T051; FR-007, R7,
  //! R9, owner decision D24): a store whose data-model.md store_header.format_version is newer than
  //! this Meep opens, and a `store.keys` with a newer layout, are both refused with
  //! `store-version-too-new`, and a slot file that belongs to another store is refused. The
  //! store_header fields themselves are covered by `tests/store_core.rs` (T023), and the key_slots
  //! formats by `tests/key_slots.rs` (T148).
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use data_encoding::HEXLOWER;
  use hkdf::Hkdf;
  use meep_core::errors::Error;
  use meep_core::messages::MessageId;
  use meep_storage::slots::SLOTS_FILE;
  use meep_storage::startup::{Recovery, Refusal};
  use meep_storage::store::FORMAT_VERSION;
  use sha2::Sha256;
  use support::STORE_FILE;
  use support::startup_kit::*;

  /// Set the header's format version of a store made by `made_store`, reaching the database with the
  /// key derived from the synthetic data key (HKDF-SHA-256, no salt, `meep/db-key/v1`).
  fn set_format_version(dir: &std::path::Path, version: u32) {
      let mut db_key = [0u8; 32];
      Hkdf::<Sha256>::new(None, &DATA_KEY)
          .expand(b"meep/db-key/v1", &mut db_key)
          .unwrap();
      let conn = rusqlite::Connection::open(dir.join(STORE_FILE)).unwrap();
      conn.execute_batch(&format!(
          "PRAGMA key = \"x'{}'\";",
          HEXLOWER.encode(&db_key)
      ))
      .unwrap();
      conn.execute(
          "UPDATE store_header SET format_version = ?1 WHERE id = 1",
          [version],
      )
      .unwrap();
  }

  /// T044, D24: a header format version newer than this Meep opens is refused with its own message.
  #[test]
  fn a_store_with_a_newer_format_version_is_refused() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      set_format_version(dir.path(), FORMAT_VERSION + 1);
      let slots_before = std::fs::read(dir.path().join(SLOTS_FILE)).unwrap();

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::Failed(Error::StoreTooNew));
      assert_eq!(refusal.message().id, MessageId::StoreVersionTooNew);
      assert_eq!(
          std::fs::read(dir.path().join(SLOTS_FILE)).unwrap(),
          slots_before
      );
  }

  /// The current version still opens, so the check compares and does not refuse every store.
  #[test]
  fn a_store_at_the_current_format_version_opens() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      set_format_version(dir.path(), FORMAT_VERSION);
      assert!(start(dir.path(), &keys, Recovery::NotGiven).is_ok());
  }

  /// D24: a slot file with a newer layout is refused with the same message, and kept as it is.
  #[test]
  fn a_slot_file_with_a_newer_layout_is_refused() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      let path = dir.path().join(SLOTS_FILE);
      let mut doc: serde_json::Value =
          serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
      doc["format_version"] = serde_json::json!(2);
      let newer = serde_json::to_vec(&doc).unwrap();
      std::fs::write(&path, &newer).unwrap();

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::Failed(Error::StoreTooNew));
      assert_eq!(refusal.message().id, MessageId::StoreVersionTooNew);
      assert_eq!(std::fs::read(&path).unwrap(), newer);
  }

  /// A slot file from another store does not open this store's database, and the owner is told the
  /// data file cannot be read rather than that the key is wrong.
  #[test]
  fn a_slot_file_from_another_store_is_refused() {
      let dir = tempfile::tempdir().unwrap();
      let other = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      let open = open_store(start(other.path(), &keys, Recovery::NotGiven).unwrap());
      drop(open);
      std::fs::copy(other.path().join(SLOTS_FILE), dir.path().join(SLOTS_FILE)).unwrap();

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert!(matches!(
          refusal,
          Refusal::Failed(Error::StoreOpenFailed { .. })
      ));
      assert_eq!(refusal.message().id, MessageId::StoreUnreadable);
  }
  ```
- **S1.8** In `crates/meep-core/tests/errors.rs`, make four insertions:
  - right after the line `        Error::TestBuildRefused => 15,`:

    EXACT:
    ```
            Error::StoreTooNew => 16,
    ```
  - right after the line `        Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",`:

    EXACT:
    ```
            Error::StoreTooNew => "E-STORE-TOO-NEW",
    ```
  - right after the line `        Error::TestBuildRefused,` (in `every_error`):

    EXACT:
    ```
            Error::StoreTooNew,
    ```
  - right after the line `    assert_eq!(failed.cause(), Cause::Sqlite(14));`:

    EXACT:
    ```
        // T051, owner decision D24: a store made by a newer Meep has its own message.
        assert_eq!(
            id_of(&Error::StoreTooNew),
            Some(MessageId::StoreVersionTooNew)
        );
        assert_eq!(Error::StoreTooNew.cause(), Cause::None);
    ```
- **S1.9** In `crates/meep-core/tests/messages.rs`, replace the line `    assert_eq!(MessageId::ALL.len(), 30);` with the EXACT line.

  EXACT:
  ```
      assert_eq!(MessageId::ALL.len(), 31);
  ```
- **S1.10** Commit S1 alone, citing 002:T039, T040, T041, T042, T044, FR-001 to FR-004 and D24. The tests must fail to compile on this commit: run `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --test open_keys` (expect `E0432` for `meep_storage::startup`) and `cargo test -p meep-core --test errors` (expect `E0599` for `StoreTooNew`). Report the first error line of each.

## S2. Start-up (T051) and the D24 variant

- **S2.1** In `crates/meep-core/src/errors.rs`, insert the EXACT lines right after the line `    TestBuildRefused,` (the last variant of `pub enum Error`).

  EXACT:
  ```
      /// The store or its key-slot file was made by a newer version of Meep, so it is not opened and
      /// nothing in it is changed (T051, owner decision D24).
      StoreTooNew,
  ```
- **S2.2** In the same file, in `message`, insert the EXACT line right after the `            }` that closes the arm whose body is `                (MessageId::StoreUnreadable, Vec::new())`.

  EXACT:
  ```
              Error::StoreTooNew => (MessageId::StoreVersionTooNew, Vec::new()),
  ```
- **S2.3** In the same file, insert the EXACT line right after the line `            Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",`.

  EXACT:
  ```
              Error::StoreTooNew => "E-STORE-TOO-NEW",
  ```
- **S2.4** In the same file, replace the line `            | Error::TestBuildRefused => None,` with the EXACT lines.

  EXACT:
  ```
              | Error::TestBuildRefused
              | Error::StoreTooNew => None,
  ```
- **S2.5** In the same file, replace the line `            | Error::TestBuildRefused => Cause::None,` with the EXACT lines.

  EXACT:
  ```
              | Error::TestBuildRefused
              | Error::StoreTooNew => Cause::None,
  ```
- **S2.6** In `crates/meep-core/src/messages.rs`, insert the EXACT line right after the line `    StoreUnreadable => "store-unreadable",`. In `crates/meep-web/locales/en/foundation.ftl`, insert the second EXACT line right after the line that starts `store-unreadable = `.

  EXACT:
  ```
      StoreVersionTooNew => "store-version-too-new",
  ```

  EXACT:
  ```
  store-version-too-new = This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed.
  ```
- **S2.7** In `crates/meep-storage/src/store.rs`, replace the two lines `/// D9: the layout version a new store starts at.` and `const FORMAT_VERSION: u32 = 1;` with the EXACT lines.

  EXACT:
  ```
  /// D9: the layout version a new store starts at, and the newest one this Meep opens (T051).
  pub const FORMAT_VERSION: u32 = 1;
  ```
- **S2.8** In `crates/meep-storage/src/slots.rs`, replace the `read` function and its two doc lines, which are exactly

  ```
  /// Read `store.keys`. A missing file is `StoreMissing`; a file that is not a slot file, or has a
  /// newer layout than this Meep reads, is `StoreOpenFailed`.
  pub fn read(dir: &Path) -> Result<Slots, Error> {
      let bytes = match std::fs::read(dir.join(SLOTS_FILE)) {
          Ok(bytes) => bytes,
          Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Error::StoreMissing),
          Err(e) => return Err(io_failed(&e)),
      };
      decode(&bytes).ok_or_else(unreadable)
  }
  ```

  with the EXACT text. Change nothing else in the file.

  EXACT:
  ```
  /// Read `store.keys`. A missing file is `StoreMissing`; a file with a newer layout than this Meep
  /// reads is `StoreTooNew` (T051, D24); any other file that is not a slot file is
  /// `StoreOpenFailed`.
  pub fn read(dir: &Path) -> Result<Slots, Error> {
      let bytes = match std::fs::read(dir.join(SLOTS_FILE)) {
          Ok(bytes) => bytes,
          Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Error::StoreMissing),
          Err(e) => return Err(io_failed(&e)),
      };
      if newer_layout(&bytes) {
          return Err(Error::StoreTooNew);
      }
      decode(&bytes).ok_or_else(unreadable)
  }

  /// Whether the file is a JSON document whose `format_version` is newer than this Meep reads.
  fn newer_layout(bytes: &[u8]) -> bool {
      serde_json::from_slice::<Value>(bytes)
          .ok()
          .and_then(|doc| doc.get("format_version")?.as_u64())
          .is_some_and(|version| version > SLOTS_FORMAT_VERSION)
  }
  ```
- **S2.9** Create `crates/meep-storage/src/startup.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Start-up (spec 002 T051; FR-001, FR-002, FR-003, FR-004, R5, PLAN-14, PLAN-15, FOUND-12, D25).
  //! One call takes the one-running-copy lock, then creates the store on first run or opens it on
  //! every later run. A first run makes a random data key, a random keychain wrapping key and a
  //! recovery key; the store is encrypted with the database key derived from the data key, the
  //! data key is wrapped once per unlock method in `store.keys`, the keychain wrapping key goes to
  //! the `KeyStore`, and the recovery key is returned once, to be shown and dropped (FR-002). A
  //! later run opens silently through the keychain slot (FR-003). When the keychain has no key, or
  //! its key does not open the slot, the recovery key opens the store and a fresh keychain key is
  //! put back (FR-004). With neither key the store stays closed; there is no other way in (FR-004).
  //! A store or slot file made by a newer Meep is refused and left unchanged (D24).
  //!
  //! A first run writes `store.creating` before it makes anything and removes it, durably, before it
  //! returns the recovery key. A start that finds the file knows a first run stopped before the
  //! owner saw the recovery key, so it removes what that run made, keychain entry included, and
  //! starts again (owner decision D26). Nothing here logs, prints or formats text; owner messages
  //! are message IDs (PLAN-26).

  use crate::keychain::{KeyStore, KeychainKey};
  use crate::keys::DataKey;
  use crate::lock::{self, LockOutcome, StoreLock};
  use crate::recovery::RecoveryKey;
  use crate::slots::{self, Method};
  use crate::store::{self, Store};
  use meep_core::clock::Clock;
  use meep_core::errors::{Cause, Error};
  use meep_core::ids::StoreId;
  use meep_core::messages::{MessageId, OwnerMessage};
  use std::path::Path;

  /// Present only while a first run is being made (owner decision D26).
  pub const CREATING_FILE: &str = "store.creating";

  /// The store's database file (data-model.md file names).
  const STORE_FILE: &str = "store.db";

  /// What a first run makes, removed again when that run did not finish.
  const MADE_BY_A_FIRST_RUN: [&str; 4] = [
      STORE_FILE,
      "store.db-wal",
      "store.db-shm",
      slots::SLOTS_FILE,
  ];

  /// The recovery key, as far as the owner has given it.
  #[derive(Debug, Clone, Copy)]
  pub enum Recovery<'a> {
      /// The owner has not been asked yet.
      NotGiven,
      /// The key the owner typed, already read and checked by `RecoveryKey::parse`.
      Key(&'a RecoveryKey),
      /// The owner says they do not have the recovery key (FR-004).
      Lost,
  }

  /// An open store and the lock that keeps it this program's for as long as it is held (FR-024).
  pub struct OpenStore {
      store: Store,
      _lock: StoreLock,
  }

  impl OpenStore {
      pub fn store(&self) -> &Store {
          &self.store
      }
  }

  /// How the store was opened.
  pub enum Started {
      /// First run: a new store. The recovery key is returned this one time, to be shown to the
      /// owner and dropped; Meep keeps it nowhere (FR-002).
      Created {
          open: OpenStore,
          recovery_key: RecoveryKey,
      },
      /// Opened with the key kept on this computer, with no typing (FR-003).
      Opened(OpenStore),
      /// Opened with the recovery key. `keychain_key_stored` says whether a fresh key was put back
      /// on this computer, so the next start needs no typing (FR-004).
      Recovered {
          open: OpenStore,
          keychain_key_stored: bool,
      },
  }

  /// Why the store was not opened. No refusal carries anything from the store (FR-003).
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum Refusal {
      /// Another running Meep holds the store, or Meep cannot tell (FR-024, FR-035).
      AlreadyOpen,
      /// The key on this computer is missing or does not fit; ask for the recovery key (FR-004).
      NeedsRecoveryKey,
      /// Neither key is available; the store stays closed and there is no way around it (FR-004).
      LostBothKeys,
      /// The recovery key given does not open this store.
      WrongKey,
      /// Any other failure, including a store made by a newer Meep (`StoreTooNew`, D24).
      Failed(Error),
  }

  impl Refusal {
      /// The owner message for this refusal (PLAN-26).
      pub fn message(&self) -> OwnerMessage {
          let id = match self {
              Refusal::AlreadyOpen => MessageId::StoreAlreadyOpen,
              Refusal::NeedsRecoveryKey => MessageId::StoreNeedsRecoveryKey,
              Refusal::LostBothKeys => MessageId::StoreLostBothKeys,
              Refusal::WrongKey => MessageId::StoreWrongKey,
              Refusal::Failed(e) => {
                  return e.message().unwrap_or(OwnerMessage {
                      id: MessageId::InternalError,
                      args: vec![("code", e.diagnostic_code().to_string())],
                  });
              }
          };
          OwnerMessage {
              id,
              args: Vec::new(),
          }
      }
  }

  /// Take the store in `dir`: create it on first run, open it on every later run.
  pub fn start(
      dir: &Path,
      key_store: &dyn KeyStore,
      recovery: Recovery<'_>,
      clock: &dyn Clock,
  ) -> Result<Started, Refusal> {
      make_dir(dir).map_err(Refusal::Failed)?;
      let lock = match lock::acquire(dir) {
          LockOutcome::Acquired(lock) => lock,
          LockOutcome::Held | LockOutcome::CannotTell(_) => return Err(Refusal::AlreadyOpen),
      };
      if exists(&dir.join(CREATING_FILE)).map_err(Refusal::Failed)? {
          clean_up_first_run(dir, key_store).map_err(Refusal::Failed)?;
      }
      let has_store = exists(&dir.join(STORE_FILE)).map_err(Refusal::Failed)?;
      let has_slots = exists(&dir.join(slots::SLOTS_FILE)).map_err(Refusal::Failed)?;
      match (has_store, has_slots) {
          (false, false) => create(dir, key_store, clock, lock),
          (true, true) => open(dir, key_store, recovery, clock, lock),
          // A store without its slots cannot be opened by anyone, and is kept as it is (D26).
          (true, false) => Err(Refusal::Failed(Error::StoreOpenFailed {
              cause: Cause::None,
          })),
          (false, true) => Err(Refusal::Failed(Error::StoreMissing)),
      }
  }

  /// First run. Every key is random; nothing is shown or kept but the recovery key returned.
  fn create(
      dir: &Path,
      key_store: &dyn KeyStore,
      clock: &dyn Clock,
      lock: StoreLock,
  ) -> Result<Started, Refusal> {
      let marker = dir.join(CREATING_FILE);
      write_marker(&marker).map_err(Refusal::Failed)?;
      let data_key = DataKey::from_bytes(rand::random());
      let keychain_key = KeychainKey::from_bytes(rand::random());
      let recovery_key = RecoveryKey::generate();
      let mut entry = None;
      let made = make(
          dir,
          key_store,
          &data_key,
          &keychain_key,
          &recovery_key,
          clock,
          &mut entry,
      )
      .and_then(|store| {
          // The marker goes, durably, before the recovery key is returned; until then a later start
          // treats this run as unfinished (D26).
          remove_durably(dir, &marker).map(|()| store)
      });
      match made {
          Ok(store) => Ok(Started::Created {
              open: OpenStore { store, _lock: lock },
              recovery_key,
          }),
          Err(e) => {
              undo(dir, key_store, entry.as_ref());
              Err(Refusal::Failed(e))
          }
      }
  }

  /// The steps of a first run, in order. `entry` is set before the keychain is written, so a
  /// failure undoes a partial write too.
  fn make(
      dir: &Path,
      key_store: &dyn KeyStore,
      data_key: &DataKey,
      keychain_key: &KeychainKey,
      recovery_key: &RecoveryKey,
      clock: &dyn Clock,
      entry: &mut Option<StoreId>,
  ) -> Result<Store, Error> {
      let store = Store::create(dir, &data_key.db_key()?, clock)?;
      let store_id = store.header()?.store_id;
      slots::create(dir, &store_id, data_key, keychain_key, recovery_key, clock)?;
      *entry = Some(store_id);
      key_store.set(&store_id, keychain_key)?;
      Ok(store)
  }

  /// Remove what a failed first run made. The marker stays when anything could not be removed, so
  /// the next start tries again.
  fn undo(dir: &Path, key_store: &dyn KeyStore, entry: Option<&StoreId>) {
      let mut removed = true;
      if let Some(store_id) = entry {
          removed &= key_store.delete(store_id).is_ok();
      }
      for name in MADE_BY_A_FIRST_RUN {
          removed &= remove_if_present(&dir.join(name)).is_ok();
      }
      if removed {
          let _ = remove_if_present(&dir.join(CREATING_FILE));
      }
  }

  /// A first run stopped before the owner saw the recovery key: remove what it made (D26).
  fn clean_up_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
      // The keychain entry is named by the store id, which only the slot file holds in the clear.
      if let Ok(found) = slots::read(dir) {
          key_store.delete(&found.store_id)?;
      }
      for name in MADE_BY_A_FIRST_RUN {
          remove_if_present(&dir.join(name))?;
      }
      remove_durably(dir, &dir.join(CREATING_FILE))
  }

  /// Every later run.
  fn open(
      dir: &Path,
      key_store: &dyn KeyStore,
      recovery: Recovery<'_>,
      clock: &dyn Clock,
      lock: StoreLock,
  ) -> Result<Started, Refusal> {
      let store_id = slots::read(dir).map_err(Refusal::Failed)?.store_id;
      let from_keychain = match slots::unwrap_with_keychain(dir, key_store) {
          Ok(found) => found,
          // A key on this computer that does not open the slot counts as lost (FR-004).
          Err(Error::StoreKeyRejected) => None,
          Err(e) => return Err(Refusal::Failed(e)),
      };
      if let Some(data_key) = from_keychain {
          let store = open_checked(dir, &data_key, &store_id)?;
          return Ok(Started::Opened(OpenStore { store, _lock: lock }));
      }
      let recovery_key = match recovery {
          Recovery::NotGiven => return Err(Refusal::NeedsRecoveryKey),
          Recovery::Lost => return Err(Refusal::LostBothKeys),
          Recovery::Key(key) => key,
      };
      let data_key = match slots::unwrap_with_recovery(dir, recovery_key) {
          Ok(key) => key,
          Err(Error::StoreKeyRejected) => return Err(Refusal::WrongKey),
          Err(e) => return Err(Refusal::Failed(e)),
      };
      let store = open_checked(dir, &data_key, &store_id)?;
      // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
      // already open; if this fails the owner keeps working and is asked again next time.
      let fresh = KeychainKey::from_bytes(rand::random());
      let keychain_key_stored = slots::replace(
          dir,
          &data_key,
          Method::Keychain,
          fresh.expose(),
          None,
          clock,
      )
      .and_then(|()| key_store.set(&store_id, &fresh))
      .is_ok();
      Ok(Started::Recovered {
          open: OpenStore { store, _lock: lock },
          keychain_key_stored,
      })
  }

  /// Open the database with the key the slot gave, then check it is the store the slot file belongs
  /// to and that this Meep can read its format.
  fn open_checked(dir: &Path, data_key: &DataKey, store_id: &StoreId) -> Result<Store, Refusal> {
      let db_key = data_key.db_key().map_err(Refusal::Failed)?;
      let store = Store::open(dir, &db_key).map_err(|e| match e {
          // The slot opened, so the key is right for the slot file: this database is not its store.
          Error::StoreKeyRejected => Refusal::Failed(Error::StoreOpenFailed { cause: Cause::None }),
          other => Refusal::Failed(other),
      })?;
      let header = store.header().map_err(Refusal::Failed)?;
      if header.format_version > store::FORMAT_VERSION {
          return Err(Refusal::Failed(Error::StoreTooNew));
      }
      if header.store_id != *store_id {
          return Err(Refusal::Failed(Error::StoreOpenFailed {
              cause: Cause::None,
          }));
      }
      Ok(store)
  }

  fn make_dir(dir: &Path) -> Result<(), Error> {
      let mut builder = std::fs::DirBuilder::new();
      builder.recursive(true);
      #[cfg(unix)]
      {
          use std::os::unix::fs::DirBuilderExt;
          builder.mode(0o700);
      }
      builder.create(dir).map_err(|e| io_failed(&e))
  }

  fn write_marker(path: &Path) -> Result<(), Error> {
      let file = std::fs::OpenOptions::new()
          .write(true)
          .create_new(true)
          .open(path)
          .map_err(|e| io_failed(&e))?;
      file.sync_all().map_err(|e| io_failed(&e))
  }

  /// Remove `path` and, where the platform allows it, make the removal durable before returning.
  fn remove_durably(dir: &Path, path: &Path) -> Result<(), Error> {
      remove_if_present(path)?;
      #[cfg(unix)]
      {
          std::fs::File::open(dir)
              .and_then(|d| d.sync_all())
              .map_err(|e| io_failed(&e))?;
      }
      #[cfg(not(unix))]
      let _ = dir;
      Ok(())
  }

  fn remove_if_present(path: &Path) -> Result<(), Error> {
      match std::fs::remove_file(path) {
          Ok(()) => Ok(()),
          Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
          Err(e) => Err(io_failed(&e)),
      }
  }

  fn exists(path: &Path) -> Result<bool, Error> {
      path.try_exists().map_err(|e| io_failed(&e))
  }

  fn io_failed(e: &std::io::Error) -> Error {
      Error::StoreOpenFailed {
          cause: Cause::Io(e.kind()),
      }
  }
  ```
- **S2.10** In `crates/meep-storage/src/lib.rs`, insert the EXACT line right after the line `pub mod sql;` (F3).

  EXACT:
  ```
  pub mod startup;
  ```
- **S2.11** Commit S2 as one commit citing 002:T051, FR-001 to FR-004, R5, PLAN-14, PLAN-15, FOUND-12, D24, D25 and D26. `Cargo.lock` must not change.

## S3. Records

- **S3.1** In `specs/002-foundation/contracts/owner-messages.md`, insert the first EXACT row right after the row that starts ``| `store-unreadable` |``. In `specs/002-foundation/contracts/diagnostic-codes.md`, insert the second EXACT row right after the row that starts ``| `E-BUILD-TEST-FEATURES` |``.

  EXACT:
  ```
  | `store-version-too-new` | The store or its key-slot file was made by a newer version of Meep (T051, D24) | "This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed." |
  ```

  EXACT:
  ```
  | `E-STORE-TOO-NEW` | `StoreTooNew` | The store's `format_version`, or its `store.keys` layout, is newer than this Meep opens, so it is not opened and nothing in it is changed (T051, D24) | `store-version-too-new` |
  ```
- **S3.2** In `specs/002-foundation/data-model.md`, insert the EXACT row right after the row that starts ``| `store.lock` |`` in the "Store layout on disk" table.

  EXACT:
  ```
  | `store.creating` | Present only while a first run is being made. A start that finds it removes what that unfinished run made, keychain entry included, and makes the store again (owner decision D26, FOUND-02) |
  ```
- **S3.3** At the end of `docs/decisions/FOUND-02.md`, add one blank line and then the EXACT line.

  EXACT:
  ```
  - **Update 2026-11-30 (owner, D26; T051):** a first run writes `store.creating` before it makes anything and removes it, durably, before the recovery key is returned. A start that finds the file removes what that unfinished run made, keychain entry included, and makes the store again: the owner never saw that run's recovery key, and nothing in it is data. A store file without its `store.keys` and without the marker is not a first run; it is kept as it is and refused with `store-unreadable`.
  ```
- **S3.4** In `specs/002-foundation/tasks.md`, change `- [ ] ` to `- [x] ` at the start of the T039, T040, T041, T042, T044 and T051 lines. Then insert the EXACT line right after the T051 line.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** `startup::start` takes the lock, then creates the store on first run or opens it, and returns `Started` (created, with the recovery key once; opened; recovered) or a `Refusal`. `Refusal::message` maps each refusal to its message ID, so T042's `store-lost-both-keys` test runs here. A store or `store.keys` made by a newer Meep is `Error::StoreTooNew` (`E-STORE-TOO-NEW`, `store-version-too-new`, owner D24). A key on this computer that does not open the slot counts as lost (FR-004). An unfinished first run is handled as owner decision D26 records (FOUND-02). Left for T052: the one-time display of the recovery key and the T146 lines; for T145: the refusal on standard error and the non-zero exit.
  ```
- **S3.5** Commit S3 as one commit citing 002:T039 to T042, T044, T051, D24 and D26.

## S4. Accept when

- **S4.1** Run from the repo root on the committed tree:
  ```
  export MEEP_ALLOW_TEST_FEATURES=1
  test "$(git diff --name-only origin/main...HEAD | LC_ALL=C sort | tr '\n' ' ')" = "crates/meep-core/src/errors.rs crates/meep-core/src/messages.rs crates/meep-core/tests/errors.rs crates/meep-core/tests/messages.rs crates/meep-storage/src/lib.rs crates/meep-storage/src/slots.rs crates/meep-storage/src/startup.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/file_unreadable.rs crates/meep-storage/tests/first_run.rs crates/meep-storage/tests/lost_keys.rs crates/meep-storage/tests/open_keys.rs crates/meep-storage/tests/store_header.rs crates/meep-storage/tests/support/mod.rs crates/meep-storage/tests/support/startup_kit.rs crates/meep-web/locales/en/foundation.ftl docs/decisions/FOUND-02.md docs/directives/Meep-Directive-ORC_2026-11-30_0244-CT.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/contracts/owner-messages.md specs/002-foundation/data-model.md specs/002-foundation/tasks.md " \
  && test -z "$(git diff --name-only origin/main...HEAD -- Cargo.lock)" \
  && ! grep -nE 'format!|write!|writeln!|push_str' crates/meep-storage/src/startup.rs \
  && cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && for f in "" "--features plaintext-test-store" "--features in-memory-key-store" "--features failpoints"; do cargo clippy -p meep-storage --all-targets $f -- -D warnings || exit 1; done \
  && cargo test -p meep-storage --features in-memory-key-store --test open_keys --test file_unreadable --test first_run --test lost_keys --test store_header \
  && cargo test -p meep-core --test errors --test messages \
  && cargo test --workspace \
  && for f in plaintext-test-store in-memory-key-store failpoints; do cargo test -p meep-storage --features $f || exit 1; done \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
  Report the five start-up results (`file_unreadable` 2, `first_run` 7, `lost_keys` 3, `open_keys` 3, `store_header` 4 passed) and every script's last line.
- **S4.2 Two-sided:** on `origin/main`, `test -f crates/meep-storage/src/startup.rs` fails and `grep -c '^store-version-too-new = ' crates/meep-web/locales/en/foundation.ftl` prints `0` (the anchor keeps `restore-version-too-new` out of the count). Report both, and the S1.10 error lines.
- **S4.3** In CI, report the `unit` job's lines for the five start-up test targets from its `--features in-memory-key-store` step.
- **Hint H1:** `jq` is missing on the owner's machine, so `check-forbid-unsafe.sh` and `check-release-features.sh` pass locally without checking anything; report that and rely on the CI jobs. `check-release-features.sh` needs Strawberry Perl first on `PATH`; if the vendored OpenSSL build fails under Git Bash's perl, rely on the CI `release-features` job and say so. Use a short `CARGO_TARGET_DIR` if a path-length error appears.
- **Stop if:** any start-up test fails, `Cargo.lock` changes, `check-sec05.sh` fails, or the F1 API differs from what S2.9's code calls.

## S5. Finish

- **S5.1** Push. Open a draft PR titled `Foundation: start-up creates and opens the store through the key slots (002:T039 to T042, T044, T051; FR-001 to FR-004, D24, D26)`. The body lists this directive's IDs with their output, the S1.10 failing lines, the S4.2 results, the owner's D26 answer as the dispatch prompt gives it, and any deviations.
- **S5.2** Wait for `all-green`, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- T052's one-time display of the recovery key and the `store-created-recovery-key` screen; the T146 lines; T145's standard-error refusal and exit code (wave 3c).
- Running the start-up tests in `build-windows` and `build-macos` (a `ci.yml` change).
- Crash tests that kill a process at failpoints during a first run.
- Any way to replace the recovery key or add an unlock method (FOUND-02 item 3).
