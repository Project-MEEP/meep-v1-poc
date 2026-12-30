//! M6b, the eventual half of M6 (owner decision D190; 7c2b3 addendum section 3 items 1 to 3). Under
//! V10's strict reading (D189), a keychain set or delete can be lost by a power loss even after it
//! finished, so "exactly one entry per kept store" cannot hold at a crash. M6a holds there: every kept
//! store opens, with its entry or with the recovery key the owner confirmed. M6b is this sweep: at a
//! later start that finds nothing of a restore in the folder, an entry a restore here made or replaced
//! (`restored_keys`, owner decision D198) and no kept store uses is removed. The kept stores are the live
//! store (`store.keys` in the store folder) and each safety copy (`store.keys` in each folder under
//! `safety/`, whatever its name). An entry no restore here named is another Meep folder's, and stays.
//!
//! It deletes only when it can tell: the keychain must list its entries (`KeyStore::store_ids`; a
//! platform that cannot gets a known-issues row and no sweep, D190), there must be no restore record and
//! no restore folder, the live store's id must read, and every `store.keys` under `safety/` must read.
//! Any doubt deletes nothing. It is best effort and silent: a failed delete is tried at the next start.
//! The computer id's entry is never listed (`StoreIds`), so it is never touched.
//!
//! An entry is only a slot-wrapping key; it opens a file only with a `store.keys` of the same store id
//! (addendum section 3 item 4). An entry left for a safety copy removed by hand is still a live key for
//! any other copy of that store's two files (an OS backup, a synced folder); this sweep removes it at the
//! next start where listing works.

use super::fs::RestoreFs;
use super::observe::{DB_FILE, KEYS_FILE, folder_path};
use super::record::{self, RecordRead};
use super::restored_keys;
use crate::keychain::{KeyStore, StoreIds};
use crate::slots;
use meep_core::errors::RestoreFolder;
use meep_core::ids::StoreId;
use std::io;
use std::path::Path;

/// The folder the safety copies are kept in (D161 S2).
const SAFETY_DIR: &str = "safety";

/// Remove every keychain entry that the keychain lists, a restore in `dir` made or replaced, and no kept
/// store in `dir` uses. The ids removed; none when it cannot tell.
pub fn sweep(fs: &dyn RestoreFs, dir: &Path, keys: &dyn KeyStore) -> Vec<StoreId> {
    let StoreIds::Listed(listed) = keys.store_ids() else {
        return Vec::new();
    };
    let Some(kept) = kept_stores(fs, dir) else {
        return Vec::new();
    };
    let ours = restored_keys::listed(fs, dir);
    let mut removed = Vec::new();
    for id in listed {
        if ours.contains(&id) && !kept.contains(&id) && keys.delete(&id).is_ok() {
            removed.push(id);
        }
    }
    removed
}

/// Whether `path` is a folder that is there; `None` when that cannot be told.
fn present(fs: &dyn RestoreFs, path: &Path) -> Option<bool> {
    match fs.list(path) {
        Ok(_) => Some(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    }
}

/// The store id of the slot file at `path`, or `None` when it does not read.
fn store_id_at(fs: &dyn RestoreFs, path: &Path) -> Option<StoreId> {
    slots::store_id_in(&fs.read(path).ok()?)
}

/// The ids of every kept store in `dir`, or `None` when any doubt remains.
pub fn kept_stores(fs: &dyn RestoreFs, dir: &Path) -> Option<Vec<StoreId>> {
    if !matches!(record::read_highest(fs, dir).ok()?, RecordRead::None) {
        return None;
    }
    for folder in [RestoreFolder::Old, RestoreFolder::Staging] {
        if present(fs, &folder_path(dir, folder))? {
            return None;
        }
    }
    fs.len(&dir.join(DB_FILE)).ok()?;
    let mut kept = vec![store_id_at(fs, &dir.join(KEYS_FILE))?];
    let root = dir.join(SAFETY_DIR);
    let names = match fs.list(&root) {
        Ok(names) => names,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return None,
    };
    for name in names {
        let copy = root.join(&name);
        let inside = match fs.list(&copy) {
            Ok(inside) => inside,
            // A file directly in `safety/` is no copy.
            Err(e) if e.kind() == io::ErrorKind::NotADirectory => continue,
            Err(_) => return None,
        };
        if inside.iter().any(|n| n == KEYS_FILE) {
            kept.push(store_id_at(fs, &copy.join(KEYS_FILE))?);
        }
    }
    Some(kept)
}
