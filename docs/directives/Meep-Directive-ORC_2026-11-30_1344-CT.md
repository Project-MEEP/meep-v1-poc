# Meep-Directive-ORC_2026-11-30_1344-CT

| Field | Value |
|---|---|
| Targets | PR #75, branch `feat/002-startup`. Addendum to `Meep-Directive-ORC_2026-11-30_0244-CT`. |
| Expected head | `e3fee31`. Stop if the PR head differs. |
| Supersedes | In 0244's S1.1 EXACT `tests/support/startup_kit.rs`: the `Keys` doc comment, struct and `get`, only as changed below. In 0244's S2 EXACT `crates/meep-storage/src/startup.rs`: the start of `start`, its `(false, false)` arm and the keychain lookup in `open`, only as changed below. Adds to `crates/meep-storage/src/store.rs` `prove_read_only`. |
| Standard | STD-02 |

**Owner confirmation:** D27-A, confirmed by the owner on 2026-11-30 (S3). S1 and S2 fix defects in the orchestrator's 0244 directive and need no confirmation.

**Why:** Codex's review of #75 at `e3fee31` found four defects. All four are in 0244's text, not in the builder's work:
- **P1, `startup.rs:135`.** A build with a test-only feature and no opt-in reaches the cleanup of an unfinished first run, which deletes files and the keychain entry, before the FOUND-07 guard in `Store::create` refuses it.
- **P1, `startup.rs:216`.** A `store.db-wal` or `store.db-shm` with no `store.db` beside it leads to first-run creation. `Store::create` refuses on it, and `undo` then deletes that file, which this run did not make (D26 allows removing only what the run made).
- **P1, `startup.rs:295`.** The newer-format check runs after `Store::open` has opened a read-write connection. Dropping that connection can write a pending log back into `store.db`, so "Nothing was changed" (D24) is false.
- **P2, `startup.rs:248`.** A keychain that cannot be reached refuses start even when the recovery key is given (FR-004).

**Fact the S3 code rests on:** an unreachable keychain (`OsKeyStore::get` fails) and an unreadable slot file both return `Error::StoreOpenFailed { cause: Cause::None }`, so `slots::unwrap_with_keychain`'s error alone cannot tell them apart. S3 therefore asks the key store directly, apart from the slot file.

**Known limits:**
- Fix 1 has no test of the order. Its test would need a process without `MEEP_ALLOW_TEST_FEATURES`, and tests cannot unset it (edition 2024 makes `remove_var` unsafe, and unsafe code is forbidden; see `tests/test_features_guard.rs`). Accept-when checks by line number that the guard comes before `make_dir`. The guard itself is tested by T026.
- After a recovery open with the keychain still unreachable, `slots::replace` rewraps the keychain slot under a fresh key that `key_store.set` then fails to store (`keychain_key_stored: false`). If that keychain comes back with its old key, that key no longer opens the slot, so the owner is asked for the recovery key once more. That behaviour is unchanged from 0244 and noted for 3c.

## Standing rules

The 0244 standing rules apply unchanged. Don't dismiss, close or comment on any code-scanning alert. Answer each of the four Codex threads after the push, naming this directive and the step that fixes it. Don't resolve them.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_1344-CT.md`.

## S1. Tests (commit before S2 and S3)

- **S1.1** In `crates/meep-storage/tests/support/startup_kit.rs`, replace the lines

  ```
  /// A key store in memory that counts its writes and can be told to refuse them.
  #[derive(Default)]
  pub struct Keys {
      inner: InMemoryKeyStore,
      pub refuse_set: Cell<bool>,
  ```

  with the EXACT text:

  EXACT:
  ```
  /// A key store in memory that counts its writes and can be told to refuse them, or to fail every
  /// read as an unreachable keychain does.
  #[derive(Default)]
  pub struct Keys {
      inner: InMemoryKeyStore,
      pub refuse_get: Cell<bool>,
      pub refuse_set: Cell<bool>,
  ```
- **S1.2** In the same file, in `impl KeyStore for Keys`, replace the two lines

  ```
      fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
          self.inner.get(store_id)
  ```

  with the EXACT text:

  EXACT:
  ```
      fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
          if self.refuse_get.get() {
              return Err(Error::StoreOpenFailed { cause: Cause::None });
          }
          self.inner.get(store_id)
  ```
- **S1.3** Create `crates/meep-storage/tests/refusals_keep_files.rs` (fixes 2 and 3) with exactly the EXACT text.

  EXACT:
  ```
  //! A refused start changes nothing it did not make (spec 002 T041, T051; FR-007, owner decisions
  //! D24 and D26; Codex review of PR #75). A log or shared-memory file with no database beside it is
  //! kept, not removed as if a first run had made it; and a store made by a newer Meep is refused
  //! before any read-write connection, so a pending log is neither applied nor removed.
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use data_encoding::HEXLOWER;
  use hkdf::Hkdf;
  use meep_core::errors::Error;
  use meep_storage::slots::SLOTS_FILE;
  use meep_storage::startup::{CREATING_FILE, Recovery, Refusal};
  use meep_storage::store::FORMAT_VERSION;
  use sha2::Sha256;
  use support::startup_kit::*;
  use support::{STORE_FILE, WAL_FILE};

  const SHM_FILE: &str = "store.db-shm";

  /// D26: a first run removes only what it made. A log file found with no database beside it was
  /// not made by this run, so start refuses before writing anything and the file is kept as it was.
  #[test]
  fn a_log_file_with_no_database_is_kept_and_start_is_refused() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let log = b"MEEP-SYNTHETIC-LOG-BYTES".to_vec();
      std::fs::write(dir.path().join(WAL_FILE), &log).unwrap();

      let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
      assert_eq!(refusal, Refusal::Failed(Error::StoreExists));
      assert!(
          std::fs::read(dir.path().join(WAL_FILE)).ok() == Some(log),
          "the log file changed or was removed"
      );
      for made in [STORE_FILE, SHM_FILE, SLOTS_FILE, CREATING_FILE] {
          assert!(!dir.path().join(made).exists(), "{made}");
      }
      assert_eq!(keys.sets.get(), 0, "nothing was put in the keychain");
  }

  /// D24: a store made by a newer Meep, with a log not yet written back, is refused and neither
  /// `store.db` nor its log changes.
  #[test]
  fn a_newer_store_with_a_pending_log_is_refused_and_both_files_are_kept() {
      let made = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(made.path(), &keys);

      // The crash-state copy, as in tests/engine_behavior.rs: the files are copied while the
      // connection that wrote the newer version is still open, so the copy has a pending log.
      let conn = keyed(made.path());
      conn.execute(
          "UPDATE store_header SET format_version = ?1 WHERE id = 1",
          [FORMAT_VERSION + 1],
      )
      .unwrap();
      let crashed = tempfile::tempdir().unwrap();
      for (name, bytes) in files(made.path()) {
          std::fs::write(crashed.path().join(name.file_name().unwrap()), bytes).unwrap();
      }
      drop(conn);
      let db_before = std::fs::read(crashed.path().join(STORE_FILE)).unwrap();
      let log_before = std::fs::read(crashed.path().join(WAL_FILE)).unwrap();
      assert!(!log_before.is_empty(), "the copy has a pending log");

      let refusal = start(crashed.path(), &keys, Recovery::NotGiven)
          .err()
          .unwrap();
      assert_eq!(refusal, Refusal::Failed(Error::StoreTooNew));
      assert!(
          std::fs::read(crashed.path().join(STORE_FILE)).unwrap() == db_before,
          "store.db changed"
      );
      assert!(
          std::fs::read(crashed.path().join(WAL_FILE)).ok() == Some(log_before),
          "the pending log changed or was removed"
      );
  }

  /// A raw connection to a store made by `made_store`, keyed with the database key derived from the
  /// synthetic data key (HKDF-SHA-256, no salt, `meep/db-key/v1`).
  fn keyed(dir: &std::path::Path) -> rusqlite::Connection {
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
      conn
  }
  ```
- **S1.4** Create `crates/meep-storage/tests/keychain_unreachable.rs` (S3, D27-A) with exactly the EXACT text.

  EXACT:
  ```
  //! A keychain that cannot be reached counts as a missing key (spec 002 T042; FR-004, owner
  //! decision D27-A; Codex review of PR #75): start asks for the recovery key, and the recovery key
  //! opens the store without the keychain.
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_storage::recovery::RecoveryKey;
  use meep_storage::startup::{Recovery, Refusal, Started};
  use support::startup_kit::*;

  /// FR-004, D27-A: with the keychain unreachable, start asks for the recovery key; the recovery key
  /// opens the store, and the owner is told no fresh key could be stored on this computer.
  #[test]
  fn with_the_keychain_unreachable_the_recovery_key_opens_the_store() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      keys.refuse_get.set(true);
      keys.refuse_set.set(true);

      assert_eq!(
          start(dir.path(), &keys, Recovery::NotGiven).err().unwrap(),
          Refusal::NeedsRecoveryKey
      );
      let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
      let Started::Recovered {
          open,
          keychain_key_stored,
      } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
      else {
          panic!("the recovery key opens the store");
      };
      assert!(!keychain_key_stored);
      drop(open);
  }
  ```
- **Two-sided:** before S2 and S3, run
  `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --no-fail-fast --test refusals_keep_files --test keychain_unreachable`.
  All three tests must fail, as in the orchestrator's prototype on `e3fee31`:
  - `a_log_file_with_no_database_is_kept_and_start_is_refused` fails with "the log file changed or was removed".
  - `a_newer_store_with_a_pending_log_is_refused_and_both_files_are_kept` fails with "store.db changed".
  - `with_the_keychain_unreachable_the_recovery_key_opens_the_store` gives left `Failed(StoreOpenFailed { cause: None })`, right `NeedsRecoveryKey`.

  Quote the three failure lines in the PR body.
- Commit S0 and S1 as one commit (tests only) citing 002:T041, T042, T051, D24, D26, D27 and this directive. No trailers.

## S2. Refuse before changing anything (fixes 1 to 3)

- **S2.1** In `crates/meep-storage/src/startup.rs`, in `pub fn start`, insert the EXACT text immediately before the line `    make_dir(dir).map_err(Refusal::Failed)?;` (it occurs once).

  EXACT:
  ```
      // FOUND-07 item 3, D13a: a build with a test-only feature changes nothing outside tests, not
      // even the files of an unfinished first run, so the guard comes before anything else.
      crate::test_features::check(&crate::test_features::BuildProfile::current())
          .map_err(Refusal::Failed)?;
  ```
- **S2.2** In the same function, insert the EXACT text immediately before the line `        (false, false) => create(dir, key_store, clock, lock),` (it occurs once).

  EXACT:
  ```
          // A log or shared-memory file with no database beside it was not made by this run, so it
          // is refused before anything is written, and kept (D26).
          (false, false) if has_side_file(dir).map_err(Refusal::Failed)? => {
              Err(Refusal::Failed(Error::StoreExists))
          }
  ```
- **S2.3** In the same file, insert the EXACT text immediately before the line `fn exists(path: &Path) -> Result<bool, Error> {` (it occurs once). Leave one blank line after it, as shown.

  EXACT:
  ```
  /// Whether the database's log or shared-memory file is present in `dir`.
  fn has_side_file(dir: &Path) -> Result<bool, Error> {
      Ok(exists(&dir.join("store.db-wal"))? || exists(&dir.join("store.db-shm"))?)
  }

  ```
- **S2.4** In `crates/meep-storage/src/store.rs`, in `fn prove_read_only`, insert the EXACT text between the closing `    }` of the block that starts with `    if !has_store_header(&conn).map_err(|e| open_failed(&e))? {` (that line, with 4 leading spaces, occurs once) and the function's final `    Ok(())`.

  EXACT:
  ```
      // D24: a store made by a newer Meep is refused here, on the read-only connection, so a pending
      // log is neither applied nor removed (T051).
      let version: i64 = sql::query_row(
          &conn,
          "SELECT format_version FROM store_header WHERE id = 1",
          [],
          |r| r.get(0),
      )
      .map_err(|e| open_failed(&e))?;
      if version > i64::from(FORMAT_VERSION) {
          return Err(Error::StoreTooNew);
      }
  ```
  `open_checked`'s own version check in `startup.rs` stays as a second line of defence. Don't change it.

## S3. An unreachable keychain falls back to recovery (fix 4, owner decision D27-A)

**Gate:** the owner confirmed D27-A on 2026-11-30. Apply this step unconditionally.

- **S3.1** In `crates/meep-storage/src/startup.rs`, in `fn open`, replace these six lines

  ```
      let from_keychain = match slots::unwrap_with_keychain(dir, key_store) {
          Ok(found) => found,
          // A key on this computer that does not open the slot counts as lost (FR-004).
          Err(Error::StoreKeyRejected) => None,
          Err(e) => return Err(Refusal::Failed(e)),
      };
  ```

  with the EXACT text:

  EXACT:
  ```
      // D27-A: a keychain that cannot be reached counts as a missing key, so the recovery key still
      // opens the store (FR-004). Its failure has the same shape as an unreadable slot file, so the
      // keychain is asked here, apart from the slot file.
      let from_keychain = if key_store.get(&store_id).is_err() {
          None
      } else {
          match slots::unwrap_with_keychain(dir, key_store) {
              Ok(found) => found,
              // A key on this computer that does not open the slot counts as lost (FR-004).
              Err(Error::StoreKeyRejected) => None,
              Err(e) => return Err(Refusal::Failed(e)),
          }
      };
  ```
- In the PR body, under the owner decisions, add: "D27-A (2026-11-30): a keychain that cannot be reached counts as a missing key; the recovery key still opens the store."

## S4. Accept when

```
s=crates/meep-storage/src/startup.rs; \
g=$(grep -n 'crate::test_features::check' $s | head -1 | cut -d: -f1); \
m=$(grep -n 'make_dir(dir).map_err' $s | head -1 | cut -d: -f1); \
[ -n "$g" ] && [ "$g" -lt "$m" ] \
&& grep -q 'fn has_side_file' $s \
&& grep -q 'SELECT format_version FROM store_header WHERE id = 1' crates/meep-storage/src/store.rs \
&& grep -q 'D27-A: a keychain that cannot be reached' $s \
&& bash .github/scripts/check-sec05.sh \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --no-fail-fast \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

- **Hint H1:** as in 0244.
- **Stop if:** any existing test changes outcome, `Cargo.lock` changes, or an anchor line above is missing or occurs more than once.
- Commit S2 and S3 as one commit citing 002:T051, FOUND-07, D24, D26, D27 and this directive. No trailers.

## S5. Finish

- **S5.1** Push. In one body save, add this addendum's IDs with their output to the PR body, including the two-sided failure lines.
- **S5.2** Reply on each of the four Codex threads with one line: the step that fixes it and the new head SHA. Don't resolve the threads.
- **S5.3** Wait for `all-green` and the `CodeQL` check on the latest run. Keep your turn going and poll every 60 seconds. Report the new head, the check results and the GraphQL `reviewThreads` total and unresolved counts. If CodeQL reports an alert, stop and report its rule, file and line. Don't dismiss it. Don't mark anything, and don't merge.
