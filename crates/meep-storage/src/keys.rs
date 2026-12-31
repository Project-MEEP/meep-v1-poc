//! The key hierarchy (data-model.md "Key hierarchy"; PLAN-15, FOUND-12, FR-005, FR-009).
//!
//! The data key (the "store key", FOUND-12) is 32 random bytes, one per store. HKDF-SHA-256 with
//! distinct labels derives from it the SQLCipher database key, the record-wrapping key and the
//! Diagnostic log's key. The
//! recovery wrap key comes from the recovery key's 256 bits, salted with the store id. Where the
//! data key comes from (a key slot unwrapped by the keychain or recovery wrapping key) is not
//! this module's concern: `slots.rs` (T149) and `recovery.rs` (T050) unwrap it and hand it here.
//!
//! A purpose value (T068, FR-012) is HMAC-SHA-256 of the feature's input under a purpose subkey,
//! HKDF-SHA-256 of the record's own key with the label `meep/purpose/<purpose>`. It is tied to that
//! record's key, so it means nothing once the key is destroyed, and the input cannot be read back.
//!
//! Every secret is wiped when dropped, cannot be copied, cloned, printed or serialized, and its
//! `Debug` output never shows the bytes. Nothing here logs.

use crate::records::RecordKey;
use crate::store::DbKey;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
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
/// HKDF label for the database key of the Diagnostic log, and of nothing else (T133, PLAN-28).
pub const DIAGNOSTIC_LOG_LABEL: &[u8] = b"meep/diagnostic-log/v1";
/// HKDF label for the key that unwraps the data key in the recovery slot.
pub const RECOVERY_WRAP_LABEL: &[u8] = b"meep/recovery-wrap/v1";
/// The start of a purpose subkey's HKDF label; the purpose follows (data-model.md key hierarchy).
pub const PURPOSE_LABEL: &[u8] = b"meep/purpose/";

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

    /// The Diagnostic log's database key: HKDF-SHA-256, no salt, label `meep/diagnostic-log/v1`.
    pub fn diagnostic_key(&self) -> Result<DbKey, Error> {
        let subkey = self.diagnostic_subkey()?;
        Ok(DbKey::from_bytes(*subkey.0))
    }

    /// The Diagnostic log's key as a `Subkey`, for comparison in tests.
    pub fn diagnostic_subkey(&self) -> Result<Subkey, Error> {
        derive(None, self.0.as_slice(), DIAGNOSTIC_LOG_LABEL)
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

/// The purpose value for `purpose` and `input` under `record_key` (T068, FR-012, PLAN-15):
/// HMAC-SHA-256 of `input` under HKDF-SHA-256 of the record key, no salt, label
/// `meep/purpose/<purpose>`. The purpose is the whole rest of the label, so two purposes never
/// share a subkey. The subkey is wiped when this returns; nothing is kept.
pub fn purpose_value(
    record_key: &RecordKey,
    purpose: &str,
    input: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut label = Vec::with_capacity(PURPOSE_LABEL.len() + purpose.len());
    label.extend_from_slice(PURPOSE_LABEL);
    label.extend_from_slice(purpose.as_bytes());
    let subkey = derive(None, record_key.expose(), &label)?;
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(subkey.expose())
        .map_err(|_| Error::StoreFailed { cause: Cause::None })?;
    mac.update(input);
    Ok(mac.finalize().into_bytes().to_vec())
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
