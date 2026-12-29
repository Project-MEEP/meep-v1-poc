//! Access to the keychain slot's wrapping key (FOUND-12, PLAN-15, FR-005). Every implementation
//! goes through the `KeyStore` trait: the operating-system keychain (`OsKeyStore`, T048) and, for
//! tests on machines without a keychain, `InMemoryKeyStore` behind the test-only
//! `in-memory-key-store` feature (FOUND-07). Nothing here logs, prints or returns key bytes.

use meep_core::errors::{Cause, Error};
use meep_core::ids::StoreId;
use std::fmt;
use std::sync::{Arc, LazyLock};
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

    /// The key a keychain entry holds. An entry of another length is `StoreKeyRejected`: the keychain
    /// answered, with something that opens no slot, so it counts as a lost key (FR-004) that recovery
    /// replaces, and never as a keychain that cannot be reached.
    fn from_entry(secret: &[u8]) -> Result<KeychainKey, Error> {
        let bytes: [u8; 32] = secret.try_into().map_err(|_| Error::StoreKeyRejected)?;
        Ok(KeychainKey::from_bytes(bytes))
    }

    /// Constant-time comparison, so tests can compare keys without exposing their bytes.
    pub fn ct_eq(&self, other: &KeychainKey) -> bool {
        self.0.as_slice().ct_eq(other.0.as_slice()).into()
    }

    /// The raw bytes, for sealing and opening the keychain slot inside this crate (T149).
    pub(crate) fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for KeychainKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeychainKey(<redacted>)")
    }
}

/// This computer's id (WDP-7c Revision 3 N16, owner decision D157 b): a random, non-secret 128-bit
/// value this computer's keychain keeps under one fixed name, `meep-computer-id`. A restore record
/// carries the id of the computer that wrote it, so a store folder synced to another computer cannot
/// finish or roll back that restore there: the other computer's keychain holds another id, or none.
/// It holds nothing secret and is not a store key; it is never counted as one (I13, X9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComputerId([u8; 16]);

impl ComputerId {
    /// A new random id, from the operating system's secure random source.
    pub fn generate() -> ComputerId {
        ComputerId(rand::random())
    }

    pub const fn from_bytes(bytes: [u8; 16]) -> ComputerId {
        ComputerId(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

/// What a keychain could list of its store entries (7c2b3, M6b, owner decision D190): every store id
/// that has an entry under this Meep's service, or "cannot tell". Never the computer id's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreIds {
    /// The ids of every store entry the keychain listed. An entry the keychain could not name is left
    /// out: the listing is used only to delete entries, so a missing id is only an entry kept.
    Listed(Vec<StoreId>),
    /// The keychain cannot list its entries (a store without search, `NotSupportedByStore`), or the
    /// listing failed: nothing is deleted on it.
    CannotTell,
}

/// The keychain entry name of the computer id (WDP-7c N16). Permanent once shipped. It cannot be
/// taken for a store's entry, whose name is a hyphenated UUID.
pub const COMPUTER_ID_ENTRY: &str = "meep-computer-id";

/// Where the keychain slot's wrapping key is kept. The entry is named by the store's `store_id`
/// (data-model.md store_header.store_id). Every implementation follows the same rules, which
/// `tests/key_store_double.rs` checks:
/// - `get` of an entry that was never set, or was deleted, is `Ok(None)`;
/// - `get` of an entry that does not hold exactly 32 bytes is `StoreKeyRejected`, and any other error
///   means the keychain cannot be asked;
/// - `set` replaces any key already held for that entry;
/// - `delete` of an entry that is not there is `Ok(())`;
/// - entries for different stores never affect each other.
///
/// The same keychain keeps this computer's id (`ComputerId`, WDP-7c N16) under its own fixed name.
/// `computer_id` of an id never stored is `Ok(None)`; an error means the keychain cannot be asked,
/// which start-up treats as "cannot tell" (D27-A). A key store that keeps no computer id (the test
/// doubles written before restore) answers with an error for both, the provided default, so a start
/// over it never makes one and a restore over it is refused before anything is written (X4(c)).
pub trait KeyStore {
    fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error>;
    fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error>;
    fn delete(&self, store_id: &StoreId) -> Result<(), Error>;

    /// This computer's id, if the keychain holds one.
    fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
        Err(keychain_failed())
    }

    /// Keep `id` as this computer's id, replacing any held.
    fn set_computer_id(&self, _id: &ComputerId) -> Result<(), Error> {
        Err(keychain_failed())
    }

    /// The store ids with an entry in this keychain, for M6b's sweep of entries no kept store uses
    /// (7c2b3, D190). The provided default is "cannot tell", so a key store that cannot list never has
    /// an entry deleted by the sweep.
    fn store_ids(&self) -> StoreIds {
        StoreIds::CannotTell
    }
}

/// The keychain service name of every real store's entry; the entry's user name is the store's
/// `store_id` (data-model.md store_header.store_id, PLAN-15). Permanent once shipped: changing it
/// would orphan every existing entry.
pub const KEYCHAIN_SERVICE: &str = "meep";

/// Whether this platform's keychain opened. The first call opens it and makes it `keyring-core`'s
/// store; the answer then stays the same until Meep restarts.
pub fn keychain_opened() -> bool {
    static OPENED: LazyLock<bool> = LazyLock::new(|| match platform_store() {
        Ok(store) => {
            keyring_core::set_default_store(store);
            true
        }
        Err(_) => false,
    });
    *OPENED
}

/// The Windows Credential Manager.
#[cfg(windows)]
fn platform_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

/// The macOS login keychain.
#[cfg(target_os = "macos")]
fn platform_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

/// The Secret Service of the person's session, over D-Bus.
#[cfg(all(unix, not(target_os = "macos")))]
fn platform_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

/// The operating system's keychain, through `keyring-core` and one store crate per platform (T048;
/// FR-005, PLAN-15, FOUND-12): the Windows Credential Manager, the macOS login keychain, or the
/// Secret Service on Linux.
/// On Windows the entry is written with `Local` persistence, so it never roams to the owner's
/// logon sessions on other computers (owner decision D21-A).
///
/// Every platform failure maps to `Error::StoreOpenFailed` with a content-free cause, because
/// the keychain is read and written only while a store is created or opened. A missing entry is
/// `Ok(None)`, not an error, and an entry of the wrong length is `StoreKeyRejected` (FR-004).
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
        self.named(&store_id.to_string())
    }

    /// The entry named `user` under this service.
    fn named(&self, user: &str) -> Result<keyring_core::Entry, Error> {
        if !keychain_opened() {
            return Err(keychain_failed());
        }
        #[cfg(windows)]
        let entry = {
            let modifiers = std::collections::HashMap::from([("persistence", "Local")]);
            keyring_core::Entry::new_with_modifiers(self.service, user, &modifiers)
        };
        #[cfg(not(windows))]
        let entry = keyring_core::Entry::new(self.service, user);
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
                KeychainKey::from_entry(&secret).map(Some)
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

    /// An entry of the wrong length under the computer id's name is an error, not "none", so it is
    /// never silently replaced.
    fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
        match self.named(COMPUTER_ID_ENTRY)?.get_secret() {
            Ok(secret) => {
                let bytes: [u8; 16] = secret
                    .as_slice()
                    .try_into()
                    .map_err(|_| keychain_failed())?;
                Ok(Some(ComputerId(bytes)))
            }
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(_) => Err(keychain_failed()),
        }
    }

    fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
        self.named(COMPUTER_ID_ENTRY)?
            .set_secret(&id.0)
            .map_err(|_| keychain_failed())
    }

    /// keyring-core 1.1.1's store `search` (`CredentialStoreApi::search`, optional: a store without it
    /// answers `NotSupportedByStore`, read here as "cannot tell"). Each platform's store, checked in its
    /// source for the versions in `Cargo.lock`, implements it:
    /// - Windows, windows-native-keyring-store 1.1.0 (`store.rs` line 135, behind its default `search`
    ///   feature): every generic credential, filtered by an optional `pattern`; the specifiers are read
    ///   back from the target name. The spec is empty and the service is matched here.
    /// - macOS, apple-native-keyring-store 1.0.3 (`keychain.rs` line 257): `service` and `user` match
    ///   the item's service and account.
    /// - Linux, zbus-secret-service-keyring-store 2.0.0 (`store.rs` line 123): the spec is the Secret
    ///   Service attributes, `service` among them; locked items are unlocked first, which may prompt.
    ///
    /// Only entries whose service is this one and whose user is a store id are listed: never the
    /// computer id's entry (`meep-computer-id`), nothing of another service.
    fn store_ids(&self) -> StoreIds {
        if !keychain_opened() {
            return StoreIds::CannotTell;
        }
        #[cfg(windows)]
        let spec: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
        #[cfg(not(windows))]
        let spec = std::collections::HashMap::from([("service", self.service)]);
        let Ok(entries) = keyring_core::Entry::search(&spec) else {
            return StoreIds::CannotTell;
        };
        let mut ids: Vec<StoreId> = entries
            .iter()
            .filter_map(|entry| entry.get_specifiers())
            .filter(|(service, user)| service == self.service && user != COMPUTER_ID_ENTRY)
            .filter_map(|(_, user)| user.parse().ok())
            .collect();
        ids.sort();
        ids.dedup();
        StoreIds::Listed(ids)
    }
}

#[cfg(feature = "in-memory-key-store")]
pub use in_memory::InMemoryKeyStore;

#[cfg(feature = "failpoints")]
pub use file::FileKeyStore;

/// A `KeyStore` kept in one file, so a crash-test child process and the test that checks what it left
/// share one keychain (PLAN-18; the restore's kill rows, directive 7c2b). Behind the test-only
/// `failpoints` feature, so a release build never has it (FOUND-07).
#[cfg(feature = "failpoints")]
mod file {
    use super::{ComputerId, Error, KeyStore, KeychainKey, StoreId, StoreIds};
    use data_encoding::HEXLOWER;
    use meep_core::errors::Cause;
    use serde_json::{Map, Value};
    use std::io::Write;
    use std::path::{Path, PathBuf};

    /// The keychain in `path`: a JSON object with `computer_id` (hex or null) and `entries` (store id to
    /// hex key). Each write replaces the file whole.
    pub struct FileKeyStore {
        path: PathBuf,
    }

    fn failed() -> Error {
        Error::StoreOpenFailed { cause: Cause::None }
    }

    impl FileKeyStore {
        pub fn at(path: &Path) -> FileKeyStore {
            FileKeyStore {
                path: path.to_path_buf(),
            }
        }

        /// The store ids that have an entry, in id order.
        pub fn store_ids(&self) -> Result<Vec<StoreId>, Error> {
            let doc = self.load()?;
            let mut ids = Vec::new();
            for name in entries(&doc).keys() {
                ids.push(name.parse().map_err(|_| failed())?);
            }
            ids.sort();
            Ok(ids)
        }

        fn load(&self) -> Result<Map<String, Value>, Error> {
            match std::fs::read(&self.path) {
                Ok(bytes) => match serde_json::from_slice(&bytes) {
                    Ok(Value::Object(doc)) => Ok(doc),
                    _ => Err(failed()),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
                Err(_) => Err(failed()),
            }
        }

        fn save(&self, doc: Map<String, Value>) -> Result<(), Error> {
            let bytes = serde_json::to_vec(&Value::Object(doc)).map_err(|_| failed())?;
            let mut tmp = self.path.clone();
            tmp.set_extension("tmp");
            let written = std::fs::File::create(&tmp).and_then(|mut file| {
                file.write_all(&bytes)?;
                file.sync_all()
            });
            written
                .and_then(|()| std::fs::rename(&tmp, &self.path))
                .map_err(|_| failed())
        }
    }

    fn entries(doc: &Map<String, Value>) -> Map<String, Value> {
        doc.get("entries")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }

    fn bytes(value: Option<&Value>) -> Result<Option<Vec<u8>>, Error> {
        match value {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => HEXLOWER
                .decode(text.as_bytes())
                .map(Some)
                .map_err(|_| failed()),
            Some(_) => Err(failed()),
        }
    }

    impl KeyStore for FileKeyStore {
        fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
            let doc = self.load()?;
            let secret = bytes(entries(&doc).get(&store_id.to_string()))?;
            secret.map(|s| KeychainKey::from_entry(&s)).transpose()
        }

        fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
            let mut doc = self.load()?;
            let mut all = entries(&doc);
            all.insert(
                store_id.to_string(),
                Value::String(HEXLOWER.encode(key.expose())),
            );
            doc.insert("entries".into(), Value::Object(all));
            self.save(doc)
        }

        fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
            let mut doc = self.load()?;
            let mut all = entries(&doc);
            all.remove(&store_id.to_string());
            doc.insert("entries".into(), Value::Object(all));
            self.save(doc)
        }

        fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
            let doc = self.load()?;
            let Some(id) = bytes(doc.get("computer_id"))? else {
                return Ok(None);
            };
            let id = id.try_into().map_err(|_| failed())?;
            Ok(Some(ComputerId::from_bytes(id)))
        }

        fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
            let mut doc = self.load()?;
            doc.insert(
                "computer_id".into(),
                Value::String(HEXLOWER.encode(id.as_bytes())),
            );
            self.save(doc)
        }

        fn store_ids(&self) -> StoreIds {
            match FileKeyStore::store_ids(self) {
                Ok(ids) => StoreIds::Listed(ids),
                Err(_) => StoreIds::CannotTell,
            }
        }
    }
}

#[cfg(feature = "in-memory-key-store")]
mod in_memory {
    use super::{ComputerId, Error, KeyStore, KeychainKey, StoreId, StoreIds};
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
        computer: RefCell<Option<ComputerId>>,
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

        fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
            Ok(*self.computer.try_borrow().map_err(|_| busy())?)
        }

        fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
            *self.computer.try_borrow_mut().map_err(|_| busy())? = Some(*id);
            Ok(())
        }

        fn store_ids(&self) -> StoreIds {
            match self.entries.try_borrow() {
                Ok(entries) => {
                    let mut ids: Vec<StoreId> = entries.keys().copied().collect();
                    ids.sort();
                    StoreIds::Listed(ids)
                }
                Err(_) => StoreIds::CannotTell,
            }
        }
    }
}
