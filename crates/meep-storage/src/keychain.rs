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
