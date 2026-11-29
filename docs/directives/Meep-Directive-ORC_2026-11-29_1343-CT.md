# Meep-Directive-ORC_2026-11-29_1343-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-key-store` off `main`: spec 002 T024 (tests) and T025 (`KeyStore` trait and the test-only `InMemoryKeyStore`) |
| Expected head | `main` at `695996a` (#55 merged). If `main` has moved, run `git diff --name-only 695996a origin/main`. Continue only if none of the files this directive names changed; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** none needed. T024 and T025 carry out Confirmed decisions PLAN-15 (its analysis fix names `KeyStore`, `OsKeyStore` and a test-only `InMemoryKeyStore`), FOUND-07 and FOUND-12. The orchestrator settles the shape below as reversible choices (H-01), and the owner sees them in the merge ask:
- the entry is named by `StoreId` (data-model.md store_header.store_id)
- a missing entry is `Ok(None)`
- `set` replaces any existing key, and deleting a missing entry is `Ok(())`
- the trait has no `Send` or `Sync` bound
- the in-memory double uses `RefCell`, so it needs no lock that could be poisoned (ERR-01 item 1)
- no new `Error` variant or diagnostic code; the operating-system keychain's failures are T048's to map

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_1343-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, wait for Codex's code and security reviews and handle every thread: fix a finding only if the fix is under 20 lines and has a test; otherwise answer the thread and stop. Every thread must end up fixed or answered; confirm with the GraphQL `reviewThreads` count and report it. Then send the A6 report.
- **Keep your turn going while you wait for CI or Codex: poll every 60 seconds.** Never end your turn while saying you are waiting.
- Tests first. The S1 test commit comes before the S2 code, and its message says it fails to compile.
- Before using any new name, test name or ID, check that it isn't already taken.
- **EXACT** blocks land verbatim. Land them with the Write or Edit tool, never through shell command text.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing, and on any Stop-if.
- Test-name checks pair `grep` with `cargo test`, because `cargo test` passes when no test matches.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A). Synthetic data only.
- **No local paths** in any file, commit, PR title, PR body or comment; use `<repo>`. CI's SEC-06 guard scans the PR title and body, and every body edit re-runs CI, so make body edits in one save.
- Don't install anything. If `scripts/check-windows-prereqs.ps1` reports a missing prerequisite, stop and report.
- **History note:** `main` was rewritten on 2026-11-28 (owner decision D14-A). Branch only from the current `origin/main`.

## Verified facts (orchestrator, `main` at `695996a`, 2026-11-29 13:43 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `specs/002-foundation/tasks.md` lines 65-66 are T024 and T025, both `- [ ]`. T048 (line 105) adds `OsKeyStore` later, for "the keychain slot's wrapping key (FOUND-12), the entry named by data-model.md store_header.store_id".
- F2. `crates/meep-storage`:
  - `Cargo.toml` line 34 already declares the feature `in-memory-key-store = []`, and line 20 has `subtle = "2"`. It also depends on `zeroize` and `meep-core`.
  - `src/lib.rs` line 4 is `pub mod store;`, its only module.
  - `src/store.rs` lines 46-61: `DbKey(Zeroizing<[u8; 32]>)`, with `from_bytes` and a manual `Debug` that prints `DbKey(<redacted>)`. Line 491 is the `#[used] static PLAINTEXT_TEST_STORE_MARKER` pattern.
- F3. `.github/scripts/check-release-features.sh` line 7 already lists the marker `MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE`, and line 6 lists the feature, so no script change is needed.
- F4. `meep_core::ids::StoreId` is `Copy`, `Eq` and `Hash` (`crates/meep-core/src/ids.rs` lines 14-17), so it can key a map. `meep_core::errors::Error::StoreFailed { cause }` and `Cause::None` exist.
- F5. ERR-01 item 1: storage code never uses `PoisonError::into_inner`, and product code may not `unwrap`, `expect` or `panic`. Test files allow `unwrap` and `expect` in helpers with `#![allow(clippy::unwrap_used, clippy::expect_used)]`, as `tests/store_core.rs` line 5 does.
- F6. CI's `unit` job (`.github/workflows/ci.yml` lines 73-76) runs `cargo test --workspace`, then `cargo test -p meep-storage --features plaintext-test-store`. Nothing runs the `in-memory-key-store` tests yet.
- F7. None of the names `KeyStore`, `KeychainKey`, `InMemoryKeyStore`, `keychain.rs`, `key_store_double.rs` or `IN_MEMORY_KEY_STORE_MARKER`, nor the S1 test names, exist on `main`.
- F8. **Prototype by the orchestrator** on a copy of `695996a`, with exactly the S1 and S2 files below:
  - 7 of 7 tests pass with the feature
  - `cargo fmt --check` passes, and `cargo clippy --all-targets -D warnings` passes with and without the feature
  - `check-sec05.sh` and `check-logging.sh` are clean
  - the marker is in the debug `libmeep_storage.rlib` with the feature (2 hits) and absent without it

**Hint, not a fact:** H1. A local `cargo build --release` of this crate failed on the orchestrator's PC in vendored OpenSSL's build script, which has nothing to do with this change. So the release-artifact marker check is left to CI's `release-features` job, and S2's local check uses a debug build.

---

## S0. Record

- **S0.1** Create branch `feat/002-key-store` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_1343-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_1343-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T024)

- **S1.1** Create `crates/meep-storage/tests/key_store_double.rs` with exactly the EXACT content. Each rule is a generic function, so T048 can run the same rules against `OsKeyStore`.

  EXACT:
  ```
  //! The `KeyStore` rules, held by the in-memory double and, from T048, by the operating-system
  //! keychain (FR-005, PLAN-15, FOUND-07, FOUND-12). Each rule is a generic function so the OS
  //! implementation can run the same checks.
  #![cfg(feature = "in-memory-key-store")]
  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::ids::StoreId;
  use meep_storage::keychain::{InMemoryKeyStore, KeyStore, KeychainKey};

  fn key(b: u8) -> KeychainKey {
      KeychainKey::from_bytes([b; 32])
  }

  fn round_trip<K: KeyStore>(ks: &K) {
      let id = StoreId::new();
      ks.set(&id, &key(0x31)).unwrap();
      let got = ks.get(&id).unwrap().expect("set entry is there");
      assert!(got.ct_eq(&key(0x31)));
  }

  fn never_set_is_none<K: KeyStore>(ks: &K) {
      assert!(ks.get(&StoreId::new()).unwrap().is_none());
  }

  fn set_replaces<K: KeyStore>(ks: &K) {
      let id = StoreId::new();
      ks.set(&id, &key(0x31)).unwrap();
      ks.set(&id, &key(0x32)).unwrap();
      let got = ks.get(&id).unwrap().expect("entry is there");
      assert!(got.ct_eq(&key(0x32)));
      assert!(!got.ct_eq(&key(0x31)));
  }

  fn delete_removes<K: KeyStore>(ks: &K) {
      let id = StoreId::new();
      ks.set(&id, &key(0x31)).unwrap();
      ks.delete(&id).unwrap();
      assert!(ks.get(&id).unwrap().is_none());
  }

  fn delete_missing_is_ok<K: KeyStore>(ks: &K) {
      ks.delete(&StoreId::new()).unwrap();
  }

  fn entries_are_separate<K: KeyStore>(ks: &K) {
      let (a, b) = (StoreId::new(), StoreId::new());
      ks.set(&a, &key(0x41)).unwrap();
      ks.set(&b, &key(0x42)).unwrap();
      ks.delete(&a).unwrap();
      assert!(ks.get(&a).unwrap().is_none());
      assert!(
          ks.get(&b)
              .unwrap()
              .expect("b is untouched")
              .ct_eq(&key(0x42))
      );
  }

  // FR-005, PLAN-15: a key that is set can be read back.
  #[test]
  fn a_key_that_is_set_is_read_back() {
      round_trip(&InMemoryKeyStore::new());
  }

  // PLAN-15: an entry that was never set reads as absent, not as an error.
  #[test]
  fn an_entry_never_set_reads_as_none() {
      never_set_is_none(&InMemoryKeyStore::new());
  }

  // FOUND-12: setting a new wrapping key replaces the old one.
  #[test]
  fn set_replaces_the_key_held_for_a_store() {
      set_replaces(&InMemoryKeyStore::new());
  }

  // FR-015, PLAN-16: a deleted entry reads as absent.
  #[test]
  fn a_deleted_entry_reads_as_none() {
      delete_removes(&InMemoryKeyStore::new());
  }

  // PLAN-16: deleting an entry that is not there succeeds, so a retried delete is safe.
  #[test]
  fn deleting_a_missing_entry_succeeds() {
      delete_missing_is_ok(&InMemoryKeyStore::new());
  }

  // data-model.md store_header.store_id: each store has its own entry.
  #[test]
  fn entries_for_different_stores_are_separate() {
      entries_are_separate(&InMemoryKeyStore::new());
  }

  // FR-003: a keychain key never shows in debug output.
  #[test]
  fn a_keychain_key_never_shows_in_debug_output() {
      assert_eq!(format!("{:?}", key(0x42)), "KeychainKey(<redacted>)");
  }
  ```
- **S1.2** Commit S1.1 alone. The message says the tests fail to compile until T025.
- **Accept when** (after S2):
  ```
  for t in a_key_that_is_set_is_read_back an_entry_never_set_reads_as_none set_replaces_the_key_held_for_a_store a_deleted_entry_reads_as_none deleting_a_missing_entry_succeeds entries_for_different_stores_are_separate a_keychain_key_never_shows_in_debug_output; do grep -q "fn $t" crates/meep-storage/tests/key_store_double.rs || { echo "missing $t"; exit 1; }; done \
  && cargo test -p meep-storage --features in-memory-key-store --test key_store_double 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 7 passed'
  ```

## S2. Trait and in-memory double (T025)

- **S2.1** Create `crates/meep-storage/src/keychain.rs` with exactly the EXACT content.

  EXACT:
  ```
  //! Access to the keychain slot's wrapping key (FOUND-12, PLAN-15, FR-005). Every implementation
  //! goes through the `KeyStore` trait: the operating-system keychain (`OsKeyStore`, T048) and, for
  //! tests on machines without a keychain, `InMemoryKeyStore` behind the test-only
  //! `in-memory-key-store` feature (FOUND-07). Nothing here logs, prints or returns key bytes.

  use meep_core::errors::Error;
  use meep_core::ids::StoreId;
  use std::fmt;
  use subtle::ConstantTimeEq;
  use zeroize::Zeroizing;

  /// The keychain slot's 256-bit wrapping key (data-model.md key_slots, FOUND-12). It is wiped when
  /// dropped, cannot be copied, cloned, printed or serialized, and its `Debug` output never shows
  /// the bytes.
  pub struct KeychainKey(Zeroizing<[u8; 32]>);

  impl KeychainKey {
      pub fn from_bytes(bytes: [u8; 32]) -> KeychainKey {
          KeychainKey(Zeroizing::new(bytes))
      }

      /// Constant-time comparison, so tests can compare keys without exposing their bytes.
      pub fn ct_eq(&self, other: &KeychainKey) -> bool {
          self.0.as_slice().ct_eq(other.0.as_slice()).into()
      }
  }

  impl fmt::Debug for KeychainKey {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("KeychainKey(<redacted>)")
      }
  }

  /// Where the keychain slot's wrapping key is kept. The entry is named by the store's `store_id`
  /// (data-model.md store_header.store_id). Every implementation follows the same rules, which
  /// `tests/key_store_double.rs` checks:
  /// - `get` of an entry that was never set, or was deleted, is `Ok(None)`;
  /// - `set` replaces any key already held for that entry;
  /// - `delete` of an entry that is not there is `Ok(())`;
  /// - entries for different stores never affect each other.
  pub trait KeyStore {
      fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error>;
      fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error>;
      fn delete(&self, store_id: &StoreId) -> Result<(), Error>;
  }

  #[cfg(feature = "in-memory-key-store")]
  pub use in_memory::InMemoryKeyStore;

  #[cfg(feature = "in-memory-key-store")]
  mod in_memory {
      use super::{Error, KeyStore, KeychainKey, StoreId};
      use meep_core::errors::Cause;
      use std::cell::RefCell;
      use std::collections::HashMap;
      use zeroize::Zeroizing;

      /// Embedded so the release check finds it if this feature ever reaches a build (FOUND-07).
      #[used]
      static IN_MEMORY_KEY_STORE_MARKER: &str = "MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE";

      /// A `KeyStore` held in memory, for tests on CI runners without a keychain (FOUND-07). Test
      /// only: never in a release build. Not `Sync`; each test makes its own.
      #[derive(Default)]
      pub struct InMemoryKeyStore {
          entries: RefCell<HashMap<StoreId, Zeroizing<[u8; 32]>>>,
      }

      impl InMemoryKeyStore {
          pub fn new() -> InMemoryKeyStore {
              InMemoryKeyStore::default()
          }
      }

      // A failed borrow cannot happen (no method calls another), but it is an error, not a panic
      // (ERR-01 item 1).
      fn busy() -> Error {
          Error::StoreFailed { cause: Cause::None }
      }

      impl KeyStore for InMemoryKeyStore {
          fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
              let entries = self.entries.try_borrow().map_err(|_| busy())?;
              Ok(entries.get(store_id).map(|k| KeychainKey::from_bytes(**k)))
          }

          fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
              let mut entries = self.entries.try_borrow_mut().map_err(|_| busy())?;
              entries.insert(*store_id, Zeroizing::new(*key.0));
              Ok(())
          }

          fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
              let mut entries = self.entries.try_borrow_mut().map_err(|_| busy())?;
              entries.remove(store_id);
              Ok(())
          }
      }
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, insert the line `pub mod keychain;` right before `pub mod store;`. Change nothing else.
- **S2.3** In `specs/002-foundation/tasks.md`, tick T024 and T025 (`- [ ]` becomes `- [x]`). Change no other text.
- **Stop if:** the prototype facts in F8 don't hold for you (clippy, fmt or a test fails with exactly these files). Report the output; don't rewrite the EXACT code.
- **Accept when:**
  ```
  cargo fmt -p meep-storage --check \
  && cargo clippy -p meep-storage --all-targets -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
  && cargo test -p meep-storage \
  && cargo test -p meep-storage --features in-memory-key-store \
  && grep -q '^pub mod keychain;$' crates/meep-storage/src/lib.rs \
  && ! git grep -n 'PoisonError\|println!\|eprintln!\|dbg!' -- crates/meep-storage/src/keychain.rs \
  && bash .github/scripts/check-sec05.sh && bash .github/scripts/check-logging.sh \
  && grep -qE '^- \[x\] T024 ' specs/002-foundation/tasks.md && grep -qE '^- \[x\] T025 ' specs/002-foundation/tasks.md
  ```
  The marker is present only with the feature (debug build; CI's `release-features` job checks release artifacts):
  ```
  cargo build -p meep-storage --features in-memory-key-store \
  && [ "$(grep -a -c MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE target/debug/libmeep_storage.rlib)" -ge 1 ] \
  && cargo build -p meep-storage \
  && ! grep -a -q MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE target/debug/libmeep_storage.rlib
  ```
  If your cargo target directory isn't `target/` (for example, `CARGO_TARGET_DIR` is set), use that directory's `debug/libmeep_storage.rlib` and list it under Deviations.

## S3. CI runs the double's tests (FOUND-07)

- **S3.1** In `.github/workflows/ci.yml`, in the `unit` job, insert the EXACT two lines right after the line `        run: cargo test -p meep-storage --features plaintext-test-store`. Change nothing else in the workflow.

  EXACT:
  ```
        - if: hashFiles('Cargo.toml') != ''
          run: cargo test -p meep-storage --features in-memory-key-store
  ```
- **Accept when:** `grep -A2 'run: cargo test -p meep-storage --features plaintext-test-store' .github/workflows/ci.yml | grep -q 'run: cargo test -p meep-storage --features in-memory-key-store' && [ "$(git diff --numstat origin/main -- .github/workflows/ci.yml | cut -f1,2)" = "$(printf '2\t0')" ]`

## S4. Finish

- **S4.1** Whole-PR check, on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".github/workflows/ci.yml crates/meep-storage/src/keychain.rs crates/meep-storage/src/lib.rs crates/meep-storage/tests/key_store_double.rs docs/directives/Meep-Directive-ORC_2026-11-29_1343-CT.md specs/002-foundation/tasks.md " ] \
  && bash .github/scripts/guard.sh
  ```
- **S4.2** Open the PR as a draft, titled `Foundation: KeyStore trait and in-memory double (002:T024, T025; PLAN-15, FOUND-07)`. Its body lists every instruction ID with its Accept-when command and raw output (build lines cut to `Compiling`, `Finished` and test results; any local path replaced by `<repo>`), and every Deviation.
- **S4.3** Wait for `all-green` on the latest run, including the new `unit` step. Then **stop and report to the orchestrator** (stop point in the standing rules). Don't mark the PR ready.
- **S4.4** When the orchestrator says the PR is ready, handle Codex under the standing rules, with the thread count. Then send the A6 report. Don't merge.

## Out of scope (not this PR)

- `OsKeyStore` over `keyring` 4.2.0 and its error mapping (T048, after the T035 keyring spike).
- The start-up guard that refuses test-only features outside tests (T026 and T027, waiting on owner decision D13).
- Generating the keychain key, and wrapping and unwrapping the data key (key_slots tasks).
