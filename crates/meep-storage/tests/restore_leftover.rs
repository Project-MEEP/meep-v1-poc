//! The owner action "Remove the empty leftover restore folder" (spec 002 T095; WDP-7c N2, R5;
//! 7c2b1 item 5, EXE ruling 2026-12-08). Start never makes a store beside a leftover restore folder,
//! and names the folder; this action is the remedy. Under the store lock it re-reads the folder when
//! it runs, removes it only when it holds nothing at all, never recursively, and flushes the store
//! folder; otherwise it refuses with `RestoreLeftoverNotEmpty` and touches nothing. Synthetic values
//! only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Error, RestoreFolder};
use meep_storage::restore::fs::{Moved, RestoreFs, StdFs};
use meep_storage::restore::leftover::{remove_empty_leftover, remove_empty_leftover_with};
use meep_storage::restore::observe::{OldFile, StoreFiles, observe};
use meep_storage::restore::record::RecordRead;
use std::io;
use std::path::{Path, PathBuf};

/// The std adapter, except that each listing of `folder` plants a file in it just after it is read:
/// something appearing between the action's check and its removal.
struct PlantsAfterListing {
    folder: PathBuf,
}

impl RestoreFs for PlantsAfterListing {
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        let names = StdFs.list(dir)?;
        if dir == self.folder {
            std::fs::write(self.folder.join("arrived.txt"), b"synthetic").unwrap();
        }
        Ok(names)
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]> {
        StdFs.sha256(path)
    }
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        StdFs.write_new(path, bytes)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        StdFs.remove_file(path)
    }
    fn create_dir(&self, path: &Path) -> io::Result<()> {
        StdFs.create_dir(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        StdFs.remove_dir(path)
    }
    fn flush_dir(&self, dir: &Path) -> io::Result<()> {
        StdFs.flush_dir(dir)
    }
    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<Moved> {
        StdFs.rename_no_replace(from, to)
    }
}

/// Item 5: one file at depth 2 (and, separately, an empty sub-folder) is "not empty": refused,
/// naming the folder, and the folder and the file are still there.
#[test]
fn a_leftover_folder_with_a_file_is_not_removed() {
    for (folder, inside) in [
        (RestoreFolder::Old, Some("sub/notes.txt")),
        (RestoreFolder::Staging, Some("sub/notes.txt")),
        (RestoreFolder::Old, None),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(folder.name());
        std::fs::create_dir_all(path.join("sub")).unwrap();
        if let Some(rel) = inside {
            std::fs::write(path.join(rel), b"synthetic").unwrap();
        }
        let refused = remove_empty_leftover(temp.path(), folder);
        assert_eq!(refused, Err(Error::RestoreLeftoverNotEmpty { folder }));
        let message = refused.unwrap_err().message().unwrap();
        assert!(
            message
                .args
                .contains(&("folder", folder.name().to_string())),
            "{message:?}"
        );
        assert!(path.join("sub").is_dir());
        if let Some(rel) = inside {
            assert_eq!(std::fs::read(path.join(rel)).unwrap(), b"synthetic");
        }
    }
}

/// Item 5: the action re-reads the folder when it runs, never trusting what start-up observed. A
/// file planted after the observation stops it; a file that appears between its own check and the
/// removal is not deleted either, because the removal is not recursive.
#[test]
fn a_file_that_appears_after_observe_stops_the_removal() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("restore.old");
    std::fs::create_dir(&path).unwrap();
    let seen = observe(&StdFs, temp.path(), &RecordRead::None).unwrap();
    assert_eq!(
        seen.old,
        Some(StoreFiles {
            db: OldFile::Absent,
            keys: OldFile::Absent
        })
    );
    std::fs::write(path.join("notes.txt"), b"synthetic").unwrap();
    assert_eq!(
        remove_empty_leftover(temp.path(), RestoreFolder::Old),
        Err(Error::RestoreLeftoverNotEmpty {
            folder: RestoreFolder::Old
        })
    );
    assert_eq!(std::fs::read(path.join("notes.txt")).unwrap(), b"synthetic");

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("restore.old");
    std::fs::create_dir(&path).unwrap();
    let racing = PlantsAfterListing {
        folder: path.clone(),
    };
    assert!(remove_empty_leftover_with(&racing, temp.path(), RestoreFolder::Old).is_err());
    assert_eq!(
        std::fs::read(path.join("arrived.txt")).unwrap(),
        b"synthetic"
    );
}

#[cfg(feature = "in-memory-key-store")]
mod with_a_store {
    use super::*;
    use meep_storage::keychain::InMemoryKeyStore;
    use meep_storage::startup::{self, Recovery, Refusal, Started};
    use support::clock;

    /// Item 5: start refuses beside an empty leftover folder and names it; after the action removes
    /// it, start makes the store (first run) or opens it normally.
    #[test]
    fn removing_an_empty_leftover_folder_lets_start_continue() {
        for folder in [RestoreFolder::Old, RestoreFolder::Staging] {
            let temp = tempfile::tempdir().unwrap();
            std::fs::create_dir(temp.path().join(folder.name())).unwrap();
            let keys = InMemoryKeyStore::new();
            let refused = startup::start(temp.path(), &keys, Recovery::NotGiven, &clock());
            assert!(matches!(
                refused,
                Err(Refusal::Failed(Error::RestoreLeftoverFolder { folder: f })) if f == folder
            ));
            assert_eq!(remove_empty_leftover(temp.path(), folder), Ok(()));
            assert!(!temp.path().join(folder.name()).exists());
            let started = startup::start(temp.path(), &keys, Recovery::NotGiven, &clock());
            assert!(matches!(started, Ok(Started::Created { .. })));
        }
        // Beside a live store the start opens; once Meep has closed it, the action removes the
        // folder and the store opens again, unchanged.
        let temp = tempfile::tempdir().unwrap();
        let keys = InMemoryKeyStore::new();
        drop(startup::start(temp.path(), &keys, Recovery::NotGiven, &clock()).unwrap());
        std::fs::create_dir(temp.path().join("restore.old")).unwrap();
        drop(startup::start(temp.path(), &keys, Recovery::NotGiven, &clock()).unwrap());
        assert_eq!(
            remove_empty_leftover(temp.path(), RestoreFolder::Old),
            Ok(())
        );
        assert!(!temp.path().join("restore.old").exists());
        let opened = startup::start(temp.path(), &keys, Recovery::NotGiven, &clock());
        assert!(matches!(opened, Ok(Started::Opened(_))));
    }
}
