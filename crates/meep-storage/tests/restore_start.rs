//! `start()` routes every start through the restore record first (spec 002 T095; WDP-7c Revision 5
//! section 3, Z2, Z10; N2; build criterion R5; Y1): the no-record and refusal rows, never a new
//! store while a restore artefact is in the folder, and the computer id made at every start that
//! finds none. On the real file system, through the public start. Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/faulty_fs.rs"]
mod faulty_fs;
#[path = "support/restore_kit.rs"]
mod restore_kit;
mod support;

use faulty_fs::{Fault, FaultyFs};
use meep_core::errors::{Cause, Error, RestoreFolder};
use meep_core::messages::MessageId;
use meep_storage::lock::LOCK_FILE;
use meep_storage::restore::at_start::at_start;
use meep_storage::restore::record::{self, Phase, file_name};
use meep_storage::startup::{self, Recovery, Refusal};
use restore_kit::{IdKeys, OTHER, THIS};
use std::collections::BTreeMap;
use std::path::Path;
use support::clock;

/// Every file and folder under `dir` but the lock file, with each file's bytes.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if prefix.is_empty() && name == LOCK_FILE {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                let path = format!("{prefix}{name}/");
                out.insert(path.clone(), Vec::new());
                walk(&entry.path(), &path, out);
            } else {
                out.insert(
                    format!("{prefix}{name}"),
                    std::fs::read(entry.path()).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, "", &mut out);
    out
}

/// A named fixture: files to make, by path in the store folder, and the refusal expected.
type Case = (&'static str, Vec<(String, Vec<u8>)>, Error);

fn refusal(dir: &Path, keys: &IdKeys) -> Refusal {
    match startup::start(dir, keys, Recovery::NotGiven, &clock()) {
        Err(refusal) => refusal,
        Ok(_) => panic!("the start was not refused"),
    }
}

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// R5, N2, I35: a restore folder holding ANY store file `dir` lacks refuses the start, names the
/// folder, and changes nothing; no new store is made over the stranded file.
#[test]
fn a_stray_folder_missing_a_live_file_refuses_and_names_it() {
    let cases = [
        (vec!["restore.old/store.db"], RestoreFolder::Old),
        (vec!["restore.old/store.keys"], RestoreFolder::Old),
        (
            vec!["store.db", "restore.staging/store.keys"],
            RestoreFolder::Staging,
        ),
        (
            vec!["restore.staging/store.db", "restore.old/store.keys"],
            RestoreFolder::Old,
        ),
    ];
    for (files, folder) in cases {
        let temp = tempfile::tempdir().unwrap();
        for f in &files {
            put(temp.path(), f, b"synthetic store file");
        }
        let before = tree(temp.path());
        let keys = IdKeys::with(Some(THIS));
        let refused = refusal(temp.path(), &keys);
        assert_eq!(
            refused,
            Refusal::Failed(Error::RestoreOldStranded { folder }),
            "{files:?}"
        );
        let message = refused.message();
        assert!(
            message
                .args
                .contains(&("folder", folder.name().to_string())),
            "{message:?}"
        );
        assert_eq!(tree(temp.path()), before, "{files:?}");
        assert_eq!(keys.calls(), ["computer_id"], "{files:?}");
    }
}

/// N2, rule 3: while any restore artefact is in the folder (a record, `restore.old/` or
/// `restore.staging/`), a start never falls through to making a new store, even where the table
/// opens normally beside it (a stray folder, or a Done record from another computer). A leftover
/// folder is named, so the owner can be offered its removal (7c2b1 item 5).
#[test]
fn start_never_creates_a_store_while_a_restore_artefact_exists() {
    let done = record::encode(&restore_kit::record(5, Phase::Done, THIS)).unwrap();
    let cases: Vec<Case> = vec![
        (
            "stranded",
            vec![("restore.old/store.db".into(), b"synthetic".to_vec())],
            Error::RestoreOldStranded {
                folder: RestoreFolder::Old,
            },
        ),
        (
            "empty stray folder",
            vec![("restore.staging/link-probe".into(), Vec::new())],
            Error::RestoreLeftoverFolder {
                folder: RestoreFolder::Staging,
            },
        ),
        (
            "side files only",
            vec![("restore.old/store.db-wal".into(), b"synthetic".to_vec())],
            Error::RestoreLeftoverFolder {
                folder: RestoreFolder::Old,
            },
        ),
        (
            "Done record from another computer",
            vec![(file_name(5), done)],
            Error::RestoreInconsistent,
        ),
    ];
    for (case, files, error) in cases {
        let temp = tempfile::tempdir().unwrap();
        for (f, bytes) in &files {
            put(temp.path(), f, bytes);
        }
        let before = tree(temp.path());
        let keys = IdKeys::with(Some(OTHER));
        assert_eq!(
            refusal(temp.path(), &keys),
            Refusal::Failed(error),
            "{case}"
        );
        assert_eq!(tree(temp.path()), before, "{case}: nothing was made");
        assert!(
            !keys.calls().contains(&"set"),
            "{case}: no keychain entry was made"
        );
    }
}

/// M10, I32, Z2: a start the table refuses changes no file and no keychain entry: the only
/// keychain call is the computer-id read, and no computer id is made while it refuses.
#[test]
fn a_refusing_start_changes_no_file_and_no_keychain_entry() {
    let swapping = restore_kit::record(2, Phase::Swapping, THIS);
    let text = String::from_utf8(record::encode(&swapping).unwrap()).unwrap();
    let too_new = text.replacen("\"1.0\"", "\"2.0\"", 1);
    assert_ne!(too_new, text);
    let cases: Vec<Case> = vec![
        (
            "stranded",
            vec![("restore.old/store.keys".into(), b"synthetic".to_vec())],
            Error::RestoreOldStranded {
                folder: RestoreFolder::Old,
            },
        ),
        (
            "unreadable record",
            vec![(file_name(2), b"not a record".to_vec())],
            Error::RestoreRecordUnreadable,
        ),
        (
            "record from a newer Meep",
            vec![(file_name(2), too_new.into_bytes())],
            Error::RestoreTooNew,
        ),
        (
            "old store not proven",
            vec![(file_name(2), text.into_bytes())],
            Error::RestoreInconsistent,
        ),
    ];
    for (case, files, error) in cases {
        let temp = tempfile::tempdir().unwrap();
        for (f, bytes) in &files {
            put(temp.path(), f, bytes);
        }
        let before = tree(temp.path());
        let keys = IdKeys::with(None);
        assert_eq!(
            refusal(temp.path(), &keys),
            Refusal::Failed(error),
            "{case}"
        );
        assert_eq!(tree(temp.path()), before, "{case}");
        assert_eq!(keys.calls(), ["computer_id"], "{case}");
        assert_eq!(*keys.id.borrow(), None, "{case}");
    }
}

#[cfg(feature = "in-memory-key-store")]
mod with_a_store {
    use super::*;
    use meep_core::ids::StoreId;
    use meep_storage::keychain::{ComputerId, InMemoryKeyStore, KeyStore, KeychainKey};
    use meep_storage::startup::Started;
    use std::cell::Cell;

    /// The in-memory key store, with a switch that makes storing the computer id fail.
    #[derive(Default)]
    struct Keys {
        inner: InMemoryKeyStore,
        refuse_id: Cell<bool>,
    }

    impl KeyStore for Keys {
        fn get(&self, id: &StoreId) -> Result<Option<KeychainKey>, Error> {
            self.inner.get(id)
        }
        fn set(&self, id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
            self.inner.set(id, key)
        }
        fn delete(&self, id: &StoreId) -> Result<(), Error> {
            self.inner.delete(id)
        }
        fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
            self.inner.computer_id()
        }
        fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
            if self.refuse_id.get() {
                return Err(Error::StoreOpenFailed {
                    cause: meep_core::errors::Cause::None,
                });
            }
            self.inner.set_computer_id(id)
        }
    }

    fn start(dir: &Path, keys: &Keys) -> Started {
        startup::start(dir, keys, Recovery::NotGiven, &clock()).unwrap()
    }

    /// Y1, Z10: every start that finds no computer id makes one, the first run included; a start
    /// that finds one keeps it; a keychain that will not store it never blocks the start.
    #[test]
    fn every_start_makes_a_computer_id_when_none() {
        let temp = tempfile::tempdir().unwrap();
        let keys = Keys::default();
        let Started::Created { mut setup } = start(temp.path(), &keys) else {
            panic!("first run")
        };
        let typed = setup.show_once().unwrap().printed();
        drop(setup.confirm_first_run(&typed).unwrap());
        let made = keys
            .computer_id()
            .unwrap()
            .expect("the first run made an id");
        assert!(matches!(start(temp.path(), &keys), Started::Opened(_)));
        assert_eq!(keys.computer_id().unwrap(), Some(made), "an id is kept");

        let temp = tempfile::tempdir().unwrap();
        let keys = Keys::default();
        keys.refuse_id.set(true);
        let Started::Created { mut setup } = start(temp.path(), &keys) else {
            panic!("first run")
        };
        let typed = setup.show_once().unwrap().printed();
        drop(setup.confirm_first_run(&typed).unwrap());
        assert_eq!(keys.computer_id().unwrap(), None);
        keys.refuse_id.set(false);
        assert!(matches!(start(temp.path(), &keys), Started::Opened(_)));
        assert!(
            keys.computer_id().unwrap().is_some(),
            "a later start makes the id the first run could not"
        );
    }
}

/// LIST-01 (owner, 2026-12-31): a store folder that cannot be listed is told as just that, with its own code,
/// never as a data file that cannot be read or as a restore that stopped. The start changes nothing.
#[test]
fn a_store_folder_that_cannot_be_listed_is_named_and_nothing_is_changed() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("store");
    put(&dir, "store.db", b"synthetic");
    put(&dir, &file_name(2), b"not a record");
    let before = tree(&dir);
    let keys = IdKeys::with(None);
    let fs = FaultyFs::new("store", Fault::ListFails);
    let refused = at_start(&fs, &dir, &keys).unwrap_err();
    assert!(fs.fired());
    assert_eq!(
        refused,
        Error::StoreFolderUnreadable {
            cause: Cause::Io(std::io::ErrorKind::PermissionDenied)
        }
    );
    assert_eq!(refused.to_string(), "E-STORE-FOLDER-UNREADABLE");
    assert_eq!(
        refused.message().unwrap().id,
        MessageId::StoreFolderUnreadable
    );
    assert_eq!(tree(&dir), before);
    assert!(!keys.calls().contains(&"set"));
}

/// LIST-01 on a real file system, through the public start, with and without the marker of an unfinished first
/// run: the two meet the unlisted folder at different places. The folder may be entered and written, not listed.
#[cfg(unix)]
#[test]
fn an_unlisted_folder_is_named_with_and_without_a_first_run_marker() {
    use std::os::unix::fs::PermissionsExt;
    for marker in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("store");
        std::fs::create_dir(&dir).unwrap();
        if marker {
            put(&dir, startup::CREATING_FILE, b"");
        }
        let before = tree(&dir);
        let mode = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode));
        mode(0o300).unwrap();
        assert!(
            std::fs::read_dir(&dir).is_err(),
            "this account may list any folder, so the test shows nothing"
        );
        let keys = IdKeys::with(None);
        let refused = refusal(&dir, &keys);
        mode(0o700).unwrap();
        assert_eq!(
            refused,
            Refusal::Failed(Error::StoreFolderUnreadable {
                cause: Cause::Io(std::io::ErrorKind::PermissionDenied)
            }),
            "marker: {marker}"
        );
        assert_eq!(tree(&dir), before, "marker: {marker}");
        assert!(!keys.calls().contains(&"set"), "marker: {marker}");
    }
}
