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
use crate::recovery::{KeyId, RecoveryKey};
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

/// Only replacement stages slots under this name.
pub(crate) const STAGED_SLOTS: &str = "store.keys.new";
/// The slot file of a first run until it is whole. A name of its own: `STAGED_SLOTS` beside an unfinished setup
/// shows that the store was in use.
pub(crate) const SETUP_SLOTS: &str = "store.keys.making";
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
    let bytes = new_slots(store_id, data_key, keychain_key, recovery_key, clock)?;
    write_new(&dir.join(SLOTS_FILE), &bytes)
}

/// As `create`, for a first run: `store.keys` gets its name only once it is whole and flushed, so a stop never
/// leaves a torn one, which every start and every discard would refuse (FIRST-01). After a failure or a stop
/// either name can be there; the first run's clean-up removes both.
pub(crate) fn create_for_setup(
    dir: &Path,
    store_id: &StoreId,
    data_key: &DataKey,
    keychain_key: &KeychainKey,
    recovery_key: &RecoveryKey,
    clock: &dyn Clock,
) -> Result<(), Error> {
    let bytes = new_slots(store_id, data_key, keychain_key, recovery_key, clock)?;
    let making = dir.join(SETUP_SLOTS);
    write_new(&making, &bytes)?;
    crate::shred::failpoint("first.slots.written")?;
    let moved = meep_durable::rename_no_replace_with(
        &making,
        &dir.join(SLOTS_FILE),
        meep_durable::NoLinks::CheckThenRename,
        || {
            let _ = meep_core::failpoint!("first.slots.linked");
        },
    );
    match moved {
        Ok(moved) if moved.flushed && !moved.source_kept => Ok(()),
        Ok(_) => Err(unreadable()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(Error::StoreExists),
        Err(e) => Err(io_failed(&e)),
    }
}

/// The bytes of a new store's slot file.
fn new_slots(
    store_id: &StoreId,
    data_key: &DataKey,
    keychain_key: &KeychainKey,
    recovery_key: &RecoveryKey,
    clock: &dyn Clock,
) -> Result<Vec<u8>, Error> {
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
    encode(&slots)
}

/// Write a new file at `path` and flush it. `StoreExists`, writing nothing, where the name is taken; after any
/// other failure the file is removed.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let mut file = match meep_durable::create_owner_only(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Error::StoreExists),
        Err(e) => return Err(io_failed(&e)),
    };
    let written = meep_core::failpoint!("slots.begun")
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all());
    if let Err(e) = written {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(io_failed(&e));
    }
    Ok(())
}

/// Read `store.keys`. A missing file is `StoreMissing`; a file with a newer layout than this Meep
/// reads is `StoreTooNew` (T051, D24); any other file that is not a slot file is
/// `StoreOpenFailed`.
pub fn read(dir: &Path) -> Result<Slots, Error> {
    let bytes = match crate::plain_file::read(&dir.join(SLOTS_FILE)) {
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

/// The store id a slot file names, read from its bytes without any key, or `None` when they are not
/// a slot file this Meep reads. For a restore's keychain cleanup, which reads the store folder through
/// its file-system port and must never delete the live store's entry (WDP-7c Z1).
pub(crate) fn store_id_in(bytes: &[u8]) -> Option<StoreId> {
    decode(bytes).map(|slots| slots.store_id)
}

/// Whether `recovery_key` opens the recovery slot of the slot file `bytes`, which must name `store_id`
/// (WDP-7c Y4: the restore's key path checks the key against the slot copy the record's hash
/// identifies, read through the file-system port). `Ok(false)` for a key that is not this store's.
pub(crate) fn recovery_opens(
    bytes: &[u8],
    store_id: &StoreId,
    recovery_key: &RecoveryKey,
) -> Result<bool, Error> {
    match recovery_unwraps(bytes, store_id, recovery_key) {
        Ok(_) => Ok(true),
        Err(Error::StoreKeyRejected) => Ok(false),
        Err(e) => Err(e),
    }
}

/// The data key in the recovery slot of the slot file `bytes`, which must name `store_id`;
/// `StoreKeyRejected` when `recovery_key` does not open that slot.
pub(crate) fn recovery_unwraps(
    bytes: &[u8],
    store_id: &StoreId,
    recovery_key: &RecoveryKey,
) -> Result<DataKey, Error> {
    let slots = decode(bytes).ok_or_else(unreadable)?;
    if slots.store_id != *store_id {
        return Err(unreadable());
    }
    let slot = slots.slot(Method::Recovery).ok_or_else(unreadable)?;
    let wrap = recovery_wrap_key(recovery_key.secret(), &slots.store_id)?;
    open(&slots.store_id, slot, wrap.expose())
}

/// Whether the recovery slot of the slot file `bytes` names `recovery_key` by its key ID (FR-056).
pub(crate) fn names_recovery_key(bytes: &[u8], recovery_key: &RecoveryKey) -> bool {
    decode(bytes)
        .and_then(|slots| slots.slot(Method::Recovery)?.key_id.clone())
        .is_some_and(|id| id == recovery_key.key_id().stored())
}

/// The key ID of every `recovery` slot, in slot order, read without any key (FR-056, owner
/// decision D37-A). v1.0 has one; listing them all lets an owner holding several printed keys
/// find the one that fits. A recovery slot without a readable key ID makes the file unreadable.
pub fn recovery_key_ids(dir: &Path) -> Result<Vec<KeyId>, Error> {
    read(dir)?
        .slots
        .iter()
        .filter(|s| s.method == Method::Recovery)
        .map(|s| {
            s.key_id
                .as_deref()
                .and_then(KeyId::from_stored)
                .ok_or_else(unreadable)
        })
        .collect()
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
    open_keychain_slot(&slots, &keychain_key).map(Some)
}

/// The data key in the keychain slot of `slots`, opened with the wrapping key the keychain gave;
/// `StoreKeyRejected` when that key does not open it. No keychain is asked, so a caller that must tell an
/// unreachable keychain apart reads it once and passes the key here (FR-004, D167 C2 b).
pub(crate) fn open_keychain_slot(
    slots: &Slots,
    keychain_key: &KeychainKey,
) -> Result<DataKey, Error> {
    let slot = slots.slot(Method::Keychain).ok_or_else(unreadable)?;
    open(&slots.store_id, slot, keychain_key.expose())
}

/// Unwrap the data key through the recovery slot. No keychain and no outside service is involved
/// (FR-054). A key that passes every check digit but is not this store's is `StoreKeyRejected`. When the slot
/// names the key by its ID and still does not open, the slot is damaged: `StoreOpenFailed`. Damage to the ID
/// itself cannot be told from a wrong key.
pub fn unwrap_with_recovery(dir: &Path, recovery_key: &RecoveryKey) -> Result<DataKey, Error> {
    let slots = read(dir)?;
    let slot = slots.slot(Method::Recovery).ok_or_else(unreadable)?;
    let wrap = recovery_wrap_key(recovery_key.secret(), &slots.store_id)?;
    open(&slots.store_id, slot, wrap.expose()).map_err(|e| match e {
        Error::StoreKeyRejected if slot.key_id == Some(recovery_key.key_id().stored()) => {
            unreadable()
        }
        other => other,
    })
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
    let staged = dir.join(STAGED_SLOTS);
    // A staged file left by a stopped rewrap is removed first, so the new one is made owner-only
    // from its first byte, as `create` makes `store.keys`.
    match std::fs::remove_file(&staged) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_failed(&e)),
    }
    let written = meep_durable::create_owner_only(&staged).and_then(|mut file| {
        file.write_all(&bytes)?;
        file.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&staged);
        return Err(io_failed(&e));
    }
    std::fs::rename(&staged, &path).map_err(|e| io_failed(&e))?;
    // The new name is flushed into the folder, so a power loss cannot bring back the old slot file
    // (WDP-7c Revision 3, N1). The rewrap has happened once the rename returns, so a failed flush is not
    // an error (review of #140, N4): if a power loss did bring the old slot back, its wrapping key no
    // longer matches the keychain, and the next start asks for the recovery key, which rewraps again
    // (D27-A). Reporting a failure for a rewrap that took effect would mislead the caller.
    // A recovery slot is different (XDL7): if a power loss brought back the old one, the recovery key the
    // owner was just given would no longer open the store. So for `Recovery`, an unflushed rewrap is an
    // error, and the caller must not treat the new key as in force.
    match meep_durable::sync_dir(dir) {
        Err(e) if method == Method::Recovery => Err(io_failed(&e)),
        _ => Ok(()),
    }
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
    // One slot per method (no-silent-skip audit, DL28): a file with two would let a rewrap's `retain` drop
    // the second without a trace, so it is refused as unreadable, like any other malformed slot file.
    let mut methods = std::collections::BTreeSet::new();
    if !slots.iter().all(|s| methods.insert(s.method.as_str())) {
        return None;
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

    /// WDP-7c Revision 3 N1 (break: no flush after the rename, as before on every platform): the
    /// rewrapped file's name is flushed into the folder before `replace` returns.
    #[test]
    fn a_rewrap_is_flushed_into_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let data_key = DataKey::from_bytes([0x5A; 32]);
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
        let store_id = store.header().unwrap().store_id;
        drop(store);
        let old = KeychainKey::from_bytes(rand::random());
        let recovery = RecoveryKey::from_bytes(rand::random());
        create(dir.path(), &store_id, &data_key, &old, &recovery, &clock()).unwrap();
        let new_bytes: [u8; 32] = rand::random();
        meep_durable::probe::take();
        replace(
            dir.path(),
            &data_key,
            Method::Keychain,
            &new_bytes,
            None,
            &clock(),
        )
        .unwrap();
        let flushes = meep_durable::probe::take_for(dir.path());
        let last = flushes.last().expect("a flush after the rename");
        assert!(last.iter().any(|n| n == SLOTS_FILE), "{flushes:?}");
        assert!(!last.iter().any(|n| n == "store.keys.new"), "{flushes:?}");
    }

    /// Review of #140, N4 (break: the flush error returned): a rewrap that took effect is `Ok` even when
    /// the folder flush fails, and the new slot is in place.
    #[test]
    fn a_rewrap_with_a_failed_flush_is_ok_and_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let data_key = DataKey::from_bytes([0x5A; 32]);
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
        let store_id = store.header().unwrap().store_id;
        drop(store);
        let old = KeychainKey::from_bytes(rand::random());
        let recovery = RecoveryKey::from_bytes(rand::random());
        create(dir.path(), &store_id, &data_key, &old, &recovery, &clock()).unwrap();
        let before = read(dir.path()).unwrap();
        let new_bytes: [u8; 32] = rand::random();
        meep_durable::probe::fail_next_sync(dir.path());
        replace(
            dir.path(),
            &data_key,
            Method::Keychain,
            &new_bytes,
            None,
            &clock(),
        )
        .unwrap();
        let after = read(dir.path()).unwrap();
        assert_ne!(
            after.slot(Method::Keychain).unwrap().wrap_nonce,
            before.slot(Method::Keychain).unwrap().wrap_nonce
        );
    }

    /// DL28, D152 (break: the one-slot-per-method check removed): a key-slot file with two slots of one
    /// method does not open, so a rewrap can never drop the second slot silently.
    #[test]
    fn a_slot_file_with_two_slots_of_one_method_does_not_open() {
        let dir = tempfile::tempdir().unwrap();
        let data_key = DataKey::from_bytes([0x5A; 32]);
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
        let store_id = store.header().unwrap().store_id;
        drop(store);
        let keychain = KeychainKey::from_bytes(rand::random());
        let recovery = RecoveryKey::from_bytes(rand::random());
        create(
            dir.path(),
            &store_id,
            &data_key,
            &keychain,
            &recovery,
            &clock(),
        )
        .unwrap();
        let path = dir.path().join(SLOTS_FILE);
        let mut doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let slots = doc["slots"].as_array_mut().unwrap();
        let mut second = slots
            .iter()
            .find(|s| s["method"] == "keychain")
            .unwrap()
            .clone();
        second["slot_id"] = serde_json::Value::from(99);
        slots.push(second);
        std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
        assert!(matches!(
            read(dir.path()),
            Err(Error::StoreOpenFailed { .. })
        ));
    }

    /// XDL7 (break: a recovery rewrap's failed flush ignored): a recovery-slot rewrap whose folder flush
    /// fails is an error, so a recovery key is never treated as in force before its slot is durable.
    #[test]
    fn a_recovery_rewrap_with_a_failed_flush_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let data_key = DataKey::from_bytes([0x5A; 32]);
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
        let store_id = store.header().unwrap().store_id;
        drop(store);
        let keychain = KeychainKey::from_bytes(rand::random());
        let recovery = RecoveryKey::from_bytes(rand::random());
        create(
            dir.path(),
            &store_id,
            &data_key,
            &keychain,
            &recovery,
            &clock(),
        )
        .unwrap();
        let new_bytes: [u8; 32] = rand::random();
        meep_durable::probe::fail_next_sync(dir.path());
        assert!(
            replace(
                dir.path(),
                &data_key,
                Method::Recovery,
                &new_bytes,
                None,
                &clock(),
            )
            .is_err()
        );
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
        // Random test keys: CodeQL flags a hard-coded value that reaches a key parameter.
        let old_bytes: [u8; 32] = rand::random();
        let new_bytes: [u8; 32] = rand::random();
        assert_ne!(old_bytes, new_bytes);
        let old = KeychainKey::from_bytes(old_bytes);
        let recovery = RecoveryKey::from_bytes([0x17; 32]);
        create(dir.path(), &store_id, &data_key, &old, &recovery, &clock()).unwrap();
        let before = read(dir.path()).unwrap();
        let db_before = std::fs::read(dir.path().join("store.db")).unwrap();

        replace(
            dir.path(),
            &data_key,
            Method::Keychain,
            &new_bytes,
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
        let opened = open(&store_id, new_slot, &new_bytes).unwrap();
        assert_eq!(opened.expose(), data_key.expose());
        assert!(matches!(
            open(&store_id, new_slot, &old_bytes),
            Err(Error::StoreKeyRejected)
        ));
        assert!(!dir.path().join("store.keys.new").exists());
    }

    /// FR-003: a rewrapped `store.keys` is owner-only, as the one `create` writes. Unix only: on
    /// Windows there are no mode bits to check, and the file takes the store folder's protection.
    #[cfg(unix)]
    #[test]
    fn a_rewrapped_slot_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let data_key = DataKey::from_bytes(rand::random());
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
        let store_id = store.header().unwrap().store_id;
        drop(store);
        let keychain = KeychainKey::from_bytes(rand::random());
        let recovery = RecoveryKey::from_bytes(rand::random());
        create(
            dir.path(),
            &store_id,
            &data_key,
            &keychain,
            &recovery,
            &clock(),
        )
        .unwrap();
        let mode =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir.path().join(SLOTS_FILE)), 0o600, "create");

        let fresh: [u8; 32] = rand::random();
        replace(
            dir.path(),
            &data_key,
            Method::Keychain,
            &fresh,
            None,
            &clock(),
        )
        .unwrap();

        assert_eq!(mode(&dir.path().join(SLOTS_FILE)), 0o600, "replace");
    }
}
