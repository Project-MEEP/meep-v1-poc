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
