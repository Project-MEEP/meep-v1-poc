# Meep-Directive-ORC_2026-11-30_0213-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-key-slots` off `main`: 002:T148 (failing tests, with T044's key_slots part) and T149 (`crates/meep-storage/src/slots.rs`) |
| Expected head | `main` at `84cf994` (#70 merged). If `main` has moved, run `git diff --name-only 84cf994 origin/main`. Continue only if none of the files S4.1 lists changed; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation needed before this is sent: D25.** The data model lists `key_slots` under its tables, but the slots cannot live inside `store.db`. The database is encrypted with a key derived from the data key, so a slot inside it could not be read until the data key it holds is already known. T148 also requires that adding or replacing a slot "leaves every record and database page unchanged". The keychain entry is named by `store_id`, which today exists only inside the encrypted header, so it is needed before the store opens too. Three one-way choices follow; the first real store fixes all three.
- **D25a, where the slots live (recommended: A).**
  - A: a JSON file `store.keys` beside `store.db`, holding `format_version` (1), the `store_id`, and one entry per slot with the data-model fields.
  - B: a second, unencrypted SQLite file holding a `key_slots` table. It keeps the "table" wording, at the cost of a second database engine path.
  - C: the slots in `store.db` with the keychain holding the database key itself. This breaks FOUND-12 and is listed only to rule it out.
- **D25b, each wrap's associated data (recommended: as below).** `meep/key-slot/v1`, then the 16 raw bytes of `store_id`, then the method's stored name (`keychain` or `recovery`). A slot copied to another store, or to the other method, is refused.
- **D25c, the slot file's encoding (recommended: as below).** `wrapped_data_key` is the 32-byte ciphertext followed by the 16-byte Poly1305 tag, written as 96 lowercase hex characters. `wrap_nonce` is 24 random bytes, written as 48 hex characters. `created_at` is UTC RFC 3339, and `key_id` is the recovery key's 8-digit stored form, or null for the keychain slot.

Already fixed by the spec, so not open: the keychain slot's wrapping key is a random 256-bit key in the OS keychain, and the recovery slot's wrapping key is `recovery_wrap_key(recovery_key.secret(), &store_id)` (data-model.md, D23-A). Both use XChaCha20-Poly1305 with a fresh random nonce on every wrap.

The S3 records state D25 as answered with A and the recommendations above. If the owner picks differently, the orchestrator revises this directive before sending it.

**Orchestrator choices, reversible (H-01), for the merge ask:**
- Slot ids are 1 (keychain) and 2 (recovery), and both slots share one `created_at`.
- `unwrap_with_keychain` returns `Ok(None)` when the keychain holds no entry, so start-up (T051/T052) can ask for the recovery key. A key that does not open a slot is `StoreKeyRejected`.
- A missing `store.keys` is `StoreMissing`; an unreadable or newer-layout file is `StoreOpenFailed`.
- `chacha20poly1305` gains its `zeroize` feature, so the cipher wipes its copy of the wrapping key. `Cargo.lock` gains two `"zeroize",` lines and no new crate.
- The tests use their own small `KeyStore`, so they need no test-only feature and run in every CI job.
- The rewrap rule (FR-055) is tested in a unit test inside `slots.rs`, because v1.0 exposes no way to add or replace a method (FOUND-02 item 3). `replace` is crate-internal only.
- Out of this PR: `recovery.rs` needs no change (`RecoveryKey::secret` already exists), and `startup.rs` does not exist yet (T051, wave 3b).

**Interfaces wave 3b (T051, T052) will use:** `slots::create`, `slots::read`, `slots::unwrap_with_keychain`, `slots::unwrap_with_recovery`, the crate-internal `slots::replace`, which stores a fresh keychain key after a recovery open (FR-004), and `KeychainKey::expose` (crate-internal).

**Instruction IDs:** `Meep-Directive-ORC_2026-11-30_0213-CT#S<step>.<item>`.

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
- `crates/meep-storage/src` takes no formatting macro (`format!`, `write!` and the rest) outside the one D11 statement (SEC-05 check 5, PL-31). Run `check-sec05.sh` after the last edit.
- Don't install anything.

## Verified facts (orchestrator, `main` at `84cf994`, 2026-11-30 02:13 CT)

- F1. `crates/meep-storage/src/slots.rs` and `crates/meep-storage/tests/key_slots.rs` do not exist. `specs/002-foundation/data-model.md` does not contain `store.keys`.
- F2. `crates/meep-storage/src/lib.rs` has the line `pub mod recovery;` followed by `pub mod sql;`.
- F3. In `crates/meep-storage/src/keychain.rs`, `impl KeychainKey` ends with the `ct_eq` function, whose last two lines are `        self.0.as_slice().ct_eq(other.0.as_slice()).into()` and `    }`, followed by the `}` that closes the impl.
- F4. `crates/meep-storage/Cargo.toml` has the line `chacha20poly1305 = "0.11.0"`.
- F5. Line 41 of `specs/002-foundation/data-model.md` is the paragraph that starts ``The `keychain` slot's wrapping key is a random 256-bit key``, followed by a blank line and ``### `records` (one row per record)``.
- F6. `docs/decisions/FOUND-12.md` ends with the paragraph that starts `Report on the plan before this decision:`.
- F7. In `specs/002-foundation/tasks.md`, the T044 line starts `- [ ] T044 [P] [US1] Write failing tests in` and is followed by the T045 line; the T148 and T149 lines start `- [ ] T148 ` and `- [ ] T149 `.

---

## S0. Record

- **S0.1** Create branch `feat/002-key-slots` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_0213-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_0213-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T148, T044's key_slots part)

- **S1.1** Create `crates/meep-storage/tests/key_slots.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Key slots (spec 002 T148, and T044's key_slots part; FR-055, FOUND-12, FR-004, FR-005, FR-054,
  //! ACCESS-02, R7). Data-model.md key_slots.method, key_slots.wrapped_data_key,
  //! key_slots.wrap_nonce, key_slots.key_id and key_slots.created_at. The slots live in `store.keys`
  //! beside `store.db` (owner decision D25). The rewrap rule (adding or replacing a slot leaves every
  //! database page unchanged) is tested inside the crate, in `src/slots.rs`, because v1.0 exposes no
  //! operation to add or replace a method (FOUND-02 item 3).
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use data_encoding::HEXLOWER;
  use meep_core::errors::Error;
  use meep_core::ids::StoreId;
  use meep_storage::keychain::{KeyStore, KeychainKey};
  use meep_storage::keys::DataKey;
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::slots::{self, Method, NONCE_LEN, SLOTS_FILE, WRAPPED_LEN};
  use meep_storage::store::Store;
  use std::cell::RefCell;
  use std::collections::HashMap;
  use std::path::Path;

  /// Synthetic keys, never real ones.
  const DATA_KEY: [u8; 32] = [0x5A; 32];
  const KEYCHAIN_KEY: [u8; 32] = [0xC3; 32];
  const RECOVERY_KEY: [u8; 32] = [0x17; 32];

  /// A key store kept in this test, so the tests need no test-only feature and no real keychain.
  #[derive(Default)]
  struct LocalKeyStore(RefCell<HashMap<StoreId, [u8; 32]>>);

  impl KeyStore for LocalKeyStore {
      fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
          Ok(self
              .0
              .borrow()
              .get(store_id)
              .map(|k| KeychainKey::from_bytes(*k)))
      }
      fn set(&self, _store_id: &StoreId, _key: &KeychainKey) -> Result<(), Error> {
          unreachable!("the slot code never writes the keychain")
      }
      fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
          self.0.borrow_mut().remove(store_id);
          Ok(())
      }
  }

  /// A closed store in a fresh directory, with both slots written, and a key store holding the
  /// keychain slot's wrapping key.
  fn store_with_slots() -> (tempfile::TempDir, StoreId, LocalKeyStore) {
      let dir = tempfile::tempdir().unwrap();
      let data_key = DataKey::from_bytes(DATA_KEY);
      let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &support::clock()).unwrap();
      let store_id = store.header().unwrap().store_id;
      drop(store);
      slots::create(
          dir.path(),
          &store_id,
          &data_key,
          &KeychainKey::from_bytes(KEYCHAIN_KEY),
          &RecoveryKey::from_bytes(RECOVERY_KEY),
          &support::clock(),
      )
      .unwrap();
      let keys = LocalKeyStore::default();
      keys.0.borrow_mut().insert(store_id, KEYCHAIN_KEY);
      (dir, store_id, keys)
  }

  fn same(a: &DataKey, b: &DataKey) -> bool {
      a.db_subkey().unwrap().ct_eq(&b.db_subkey().unwrap())
  }

  /// Every byte of every file in the store directory.
  fn all_bytes(dir: &Path) -> Vec<u8> {
      let mut bytes = Vec::new();
      for entry in std::fs::read_dir(dir).unwrap() {
          bytes.extend(std::fs::read(entry.unwrap().path()).unwrap());
      }
      bytes
  }

  #[test]
  fn the_store_opens_through_the_keychain_slot_and_through_the_recovery_slot() {
      let (dir, _, keys) = store_with_slots();
      let through_keychain = slots::unwrap_with_keychain(dir.path(), &keys)
          .unwrap()
          .expect("the keychain holds the wrapping key");
      let through_recovery =
          slots::unwrap_with_recovery(dir.path(), &RecoveryKey::from_bytes(RECOVERY_KEY)).unwrap();
      let expected = DataKey::from_bytes(DATA_KEY);
      assert!(same(&through_keychain, &expected));
      assert!(same(&through_recovery, &expected));
      drop(Store::open(dir.path(), &through_keychain.db_key().unwrap()).unwrap());
      drop(Store::open(dir.path(), &through_recovery.db_key().unwrap()).unwrap());
  }

  #[test]
  fn the_slots_hold_the_data_model_fields() {
      let (dir, store_id, _) = store_with_slots();
      let file = slots::read(dir.path()).unwrap();
      assert_eq!(file.format_version, 1);
      assert_eq!(file.store_id, store_id);
      assert_eq!(file.slots.len(), 2, "v1.0 has two methods (FR-055)");
      let keychain = file.slot(Method::Keychain).unwrap();
      let recovery = file.slot(Method::Recovery).unwrap();
      assert_eq!(
          (keychain.slot_id, keychain.method.as_str()),
          (1, "keychain")
      );
      assert_eq!(
          (recovery.slot_id, recovery.method.as_str()),
          (2, "recovery")
      );
      assert_eq!(WRAPPED_LEN, 48, "32-byte ciphertext and 16-byte tag");
      assert_eq!(NONCE_LEN, 24, "XChaCha20-Poly1305");
      assert_eq!(keychain.key_id, None);
      let expected_id = RecoveryKey::from_bytes(RECOVERY_KEY).key_id().stored();
      assert_eq!(recovery.key_id.as_deref(), Some(expected_id.as_str()));
      assert_eq!(keychain.created_at, support::CREATED_AT);
      assert_eq!(recovery.created_at, support::CREATED_AT);
      assert_ne!(keychain.wrapped_data_key, recovery.wrapped_data_key);
  }

  #[test]
  fn every_wrap_has_a_fresh_nonce() {
      let (one, _, _) = store_with_slots();
      let (two, _, _) = store_with_slots();
      let one = slots::read(one.path()).unwrap();
      let two = slots::read(two.path()).unwrap();
      let mut nonces: Vec<[u8; NONCE_LEN]> = one
          .slots
          .iter()
          .chain(&two.slots)
          .map(|s| s.wrap_nonce)
          .collect();
      nonces.sort_unstable();
      nonces.dedup();
      assert_eq!(nonces.len(), 4, "four wraps, four different nonces");
  }

  #[test]
  fn no_copy_of_the_data_key_or_the_keychain_key_is_in_the_files() {
      let (dir, _, _) = store_with_slots();
      let bytes = all_bytes(dir.path());
      for secret in [DATA_KEY, KEYCHAIN_KEY, RECOVERY_KEY] {
          assert!(!support::contains(&bytes, &secret), "raw bytes");
          let hex = HEXLOWER.encode(&secret);
          assert!(!support::contains(&bytes, hex.as_bytes()), "hex text");
      }
  }

  #[test]
  fn a_wrong_key_is_refused_and_a_missing_keychain_entry_is_not_an_error() {
      let (dir, store_id, keys) = store_with_slots();
      let wrong = RecoveryKey::from_bytes([0x18; 32]);
      assert!(matches!(
          slots::unwrap_with_recovery(dir.path(), &wrong),
          Err(Error::StoreKeyRejected)
      ));
      keys.0.borrow_mut().insert(store_id, [0xC4; 32]);
      assert!(matches!(
          slots::unwrap_with_keychain(dir.path(), &keys),
          Err(Error::StoreKeyRejected)
      ));
      keys.delete(&store_id).unwrap();
      assert!(
          slots::unwrap_with_keychain(dir.path(), &keys)
              .unwrap()
              .is_none()
      );
  }

  /// D25: the associated data binds a slot to its store. Both stores' keychain slots are sealed
  /// under the same wrapping key, so only the associated data can refuse a slot moved between them.
  #[test]
  fn a_slot_moved_to_another_store_is_refused() {
      let (one, _, _) = store_with_slots();
      let (two, two_id, two_keys) = store_with_slots();
      let first = slots::read(one.path()).unwrap();
      let text = std::fs::read_to_string(two.path().join(SLOTS_FILE)).unwrap();
      let theirs = slots::read(two.path()).unwrap();
      let own = theirs.slot(Method::Keychain).unwrap();
      let moved = first.slot(Method::Keychain).unwrap();
      let rewritten = text
          .replacen(
              &HEXLOWER.encode(&own.wrapped_data_key),
              &HEXLOWER.encode(&moved.wrapped_data_key),
              1,
          )
          .replacen(
              &HEXLOWER.encode(&own.wrap_nonce),
              &HEXLOWER.encode(&moved.wrap_nonce),
              1,
          );
      std::fs::write(two.path().join(SLOTS_FILE), rewritten).unwrap();
      assert_eq!(slots::read(two.path()).unwrap().store_id, two_id);
      assert!(matches!(
          slots::unwrap_with_keychain(two.path(), &two_keys),
          Err(Error::StoreKeyRejected)
      ));
  }

  #[test]
  fn creating_slots_twice_is_refused_and_a_missing_file_is_store_missing() {
      let (dir, store_id, _) = store_with_slots();
      let again = slots::create(
          dir.path(),
          &store_id,
          &DataKey::from_bytes(DATA_KEY),
          &KeychainKey::from_bytes(KEYCHAIN_KEY),
          &RecoveryKey::from_bytes(RECOVERY_KEY),
          &support::clock(),
      );
      assert!(matches!(again, Err(Error::StoreExists)));
      let empty = tempfile::tempdir().unwrap();
      assert!(matches!(
          slots::read(empty.path()),
          Err(Error::StoreMissing)
      ));
  }

  /// FR-054, ACCESS-02: the data key is reached through the keychain or the recovery key and nothing
  /// else. The two unwrap functions take only the store directory and that one key source: no
  /// account, sign-in, network address or provider handle appears anywhere on the path.
  #[test]
  fn no_outside_provider_is_on_the_path_to_the_data_key() {
      let (dir, _, keys) = store_with_slots();
      let by_keychain: fn(&Path, &dyn KeyStore) -> Result<Option<DataKey>, Error> =
          slots::unwrap_with_keychain;
      let by_recovery: fn(&Path, &RecoveryKey) -> Result<DataKey, Error> =
          slots::unwrap_with_recovery;
      assert!(by_keychain(dir.path(), &keys).unwrap().is_some());
      assert!(by_recovery(dir.path(), &RecoveryKey::from_bytes(RECOVERY_KEY)).is_ok());
  }
  ```
- **S1.2** Commit S1 alone, citing 002:T148, T044, FR-055 and FOUND-12. The tests must fail to compile on this commit.
  - **Accept when:** `cargo test -p meep-storage --test key_slots 2>&1 | grep -q "unresolved import \`meep_storage::slots\`"`. Report the error line.

## S2. Key slots (T149)

- **S2.1** Create `crates/meep-storage/src/slots.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Key slots (spec 002 T149; FR-055, FOUND-12, FOUND-02 item 3, FR-004, FR-005, FR-054).
  //!
  //! The store has one random data key. Each unlock method has its own wrapped copy of it, sealed
  //! with XChaCha20-Poly1305 under that method's wrapping key with a fresh random 24-byte nonce:
  //! the `keychain` slot under a random 256-bit key held in the operating-system keychain, the
  //! `recovery` slot under the key HKDF derives from the recovery key and the store id. The slots
  //! live in `store.keys` beside `store.db`, not in the database, because they must be read before
  //! the database can be opened and because adding or replacing a slot must leave every database
  //! page unchanged (owner decision D25). The file holds only the store id, wrapped copies, nonces,
  //! key IDs and times: nothing in it is secret on its own.
  //!
  //! v1.0 exposes no operation to add or replace a method (FOUND-02 item 3). The crate-internal
  //! `replace` exists so the rewrap rule (FR-055) is tested; nothing outside this crate can call it.
  //! Opening needs only the keychain or the recovery key: no sign-in, network or account service is
  //! on the path to the data key (FR-054). Nothing here logs.

  use crate::keychain::{KeyStore, KeychainKey};
  use crate::keys::{DataKey, recovery_wrap_key};
  use crate::recovery::RecoveryKey;
  use chacha20poly1305::aead::{AeadInOut, KeyInit};
  use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
  use data_encoding::HEXLOWER;
  use meep_core::clock::{Clock, to_rfc3339};
  use meep_core::errors::{Cause, Error};
  use meep_core::ids::StoreId;
  use serde_json::{Value, json};
  use std::io::Write;
  use std::path::Path;
  use zeroize::Zeroizing;

  /// The slot file beside `store.db` (owner decision D25).
  pub const SLOTS_FILE: &str = "store.keys";
  /// The slot file's own layout version.
  pub const SLOTS_FORMAT_VERSION: u64 = 1;
  /// The first 16 bytes of every slot's associated data (owner decision D25).
  pub const SLOT_AAD_LABEL: &[u8] = b"meep/key-slot/v1";
  /// Bytes of a wrapped data key: the 32-byte ciphertext, then the 16-byte tag.
  pub const WRAPPED_LEN: usize = 48;
  /// Bytes of an XChaCha20-Poly1305 nonce.
  pub const NONCE_LEN: usize = 24;

  /// An unlock method (data-model.md key_slots.method). v1.0 has two (FR-055).
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum Method {
      Keychain,
      Recovery,
  }

  impl Method {
      /// The stored name.
      pub fn as_str(self) -> &'static str {
          match self {
              Method::Keychain => "keychain",
              Method::Recovery => "recovery",
          }
      }

      fn parse(text: &str) -> Option<Method> {
          match text {
              "keychain" => Some(Method::Keychain),
              "recovery" => Some(Method::Recovery),
              _ => None,
          }
      }

      fn slot_id(self) -> u64 {
          match self {
              Method::Keychain => 1,
              Method::Recovery => 2,
          }
      }
  }

  /// One slot as stored (data-model.md key_slots). Nothing in it is secret on its own.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Slot {
      pub slot_id: u64,
      pub method: Method,
      pub wrapped_data_key: [u8; WRAPPED_LEN],
      pub wrap_nonce: [u8; NONCE_LEN],
      /// The recovery key's ID in its stored form (8 digits); `None` for the keychain slot.
      pub key_id: Option<String>,
      /// UTC, RFC 3339.
      pub created_at: String,
  }

  /// The slot file's contents.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Slots {
      pub format_version: u64,
      pub store_id: StoreId,
      pub slots: Vec<Slot>,
  }

  impl Slots {
      /// The slot for `method`, if the file has one.
      pub fn slot(&self, method: Method) -> Option<&Slot> {
          self.slots.iter().find(|s| s.method == method)
      }
  }

  /// Write `store.keys` for a new store: the keychain slot under `keychain_key` and the recovery
  /// slot under the key derived from `recovery_key`, each with its own fresh nonce. Refuses, writing
  /// nothing, where the file already exists.
  pub fn create(
      dir: &Path,
      store_id: &StoreId,
      data_key: &DataKey,
      keychain_key: &KeychainKey,
      recovery_key: &RecoveryKey,
      clock: &dyn Clock,
  ) -> Result<(), Error> {
      let created_at = now(clock)?;
      let recovery_wrap = recovery_wrap_key(recovery_key.secret(), store_id)?;
      let slots = Slots {
          format_version: SLOTS_FORMAT_VERSION,
          store_id: *store_id,
          slots: vec![
              seal(
                  store_id,
                  Method::Keychain,
                  data_key,
                  keychain_key.expose(),
                  None,
                  &created_at,
              )?,
              seal(
                  store_id,
                  Method::Recovery,
                  data_key,
                  recovery_wrap.expose(),
                  Some(recovery_key.key_id().stored()),
                  &created_at,
              )?,
          ],
      };
      let bytes = encode(&slots)?;
      let mut options = std::fs::OpenOptions::new();
      options.write(true).create_new(true);
      #[cfg(unix)]
      {
          use std::os::unix::fs::OpenOptionsExt;
          options.mode(0o600);
      }
      let path = dir.join(SLOTS_FILE);
      let mut file = match options.open(&path) {
          Ok(file) => file,
          Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Error::StoreExists),
          Err(e) => return Err(io_failed(&e)),
      };
      let written = file.write_all(&bytes).and_then(|()| file.sync_all());
      if let Err(e) = written {
          drop(file);
          let _ = std::fs::remove_file(&path);
          return Err(io_failed(&e));
      }
      Ok(())
  }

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

  /// Unwrap the data key through the keychain slot. `Ok(None)` when the keychain holds no wrapping
  /// key for this store, so the caller can ask for the recovery key (FR-004). A wrapping key that
  /// does not open the slot is `StoreKeyRejected`.
  pub fn unwrap_with_keychain(
      dir: &Path,
      key_store: &dyn KeyStore,
  ) -> Result<Option<DataKey>, Error> {
      let slots = read(dir)?;
      let Some(keychain_key) = key_store.get(&slots.store_id)? else {
          return Ok(None);
      };
      let slot = slots.slot(Method::Keychain).ok_or_else(unreadable)?;
      open(&slots.store_id, slot, keychain_key.expose()).map(Some)
  }

  /// Unwrap the data key through the recovery slot. No keychain and no outside service is involved
  /// (FR-054). A key that passes every check digit but is not this store's is `StoreKeyRejected`.
  pub fn unwrap_with_recovery(dir: &Path, recovery_key: &RecoveryKey) -> Result<DataKey, Error> {
      let slots = read(dir)?;
      let slot = slots.slot(Method::Recovery).ok_or_else(unreadable)?;
      let wrap = recovery_wrap_key(recovery_key.secret(), &slots.store_id)?;
      open(&slots.store_id, slot, wrap.expose())
  }

  /// Rewrap the data key for `method` under `wrapping_key`, with a fresh nonce, replacing that slot
  /// in `store.keys` atomically. No database page is touched (FR-055). Crate-internal: v1.0 offers
  /// no way to add or replace a method (FOUND-02 item 3).
  #[cfg_attr(not(test), allow(dead_code))]
  pub(crate) fn replace(
      dir: &Path,
      data_key: &DataKey,
      method: Method,
      wrapping_key: &[u8; 32],
      key_id: Option<String>,
      clock: &dyn Clock,
  ) -> Result<(), Error> {
      let mut slots = read(dir)?;
      let created_at = now(clock)?;
      let fresh = seal(
          &slots.store_id,
          method,
          data_key,
          wrapping_key,
          key_id,
          &created_at,
      )?;
      slots.slots.retain(|s| s.method != method);
      slots.slots.push(fresh);
      slots.slots.sort_by_key(|s| s.slot_id);
      let bytes = encode(&slots)?;
      let path = dir.join(SLOTS_FILE);
      let staged = dir.join("store.keys.new");
      let written = std::fs::File::create(&staged).and_then(|mut file| {
          file.write_all(&bytes)?;
          file.sync_all()
      });
      if let Err(e) = written {
          let _ = std::fs::remove_file(&staged);
          return Err(io_failed(&e));
      }
      std::fs::rename(&staged, &path).map_err(|e| io_failed(&e))
  }

  /// Seal the data key for one slot: XChaCha20-Poly1305, a fresh random nonce, and associated data
  /// that binds the slot to this store and this method.
  fn seal(
      store_id: &StoreId,
      method: Method,
      data_key: &DataKey,
      wrapping_key: &[u8; 32],
      key_id: Option<String>,
      created_at: &str,
  ) -> Result<Slot, Error> {
      let cipher = XChaCha20Poly1305::new_from_slice(wrapping_key).map_err(|_| sealing_failed())?;
      let nonce: [u8; NONCE_LEN] = rand::random();
      let mut buffer = Zeroizing::new(*data_key.expose());
      let tag = cipher
          .encrypt_inout_detached(
              &XNonce::from(nonce),
              &associated_data(store_id, method),
              buffer.as_mut_slice().into(),
          )
          .map_err(|_| sealing_failed())?;
      let mut wrapped = [0u8; WRAPPED_LEN];
      for (slot, byte) in wrapped.iter_mut().zip(buffer.iter().chain(tag.iter())) {
          *slot = *byte;
      }
      Ok(Slot {
          slot_id: method.slot_id(),
          method,
          wrapped_data_key: wrapped,
          wrap_nonce: nonce,
          key_id,
          created_at: created_at.to_owned(),
      })
  }

  /// Open one slot. The plaintext is written into a fixed buffer that is wiped when dropped.
  fn open(store_id: &StoreId, slot: &Slot, wrapping_key: &[u8; 32]) -> Result<DataKey, Error> {
      let cipher =
          XChaCha20Poly1305::new_from_slice(wrapping_key).map_err(|_| Error::StoreKeyRejected)?;
      let (ciphertext, tag_bytes) = slot.wrapped_data_key.split_at(32);
      let mut buffer = Zeroizing::new([0u8; 32]);
      for (out, byte) in buffer.iter_mut().zip(ciphertext) {
          *out = *byte;
      }
      let tag = Tag::try_from(tag_bytes).map_err(|_| unreadable())?;
      cipher
          .decrypt_inout_detached(
              &XNonce::from(slot.wrap_nonce),
              &associated_data(store_id, slot.method),
              buffer.as_mut_slice().into(),
              &tag,
          )
          .map_err(|_| Error::StoreKeyRejected)?;
      Ok(DataKey::from_bytes(*buffer))
  }

  /// `meep/key-slot/v1`, the 16 raw bytes of the store id, then the method's stored name (D25).
  fn associated_data(store_id: &StoreId, method: Method) -> Vec<u8> {
      let mut aad = Vec::with_capacity(SLOT_AAD_LABEL.len() + 16 + 8);
      aad.extend_from_slice(SLOT_AAD_LABEL);
      aad.extend_from_slice(store_id.as_uuid().as_bytes());
      aad.extend_from_slice(method.as_str().as_bytes());
      aad
  }

  fn encode(slots: &Slots) -> Result<Vec<u8>, Error> {
      let list: Vec<Value> = slots
          .slots
          .iter()
          .map(|s| {
              json!({
                  "slot_id": s.slot_id,
                  "method": s.method.as_str(),
                  "wrapped_data_key": HEXLOWER.encode(&s.wrapped_data_key),
                  "wrap_nonce": HEXLOWER.encode(&s.wrap_nonce),
                  "key_id": s.key_id,
                  "created_at": s.created_at,
              })
          })
          .collect();
      let doc = json!({
          "format_version": slots.format_version,
          "store_id": slots.store_id.to_string(),
          "slots": list,
      });
      serde_json::to_vec_pretty(&doc).map_err(|_| sealing_failed())
  }

  fn decode(bytes: &[u8]) -> Option<Slots> {
      let doc: Value = serde_json::from_slice(bytes).ok()?;
      let format_version = doc.get("format_version")?.as_u64()?;
      if format_version != SLOTS_FORMAT_VERSION {
          return None;
      }
      let store_id: StoreId = doc.get("store_id")?.as_str()?.parse().ok()?;
      let mut slots = Vec::new();
      for s in doc.get("slots")?.as_array()? {
          let method = Method::parse(s.get("method")?.as_str()?)?;
          let key_id = match s.get("key_id")? {
              Value::Null => None,
              Value::String(text) => Some(text.clone()),
              _ => return None,
          };
          slots.push(Slot {
              slot_id: s.get("slot_id")?.as_u64()?,
              method,
              wrapped_data_key: hex_array(s.get("wrapped_data_key")?.as_str()?)?,
              wrap_nonce: hex_array(s.get("wrap_nonce")?.as_str()?)?,
              key_id,
              created_at: s.get("created_at")?.as_str()?.to_owned(),
          });
      }
      Some(Slots {
          format_version,
          store_id,
          slots,
      })
  }

  fn hex_array<const N: usize>(text: &str) -> Option<[u8; N]> {
      HEXLOWER.decode(text.as_bytes()).ok()?.try_into().ok()
  }

  fn now(clock: &dyn Clock) -> Result<String, Error> {
      to_rfc3339(clock.now()).map_err(|_| sealing_failed())
  }

  fn sealing_failed() -> Error {
      Error::StoreFailed { cause: Cause::None }
  }

  fn unreadable() -> Error {
      Error::StoreOpenFailed { cause: Cause::None }
  }

  fn io_failed(e: &std::io::Error) -> Error {
      Error::StoreOpenFailed {
          cause: Cause::Io(e.kind()),
      }
  }

  #[cfg(test)]
  #[allow(clippy::unwrap_used, clippy::expect_used)]
  mod tests {
      use super::*;
      use crate::store::Store;
      use meep_core::clock::{FixedClock, parse_rfc3339};

      fn clock() -> FixedClock {
          FixedClock::new(parse_rfc3339("2026-11-30T08:00:00Z").unwrap())
      }

      /// FR-055, FOUND-12: replacing a slot rewraps the data key only. The database file is byte for
      /// byte unchanged, the new wrapping key opens the slot with a fresh nonce, the old one no
      /// longer does, and the other slot is untouched.
      #[test]
      fn replacing_a_slot_rewraps_the_data_key_and_leaves_the_database_unchanged() {
          let dir = tempfile::tempdir().unwrap();
          let data_key = DataKey::from_bytes([0x5A; 32]);
          let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
          let store_id = store.header().unwrap().store_id;
          drop(store);
          let old = KeychainKey::from_bytes([0xC3; 32]);
          let recovery = RecoveryKey::from_bytes([0x17; 32]);
          create(dir.path(), &store_id, &data_key, &old, &recovery, &clock()).unwrap();
          let before = read(dir.path()).unwrap();
          let db_before = std::fs::read(dir.path().join("store.db")).unwrap();

          replace(
              dir.path(),
              &data_key,
              Method::Keychain,
              &[0x3C; 32],
              None,
              &clock(),
          )
          .unwrap();

          let after = read(dir.path()).unwrap();
          assert_eq!(
              std::fs::read(dir.path().join("store.db")).unwrap(),
              db_before
          );
          let new_slot = after.slot(Method::Keychain).unwrap();
          let old_slot = before.slot(Method::Keychain).unwrap();
          assert_ne!(new_slot.wrap_nonce, old_slot.wrap_nonce, "a fresh nonce");
          assert_ne!(new_slot.wrapped_data_key, old_slot.wrapped_data_key);
          assert_eq!(after.slot(Method::Recovery), before.slot(Method::Recovery));
          let opened = open(&store_id, new_slot, &[0x3C; 32]).unwrap();
          assert_eq!(opened.expose(), data_key.expose());
          assert!(matches!(
              open(&store_id, new_slot, &[0xC3; 32]),
              Err(Error::StoreKeyRejected)
          ));
          assert!(!dir.path().join("store.keys.new").exists());
      }
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, insert the EXACT line right after `pub mod recovery;` (F2).

  EXACT:
  ```
  pub mod slots;
  ```
- **S2.3** In `crates/meep-storage/src/keychain.rs`, insert the EXACT text inside `impl KeychainKey`, after the closing `    }` of `ct_eq` and before the `}` that closes the impl (F3). Keep one blank line before it.

  EXACT:
  ```
      /// The raw bytes, for sealing and opening the keychain slot inside this crate (T149).
      pub(crate) fn expose(&self) -> &[u8; 32] {
          &self.0
      }
  ```
- **S2.4** In `crates/meep-storage/Cargo.toml`, replace the line `chacha20poly1305 = "0.11.0"` (F4) with the two EXACT lines. Let Cargo update `Cargo.lock` with the next build. The only expected `Cargo.lock` change is two added `"zeroize",` lines (in the `chacha20` and `chacha20poly1305` entries). Stop if it changes anything else.

  EXACT:
  ```
  # `zeroize`: the cipher wipes its copy of a slot's wrapping key when dropped (T149, FOUND-12).
  chacha20poly1305 = { version = "0.11.0", features = ["zeroize"] }
  ```
- **S2.5** Commit S2 as one commit, with `Cargo.lock`, citing 002:T149, FR-055, FOUND-12, FR-054 and D25.

## S3. Records

- **S3.1** In `specs/002-foundation/data-model.md`, after line 41 (F5), insert one blank line and then the EXACT paragraph, so a blank line still separates it from ``### `records` ``.

  EXACT:
  ```
  **Where the slots live (owner, 2026-11-30, D25):** the slots are kept in `store.keys`, a JSON file beside `store.db`, not in the database. They must be read before the database key exists, and adding or replacing a slot must leave every database page unchanged (FR-055). The file holds `format_version` (1), the `store_id` (which names the keychain entry before the store is open) and one entry per slot with the fields above. `wrapped_data_key` is the 32-byte ciphertext followed by the 16-byte tag (96 hex characters), and `wrap_nonce` is 24 random bytes (48 hex characters). Each wrap's associated data is `meep/key-slot/v1`, then the 16 raw bytes of `store_id`, then the method's name, so a slot cannot be moved to another store or method. Nothing in the file is secret on its own.
  ```
- **S3.2** At the end of `docs/decisions/FOUND-12.md` (F6), add one blank line and then the EXACT line.

  EXACT:
  ```
  - **Implementation note 2026-11-30 (T148, T149; owner D25):** the slots live in `store.keys` beside `store.db` (data-model.md key_slots). `crates/meep-storage/src/slots.rs` seals and opens them with XChaCha20-Poly1305. v1.0 has no public way to add or replace a slot; the crate-internal rewrap exists only so the FR-055 rule is tested.
  ```
- **S3.3** In `specs/002-foundation/tasks.md`, insert the EXACT line right after the T044 line (F7). Then change `- [ ] T148 ` to `- [x] T148 ` and `- [ ] T149 ` to `- [x] T149 ` at the start of those lines. Leave T044 unticked: its format-version part comes with T051.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** the key_slots part of this task (the `wrapped_data_key` and `wrap_nonce` formats, a fresh nonce on every wrap) is tested in `tests/key_slots.rs` (T148). The store_header fields are covered by `tests/store_core.rs` (T023), and the refusal of a newer format version comes with T051.
  ```
- **S3.4** Commit S3 as one commit citing 002:T148, T149, T044, FOUND-12 and D25.

## S4. Accept when

- **S4.1** Run from the repo root on the committed tree:
  ```
  export MEEP_ALLOW_TEST_FEATURES=1
  test "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-storage/Cargo.toml crates/meep-storage/src/keychain.rs crates/meep-storage/src/lib.rs crates/meep-storage/src/slots.rs crates/meep-storage/tests/key_slots.rs docs/decisions/FOUND-12.md docs/directives/Meep-Directive-ORC_2026-11-30_0213-CT.md specs/002-foundation/data-model.md specs/002-foundation/tasks.md " \
  && test "$(git diff origin/main...HEAD -- Cargo.lock | grep -cE '^[-+] ')" = "2" \
  && cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && for f in "" "--features plaintext-test-store" "--features in-memory-key-store" "--features failpoints"; do cargo clippy -p meep-storage --all-targets $f -- -D warnings || exit 1; done \
  && cargo test -p meep-storage --test key_slots \
  && cargo test -p meep-storage --lib slots \
  && cargo test --workspace \
  && for f in plaintext-test-store in-memory-key-store failpoints; do cargo test -p meep-storage --features $f || exit 1; done \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
  Report the `key_slots` result (8 passed) and the `slots` unit result (1 passed).
- **S4.2 Two-sided:** on `origin/main`, `test -f crates/meep-storage/src/slots.rs` fails and `grep -c 'store.keys' specs/002-foundation/data-model.md` prints `0`. Report both, and the S1.2 error line.
- **Hint H1:** `jq` is missing on the owner's machine, so `check-forbid-unsafe.sh` and `check-release-features.sh` pass locally without checking anything; report that and rely on the CI jobs. `check-release-features.sh` needs Strawberry Perl first on `PATH`; if the vendored OpenSSL build fails under Git Bash's perl, rely on the CI `release-features` job and say so. Use a short `CARGO_TARGET_DIR` if a path-length error appears.
- **Stop if:** any `key_slots` or `slots` test fails, `Cargo.lock` changes beyond the two lines, or `check-sec05.sh` fails.

## S5. Finish

- **S5.1** Push. Open a draft PR titled `Foundation: key slots, one wrapped data key per unlock method (002:T148, T149; FR-055, FOUND-12, D25)`. The body lists this directive's IDs with their output, the S1.2 failing line, the S4.2 results, the owner's D25 answer as the dispatch prompt gives it, and any deviations.
- **S5.2** Wait for `all-green`, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- `startup.rs`: store creation and opening through the slots, the keychain write, showing the recovery key once, the fresh keychain key after a recovery open, and the format-version refusal (T051, T052).
- Any public way to add or replace an unlock method (FOUND-02 item 3).
- Crash tests of slot creation (later, with T051).
