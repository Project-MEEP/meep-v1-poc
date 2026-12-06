//! Editing a store outside Meep, for the acceptance tests only (spec 002 T081; owner decisions
//! D74-B, D80-A). It stands in for someone who has the key and opens the encrypted store with
//! another program, so Story 4's tampering scenarios run end to end on the real encrypted store
//! (D64-A). It offers named edits only, each a fixed statement through `sql`, so no SQL is built at
//! run time and no connection or key leaves the crate (SEC-05, PL-57). It is compiled only with the
//! test-only `in-memory-key-store` feature and opens through `Store::open`, so the start-up guard
//! refuses it in any other build or without the test variable (FOUND-07). It takes no lock: a test
//! uses it only after Meep has stopped (FR-024).

use crate::keychain::KeyStore;
use crate::slots;
use crate::store::Store;
use meep_core::errors::Error;
use std::path::Path;

/// Embedded so the release check finds it if this module ever reaches a build (FOUND-07).
#[used]
static OUTSIDE_EDIT_MARKER: &str = "MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE";

/// An encrypted store opened as another program with the right key would open it.
pub struct OutsideEdit {
    _store: Store,
}

impl OutsideEdit {
    /// Open the store in `dir` with the key this computer's keychain holds for it, through
    /// `Store::open` (so the start-up guard applies), with no lock and none of Meep's rules.
    pub fn open(dir: &Path, key_store: &dyn KeyStore) -> Result<OutsideEdit, Error> {
        let data_key =
            slots::unwrap_with_keychain(dir, key_store)?.ok_or(Error::StoreKeyRejected)?;
        let store = Store::open(dir, &data_key.db_key()?)?;
        Ok(OutsideEdit { _store: store })
    }

    /// Stub (tests first): does nothing yet.
    pub fn try_change_entry(&mut self, _seq: u64) -> Result<(), Error> {
        Ok(())
    }

    /// Stub (tests first): does nothing yet.
    pub fn try_remove_entry(&mut self, _seq: u64) -> Result<(), Error> {
        Ok(())
    }

    /// Stub (tests first): does nothing yet.
    pub fn edit_entry(&mut self, _seq: u64) -> Result<(), Error> {
        Ok(())
    }

    /// Stub (tests first): does nothing yet.
    pub fn remove_entry(&mut self, _seq: u64) -> Result<(), Error> {
        Ok(())
    }

    /// Stub (tests first): does nothing yet.
    pub fn move_entry(&mut self, _seq: u64) -> Result<(), Error> {
        Ok(())
    }

    /// Stub (tests first): does nothing yet.
    pub fn damage_last_page(self) -> Result<(), Error> {
        Ok(())
    }
}
