//! Undoing the prepare half of a restore (WDP-7c Revision 2 R3 as amended by Revisions 3 to 5.2: N5, N6,
//! N12, N14, Z1, Z9; directive 7c2b section 3, the in-call rollback; DL34). Before Swapping nothing of
//! the live store has moved, so a rollback removes only what prepare made:
//! - `restore.staging/` by its fixed names (`STAGING_FILES`), then the folder only if it is then empty
//!   (N12, Z9). A name outside them stays, and the folder with it: it is seen as a leftover folder,
//!   never deleted by guess (L11, V3 b);
//! - the new store's keychain entry, by the id the record holds (N5), never the live store's (Z1);
//! - then the record: removed by its exact names when no keychain work is left, or rewritten as Done
//!   with the ids still to delete, which each start retries (N6, D27-A).
//!
//! The same code serves the in-call rollback, `Prepared::cancel` and its `Drop` (N14), and the start
//! that finds a Prepared or Staged record (`at_start`, route row RollBack). It runs on the file-system
//! port, so the model check runs it over every crash state.
//!
//! 7c2b3 adds the rollback after the swap began (`undo_swap`; Revision 2 R2 per file, Revision 3 W1 and
//! W5, N7, R2): a new file in the store folder whose old file is proven in `restore.old/` is deleted by
//! its staged hash; then the RollingBack record; then each old file moved back by `rename_no_replace`,
//! or, where both names hold it (a move cut short after its link), the name in `restore.old/` removed
//! once both are proven by hash; then the folders by their fixed names, the new store's keychain entry,
//! and Done. `undo` picks the right one for a record read from disk. A damaged store's log goes through the
//! same steps as its other files when the record names it (D197): it comes back only after the new store's
//! files are gone from the store folder, so an old log never stands beside a new store.

use super::commit::{SIDE_FILES, hash_of, move_whole};
use super::fs::RestoreFs;
use super::observe::{KEYS_FILE, folder_path};
use super::record::{self, Phase, RestoreRecord};
use crate::keychain::KeyStore;
use crate::slots;
use meep_core::errors::{Cause, Error, RestoreFolder};
use meep_core::ids::StoreId;
use std::io;
use std::path::Path;

/// The link probe's two names in `restore.staging/` (WDP-7c X10).
pub const LINK_PROBE: &str = "link-probe";
pub const LINK_PROBE_2: &str = "link-probe.2";

/// Every name prepare makes in `restore.staging/`: the staged store, its side files, its key slots and
/// the link probe (N12, Z9). Nothing else is ever deleted there.
pub const STAGING_FILES: [&str; 6] = [
    "store.db",
    "store.db-wal",
    "store.db-shm",
    "store.keys",
    LINK_PROBE,
    LINK_PROBE_2,
];

/// What a rollback left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undone {
    /// Nothing of the restore is left: no record, no staging.
    Clean,
    /// A Done record keeps keychain entries still to delete; each start retries them (N6). It names
    /// the generation the Done record is left at and the ids still pending, so a restore that follows
    /// writes its own record above it and carries only those (Codex on #159).
    KeychainPending { generation: u64, left: Vec<StoreId> },
}

fn failed(e: &io::Error) -> Error {
    Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// Undo what prepare made for `record`, a Prepared or Staged record read from the store folder `dir`.
pub fn undo_prepare(
    fs: &dyn RestoreFs,
    dir: &Path,
    keys: &dyn KeyStore,
    record: &RestoreRecord,
) -> Result<Undone, Error> {
    if !matches!(record.phase, Phase::Prepared | Phase::Staged) {
        return Err(Error::RestoreInconsistent);
    }
    remove_staging(fs, dir)?;
    let mut pending = record.keychain_pending.clone();
    pending.push(record.new_store_id);
    let left = delete_entries(fs, dir, keys, record, &pending);
    settle(fs, dir, record, left)
}

/// Undo the restore `record`, read from the store folder `dir`, whatever its phase below Committed: the
/// prepare half when nothing was set aside, otherwise the swap too.
pub fn undo(
    fs: &dyn RestoreFs,
    dir: &Path,
    keys: &dyn KeyStore,
    record: &RestoreRecord,
) -> Result<Undone, Error> {
    let old = folder_path(dir, RestoreFolder::Old);
    let set_aside = match fs.list(&old) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(failed(&e)),
    };
    match record.phase {
        Phase::Prepared | Phase::Staged if !set_aside => undo_prepare(fs, dir, keys, record),
        Phase::Prepared | Phase::Staged | Phase::Swapping | Phase::RollingBack => {
            undo_swap(fs, dir, keys, record)
        }
        Phase::Committed | Phase::Done => Err(Error::RestoreInconsistent),
    }
}

/// A crash-test point (PLAN-18).
fn failpoint(name: &str) -> Result<(), Error> {
    crate::shred::failpoint(name)
}

/// The rollback after the swap began (Revision 2 R2, Revision 3 W1 and W5, N7, R2), for a record below
/// Committed. Every file is identified by hash before it is moved or deleted (M8, L11).
pub fn undo_swap(
    fs: &dyn RestoreFs,
    dir: &Path,
    keys: &dyn KeyStore,
    record: &RestoreRecord,
) -> Result<Undone, Error> {
    if record.phase >= Phase::Committed && record.phase != Phase::RollingBack {
        return Err(Error::RestoreInconsistent);
    }
    let old = folder_path(dir, RestoreFolder::Old);
    let staged = record.staged_files.map(|h| h.files()).unwrap_or_default();
    let new_hash_of = |name: &str| staged.iter().find(|(n, _)| *n == name).map(|(_, h)| *h);
    let files = record.old_files.files();
    // N7, R2: a new file in the store folder goes, by its staged hash, before the RollingBack record is
    // written (which frees the space a full disk needs for that write), only where its old file is
    // proven in `restore.old/`.
    for &(name, old_hash) in &files {
        let in_dir = hash_of(fs, &dir.join(name))?;
        let aside = hash_of(fs, &old.join(name))?;
        if aside == Some(old_hash) && in_dir.is_some() && in_dir != Some(old_hash) {
            if in_dir != new_hash_of(name) {
                return Err(Error::RestoreInconsistent);
            }
            fs.remove_file(&dir.join(name)).map_err(|e| failed(&e))?;
        }
    }
    fs.flush_dir(dir).map_err(|e| failed(&e))?;
    let rolling = if record.phase == Phase::RollingBack {
        record.clone()
    } else {
        let rolling = RestoreRecord {
            generation: record
                .generation
                .checked_add(1)
                .ok_or(Error::RestoreInconsistent)?,
            phase: Phase::RollingBack,
            ..record.clone()
        };
        record::write_next(fs, dir, &rolling)?;
        failpoint("restore.record.rolling_back")?;
        rolling
    };
    // The moves back (W1, W5).
    for (name, old_hash) in files {
        let in_dir = hash_of(fs, &dir.join(name))?;
        let aside = hash_of(fs, &old.join(name))?;
        match (in_dir, aside) {
            (None, Some(a)) if a == old_hash => {
                move_whole(fs, &old.join(name), &dir.join(name)).map_err(|e| failed(&e))?;
                failpoint("restore.back.moved")?;
            }
            (Some(d), Some(a)) if d == old_hash && a == old_hash => {
                fs.remove_file(&old.join(name)).map_err(|e| failed(&e))?;
                fs.flush_dir(&old).map_err(|e| failed(&e))?;
            }
            (Some(d), None) if d == old_hash => {}
            _ => return Err(Error::RestoreInconsistent),
        }
    }
    // `restore.old/` by its fixed names, then itself when empty; then staging.
    match fs.list(&old) {
        Ok(_) => {
            for name in SIDE_FILES {
                fs.remove_file(&old.join(name)).map_err(|e| failed(&e))?;
            }
            fs.flush_dir(&old).map_err(|e| failed(&e))?;
            remove_if_empty(fs, dir, &old)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(failed(&e)),
    }
    remove_staging(fs, dir)?;
    let mut pending = rolling.keychain_pending.clone();
    pending.push(rolling.new_store_id);
    let left = delete_entries(fs, dir, keys, &rolling, &pending);
    settle(fs, dir, &rolling, left)
}

/// Remove the folder `folder` in `dir` when it is empty, and flush `dir`. A name the restore never makes
/// stays, with its folder: a leftover the next restore names (V3 b).
pub(crate) fn remove_if_empty(fs: &dyn RestoreFs, dir: &Path, folder: &Path) -> Result<(), Error> {
    match fs.remove_empty_dir(dir, folder) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {
            fs.flush_dir(dir).map_err(|e| failed(&e))
        }
        Err(e) => Err(failed(&e)),
    }
}

/// Retry a Done record's keychain work (route row FinishDone; V2): each id is deleted, never the live
/// store's (Z1); the record goes once nothing is left, and is rewritten with what still fails.
pub fn finish_done(
    fs: &dyn RestoreFs,
    dir: &Path,
    keys: &dyn KeyStore,
    record: &RestoreRecord,
) -> Result<Undone, Error> {
    if record.phase != Phase::Done {
        return Err(Error::RestoreInconsistent);
    }
    let left = delete_entries(fs, dir, keys, record, &record.keychain_pending);
    if left == record.keychain_pending && !left.is_empty() {
        return Ok(Undone::KeychainPending {
            generation: record.generation,
            left,
        });
    }
    settle(fs, dir, record, left)
}

/// The staged store's names, then `restore.staging/` itself when it is then empty. The folder's own
/// flush makes the removals durable before the folder goes (N12).
pub(crate) fn remove_staging(fs: &dyn RestoreFs, dir: &Path) -> Result<(), Error> {
    let staging = folder_path(dir, RestoreFolder::Staging);
    let present = match fs.list(&staging) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(failed(&e)),
    };
    if !present {
        return Ok(());
    }
    for name in STAGING_FILES {
        fs.remove_file(&staging.join(name))
            .map_err(|e| failed(&e))?;
    }
    fs.flush_dir(&staging).map_err(|e| failed(&e))?;
    remove_if_empty(fs, dir, &staging)
}

/// The live store's id, read from `dir/store.keys` through the port; `None` when it does not read.
fn live_store_id(fs: &dyn RestoreFs, dir: &Path) -> Option<StoreId> {
    let bytes = fs.read(&dir.join(KEYS_FILE)).ok()?;
    slots::store_id_in(&bytes)
}

/// Delete each id's keychain entry; the ids whose delete failed, in order. Z1: the record's old store
/// (live, or kept as the safety copy), the live store and any id twice are never deleted (a kept store's
/// entry, D161, M14).
fn delete_entries(
    fs: &dyn RestoreFs,
    dir: &Path,
    keys: &dyn KeyStore,
    record: &RestoreRecord,
    ids: &[StoreId],
) -> Vec<StoreId> {
    let live = live_store_id(fs, dir);
    let mut left = Vec::new();
    for id in ids {
        let kept = *id == record.old_store_id || Some(*id) == live;
        if kept || left.contains(id) {
            continue;
        }
        if keys.delete(id).is_err() {
            left.push(*id);
        }
    }
    left
}

/// The record after the rollback's other steps: removed by its exact names when no keychain work is
/// left, otherwise Done with what is left, as the next generation.
fn settle(
    fs: &dyn RestoreFs,
    dir: &Path,
    record: &RestoreRecord,
    left: Vec<StoreId>,
) -> Result<Undone, Error> {
    let next = record
        .generation
        .checked_add(1)
        .ok_or(Error::RestoreInconsistent)?;
    if left.is_empty() {
        record::remove_below(fs, dir, next)?;
        failpoint("restore.record.removed")?;
        return Ok(Undone::Clean);
    }
    let done = RestoreRecord {
        generation: next,
        phase: Phase::Done,
        keychain_pending: left.clone(),
        ..record.clone()
    };
    record::write_next(fs, dir, &done)?;
    Ok(Undone::KeychainPending {
        generation: next,
        left,
    })
}
