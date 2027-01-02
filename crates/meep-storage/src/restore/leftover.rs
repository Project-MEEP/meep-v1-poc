//! The owner action "Remove the empty leftover restore folder" (WDP-7c N2, R5; 7c2b1 item 5, EXE
//! ruling 2026-12-08). Start never makes a store beside a restore folder an earlier restore left
//! (`RestoreLeftoverFolder`, naming it), so a patient is never left to delete folders by hand: the
//! shell offers this action, after the owner confirms.
//!
//! It takes the store lock, so no running Meep can be using the folder. It re-reads the folder when
//! it runs, never trusting what start-up observed, and removes it only when it holds nothing at all:
//! no file and no folder, at any depth. The removal is meep-durable's `remove_empty_dir_durably`
//! (known issue DUR-01): it is not recursive, so anything that appears after the check makes it
//! fail, never deletes it; a folder already gone is not an error; then the store folder is flushed.
//! In every refusal nothing is touched. Like `startup::start`, it runs the test-feature guard first
//! (FOUND-07 item 3, D13a).

use super::fs::{RestoreFs, StdFs};
use super::observe::folder_path;
use crate::lock::{self, LockOutcome};
use crate::test_features::{self, BuildProfile};
use meep_core::errors::{Cause, Error, RestoreFolder};
use meep_core::log;
use std::io;
use std::path::Path;

/// Remove `folder` from the store folder `dir` if, and only if, it is empty. A folder already gone
/// is `Ok`. One that holds anything is `RestoreLeftoverNotEmpty`, and nothing is changed; so is a
/// store a Meep holds (`RestoreLeftoverStoreOpen`).
pub fn remove_empty_leftover(dir: &Path, folder: RestoreFolder) -> Result<(), Error> {
    test_features::check(&BuildProfile::current())
        .and_then(|()| remove_empty_leftover_with(&StdFs, dir, folder))
        // The folder is what a restore left, so the boot log takes no line beside it.
        .inspect_err(|error| log::last_resort(error.into()))
}

/// `remove_empty_leftover` over the file-system port `fs`, for the tests.
pub fn remove_empty_leftover_with(
    fs: &dyn RestoreFs,
    dir: &Path,
    folder: RestoreFolder,
) -> Result<(), Error> {
    // As `discard_unfinished_first_run`: a Meep that holds the store refuses the action, here with
    // its own error naming the folder (D186; the read-only text misleads here).
    let _lock = match lock::acquire(dir) {
        LockOutcome::Acquired(lock) => lock,
        LockOutcome::Held | LockOutcome::CannotTell(_) => {
            return Err(Error::RestoreLeftoverStoreOpen { folder });
        }
    };
    let path = folder_path(dir, folder);
    // Re-read now, under the lock.
    let entries = match fs.list(&path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(failed(&e)),
    };
    if !entries.is_empty() {
        return Err(Error::RestoreLeftoverNotEmpty { folder });
    }
    // Through meep-durable (DUR-01): not recursive, so an entry that appears after the check makes
    // this fail, and it is kept; then the store folder is flushed. A failure of either is the
    // action's own error, naming the folder (the desk's ruling on #157).
    fs.remove_empty_dir(dir, &path)
        .map_err(|e| remove_failed(folder, &e))
}

/// The removal or the flush after it failed; the kind goes to the diagnostic log only.
fn remove_failed(folder: RestoreFolder, e: &io::Error) -> Error {
    Error::RestoreLeftoverRemoveFailed {
        folder,
        cause: Cause::Io(e.kind()),
    }
}

fn failed(e: &io::Error) -> Error {
    Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    }
}
