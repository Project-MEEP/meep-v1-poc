# Meep-Directive-ORC_2026-12-04_0845-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-record-keys` from `origin/main`. Wave 4c of spec 002: T061, and the parts of T056 that need no record store. |
| Expected head | `main` with wave 4b merged (PR #85, directive `Meep-Directive-ORC_2026-12-03_0123-CT`), or a later `main` that contains it. Check F1 to F6 first; stop if any is false. |
| Not in this directive | The record store (T062, wave 4d). That covers save, update, read and list, each one transaction holding the record row, its `record_keys` row and its log entry. It also covers the `records` and `record_keys` tables and the zero-then-delete of a destroyed key (FR-010, PLAN-16). Whether an update keeps the record key or draws a new one is decided with T062. T056 stays open until the store keeps what this directive seals. |
| Standard | STD-02 |

**Owner confirmation:**
- **D44-A (owner, 2026-12-04): associated data layouts.**
  - A wrapped record key's associated data is `meep/record-key/v1` followed by the 16 raw bytes of the record id.
  - The content's associated data is `meep/record-content/v1`, then the 16 raw bytes of the record id, then the address. The address comes last, so no length prefix is needed.
  - The spec says only "the record id as associated data" (T061) and "binds `id` and `address`" (data-model.md records). The label-first layout follows the key slots (D25).
- **D45-A (owner, 2026-12-04): the address in the content's associated data is as written,** the exact text kept in `records.address`. It is not lower-cased. data-model.md says the address is "stored as written, compared case-insensitively". Binding the written text means any change to the stored address, even a case-only one, makes the content unreadable. A rename re-seals the content, as every update does (T062).

Everything else is in the spec as written:
- XChaCha20-Poly1305 for both the wrap and the content (T062, data-model.md).
- A random 256-bit key per record, wrapped under the record-wrapping subkey (T061, PLAN-15, `DataKey::record_wrap_subkey` from T043).
- Separate `wrapped_key`/`wrap_nonce` and `content_ct`/`content_nonce` (data-model.md).
- A fresh random 24-byte nonce for each seal, and `Unreadable { id }` when a record cannot be decrypted (ports contract, `RecordStore::read`).
- The wrap code follows `slots.rs` (T149): the same cipher, a buffer that is wiped when dropped, and the ciphertext followed by the 16-byte tag.

No new crate: `chacha20poly1305` 0.11.0, `rand` 0.10.4, `subtle` and `zeroize` are already meep-storage dependencies, so `Cargo.lock` does not change.

## Standing rules

As in 0123-CT:
- Copy EXACT blocks byte for byte. Tests are committed before the code.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker. `check-sec05.sh` checks it. The EXACT `records.rs` uses only `extend_from_slice`.
- Add no dependency. Don't change `crates/meep-web/src/main.rs` (D34-A).
- Nothing here logs and nothing here touches the database.
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 4b: `docs/directives/Meep-Directive-ORC_2026-12-03_0123-CT.md` and `crates/meep-core/src/alias.rs` both exist.
- F2. Neither `crates/meep-storage/src/records.rs` nor `crates/meep-storage/tests/record_crypto.rs` exists.
- F3. `crates/meep-storage/src/lib.rs` has the line `pub mod log_store;` once and no line `pub mod records;`.
- F4. `crates/meep-storage/src/keys.rs` has `pub fn record_wrap_subkey(&self) -> Result<Subkey, Error>`, and `Subkey` has `pub(crate) fn expose(&self) -> &[u8; 32]`.
- F5. `crates/meep-storage/Cargo.toml` has `chacha20poly1305 = { version = "0.11.0", features = ["zeroize"] }`, `rand = "0.10.4"`, `subtle = "2"` and `zeroize = "1"` under `[dependencies]`.
- F6. In `specs/002-foundation/tasks.md`, the lines starting `- [ ] T056 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_crypto.rs`` and `- [ ] T061 [US2] Implement per-record keys in `crates/meep-storage/src/records.rs`` each occur once.

---

## S0. Record

- **S0.1** Create branch `feat/002-record-keys` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_0845-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-12-04_0845-CT.md && bash .github/scripts/guard.sh`

## S1. Tests first (T056's store-free parts; FR-009, PLAN-15, D44, D45)

- **S1.1** Create `crates/meep-storage/tests/record_crypto.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Per-record keys and record content encryption (spec 002 T056, the parts that need no record
  //! store; FR-009, PLAN-15, D44, D45). data-model.md records.content_ct, records.content_nonce,
  //! record_keys.record_id, record_keys.wrapped_key, record_keys.wrap_nonce. That the record store
  //! keeps these in one transaction with the record and its log entry is tested with T062.
  //!
  //! The layout tests open what the module wrote with the cipher directly and associated data built
  //! here, so the D44 and D45 layouts are pinned independently of the module's own helpers.
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  use chacha20poly1305::aead::{AeadInOut, KeyInit};
  use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
  use meep_core::address::Address;
  use meep_core::errors::Error;
  use meep_core::ids::RecordId;
  use meep_storage::keys::{DataKey, Subkey};
  use meep_storage::records::{
      CONTENT_AAD_LABEL, NONCE_LEN, RECORD_KEY_AAD_LABEL, RecordKey, SealedContent, TAG_LEN,
      WRAPPED_KEY_LEN, WrappedRecordKey, open_content, seal_content, unwrap_key, wrap_key,
  };

  /// Synthetic inputs only.
  const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
  const KEY_BYTES: [u8; 32] = [7u8; 32];
  const SUBKEY_BYTES: [u8; 32] = [9u8; 32];

  fn wrap_subkey() -> Subkey {
      DataKey::from_bytes(std::array::from_fn(|i| i as u8))
          .record_wrap_subkey()
          .unwrap()
  }

  fn record_id() -> RecordId {
      "6f1d2c3b-4a59-4e68-8f7a-0b1c2d3e4f50".parse().unwrap()
  }

  fn other_id() -> RecordId {
      "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d".parse().unwrap()
  }

  fn address() -> Address {
      Address::parse("Alpha.Meep.Personal.Identity.Names").unwrap()
  }

  fn unreadable(id: RecordId) -> Error {
      Error::Unreadable { id }
  }

  /// Open `body || tag` directly with the cipher.
  fn open_directly(key: &[u8; 32], nonce: [u8; NONCE_LEN], aad: &[u8], sealed: &[u8]) -> Vec<u8> {
      let cipher = XChaCha20Poly1305::new_from_slice(key).unwrap();
      let (body, tag) = sealed.split_at(sealed.len() - TAG_LEN);
      let mut buffer = body.to_vec();
      cipher
          .decrypt_inout_detached(
              &XNonce::from(nonce),
              aad,
              buffer.as_mut_slice().into(),
              &Tag::try_from(tag).unwrap(),
          )
          .expect("opens with the expected key and associated data");
      buffer
  }

  #[test]
  fn the_labels_and_sizes_are_the_chosen_ones() {
      assert_eq!(RECORD_KEY_AAD_LABEL, b"meep/record-key/v1");
      assert_eq!(CONTENT_AAD_LABEL, b"meep/record-content/v1");
      assert_eq!(NONCE_LEN, 24);
      assert_eq!(TAG_LEN, 16);
      assert_eq!(WRAPPED_KEY_LEN, 48);
  }

  /// D44: the wrapped key opens under the subkey with `meep/record-key/v1` and the 16 raw bytes of
  /// the record id as associated data, and holds the record key.
  #[test]
  fn a_wrapped_key_is_bound_to_its_record_id() {
      let subkey = Subkey::from_bytes(SUBKEY_BYTES);
      let wrapped = wrap_key(&subkey, &record_id(), &RecordKey::from_bytes(KEY_BYTES)).unwrap();
      let aad = [RECORD_KEY_AAD_LABEL, record_id().as_uuid().as_bytes()].concat();
      let opened = open_directly(
          &SUBKEY_BYTES,
          wrapped.wrap_nonce,
          &aad,
          &wrapped.wrapped_key,
      );
      assert_eq!(opened, KEY_BYTES);
  }

  /// D44, D45: content opens under the record key with `meep/record-content/v1`, the 16 raw bytes of
  /// the record id and the address as written as associated data. The ciphertext is the content's
  /// length plus the tag, and the content does not appear in it.
  #[test]
  fn content_is_sealed_with_the_records_own_key_bound_to_id_and_address() {
      let key = RecordKey::from_bytes(KEY_BYTES);
      let sealed = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
      assert_eq!(sealed.content_ct.len(), CONTENT.len() + TAG_LEN);
      assert!(
          !sealed
              .content_ct
              .windows(9)
              .any(|w| CONTENT.windows(9).any(|c| c == w)),
          "no run of 9 content bytes appears in the ciphertext"
      );
      let aad = [
          CONTENT_AAD_LABEL,
          record_id().as_uuid().as_bytes(),
          address().as_str().as_bytes(),
      ]
      .concat();
      let opened = open_directly(&KEY_BYTES, sealed.content_nonce, &aad, &sealed.content_ct);
      assert_eq!(opened, CONTENT);
  }

  #[test]
  fn a_record_key_round_trips_through_its_wrap() {
      let key = RecordKey::generate();
      let wrapped = wrap_key(&wrap_subkey(), &record_id(), &key).unwrap();
      let back = unwrap_key(&wrap_subkey(), &record_id(), &wrapped).unwrap();
      assert!(back.ct_eq(&key));
  }

  /// Moving a wrapped key to another record, using another store's subkey, or changing any byte
  /// makes it unreadable.
  #[test]
  fn a_moved_or_changed_wrapped_key_is_unreadable() {
      let wrapped = wrap_key(&wrap_subkey(), &record_id(), &RecordKey::generate()).unwrap();
      assert_eq!(
          unwrap_key(&wrap_subkey(), &other_id(), &wrapped).unwrap_err(),
          unreadable(other_id())
      );
      let other_store = DataKey::from_bytes([1u8; 32]).record_wrap_subkey().unwrap();
      assert_eq!(
          unwrap_key(&other_store, &record_id(), &wrapped).unwrap_err(),
          unreadable(record_id())
      );
      for i in 0..WRAPPED_KEY_LEN {
          let mut changed = wrapped.clone();
          changed.wrapped_key[i] ^= 0x01;
          assert_eq!(
              unwrap_key(&wrap_subkey(), &record_id(), &changed).unwrap_err(),
              unreadable(record_id()),
              "byte {i}"
          );
      }
      let mut changed = wrapped.clone();
      changed.wrap_nonce[0] ^= 0x01;
      assert_eq!(
          unwrap_key(&wrap_subkey(), &record_id(), &changed).unwrap_err(),
          unreadable(record_id())
      );
  }

  #[test]
  fn content_round_trips() {
      let key = RecordKey::generate();
      for content in [CONTENT, b"".as_slice()] {
          let sealed = seal_content(&key, &record_id(), &address(), content).unwrap();
          let opened = open_content(&key, &record_id(), &address(), &sealed).unwrap();
          assert_eq!(opened, content);
      }
  }

  /// Moving the ciphertext to another record id or address, even one that differs only in case,
  /// opening it with another record's key, or changing any byte makes it unreadable (FR-009).
  #[test]
  fn moved_or_changed_content_is_unreadable() {
      let key = RecordKey::generate();
      let sealed = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
      assert_eq!(
          open_content(&key, &other_id(), &address(), &sealed).unwrap_err(),
          unreadable(other_id())
      );
      for moved in [
          "Alpha.Meep.Personal.Identity.Other",
          "alpha.meep.personal.identity.names",
      ] {
          let moved = Address::parse(moved).unwrap();
          assert_eq!(
              open_content(&key, &record_id(), &moved, &sealed).unwrap_err(),
              unreadable(record_id()),
              "{}",
              moved.as_str()
          );
      }
      assert_eq!(
          open_content(&RecordKey::generate(), &record_id(), &address(), &sealed).unwrap_err(),
          unreadable(record_id())
      );
      for i in 0..sealed.content_ct.len() {
          let mut changed = sealed.clone();
          changed.content_ct[i] ^= 0x01;
          assert_eq!(
              open_content(&key, &record_id(), &address(), &changed).unwrap_err(),
              unreadable(record_id()),
              "byte {i}"
          );
      }
      let mut changed = sealed.clone();
      changed.content_nonce[0] ^= 0x01;
      assert_eq!(
          open_content(&key, &record_id(), &address(), &changed).unwrap_err(),
          unreadable(record_id())
      );
      let short = SealedContent {
          content_ct: vec![0u8; TAG_LEN - 1],
          content_nonce: sealed.content_nonce,
      };
      assert_eq!(
          open_content(&key, &record_id(), &address(), &short).unwrap_err(),
          unreadable(record_id())
      );
  }

  /// Each record has a different key, and each seal and each wrap draws a fresh nonce.
  #[test]
  fn keys_and_nonces_are_fresh() {
      let keys: Vec<RecordKey> = (0..200).map(|_| RecordKey::generate()).collect();
      for (i, a) in keys.iter().enumerate() {
          for b in &keys[i + 1..] {
              assert!(!a.ct_eq(b), "two records got the same key");
          }
      }
      let key = RecordKey::from_bytes(KEY_BYTES);
      let first = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
      let second = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
      assert_ne!(first.content_nonce, second.content_nonce);
      assert_ne!(first.content_ct, second.content_ct);
      let one: WrappedRecordKey = wrap_key(&wrap_subkey(), &record_id(), &key).unwrap();
      let two = wrap_key(&wrap_subkey(), &record_id(), &key).unwrap();
      assert_ne!(one.wrap_nonce, two.wrap_nonce);
      assert_ne!(one.wrapped_key, two.wrapped_key);
  }

  /// A record key never shows its bytes.
  #[test]
  fn a_record_key_is_redacted() {
      assert_eq!(
          format!("{:?}", RecordKey::from_bytes(KEY_BYTES)),
          "RecordKey(<redacted>)"
      );
  }
  ```
- **S1.2** Commit S1.1 as one commit citing 002:T056, FR-009, PLAN-15, D44, D45 and this directive. No trailers.
- **S1.3** Two-sided, first side. On that commit run `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test record_crypto` (hint H1). It must not compile, and it must give exactly one error: `error[E0432]: unresolved import `meep_storage::records``. Report that line.

## S2. Record keys and content sealing (T061; FR-009, PLAN-15, D44, D45)

- **S2.1** Create `crates/meep-storage/src/records.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Per-record keys and record content encryption (spec 002 T061, and T062's sealing; FR-009,
  //! PLAN-15). data-model.md `record_keys` and `records.content_ct`, `records.content_nonce`.
  //!
  //! Every record has its own random 256-bit key. The key is wrapped with XChaCha20-Poly1305 under
  //! the record-wrapping subkey (`DataKey::record_wrap_subkey`), with associated data that binds it
  //! to the record id, so a wrapped key cannot be moved to another record (D44). The record's
  //! content is sealed with XChaCha20-Poly1305 under the record key, with associated data that binds
  //! the record id and the address as written, so ciphertext cannot be moved to another record or
  //! another address (D44, D45). Each seal draws a fresh random 24-byte nonce. Anything that does
  //! not open is `Unreadable { id }`. The record store (T062) keeps what this returns in its rows;
  //! nothing here touches the database, and nothing here logs.

  use crate::keys::Subkey;
  use chacha20poly1305::aead::{AeadInOut, KeyInit};
  use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
  use meep_core::address::Address;
  use meep_core::errors::{Cause, Error};
  use meep_core::ids::RecordId;
  use std::fmt;
  use subtle::ConstantTimeEq;
  use zeroize::{ZeroizeOnDrop, Zeroizing};

  /// The start of a wrapped record key's associated data; the 16 raw bytes of the record id follow
  /// (D44).
  pub const RECORD_KEY_AAD_LABEL: &[u8] = b"meep/record-key/v1";
  /// The start of the content's associated data; the 16 raw bytes of the record id and then the
  /// address as written follow (D44, D45).
  pub const CONTENT_AAD_LABEL: &[u8] = b"meep/record-content/v1";
  /// Bytes of an XChaCha20-Poly1305 nonce.
  pub const NONCE_LEN: usize = 24;
  /// Bytes of an XChaCha20-Poly1305 tag.
  pub const TAG_LEN: usize = 16;
  /// Bytes of a wrapped record key: the 32-byte ciphertext, then the 16-byte tag.
  pub const WRAPPED_KEY_LEN: usize = 48;

  /// A record's own 256-bit key (FR-009). Wiped when dropped; it cannot be copied, cloned, printed
  /// or serialized, and its `Debug` output never shows the bytes.
  pub struct RecordKey(Zeroizing<[u8; 32]>);

  impl RecordKey {
      /// A new random key from the operating system-seeded secure generator.
      pub fn generate() -> RecordKey {
          RecordKey(Zeroizing::new(rand::random()))
      }

      pub fn from_bytes(bytes: [u8; 32]) -> RecordKey {
          RecordKey(Zeroizing::new(bytes))
      }

      /// Constant-time comparison, so tests can compare keys without exposing their bytes.
      pub fn ct_eq(&self, other: &RecordKey) -> bool {
          self.0.as_slice().ct_eq(other.0.as_slice()).into()
      }
  }

  impl ZeroizeOnDrop for RecordKey {}

  impl fmt::Debug for RecordKey {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("RecordKey(<redacted>)")
      }
  }

  /// A record key as `record_keys` keeps it: `wrapped_key` and `wrap_nonce`.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct WrappedRecordKey {
      pub wrapped_key: [u8; WRAPPED_KEY_LEN],
      pub wrap_nonce: [u8; NONCE_LEN],
  }

  /// Record content as `records` keeps it: `content_ct` (ciphertext, then the 16-byte tag) and
  /// `content_nonce`.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct SealedContent {
      pub content_ct: Vec<u8>,
      pub content_nonce: [u8; NONCE_LEN],
  }

  /// Wrap `key` for record `id` under the record-wrapping subkey, with a fresh nonce.
  pub fn wrap_key(
      wrap_subkey: &Subkey,
      id: &RecordId,
      key: &RecordKey,
  ) -> Result<WrappedRecordKey, Error> {
      let cipher =
          XChaCha20Poly1305::new_from_slice(wrap_subkey.expose()).map_err(|_| sealing_failed())?;
      let nonce: [u8; NONCE_LEN] = rand::random();
      let mut buffer = Zeroizing::new(*key.0);
      let tag = cipher
          .encrypt_inout_detached(
              &XNonce::from(nonce),
              &key_aad(id),
              buffer.as_mut_slice().into(),
          )
          .map_err(|_| sealing_failed())?;
      let mut wrapped = [0u8; WRAPPED_KEY_LEN];
      for (out, byte) in wrapped.iter_mut().zip(buffer.iter().chain(tag.iter())) {
          *out = *byte;
      }
      Ok(WrappedRecordKey {
          wrapped_key: wrapped,
          wrap_nonce: nonce,
      })
  }

  /// Unwrap record `id`'s key. A wrong subkey, another record's id or a changed byte is
  /// `Unreadable { id }`.
  pub fn unwrap_key(
      wrap_subkey: &Subkey,
      id: &RecordId,
      wrapped: &WrappedRecordKey,
  ) -> Result<RecordKey, Error> {
      let cipher =
          XChaCha20Poly1305::new_from_slice(wrap_subkey.expose()).map_err(|_| unreadable(id))?;
      let (ciphertext, tag_bytes) = wrapped.wrapped_key.split_at(32);
      let mut buffer = Zeroizing::new([0u8; 32]);
      for (out, byte) in buffer.iter_mut().zip(ciphertext) {
          *out = *byte;
      }
      let tag = Tag::try_from(tag_bytes).map_err(|_| unreadable(id))?;
      cipher
          .decrypt_inout_detached(
              &XNonce::from(wrapped.wrap_nonce),
              &key_aad(id),
              buffer.as_mut_slice().into(),
              &tag,
          )
          .map_err(|_| unreadable(id))?;
      Ok(RecordKey(buffer))
  }

  /// Seal `content` for record `id` at `address` under the record's key, with a fresh nonce.
  pub fn seal_content(
      key: &RecordKey,
      id: &RecordId,
      address: &Address,
      content: &[u8],
  ) -> Result<SealedContent, Error> {
      let cipher =
          XChaCha20Poly1305::new_from_slice(key.0.as_slice()).map_err(|_| sealing_failed())?;
      let nonce: [u8; NONCE_LEN] = rand::random();
      let mut buffer = content.to_vec();
      let tag = cipher
          .encrypt_inout_detached(
              &XNonce::from(nonce),
              &content_aad(id, address),
              buffer.as_mut_slice().into(),
          )
          .map_err(|_| sealing_failed())?;
      buffer.extend_from_slice(&tag);
      Ok(SealedContent {
          content_ct: buffer,
          content_nonce: nonce,
      })
  }

  /// Open record `id`'s content at `address`. A wrong key, another id or address, or a changed
  /// byte is `Unreadable { id }`.
  pub fn open_content(
      key: &RecordKey,
      id: &RecordId,
      address: &Address,
      sealed: &SealedContent,
  ) -> Result<Vec<u8>, Error> {
      let cipher = XChaCha20Poly1305::new_from_slice(key.0.as_slice()).map_err(|_| unreadable(id))?;
      let body_len = sealed
          .content_ct
          .len()
          .checked_sub(TAG_LEN)
          .ok_or_else(|| unreadable(id))?;
      let (ciphertext, tag_bytes) = sealed.content_ct.split_at(body_len);
      let tag = Tag::try_from(tag_bytes).map_err(|_| unreadable(id))?;
      let mut buffer = ciphertext.to_vec();
      cipher
          .decrypt_inout_detached(
              &XNonce::from(sealed.content_nonce),
              &content_aad(id, address),
              buffer.as_mut_slice().into(),
              &tag,
          )
          .map_err(|_| unreadable(id))?;
      Ok(buffer)
  }

  /// `meep/record-key/v1`, then the 16 raw bytes of the record id (D44).
  fn key_aad(id: &RecordId) -> Vec<u8> {
      let mut aad = Vec::with_capacity(RECORD_KEY_AAD_LABEL.len() + 16);
      aad.extend_from_slice(RECORD_KEY_AAD_LABEL);
      aad.extend_from_slice(id.as_uuid().as_bytes());
      aad
  }

  /// `meep/record-content/v1`, the 16 raw bytes of the record id, then the address as written
  /// (D44, D45). The address is last, so the layout needs no length prefix.
  fn content_aad(id: &RecordId, address: &Address) -> Vec<u8> {
      let text = address.as_str().as_bytes();
      let mut aad = Vec::with_capacity(CONTENT_AAD_LABEL.len() + 16 + text.len());
      aad.extend_from_slice(CONTENT_AAD_LABEL);
      aad.extend_from_slice(id.as_uuid().as_bytes());
      aad.extend_from_slice(text);
      aad
  }

  fn sealing_failed() -> Error {
      Error::StoreFailed { cause: Cause::None }
  }

  fn unreadable(id: &RecordId) -> Error {
      Error::Unreadable { id: *id }
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, directly after the line `pub mod log_store;`, insert the EXACT line.

  EXACT:
  ```
  pub mod records;
  ```
- **S2.3** Second side: `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test record_crypto` gives `test result: ok. 9 passed; 0 failed`. Report that line.
- **S2.4** Mutants, none committed. For each one, make the one change in `crates/meep-storage/src/records.rs` and run S2.3's command. Report the failing test names and their `left`/`right` lines or panic message. Then run `git checkout -- crates/meep-storage/src/records.rs` and check that `git status --short` prints nothing.
  - **M1** In `key_aad`, delete the line `aad.extend_from_slice(RECORD_KEY_AAD_LABEL);`. Expected: `a_wrapped_key_is_bound_to_its_record_id` fails (panic `opens with the expected key and associated data`).
  - **M2** In `content_aad`, delete the line `aad.extend_from_slice(text);`. Expected: `content_is_sealed_with_the_records_own_key_bound_to_id_and_address` and `moved_or_changed_content_is_unreadable` fail.
  - **M3** In `content_aad`, replace `let text = address.as_str().as_bytes();` with `let lower = address.as_str().to_ascii_lowercase(); let text = lower.as_bytes();` (D45-B). Expected: `content_is_sealed_with_the_records_own_key_bound_to_id_and_address` and `moved_or_changed_content_is_unreadable` fail; the case-only move now opens.
  - **M4** In `seal_content` (not `wrap_key`), replace `let nonce: [u8; NONCE_LEN] = rand::random();` with `let nonce = [0u8; NONCE_LEN];`. Expected: `keys_and_nonces_are_fresh` fails (`left` and `right` both 24 zeros).
  - **M5** In `generate`, replace `RecordKey(Zeroizing::new(rand::random()))` with `RecordKey(Zeroizing::new([0u8; 32]))`. Expected: `keys_and_nonces_are_fresh` (`two records got the same key`) and `moved_or_changed_content_is_unreadable` fail.
  - **M6** In `unreadable`, replace `Error::Unreadable { id: *id }` with `Error::NotFound`. Expected: `a_moved_or_changed_wrapped_key_is_unreadable` and `moved_or_changed_content_is_unreadable` fail (`left: NotFound`).
- Commit S2.1 and S2.2 as one commit citing 002:T061, FR-009, PLAN-15, D44, D45 and this directive. No trailers.

## S3. Tasks (T061 ticked, T056 noted)

- **S3.1** In `specs/002-foundation/tasks.md`, change the start of the T061 line from `- [ ] T061 [US2]` to `- [x] T061 [US2]`. Change nothing else on that line.
- **S3.2** In the same file, directly after the T061 line, insert the EXACT line.

  EXACT:
  ```
    - **Note 2026-12-04 (orchestrator, reversible):** done in `crates/meep-storage/src/records.rs` (directive `Meep-Directive-ORC_2026-12-04_0845-CT`): `RecordKey`, `wrap_key`/`unwrap_key` under the record-wrapping subkey with `meep/record-key/v1` and the record id's 16 raw bytes as associated data (D44), and `seal_content`/`open_content` for T062, binding `meep/record-content/v1`, the record id and the address as written (D44, D45). Keeping them in `record_keys` and `records` lands with T062.
  ```
- **S3.3** In the same file, directly after the line starting `- [ ] T056 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_crypto.rs``, insert the EXACT line. Leave T056 unticked.

  EXACT:
  ```
    - **Note 2026-12-04 (orchestrator, reversible):** the parts that need no record store are tested in `crates/meep-storage/tests/record_crypto.rs` (directive `Meep-Directive-ORC_2026-12-04_0845-CT`): each record's own key, content and key bound to the record id and address (D44, D45), a different key per record, a fresh nonce per seal. That a saved record's row holds exactly this is tested with T062.
  ```
- Commit S3 as one commit citing 002:T056, T061 and this directive. No trailers.

## S4. Accept when (the final tree)

```
test -f crates/meep-storage/src/records.rs \
&& [ "$(grep -c '^pub mod records;$' crates/meep-storage/src/lib.rs)" = 1 ] \
&& [ "$(grep -c '^- \[x\] T061 ' specs/002-foundation/tasks.md)" = 1 ] \
&& [ "$(grep -c '^- \[ \] T056 ' specs/002-foundation/tasks.md)" = 1 ] \
&& git diff --quiet origin/main -- Cargo.lock crates/meep-storage/Cargo.toml crates/meep-storage/src/keys.rs crates/meep-storage/src/slots.rs crates/meep-core crates/meep-web crates/meep-backup tests \
&& [ -z "$(git status --short)" ] \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

The orchestrator's dry run on the 4b tree (`52ebe8c`):
- S1.3 gave the one `E0432` error as quoted.
- S2.3 gave 9 passed.
- M1 to M6 each failed as expected, and the tree was clean after each one.
- S4: `cargo test --workspace` gave 259 passed, 0 failed (250 before, plus 9). The acceptance run gave 8 scenarios and 41 steps passed. fmt, clippy, every `check-*.sh` and `guard.sh` were clean. `Cargo.lock` was unchanged.

`cargo clippy` also prints the existing `unused dependency` manifest warnings for `meep-backup` and `meep-web`. They are not errors, and this directive leaves them alone. If jq is missing locally, `check-forbid-unsafe.sh` and `check-release-features.sh` may prove little. Report that and rely on CI.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the S1.3 line, the S2.3 pass line, the mutant failure lines and the S4 output;
   - D44-A and D45-A as the owner's answers;
   - that T061 is ticked and T056 stays open until T062;
   - that no dependency was added.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code. Report it and leave the rerun to the orchestrator.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
