# Meep-Directive-ORC_2026-11-30_0039-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-key-hierarchy` off `main`: 002:T043 (failing tests) and T049 (`crates/meep-storage/src/keys.rs`) |
| Expected head | `main` at `edc7b83` (#68, the OS key store, merged). If `main` has moved, run `git diff --name-only edc7b83 origin/main`. The recovery-key PR (T050) and the store-header PR (T044) are drafted in parallel; either may merge first. Continue unless a file this directive names changed in a line this directive edits: the `pub mod keychain;` line of `crates/meep-storage/src/lib.rs`, the T043 or T049 line of `specs/002-foundation/tasks.md`, or the last line of `docs/decisions/PLAN-15.md`. Otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation needed before this is sent: D23.** The data model fixes the three labels and says the recovery wrap is salted with `store_id`, but not how the store id is turned into salt bytes, and it shows no salt for the two data-key subkeys. Both choices are fixed forever by the first real store (the known-answer tests pin them):
- **D23a, recovery salt (recommended: A).** A: the 16 raw bytes of the UUID. B: the 36-character hyphenated text. A is the identifier itself, independent of letter case and formatting.
- **D23b, data-key subkeys (recommended: accept).** No salt. The data key is already 32 uniformly random bytes, which RFC 5869 section 3.1 says needs no salt. The alternative is a fixed project salt, which adds nothing here.
- Every subkey is 32 bytes (the SQLCipher raw key and the XChaCha20-Poly1305 key are both 256 bits); that is fixed by the data model and PLAN-14, not a choice.

The S3.2 record line states D23 as answered. If the owner picks differently, the orchestrator revises this directive (and its known answers) before sending it.

**Orchestrator choices (reversible, H-01), for the merge ask:**
1. `keys.rs` takes the data key as given (`DataKey::from_bytes`). Where it comes from is not this module's concern: T149 (`slots.rs`) and T050 (`recovery.rs`) unwrap it from a key slot. Nothing here assumes the keychain holds the data key (FOUND-12).
2. The derivation functions return `Result` (`StoreFailed`, no cause) instead of panicking (ERR-01 item 1). Expanding 32 bytes cannot fail with this library; the `Result` refuses rather than ever returning a zero key.
3. `DataKey::expose` and `Subkey::expose` are `pub(crate)`, for the crate's own wrapping code (T050, T061, T149). Tests compare keys with `ct_eq` and build expected values with `Subkey::from_bytes`.
4. `secrets are zeroized on drop` is checked by a `ZeroizeOnDrop` trait bound; both types hold `Zeroizing<[u8; 32]>`, so the marker impl is truthful. Reading freed memory to prove it would need `unsafe`, which is forbidden.
5. "Never in logs or messages": nothing in `keys.rs` logs or formats key bytes; `Debug` prints a fixed placeholder (tested), and `check-logging.sh` already fails on any print or log call outside the log module. T043's citation of "principle 15" is parked: constitution principle 15 is about AI-persona secrets and is Proposed.

**Who owns what (this PR, the T050 recovery-key PR `Meep-Directive-ORC_2026-11-30_0037-CT`, and T149):**
- **This PR (`keys.rs`) owns:** `DataKey` (`from_bytes`, `db_key`, `db_subkey`, `record_wrap_subkey`, crate-only `expose`), `Subkey` (`from_bytes`, `ct_eq`, crate-only `expose`), the three label constants `DB_KEY_LABEL`, `RECORD_WRAP_LABEL` and `RECOVERY_WRAP_LABEL`, and `recovery_wrap_key(recovery_secret: &[u8; 32], store_id: &StoreId) -> Result<Subkey, Error>`. It defines no recovery-key type.
- **The T050 PR (`recovery.rs`) owns:** `RecoveryKey` (with its crate-only `secret(&self) -> &[u8; 32]`), its PLAN-29 encoding and `KeyId`. It defines no label constant, no `Subkey` and no derivation.
- **T149 (`slots.rs`) joins them:** it calls `recovery_wrap_key(recovery_key.secret(), &store_id)` and wraps or unwraps `DataKey::expose()` in the `recovery` slot, and does the same for the `keychain` slot with the `KeychainKey` from `keychain.rs`. Neither this PR nor T050 wraps anything.
- Neither PR edits the other's file. Both add one `pub mod` line to `crates/meep-storage/src/lib.rs` (`keys` after `keychain`; `recovery` in its own sorted place), so whichever merges second may need a keep-both merge there.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-30_0039-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it and keep both sides of any conflict.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the A6 report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text. Each block is indented by two spaces in this file; remove exactly those two spaces. Everything outside an EXACT block is instruction, not content.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). No local paths in any file, commit, PR title, PR body or comment; use `<repo>` instead. Make all PR body edits in one save.
- Don't install anything.
- Test runs that turn on a test-only feature need `MEEP_ALLOW_TEST_FEATURES=1` (D13, #65).

## Verified facts (orchestrator, `main` at `edc7b83`, 2026-11-30 00:36 CT)

- F1. `crates/meep-storage/Cargo.toml` already depends on `hkdf` 0.13.0, `sha2` 0.11.1, `zeroize` 1, `subtle` 2 and `data-encoding` 2. No dependency changes are needed, and `Cargo.lock` does not change.
- F2. `crates/meep-storage/src/keys.rs` and `crates/meep-storage/tests/key_hierarchy.rs` do not exist.
- F3. `crates/meep-storage/src/lib.rs` has the line `pub mod keychain;`, followed by `pub mod lock;`.
- F4. `DbKey::from_bytes([u8; 32])` exists in `crates/meep-storage/src/store.rs`, and its `Debug` prints `DbKey(<redacted>)`. This directive does not edit `store.rs`.
- F5. The known answers in S1 were computed with an HKDF-SHA-256 written from RFC 5869 in another language and checked against RFC 5869 test case 1 first; they do not depend on the `hkdf` crate.
- F6. `meep_core::ids::StoreId` has `as_uuid()`; the synthetic id in S1 is a valid version-4 UUID.

---

## S0. Record

- **S0.1** Create branch `feat/002-key-hierarchy` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_0039-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_0039-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T043), before the code

- **S1.1** Create `crates/meep-storage/tests/key_hierarchy.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The key hierarchy (spec 002 T043; FR-005, PLAN-15, data-model.md "Key hierarchy").
  //! Expected values were computed outside Rust with an HKDF-SHA-256 written from RFC 5869 and
  //! checked against its test case 1, so they do not depend on the `hkdf` crate under test.
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  use meep_core::ids::StoreId;
  use meep_storage::keys::{
      DB_KEY_LABEL, DataKey, RECORD_WRAP_LABEL, RECOVERY_WRAP_LABEL, Subkey, recovery_wrap_key,
  };
  use zeroize::{ZeroizeOnDrop, Zeroizing};

  /// Synthetic inputs only: bytes 0 to 31 for the data key, 32 to 63 for the recovery key.
  fn data_key() -> DataKey {
      DataKey::from_bytes(std::array::from_fn(|i| i as u8))
  }

  fn recovery_bits() -> Zeroizing<[u8; 32]> {
      Zeroizing::new(std::array::from_fn(|i| (i + 32) as u8))
  }

  fn store_id() -> StoreId {
      "0b8f1c6e-3a2d-4e5f-9a7b-1c2d3e4f5a6b".parse().unwrap()
  }

  fn subkey(hex: &str) -> Subkey {
      let bytes = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
      Subkey::from_bytes(bytes.try_into().unwrap())
  }

  #[test]
  fn the_labels_are_the_ones_the_data_model_fixes() {
      assert_eq!(DB_KEY_LABEL, b"meep/db-key/v1");
      assert_eq!(RECORD_WRAP_LABEL, b"meep/record-wrap/v1");
      assert_eq!(RECOVERY_WRAP_LABEL, b"meep/recovery-wrap/v1");
  }

  #[test]
  fn known_answers_for_each_subkey() {
      let key = data_key();
      let db = subkey("8136b9f0b357cc731c8e1424e94db4f8f90272e96116dfbe89424b0b4f121518");
      let wrap = subkey("b1d62f55f349003b126c4b994f3acfd0dcfa37619adb17f1da82476ae82870a0");
      let recovery = subkey("1aab62905905d8727db8982c167e1cc7a414d8d370d0a6006b5051afa7f48137");
      assert!(key.db_subkey().unwrap().ct_eq(&db));
      assert!(key.record_wrap_subkey().unwrap().ct_eq(&wrap));
      assert!(
          recovery_wrap_key(&recovery_bits(), &store_id())
              .unwrap()
              .ct_eq(&recovery)
      );
  }

  #[test]
  fn the_labels_give_distinct_keys() {
      let key = data_key();
      let db = key.db_subkey().unwrap();
      let wrap = key.record_wrap_subkey().unwrap();
      // The same input bytes as the data key, so only the label and the salt differ.
      let same_bits = Zeroizing::new(std::array::from_fn(|i| i as u8));
      let recovery = recovery_wrap_key(&same_bits, &store_id()).unwrap();
      assert!(!db.ct_eq(&wrap));
      assert!(!db.ct_eq(&recovery));
      assert!(!wrap.ct_eq(&recovery));
  }

  #[test]
  fn derivation_is_deterministic_and_depends_on_its_inputs() {
      let key = data_key();
      assert!(key.db_subkey().unwrap().ct_eq(&key.db_subkey().unwrap()));
      assert!(
          key.record_wrap_subkey()
              .unwrap()
              .ct_eq(&key.record_wrap_subkey().unwrap())
      );
      let other = DataKey::from_bytes([7; 32]);
      assert!(!key.db_subkey().unwrap().ct_eq(&other.db_subkey().unwrap()));

      let first = recovery_wrap_key(&recovery_bits(), &store_id()).unwrap();
      let again = recovery_wrap_key(&recovery_bits(), &store_id()).unwrap();
      let other_store = recovery_wrap_key(&recovery_bits(), &StoreId::new()).unwrap();
      assert!(first.ct_eq(&again));
      assert!(
          !first.ct_eq(&other_store),
          "the store id salts the recovery wrap"
      );
  }

  #[test]
  fn secrets_are_wiped_on_drop() {
      fn wiped_on_drop<T: ZeroizeOnDrop>() {}
      wiped_on_drop::<DataKey>();
      wiped_on_drop::<Subkey>();
  }

  #[test]
  fn debug_never_shows_key_bytes() {
      let key = data_key();
      let shown = [
          format!("{key:?}"),
          format!("{:?}", key.db_subkey().unwrap()),
          format!("{:?}", key.record_wrap_subkey().unwrap()),
          format!("{:?}", key.db_key().unwrap()),
      ];
      assert_eq!(shown[0], "DataKey(<redacted>)");
      assert_eq!(shown[1], "Subkey(<redacted>)");
      assert_eq!(shown[2], "Subkey(<redacted>)");
      assert_eq!(shown[3], "DbKey(<redacted>)");
      for text in &shown {
          assert!(!text.contains("8136b9"), "{text}");
          assert!(!text.contains("[0, 1, 2"), "{text}");
      }
  }
  ```
- **S1.2** Commit S1 alone. The message cites 002:T043, FR-005 and PLAN-15.
- **Accept when (it must fail):**
  ```
  cargo test -p meep-storage --test key_hierarchy 2>&1 | grep -q "unresolved import \`meep_storage::keys\`"
  ```
  Report the error line.

## S2. The key hierarchy (T049)

- **S2.1** Create `crates/meep-storage/src/keys.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The key hierarchy (data-model.md "Key hierarchy"; PLAN-15, FOUND-12, FR-005, FR-009).
  //!
  //! The data key (the "store key", FOUND-12) is 32 random bytes, one per store. HKDF-SHA-256 with
  //! distinct labels derives from it the SQLCipher database key and the record-wrapping key. The
  //! recovery wrap key comes from the recovery key's 256 bits, salted with the store id. Where the
  //! data key comes from (a key slot unwrapped by the keychain or recovery wrapping key) is not
  //! this module's concern: `slots.rs` (T149) and `recovery.rs` (T050) unwrap it and hand it here.
  //!
  //! Every secret is wiped when dropped, cannot be copied, cloned, printed or serialized, and its
  //! `Debug` output never shows the bytes. Nothing here logs.

  use crate::store::DbKey;
  use hkdf::Hkdf;
  use meep_core::errors::{Cause, Error};
  use meep_core::ids::StoreId;
  use sha2::Sha256;
  use std::fmt;
  use subtle::ConstantTimeEq;
  use zeroize::{ZeroizeOnDrop, Zeroizing};

  /// HKDF label for the SQLCipher database key.
  pub const DB_KEY_LABEL: &[u8] = b"meep/db-key/v1";
  /// HKDF label for the key that wraps each record key (AAD = record id).
  pub const RECORD_WRAP_LABEL: &[u8] = b"meep/record-wrap/v1";
  /// HKDF label for the key that unwraps the data key in the recovery slot.
  pub const RECOVERY_WRAP_LABEL: &[u8] = b"meep/recovery-wrap/v1";

  /// The store's 256-bit data key (FOUND-12).
  pub struct DataKey(Zeroizing<[u8; 32]>);

  impl DataKey {
      pub fn from_bytes(bytes: [u8; 32]) -> DataKey {
          DataKey(Zeroizing::new(bytes))
      }

      /// The SQLCipher database key: HKDF-SHA-256, no salt, label `meep/db-key/v1`.
      pub fn db_key(&self) -> Result<DbKey, Error> {
          let subkey = self.db_subkey()?;
          Ok(DbKey::from_bytes(*subkey.0))
      }

      /// The database key as a `Subkey`, for comparison in tests.
      pub fn db_subkey(&self) -> Result<Subkey, Error> {
          derive(None, self.0.as_slice(), DB_KEY_LABEL)
      }

      /// The key that wraps each record key: HKDF-SHA-256, no salt, label `meep/record-wrap/v1`.
      pub fn record_wrap_subkey(&self) -> Result<Subkey, Error> {
          derive(None, self.0.as_slice(), RECORD_WRAP_LABEL)
      }

      /// The raw bytes, for the crate's own wrapping code only (key slots, T149; recovery, T050).
      #[allow(dead_code)]
      pub(crate) fn expose(&self) -> &[u8; 32] {
          &self.0
      }
  }

  impl ZeroizeOnDrop for DataKey {}

  impl fmt::Debug for DataKey {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("DataKey(<redacted>)")
      }
  }

  /// A 256-bit key derived by HKDF-SHA-256.
  pub struct Subkey(Zeroizing<[u8; 32]>);

  impl Subkey {
      pub fn from_bytes(bytes: [u8; 32]) -> Subkey {
          Subkey(Zeroizing::new(bytes))
      }

      /// Constant-time comparison, so tests can compare keys without exposing their bytes.
      pub fn ct_eq(&self, other: &Subkey) -> bool {
          self.0.as_slice().ct_eq(other.0.as_slice()).into()
      }

      /// The raw bytes, for the crate's own wrapping code only (records, T061; slots, T149).
      #[allow(dead_code)]
      pub(crate) fn expose(&self) -> &[u8; 32] {
          &self.0
      }
  }

  impl ZeroizeOnDrop for Subkey {}

  impl fmt::Debug for Subkey {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("Subkey(<redacted>)")
      }
  }

  /// The recovery wrap key: HKDF-SHA-256 over the recovery key's 256 secret bits, salted with the
  /// 16 bytes of the store id, label `meep/recovery-wrap/v1`. It unwraps the data key in the
  /// recovery slot. The recovery key type lives in `recovery.rs` (T050); its crate-only `secret()`
  /// gives the bytes this takes (T149).
  pub fn recovery_wrap_key(recovery_secret: &[u8; 32], store_id: &StoreId) -> Result<Subkey, Error> {
      derive(
          Some(store_id.as_uuid().as_bytes()),
          recovery_secret.as_slice(),
          RECOVERY_WRAP_LABEL,
      )
  }

  /// HKDF-SHA-256 to 32 bytes. Expanding 32 bytes cannot fail; if the library ever says otherwise
  /// the derivation is refused rather than returning a zero key.
  fn derive(salt: Option<&[u8]>, ikm: &[u8], label: &[u8]) -> Result<Subkey, Error> {
      let mut okm = Zeroizing::new([0u8; 32]);
      Hkdf::<Sha256>::new(salt, ikm)
          .expand(label, okm.as_mut_slice())
          .map_err(|_| Error::StoreFailed { cause: Cause::None })?;
      Ok(Subkey(okm))
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, insert the EXACT line as a new line right after `pub mod keychain;`. Change nothing else.

  EXACT:
  ```
  pub mod keys;
  ```
- **S2.3** Commit S2 as one commit. The message cites 002:T049, FR-005, FR-009 and PLAN-15.

## S3. Records

- **S3.1** In `specs/002-foundation/tasks.md`, change `- [ ] T043 ` to `- [x] T043 ` and `- [ ] T049 ` to `- [x] T049 ` at the start of those two lines. Change nothing else.
- **S3.2** At the end of `docs/decisions/PLAN-15.md`, after its last line, add the EXACT line as a new last line. Change nothing else.

  EXACT:
  ```
  - **Update 2026-11-30 (owner, D23; T043, T049):** every subkey is 32 bytes of HKDF-SHA-256. The database key (`meep/db-key/v1`) and the record-wrapping key (`meep/record-wrap/v1`) are derived from the data key with no salt; the data key is already 32 uniformly random bytes (RFC 5869 section 3.1). The recovery wrap key (`meep/recovery-wrap/v1`) is derived from the recovery key's 256 bits with the 16 raw bytes of the store id (the UUID's binary form, not its text) as the salt. Known-answer tests in `crates/meep-storage/tests/key_hierarchy.rs` fix these values, so changing any of them breaks every existing store.
  ```
- **S3.3** Commit S3 as one commit citing 002:T043, T049, PLAN-15 and D23.

## S4. Accept when

- **S4.1** Run from the repo root:
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && for f in plaintext-test-store in-memory-key-store failpoints; do MEEP_ALLOW_TEST_FEATURES=1 cargo clippy -p meep-storage --all-targets --features "$f" -- -D warnings || exit 1; done \
  && cargo test -p meep-storage --test key_hierarchy \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
  && for f in plaintext-test-store in-memory-key-store failpoints; do MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features "$f" || exit 1; done \
  && test "$(grep -cE '^- \[x\] T0(43|49) ' specs/002-foundation/tasks.md)" = 2 \
  && test "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-storage/src/keys.rs crates/meep-storage/src/lib.rs crates/meep-storage/tests/key_hierarchy.rs docs/decisions/PLAN-15.md docs/directives/Meep-Directive-ORC_2026-11-30_0039-CT.md specs/002-foundation/tasks.md " \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
  Expected: `key_hierarchy` reports 6 passed.
- **S4.2 Two-sided:** on `origin/main`, `crates/meep-storage/src/keys.rs` does not exist (`git show origin/main:crates/meep-storage/src/keys.rs` fails) and the T043/T049 tick count is 0. Report both.
- **Hint H1:** `jq` is missing on the orchestrator's machine, so `check-forbid-unsafe.sh` and `check-release-features.sh` can pass there without checking anything; if the same happens to you, report it and rely on the CI jobs. If `check-release-features.sh` fails on the vendored OpenSSL build under Git Bash's perl, put Strawberry Perl first on `PATH` or rely on the CI `release-features` job, and say which.
- **Hint H2:** if a Windows build fails on path length, set a short `CARGO_TARGET_DIR`.

## S5. Finish

- **S5.1** Push. Open a draft PR titled `Foundation: key hierarchy, HKDF subkeys and secret handling (002:T043, T049; PLAN-15, D23)`. The body lists this directive's IDs with their output, the S1 failing line, the S4.2 results and any deviations.
- **S5.2** Wait for `all-green`, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- Generating the data key and wiring the derived keys into store creation and opening (T051).
- Wrapping and unwrapping the data key in key slots (T050 for recovery, T149 for the keychain slot).
- Record keys and purpose subkeys (`meep/purpose/<purpose>`, T061 and T068).
- The recovery key's encoding (PLAN-29, T050).
