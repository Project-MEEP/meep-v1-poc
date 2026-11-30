# Meep-Directive-ORC_2026-11-29_2339-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-os-keystore` off `main`: the operating-system key store (002:T046 tests, T048 code) |
| Expected head | `main` at `8f484de` (#64 merged), or later. PR #65 (T026/T027 guard) may merge first; it was prototyped in both orders with this directive (no conflicts, identical trees). If `main` has moved, run `git diff --name-only 8f484de origin/main`. Continue unless one of `crates/meep-storage/src/keychain.rs`, `crates/meep-storage/Cargo.toml`, `crates/meep-storage/tests/key_store_double.rs`, `crates/meep-storage/tests/keyring_spike.rs` or `docs/decisions/PLAN-15.md` changed, or an anchor named below doesn't match; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner gave the go for wave 1 on 2026-11-29 ("go wave"). Owner decision **D21-A** (2026-11-29, recorded in PLAN-15 by #62) sets the Windows persistence: `Local`, not `Enterprise`.

**Orchestrator choices (reversible, H-01), told to the owner in the merge ask:**
1. **Service name `meep`**, with the store's `store_id` as the entry's user name. `KEYCHAIN_SERVICE` is public and pinned by a test. Changing it after release would orphan existing entries.
2. **No new error code.** Every platform failure, and an entry that doesn't hold exactly 32 bytes, maps to the existing `Error::StoreOpenFailed { cause: Cause::None }` (`E-STORE-OPEN-FAILED`, message `store-unreadable`). The keychain is used only while a store is created or opened. The platform error is dropped because it can carry text (ERR-01 item 3). A missing entry is `Ok(None)`. T052 wires the lost-key outcomes to their own messages. This also keeps the PR out of `errors.rs`, which #65 edits.
3. **`OsKeyStore::for_service`** lets tests use the synthetic service `meep-test-T046`, so they never touch a real store's entry.
4. **Shared rules.** The six `KeyStore` rule functions move from `tests/key_store_double.rs` into `tests/key_store_rules/mod.rs`, so the double and the OS keychain run the same checks, as the #57 file intended.
5. **CI.** One step in each of `build-windows` and `build-macos` runs the ignored keychain tests, as T046 asks. The step goes right after `cargo build --workspace --all-targets`. It needs no `MEEP_ALLOW_TEST_FEATURES`: it turns on no test feature and never opens a store.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_2339-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the A6 report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text. Everything outside an EXACT block is instruction, not content. Each EXACT block is indented two spaces inside its fence; drop those two spaces.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). No local paths in any file, commit, PR title, PR body or comment; use `<repo>` instead. Make all PR body edits in one save.
- Don't install anything.
- **Keychain safety:** the ignored tests write entries under the synthetic service `meep-test-T046` only, and delete them when they end. Run them only as S4 says. Never read, list or print any other Credential Manager or keychain entry.

## Verified facts (orchestrator, `main` at `8f484de`, 2026-11-29 23:39 CT)

- F1. `crates/meep-storage/src/keychain.rs` defines `KeychainKey`, the `KeyStore` trait and, behind `in-memory-key-store`, `InMemoryKeyStore`. Its only `meep_core::errors` import line is `use meep_core::errors::Error;`. The line `#[cfg(feature = "in-memory-key-store")]` occurs twice; the first one is right before `pub use in_memory::InMemoryKeyStore;`.
- F2. `crates/meep-storage/Cargo.toml` has `keyring = "4.2.0"` under `[dependencies]` and ends with a `[dev-dependencies]` section that holds only `keyring-core = "1.1.0"`, under a one-line comment about the keyring spike. Moving `keyring-core` leaves `Cargo.lock` unchanged.
- F3. `keyring` 4.2.0's `v1` registers the platform store on first use of `keyring::Entry::store_status()`. On Windows, `Local` persistence needs `keyring_core::Entry::new_with_modifiers` (PLAN-15 spike result).
- F4. In `.github/workflows/ci.yml`, the line `        run: cargo build --workspace --all-targets` occurs exactly twice, in `build-windows` and `build-macos`. That's still true with #65 merged, because #65 adds its env blocks after the `cargo test` run lines.
- F5. `tasks.md` has `- [ ] T046 ` and `- [ ] T048 ` at the start of the T046 and T048 lines. The wave-1 lock PR (T045, T047) ticks the adjacent lines; if `tasks.md` conflicts, merge `main` in and keep both sides.
- F6. **Prototype (Windows 11, applied to `8f484de`):**
  - **S1 only:** `os_keystore` fails to compile on the unresolved imports `KEYCHAIN_SERVICE` and `OsKeyStore`, and `key_store_double` passes, 7 of 7.
  - **Full tree:** `os_keystore` default run gives 1 passed, 8 ignored; the `--ignored` run gives 8 passed, with 0 `meep-test-T046` entries before and after.
  - **Mutation:** with the `Local` modifier removed, the Windows persistence test fails (`"Enterprise"` against `"Local"`).
  - **Lints and tests:** fmt clean; clippy `-D warnings` clean on the workspace and on meep-storage with no features and each of its 3 features; `cargo test --workspace` 138 passed, 0 failed.
  - **Scripts:** every `check-*.sh` and `guard.sh` exit 0.
  - **Merge with #65:** both orders merge cleanly into identical trees, and the keychain step passes there without the env variable.

---

## S0. Record

- **S0.1** Create branch `feat/002-os-keystore` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_2339-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_2339-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T046), before the code

- **S1.1** Create `crates/meep-storage/tests/key_store_rules/mod.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The `KeyStore` rules every implementation holds (FR-005, PLAN-15, FOUND-07, FOUND-12): the
  //! in-memory double (`key_store_double.rs`) and the operating-system keychain (`os_keystore.rs`)
  //! run the same generic checks. Each test target includes this with `mod key_store_rules;`.
  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::ids::StoreId;
  use meep_storage::keychain::{KeyStore, KeychainKey};

  pub fn key(b: u8) -> KeychainKey {
      KeychainKey::from_bytes([b; 32])
  }

  pub fn round_trip<K: KeyStore>(ks: &K, id: &StoreId) {
      ks.set(id, &key(0x31)).unwrap();
      let got = ks.get(id).unwrap().expect("set entry is there");
      assert!(got.ct_eq(&key(0x31)));
  }

  pub fn never_set_is_none<K: KeyStore>(ks: &K, id: &StoreId) {
      assert!(ks.get(id).unwrap().is_none());
  }

  pub fn set_replaces<K: KeyStore>(ks: &K, id: &StoreId) {
      ks.set(id, &key(0x31)).unwrap();
      ks.set(id, &key(0x32)).unwrap();
      let got = ks.get(id).unwrap().expect("entry is there");
      assert!(got.ct_eq(&key(0x32)));
      assert!(!got.ct_eq(&key(0x31)));
  }

  pub fn delete_removes<K: KeyStore>(ks: &K, id: &StoreId) {
      ks.set(id, &key(0x31)).unwrap();
      ks.delete(id).unwrap();
      assert!(ks.get(id).unwrap().is_none());
  }

  pub fn delete_missing_is_ok<K: KeyStore>(ks: &K, id: &StoreId) {
      ks.delete(id).unwrap();
  }

  pub fn entries_are_separate<K: KeyStore>(ks: &K, a: &StoreId, b: &StoreId) {
      ks.set(a, &key(0x41)).unwrap();
      ks.set(b, &key(0x42)).unwrap();
      ks.delete(a).unwrap();
      assert!(ks.get(a).unwrap().is_none());
      assert!(
          ks.get(b)
              .unwrap()
              .expect("b is untouched")
              .ct_eq(&key(0x42))
      );
  }
  ```
- **S1.2** Replace the whole content of `crates/meep-storage/tests/key_store_double.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The `KeyStore` rules, held by the in-memory double (FR-005, PLAN-15, FOUND-07, FOUND-12). The
  //! rules live in `key_store_rules/`, so the operating-system keychain (`os_keystore.rs`, T046)
  //! runs the same checks.
  #![cfg(feature = "in-memory-key-store")]

  mod key_store_rules;

  use key_store_rules::*;
  use meep_core::ids::StoreId;
  use meep_storage::keychain::InMemoryKeyStore;

  // FR-005, PLAN-15: a key that is set can be read back.
  #[test]
  fn a_key_that_is_set_is_read_back() {
      round_trip(&InMemoryKeyStore::new(), &StoreId::new());
  }

  // PLAN-15: an entry that was never set reads as absent, not as an error.
  #[test]
  fn an_entry_never_set_reads_as_none() {
      never_set_is_none(&InMemoryKeyStore::new(), &StoreId::new());
  }

  // FOUND-12: setting a new wrapping key replaces the old one.
  #[test]
  fn set_replaces_the_key_held_for_a_store() {
      set_replaces(&InMemoryKeyStore::new(), &StoreId::new());
  }

  // FR-015, PLAN-16: a deleted entry reads as absent.
  #[test]
  fn a_deleted_entry_reads_as_none() {
      delete_removes(&InMemoryKeyStore::new(), &StoreId::new());
  }

  // PLAN-16: deleting an entry that is not there succeeds, so a retried delete is safe.
  #[test]
  fn deleting_a_missing_entry_succeeds() {
      delete_missing_is_ok(&InMemoryKeyStore::new(), &StoreId::new());
  }

  // data-model.md store_header.store_id: each store has its own entry.
  #[test]
  fn entries_for_different_stores_are_separate() {
      entries_are_separate(&InMemoryKeyStore::new(), &StoreId::new(), &StoreId::new());
  }

  // FR-003: a keychain key never shows in debug output.
  #[test]
  fn a_keychain_key_never_shows_in_debug_output() {
      assert_eq!(format!("{:?}", key(0x42)), "KeychainKey(<redacted>)");
  }
  ```
- **S1.3** Create `crates/meep-storage/tests/os_keystore.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! `OsKeyStore` against the operating system's keychain (002:T046; FR-005, PLAN-15, FOUND-07,
  //! FOUND-12). It runs the same `KeyStore` rules as the in-memory double, plus what only the real
  //! keychain can show. It replaces the T035 spike.
  //!
  //! The keychain tests are ignored by default, because the Linux runner has no keychain service.
  //! The Windows and macOS CI jobs run them with
  //! `cargo test -p meep-storage --test os_keystore -- --ignored --test-threads=1`.
  //! They use the synthetic service name `meep-test-T046` and random store ids, and delete every
  //! entry they make, even when an assertion fails.

  mod key_store_rules;

  use key_store_rules::*;
  use meep_core::ids::StoreId;
  use meep_storage::keychain::{KEYCHAIN_SERVICE, KeyStore, OsKeyStore};

  /// A synthetic service name. No real store uses it.
  const SERVICE: &str = "meep-test-T046";

  fn os() -> OsKeyStore {
      OsKeyStore::for_service(SERVICE)
  }

  /// Random store ids whose entries are deleted when dropped, so a failed assertion leaves nothing
  /// behind in the keychain.
  struct Ids(Vec<StoreId>);

  impl Ids {
      fn new(n: usize) -> Ids {
          Ids((0..n).map(|_| StoreId::new()).collect())
      }
  }

  impl Drop for Ids {
      fn drop(&mut self) {
          for id in &self.0 {
              let _ = os().delete(id);
              if keyring::Entry::store_status().is_ok()
                  && let Ok(entry) = keyring_core::Entry::new(SERVICE, &id.to_string())
              {
                  let _ = entry.delete_credential();
              }
          }
      }
  }

  // PLAN-15: the real entries are named under the service `meep` (data-model.md store_header.store_id
  // names the entry). Not ignored: it touches no keychain.
  #[test]
  fn the_real_service_name_is_meep() {
      assert_eq!(KEYCHAIN_SERVICE, "meep");
  }

  // FR-005, PLAN-15: a key that is set can be read back.
  #[test]
  #[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
  fn a_key_that_is_set_is_read_back() {
      let ids = Ids::new(1);
      round_trip(&os(), &ids.0[0]);
  }

  // PLAN-15: an entry that was never set reads as absent, not as an error.
  #[test]
  #[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
  fn an_entry_never_set_reads_as_none() {
      let ids = Ids::new(1);
      never_set_is_none(&os(), &ids.0[0]);
  }

  // FOUND-12: setting a new wrapping key replaces the old one.
  #[test]
  #[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
  fn set_replaces_the_key_held_for_a_store() {
      let ids = Ids::new(1);
      set_replaces(&os(), &ids.0[0]);
  }

  // FR-015, PLAN-16: a deleted entry reads as absent.
  #[test]
  #[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
  fn a_deleted_entry_reads_as_none() {
      let ids = Ids::new(1);
      delete_removes(&os(), &ids.0[0]);
  }

  // PLAN-16: deleting an entry that is not there succeeds, so a retried delete is safe.
  #[test]
  #[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
  fn deleting_a_missing_entry_succeeds() {
      let ids = Ids::new(1);
      delete_missing_is_ok(&os(), &ids.0[0]);
  }

  // data-model.md store_header.store_id: each store has its own entry.
  #[test]
  #[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
  fn entries_for_different_stores_are_separate() {
      let ids = Ids::new(2);
      entries_are_separate(&os(), &ids.0[0], &ids.0[1]);
  }

  // FOUND-12, ERR-01: an entry that does not hold exactly 32 bytes is refused with an error, never
  // returned as a key and never a panic.
  #[test]
  #[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
  fn an_entry_of_the_wrong_length_is_refused() {
      let ids = Ids::new(1);
      assert!(keyring::Entry::store_status().is_ok());
      let entry = keyring_core::Entry::new(SERVICE, &ids.0[0].to_string()).expect("create the entry");
      entry.set_secret(&[0x5a; 16]).expect("store 16 bytes");
      assert!(os().get(&ids.0[0]).is_err());
  }

  // Owner decision D21-A (PLAN-15, FR-005): on Windows the key is written with `Local`
  // persistence, so it never roams to the owner's logon sessions on other computers.
  #[cfg(windows)]
  #[test]
  #[ignore = "touches the Windows Credential Manager; run in the Windows CI job"]
  fn windows_writes_the_key_with_local_persistence() {
      let ids = Ids::new(1);
      os().set(&ids.0[0], &key(0x51)).expect("store the key");
      assert!(keyring::Entry::store_status().is_ok());
      let entry = keyring_core::Entry::new(SERVICE, &ids.0[0].to_string()).expect("open the entry");
      let attributes = entry.get_attributes().expect("read the attributes");
      assert_eq!(attributes["persistence"], "Local");
  }
  ```
- **S1.4** Delete `crates/meep-storage/tests/keyring_spike.rs` with `git rm`. T046 replaces it, as its own header says.
- Commit S1 as one commit. The message cites 002:T046, FR-005, PLAN-15 and FOUND-12.
- **Accept when (tests fail first):**
  ```
  cargo test -p meep-storage --test os_keystore --no-run 2>&1 | grep -q 'unresolved imports `meep_storage::keychain::KEYCHAIN_SERVICE`, `meep_storage::keychain::OsKeyStore`' \
  && cargo test -p meep-storage --features in-memory-key-store --test key_store_double 2>&1 | grep -q 'test result: ok. 7 passed'
  ```
  Report the compile error line.

## S2. The OS key store (T048)

- **S2.1** In `crates/meep-storage/Cargo.toml`, insert the EXACT lines right after the line `keyring = "4.2.0"`.

  EXACT:
  ```
  # Windows keychain entries are written with `Local` persistence (owner D21-A, PLAN-15, T048).
  keyring-core = "1.1.0"
  ```
- **S2.2** In the same file, delete these four lines at the end, starting with the blank line before them, so that the file ends with the line `required-features = ["failpoints"]`:
  ```

  # The keyring spike reads a credential's persistence through keyring-core (T035, PLAN-15).
  [dev-dependencies]
  keyring-core = "1.1.0"
  ```
  - **Stop if** `Cargo.lock` changes.
- **S2.3** In `crates/meep-storage/src/keychain.rs`, change the line `use meep_core::errors::Error;` to `use meep_core::errors::{Cause, Error};`. Change nothing else on that line.
- **S2.4** In the same file, insert the EXACT text, followed by one blank line, right before the first line `#[cfg(feature = "in-memory-key-store")]`, the one directly above `pub use in_memory::InMemoryKeyStore;`. After the edit, the closing `}` of `pub trait KeyStore`, one blank line, this text, one blank line and that `#[cfg(...)]` line follow each other.

  EXACT:
  ```
  /// The keychain service name of every real store's entry; the entry's user name is the store's
  /// `store_id` (data-model.md store_header.store_id, PLAN-15). Permanent once shipped: changing it
  /// would orphan every existing entry.
  pub const KEYCHAIN_SERVICE: &str = "meep";

  /// The operating system's keychain, through `keyring` 4.2.0 (T048; FR-005, PLAN-15, FOUND-12):
  /// the Windows Credential Manager, the macOS login keychain, or the Secret Service on Linux.
  /// On Windows the entry is written with `Local` persistence, so it never roams to the owner's
  /// logon sessions on other computers (owner decision D21-A).
  ///
  /// Every platform failure maps to `Error::StoreOpenFailed` with a content-free cause, because
  /// the keychain is read and written only while a store is created or opened. A missing entry is
  /// `Ok(None)`, not an error.
  pub struct OsKeyStore {
      service: &'static str,
  }

  impl OsKeyStore {
      /// The keychain every real store uses.
      pub fn new() -> OsKeyStore {
          OsKeyStore::for_service(KEYCHAIN_SERVICE)
      }

      /// The same keychain under another service name, so tests never touch a real store's entry.
      pub fn for_service(service: &'static str) -> OsKeyStore {
          OsKeyStore { service }
      }

      fn entry(&self, store_id: &StoreId) -> Result<keyring_core::Entry, Error> {
          // `keyring`'s `v1` feature picks and registers the platform store on first use.
          if keyring::Entry::store_status().is_err() {
              return Err(keychain_failed());
          }
          let user = store_id.to_string();
          #[cfg(windows)]
          let entry = {
              let modifiers = std::collections::HashMap::from([("persistence", "Local")]);
              keyring_core::Entry::new_with_modifiers(self.service, &user, &modifiers)
          };
          #[cfg(not(windows))]
          let entry = keyring_core::Entry::new(self.service, &user);
          entry.map_err(|_| keychain_failed())
      }
  }

  impl Default for OsKeyStore {
      fn default() -> OsKeyStore {
          OsKeyStore::new()
      }
  }

  // The platform error is dropped: it can carry text, and nothing about a keychain failure may
  // reach the owner or the logs except the code (ERR-01 item 3).
  fn keychain_failed() -> Error {
      Error::StoreOpenFailed { cause: Cause::None }
  }

  impl KeyStore for OsKeyStore {
      fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
          match self.entry(store_id)?.get_secret() {
              Ok(secret) => {
                  let secret = Zeroizing::new(secret);
                  let bytes: [u8; 32] = secret
                      .as_slice()
                      .try_into()
                      .map_err(|_| keychain_failed())?;
                  Ok(Some(KeychainKey::from_bytes(bytes)))
              }
              Err(keyring_core::Error::NoEntry) => Ok(None),
              Err(_) => Err(keychain_failed()),
          }
      }

      fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
          self.entry(store_id)?
              .set_secret(key.0.as_slice())
              .map_err(|_| keychain_failed())
      }

      fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
          match self.entry(store_id)?.delete_credential() {
              Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
              Err(_) => Err(keychain_failed()),
          }
      }
  }
  ```
- Commit S2 as one commit. The message cites 002:T048, D21-A, FR-005, PLAN-15 and FOUND-12.

## S3. CI and records

- **S3.1** In `.github/workflows/ci.yml`, insert the EXACT lines right after each of the two lines whose whole text is `        run: cargo build --workspace --all-targets` (jobs `build-windows` and `build-macos`). Change nothing else.
  - **Stop if** that line doesn't occur exactly twice.

  EXACT:
  ```
        - if: hashFiles('Cargo.toml') != ''
          # The OS keychain tests (T046, PLAN-15); ignored elsewhere, since Linux runners have no keychain.
          run: cargo test -p meep-storage --test os_keystore -- --ignored --test-threads=1
  ```
- **S3.2** At the end of `docs/decisions/PLAN-15.md`, add one blank line and then exactly the EXACT line.

  EXACT:
  ```
  - **Implementation note 2026-11-29 (orchestrator, reversible; T046, T048):** `OsKeyStore` names each entry with the service `meep` and the store's `store_id` as the user, writes it with `Local` persistence on Windows (D21-A), and maps every platform failure to `E-STORE-OPEN-FAILED` with no cause, because the keychain is read and written only while a store is created or opened. `crates/meep-storage/tests/os_keystore.rs` replaces the T035 spike file and runs the same `KeyStore` rules as the in-memory double; its keychain tests run in the `build-windows` and `build-macos` CI jobs.
  ```
- **S3.3** In `specs/002-foundation/tasks.md`, change `- [ ] T046 ` to `- [x] T046 ` and `- [ ] T048 ` to `- [x] T048 `, at the start of those two lines. Change nothing else.
- Commit S3 as one commit. The message cites 002:T046, T048 and PLAN-15.

## S4. Accept when

- **S4.1** Run from the repo root on the finished branch, with `MEEP_ALLOW_TEST_FEATURES=1` exported (needed once #65 is on `main`):
  ```
  export MEEP_ALLOW_TEST_FEATURES=1
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && for f in "" "--features plaintext-test-store" "--features in-memory-key-store" "--features failpoints"; do cargo clippy -p meep-storage --all-targets $f -- -D warnings || exit 1; done \
  && cargo test --workspace \
  && cargo test -p meep-storage --test os_keystore 2>&1 | grep -q 'test result: ok. 1 passed; 0 failed; 8 ignored' \
  && test "$(grep -c '^        run: cargo test -p meep-storage --test os_keystore -- --ignored --test-threads=1$' .github/workflows/ci.yml)" = 2 \
  && grep -q '^keyring-core = "1.1.0"$' crates/meep-storage/Cargo.toml \
  && ! grep -q '^\[dev-dependencies\]' crates/meep-storage/Cargo.toml \
  && test ! -e crates/meep-storage/tests/keyring_spike.rs \
  && git diff --quiet origin/main -- Cargo.lock \
  && grep -q '^- \[x\] T046 ' specs/002-foundation/tasks.md && grep -q '^- \[x\] T048 ' specs/002-foundation/tasks.md \
  && tail -n 1 docs/decisions/PLAN-15.md | grep -q '^- \*\*Implementation note 2026-11-29 (orchestrator, reversible; T046, T048):\*\*' \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- **S4.2 The keychain run, by hand on Windows.** Count first, run, then count again. Print only the two counts and the test summary lines. Report all three.
  ```
  powershell -NoProfile -Command "@(cmdkey /list | Select-String -SimpleMatch 'meep-test-T046').Count"
  cargo test -p meep-storage --test os_keystore -- --ignored --test-threads=1
  powershell -NoProfile -Command "@(cmdkey /list | Select-String -SimpleMatch 'meep-test-T046').Count"
  ```
  - Expect `0`, then `8 passed; 0 failed`, then `0`.
  - **Stop if** the second count isn't `0`. Report it, and don't try to delete entries by hand.
- **S4.3 Two-sided:** on `origin/main`, `crates/meep-storage/tests/os_keystore.rs` doesn't exist and `grep -c os_keystore .github/workflows/ci.yml` prints `0`. Report both.
- **S4.4 CI:** for the `os_keystore -- --ignored` step, the `build-windows` log shows `test result: ok. 8 passed` and the `build-macos` log shows `test result: ok. 7 passed`, because the Windows-only persistence test isn't compiled on macOS. Quote both lines in the PR body.
  - **Stop if** the keychain step fails in either job, for example because a hosted runner has no unlocked keychain or no credential access. Report the log lines; don't add setup steps or mark tests ignored.
- **Hint H1:** `jq` is missing on the owner's machine, so `check-forbid-unsafe.sh` and `check-release-features.sh` pass there without checking anything. If the vendored OpenSSL release build fails under Git Bash's perl, put Strawberry Perl first on `PATH`, or rely on the CI `release-features` job and say so. If a build fails on path length, set a short `CARGO_TARGET_DIR`.

## S5. Finish

- **S5.1** Push. Open a draft PR titled `Foundation: OS key store with Local persistence on Windows (002:T046, T048; D21-A, PLAN-15)`. In one body save, list this directive's IDs with their output, the S4.2 counts, the S4.3 results and the orchestrator choices above.
- **S5.2** Wait for `all-green`, keeping your turn going and polling every 60 seconds. Then add the S4.4 lines in a single body edit, and stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- `key_slots` and the rework of `keychain.rs` for per-method wrapped copies (T149).
- Wiring `OsKeyStore` into store creation and opening (T051), and the lost-key messages (T052).
- A dedicated keychain error code.
