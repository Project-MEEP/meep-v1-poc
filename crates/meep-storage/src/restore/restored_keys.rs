//! `restored-keys/`, the list of store ids whose keychain entry a restore on this store folder made or
//! replaced (owner decision D198). M6b's sweep may delete only an entry named here, so it can never
//! remove the entry of another Meep folder on the same computer.
//!
//! The list is a folder in the store folder with one empty file per store id, named by it. Prepare adds
//! the old and the new store id, durably, before it sets the new keychain entry, so an entry a restore
//! made is named at every crash point.
//!
//! It is never pruned and never rewritten. Under V10's strict reading (D189) a finished keychain delete
//! can still be lost by a power loss, so "the entry is gone" is never proof that a name may go. The cost
//! is two empty files per restore. The folder holds no data and blocks nothing: not a start, a first
//! run, a later restore, or the leftover-folder action.

use super::commit::ensure_dir;
use super::fs::RestoreFs;
use meep_core::errors::{Cause, Error};
use meep_core::ids::StoreId;
use std::io;
use std::path::Path;

/// The list's folder, inside the store folder.
pub const RESTORED_KEYS_DIR: &str = "restored-keys";

/// Add `ids` to the list in the store folder `dir`, durably. An id already there is fine.
pub(crate) fn add(fs: &dyn RestoreFs, dir: &Path, ids: &[StoreId]) -> Result<(), Error> {
    let failed = |e: io::Error| Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    };
    let folder = dir.join(RESTORED_KEYS_DIR);
    ensure_dir(fs, dir, &folder)?;
    for id in ids {
        match fs.write_new(&folder.join(id.to_string()), &[]) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(failed(e)),
            Ok(()) | Err(_) => {}
        }
    }
    fs.flush_dir(&folder).map_err(failed)
}

/// The store ids listed in `dir`. None when the folder is not there or cannot be read, and a name that
/// is not a store id is not one: what is not listed is never swept.
pub fn listed(fs: &dyn RestoreFs, dir: &Path) -> Vec<StoreId> {
    fs.list(&dir.join(RESTORED_KEYS_DIR))
        .unwrap_or_default()
        .iter()
        .filter_map(|name| name.parse().ok())
        .collect()
}
