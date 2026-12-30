//! The owner action "Remove the empty leftover restore folder" (spec 002 T095; WDP-7c N2, R5;
//! 7c2b1 item 5, EXE ruling 2026-12-08). Start never makes a store beside a leftover restore folder,
//! and names the folder; this action is the remedy. Under the store lock it re-reads the folder when
//! it runs, removes it only when it holds nothing at all, never recursively, and flushes the store
//! folder; otherwise it refuses, touching nothing, with its own named error: `RestoreLeftoverNotEmpty`,
//! `RestoreLeftoverStoreOpen` while a Meep holds the store (D186), or `RestoreLeftoverRemoveFailed`
//! when the removal fails. Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Cause, Error, RestoreFolder};
use meep_storage::lock::{self, LOCK_FILE, LockOutcome};
use meep_storage::restore::fs::{Moved, RestoreFs, StdFs};
use meep_storage::restore::leftover::{remove_empty_leftover, remove_empty_leftover_with};
use meep_storage::restore::observe::{OldFile, StoreFiles, observe};
use meep_storage::restore::record::RecordRead;
use std::io;
use std::path::{Path, PathBuf};

/// The std adapter, scripted: each listing of `folder` runs `then` on it just after it is read
/// (something happening to the folder between the action's check and its removal), and when
/// `removal_fails` is set, the removal fails with that kind instead of running (an injected
/// failure, as a folder another program holds open).
struct ScriptedFs {
    folder: PathBuf,
    then: fn(&Path),
    removal_fails: Option<io::ErrorKind>,
}

impl RestoreFs for ScriptedFs {
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        let names = StdFs.list(dir)?;
        if dir == self.folder {
            (self.then)(&self.folder);
        }
        Ok(names)
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]> {
        StdFs.sha256(path)
    }
    fn len(&self, path: &Path) -> io::Result<u64> {
        StdFs.len(path)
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
    fn remove_empty_dir(&self, dir: &Path, folder: &Path) -> io::Result<()> {
        match self.removal_fails {
            Some(kind) => Err(io::Error::from(kind)),
            None => StdFs.remove_empty_dir(dir, folder),
        }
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
    // The test plants the file directly, as another program writing into the folder would.
    let racing = ScriptedFs {
        folder: path.clone(),
        then: |folder| std::fs::write(folder.join("arrived.txt"), b"synthetic").unwrap(),
        removal_fails: None,
    };
    assert!(remove_empty_leftover_with(&racing, temp.path(), RestoreFolder::Old).is_err());
    assert_eq!(
        std::fs::read(path.join("arrived.txt")).unwrap(),
        b"synthetic"
    );
}

/// Owner decision D186 (known issue TXT-01): while a Meep holds the store, or the lock cannot be
/// told, the action refuses with its own error, naming the folder (not the read-only one, whose
/// text misleads here), and the folder is kept.
#[test]
fn the_action_refuses_while_meep_holds_the_store() {
    for (folder, lock_state) in [
        (RestoreFolder::Old, "held"),
        (RestoreFolder::Staging, "held"),
        (RestoreFolder::Old, "cannot tell"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(folder.name());
        // Created directly: the empty folder an earlier restore left.
        std::fs::create_dir(&path).unwrap();
        // Taken directly, as a running Meep holds it; or the lock's place made a folder, so the
        // lock cannot be told.
        let _held = match lock_state {
            "held" => match lock::acquire(temp.path()) {
                LockOutcome::Acquired(held) => Some(held),
                other => panic!("the test could not take the lock: {other:?}"),
            },
            _ => {
                std::fs::create_dir(temp.path().join(LOCK_FILE)).unwrap();
                None
            }
        };
        let refused = remove_empty_leftover(temp.path(), folder);
        assert_eq!(
            refused,
            Err(Error::RestoreLeftoverStoreOpen { folder }),
            "{lock_state}"
        );
        assert!(path.is_dir(), "{lock_state}");
    }
}

/// Known issue DUR-01: the folder is removed through meep-durable's `remove_empty_dir_durably`, for
/// which a folder already gone is not an error. A leftover folder that is gone by the time the
/// action removes it (here the test removes it directly, as a person deleting it by hand would)
/// leaves the action successful, as one gone before the check does, not a "could not be saved"
/// failure.
#[test]
fn a_leftover_folder_gone_before_its_removal_is_not_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("restore.staging");
    // Created directly: the folder an earlier restore left.
    std::fs::create_dir(&path).unwrap();
    let vanishing = ScriptedFs {
        folder: path.clone(),
        then: |folder| std::fs::remove_dir(folder).unwrap(),
        removal_fails: None,
    };
    assert_eq!(
        remove_empty_leftover_with(&vanishing, temp.path(), RestoreFolder::Staging),
        Ok(())
    );
    assert!(!path.exists());
}

/// The desk's ruling on #157 (known issue TXT-01): a removal or flush that fails (here injected
/// through the port, as a folder another program holds open would make it) shows the action's own
/// error, naming the folder and keeping the failure's kind for the diagnostic log, not the generic
/// could-not-be-saved one. The folder is kept.
#[test]
fn a_failed_removal_names_the_folder() {
    for (folder, kind) in [
        (RestoreFolder::Old, io::ErrorKind::PermissionDenied),
        (RestoreFolder::Staging, io::ErrorKind::Other),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(folder.name());
        // Created directly: the empty folder an earlier restore left.
        std::fs::create_dir(&path).unwrap();
        let failing = ScriptedFs {
            folder: path.clone(),
            then: |_| {},
            removal_fails: Some(kind),
        };
        let refused = remove_empty_leftover_with(&failing, temp.path(), folder);
        assert_eq!(
            refused,
            Err(Error::RestoreLeftoverRemoveFailed {
                folder,
                cause: Cause::Io(kind)
            })
        );
        let message = refused.unwrap_err().message().unwrap();
        assert!(
            message
                .args
                .contains(&("folder", folder.name().to_string())),
            "{message:?}"
        );
        assert!(path.is_dir());
    }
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
        let Started::Created { mut setup } =
            startup::start(temp.path(), &keys, Recovery::NotGiven, &clock()).unwrap()
        else {
            panic!("new store")
        };
        let typed = setup.show_once().unwrap().printed();
        drop(setup.confirm_first_run(&typed).unwrap());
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
