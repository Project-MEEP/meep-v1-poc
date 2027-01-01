//! Helpers for the start-up tests (spec 002 T039 to T042, T044, T051). They need the test-only
//! `in-memory-key-store` feature, because start-up writes a key it made itself.

use super::clock;
use meep_core::errors::{Cause, Error};
use meep_core::ids::StoreId;
use meep_storage::keychain::{ComputerId, InMemoryKeyStore, KeyStore, KeychainKey};
use meep_storage::keys::DataKey;
use meep_storage::lock::LOCK_FILE;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots;
use meep_storage::startup::{self, OpenStore, Recovery, Refusal, Started};
use meep_storage::store::Store;
use std::cell::Cell;
use std::path::{Path, PathBuf};

/// The synthetic keys of a store made by `made_store`.
pub const DATA_KEY: [u8; 32] = [0x5A; 32];
pub const KEYCHAIN_KEY: [u8; 32] = [0xC3; 32];
pub const RECOVERY_KEY: [u8; 32] = [0x17; 32];

/// A key store in memory that counts its writes and can be told to refuse them, or to fail every
/// read as an unreachable keychain does.
#[derive(Default)]
pub struct Keys {
    inner: InMemoryKeyStore,
    pub refuse_get: Cell<bool>,
    pub refuse_set: Cell<bool>,
    pub sets: Cell<usize>,
}

impl Keys {
    pub fn new() -> Keys {
        Keys::default()
    }
}

impl KeyStore for Keys {
    fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        if self.refuse_get.get() {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        self.inner.get(store_id)
    }

    fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
        if self.refuse_set.get() {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        self.sets.set(self.sets.get() + 1);
        self.inner.set(store_id, key)
    }

    fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
        self.inner.delete(store_id)
    }

    fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
        if self.refuse_get.get() {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        self.inner.computer_id()
    }

    fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
        if self.refuse_set.get() {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        self.inner.set_computer_id(id)
    }
}

/// Start the store in `dir`.
pub fn start(dir: &Path, keys: &Keys, recovery: Recovery<'_>) -> Result<Started, Refusal> {
    startup::start(dir, keys, recovery, &clock())
}

/// The open store from any successful start.
pub fn open_store(started: Started) -> OpenStore {
    match started {
        Started::Created { mut setup } => {
            let printed = setup.show_once().expect("first display").printed();
            setup.confirm_first_run(&printed).expect("confirmed")
        }
        Started::Opened(open) | Started::Recovered { open, .. } => open,
    }
}

/// A store laid out exactly as a first run leaves it, but with the synthetic keys above, so a
/// test can reach inside it. Returns the store id.
pub fn made_store(dir: &Path, keys: &Keys) -> StoreId {
    let data_key = DataKey::from_bytes(DATA_KEY);
    let store = Store::create(dir, &data_key.db_key().unwrap(), &clock()).unwrap();
    let store_id = store.header().unwrap().store_id;
    drop(store);
    slots::create(
        dir,
        &store_id,
        &data_key,
        &KeychainKey::from_bytes(KEYCHAIN_KEY),
        &RecoveryKey::from_bytes(RECOVERY_KEY),
        &clock(),
    )
    .unwrap();
    keys.set(&store_id, &KeychainKey::from_bytes(KEYCHAIN_KEY))
        .unwrap();
    // A first run leaves the empty lock file behind too.
    drop(std::fs::File::create(dir.join(LOCK_FILE)).unwrap());
    store_id
}

/// The bytes of every file in `dir`, by name, sorted.
pub fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect();
    out.sort();
    out
}

/// What `files` must give for a folder after refused starts (contracts/logging.md, "Which refusals
/// get a line"): every file of `before` byte for byte, and the boot log as the one new file, holding
/// exactly one line, a time and a code, for each of `codes`, in order. The time is the harness
/// clock's. `before` must not hold a boot log.
pub fn with_boot_log(
    mut before: Vec<(PathBuf, Vec<u8>)>,
    dir: &Path,
    codes: &[&str],
) -> Vec<(PathBuf, Vec<u8>)> {
    let name = dir.join(meep_storage::boot_log::BOOT_FILE);
    assert!(
        before.iter().all(|(path, _)| *path != name),
        "a boot log before"
    );
    let lines: String = codes
        .iter()
        .map(|code| format!("{} {code}\n", super::CREATED_AT))
        .collect();
    before.push((name, lines.into_bytes()));
    before.sort();
    before
}

/// The names of the files in `dir`, sorted.
pub fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}
