//! The keychain beside the persistence model (WDP-7c V10; 7c2b1 ruling 17): sets and deletes can each
//! be lost by a power loss, in any order with each other and with the file operations, so after a crash
//! each entry is as it was before, or as any one call left it. Calls fail once the model's process has
//! crashed, and a test can make every set or delete fail. Entries hold no key bytes: the model check
//! opens no store, so only which store ids have an entry matters. Synthetic values only.
#![allow(dead_code)]

use super::model_fs::ModelFs;
use meep_core::errors::{Cause, Error};
use meep_core::ids::StoreId;
use meep_storage::keychain::{ComputerId, KeyStore, KeychainKey, StoreIds};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

pub struct ModelKeys<'a> {
    fs: Option<&'a ModelFs>,
    computer: RefCell<Option<ComputerId>>,
    /// `computer_id` fails, as a keychain that cannot be asked (D27-A).
    pub unavailable: Cell<bool>,
    /// `store_ids` answers "cannot tell" (a platform whose store has no search, D190).
    pub cannot_list: Cell<bool>,
    /// What the running process sees.
    entries: RefCell<BTreeSet<StoreId>>,
    /// What a crash keeps for sure: the entries before the first call.
    durable: BTreeSet<StoreId>,
    /// Each set (`true`) and delete (`false`) made, in order.
    calls: RefCell<Vec<(StoreId, bool)>>,
    pub refuse_set: Cell<bool>,
    pub refuse_delete: Cell<bool>,
    /// Deletes of these ids fail; the others succeed.
    pub refuse_delete_of: RefCell<BTreeSet<StoreId>>,
}

fn failed() -> Error {
    Error::StoreOpenFailed { cause: Cause::None }
}

impl<'a> ModelKeys<'a> {
    /// A keychain holding `entries` and `computer`, whose calls fail once `fs` has crashed.
    pub fn new(
        fs: Option<&'a ModelFs>,
        computer: Option<ComputerId>,
        entries: &[StoreId],
    ) -> ModelKeys<'a> {
        let entries: BTreeSet<StoreId> = entries.iter().copied().collect();
        ModelKeys {
            fs,
            computer: RefCell::new(computer),
            unavailable: Cell::new(false),
            cannot_list: Cell::new(false),
            durable: entries.clone(),
            entries: RefCell::new(entries),
            calls: RefCell::new(Vec::new()),
            refuse_set: Cell::new(false),
            refuse_delete: Cell::new(false),
            refuse_delete_of: RefCell::new(BTreeSet::new()),
        }
    }

    pub fn entries(&self) -> BTreeSet<StoreId> {
        self.entries.borrow().clone()
    }

    /// The computer id the keychain holds now.
    pub fn computer(&self) -> Option<ComputerId> {
        *self.computer.borrow()
    }

    pub fn calls(&self) -> Vec<(StoreId, bool)> {
        self.calls.borrow().clone()
    }

    fn alive(&self) -> Result<(), Error> {
        match self.fs {
            Some(fs) if fs.crashed() => Err(failed()),
            _ => Ok(()),
        }
    }

    /// Every keychain a power loss may leave now: per store id, the durable state or the result of any
    /// one call made on it.
    pub fn crash_states(&self) -> Vec<BTreeSet<StoreId>> {
        let mut choices: BTreeMap<StoreId, BTreeSet<bool>> = BTreeMap::new();
        for (id, set) in self.calls.borrow().iter() {
            let options = choices.entry(*id).or_default();
            options.insert(self.durable.contains(id));
            options.insert(*set);
        }
        let mut states = vec![self.durable.clone()];
        for (id, options) in choices {
            let mut next = Vec::new();
            for state in &states {
                for present in &options {
                    let mut s = state.clone();
                    if *present {
                        s.insert(id);
                    } else {
                        s.remove(&id);
                    }
                    next.push(s);
                }
            }
            states = next;
        }
        states.sort();
        states.dedup();
        states
    }
}

impl KeyStore for ModelKeys<'_> {
    fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        self.alive()?;
        Ok(self
            .entries
            .borrow()
            .contains(store_id)
            .then(|| KeychainKey::from_bytes([0x4b; 32])))
    }

    fn set(&self, store_id: &StoreId, _key: &KeychainKey) -> Result<(), Error> {
        self.alive()?;
        if self.refuse_set.get() {
            return Err(failed());
        }
        self.entries.borrow_mut().insert(*store_id);
        self.calls.borrow_mut().push((*store_id, true));
        Ok(())
    }

    fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
        self.alive()?;
        if self.refuse_delete.get() || self.refuse_delete_of.borrow().contains(store_id) {
            return Err(failed());
        }
        self.entries.borrow_mut().remove(store_id);
        self.calls.borrow_mut().push((*store_id, false));
        Ok(())
    }

    fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
        self.alive()?;
        if self.unavailable.get() {
            return Err(failed());
        }
        Ok(*self.computer.borrow())
    }

    fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
        self.alive()?;
        if self.unavailable.get() {
            return Err(failed());
        }
        *self.computer.borrow_mut() = Some(*id);
        Ok(())
    }

    fn store_ids(&self) -> StoreIds {
        if self.alive().is_err() || self.cannot_list.get() {
            return StoreIds::CannotTell;
        }
        StoreIds::Listed(self.entries.borrow().iter().copied().collect())
    }
}
