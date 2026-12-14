//! Helpers for the restore tests (spec 002 T095, T097; WDP-7c Revision 5): a key store double that
//! keeps a computer id and logs every call, synthetic store files, and records built field by
//! field. Every value here is synthetic.
#![allow(dead_code)]

use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_storage::keychain::{ComputerId, KeyStore, KeychainKey};
use meep_storage::restore::record::{Hashes, Phase, RestoreRecord};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};

/// This computer's id, as the double holds it.
pub const THIS: ComputerId = ComputerId::from_bytes([0x11; 16]);
/// Another computer's id.
pub const OTHER: ComputerId = ComputerId::from_bytes([0x22; 16]);

/// Synthetic store files: the old store's, and the restore's new (staged) ones.
pub const OLD_DB: &[u8] = b"synthetic old store.db";
pub const OLD_KEYS: &[u8] = b"synthetic old store.keys";
pub const NEW_DB: &[u8] = b"synthetic new store.db";
pub const NEW_KEYS: &[u8] = b"synthetic new store.keys";

pub fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn old_hashes() -> Hashes {
    Hashes {
        db: sha(OLD_DB),
        keys: sha(OLD_KEYS),
        log: None,
    }
}

pub fn new_hashes() -> Hashes {
    Hashes {
        db: sha(NEW_DB),
        keys: sha(NEW_KEYS),
        log: None,
    }
}

/// A record of `generation` in `phase`, written on `computer`, with the synthetic hashes.
pub fn record(generation: u64, phase: Phase, computer: ComputerId) -> RestoreRecord {
    RestoreRecord {
        generation,
        phase,
        old_store_id: StoreId::new(),
        new_store_id: StoreId::new(),
        old_files: old_hashes(),
        staged_files: (phase != Phase::Prepared).then(new_hashes),
        computer_id: computer,
        adopted_by_recovery_key: false,
        keychain_pending: Vec::new(),
        safety: None,
    }
}

/// A key store double: no store key is kept (the tests that use it never open a store), the
/// computer id is kept, and every call is logged by name, so a test can show a refusal touched
/// nothing in the keychain but the computer-id read (M10, I32).
#[derive(Default)]
pub struct IdKeys {
    pub id: RefCell<Option<ComputerId>>,
    /// Every call fails, as an unreachable keychain does (D27-A).
    pub unavailable: Cell<bool>,
    pub calls: RefCell<Vec<&'static str>>,
}

impl IdKeys {
    pub fn with(id: Option<ComputerId>) -> IdKeys {
        IdKeys {
            id: RefCell::new(id),
            ..IdKeys::default()
        }
    }

    pub fn calls(&self) -> Vec<&'static str> {
        self.calls.borrow().clone()
    }

    fn call(&self, name: &'static str) -> Result<(), Error> {
        self.calls.borrow_mut().push(name);
        if self.unavailable.get() {
            return Err(Error::StoreOpenFailed {
                cause: meep_core::errors::Cause::None,
            });
        }
        Ok(())
    }
}

impl KeyStore for IdKeys {
    fn get(&self, _store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        self.call("get").map(|()| None)
    }

    fn set(&self, _store_id: &StoreId, _key: &KeychainKey) -> Result<(), Error> {
        self.call("set")
    }

    fn delete(&self, _store_id: &StoreId) -> Result<(), Error> {
        self.call("delete")
    }

    fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
        self.call("computer_id")?;
        Ok(*self.id.borrow())
    }

    fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
        self.call("set_computer_id")?;
        *self.id.borrow_mut() = Some(*id);
        Ok(())
    }
}
