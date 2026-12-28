//! The launch file on disk (SHELL work order slice 6; FR-052, FOUND-11, F1, F9, T138 and T139, file
//! part). Made-up bytes only; the expiry is driven by handed-in instants, so nothing sleeps. The
//! clean-up's failures, one at a time, are tested in the module with a disk that fails on demand.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_storage::lock::{self, LockOutcome, StoreLock};
use meep_web::launch_file::{LaunchFileError, write_launch_file};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const CONTENT: &[u8] = b"<html>made-up launch page</html>";

/// A store folder and a launch folder side by side in one throwaway folder.
struct Place {
    _root: tempfile::TempDir,
    store: PathBuf,
    folder: PathBuf,
}

fn place() -> Place {
    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("store");
    fs::create_dir(&store).unwrap();
    let folder = root.path().join("launch");
    Place {
        store,
        folder,
        _root: root,
    }
}

fn held(store: &Path) -> StoreLock {
    match lock::acquire(store) {
        LockOutcome::Acquired(lock) => lock,
        other => panic!("the store lock was not taken: {other:?}"),
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A made-up launch file name: the whole shape, with a repeated byte.
fn launch_name(byte: u8) -> String {
    let digits = format!("{byte:02x}").repeat(32);
    format!("meep-launch-{digits}.html")
}

#[cfg(all(unix, not(target_os = "macos")))]
mod judged {
    use super::*;
    use meep_web::launch_file::{
        Cleanup, Expiry, LAUNCH_LIFETIME, OldFileStage, is_launch_file_name,
    };
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::time::Duration;

    #[test]
    fn the_file_holds_the_bytes_and_is_exactly_0600() {
        let p = place();
        let lock = held(&p.store);
        let written = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap();
        let path = written.file.path();
        assert_eq!(path.parent().unwrap(), p.folder);
        assert!(is_launch_file_name(
            path.file_name().unwrap().to_str().unwrap()
        ));
        assert_eq!(fs::read(path).unwrap(), CONTENT);
        let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "found {mode:o}");
        assert!(written.old_files.is_empty());
    }

    #[test]
    fn old_launch_files_go_before_a_new_one_is_written() {
        let p = place();
        let _judged = meep_durable::private_folder(&p.folder).unwrap();
        let old = [launch_name(1), launch_name(2)];
        for n in &old {
            fs::write(p.folder.join(n), b"old").unwrap();
        }
        let lock = held(&p.store);
        let written = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap();
        let now_there = names_in(&p.folder);
        assert_eq!(
            now_there,
            vec![
                written
                    .file
                    .path()
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned()
            ]
        );
        assert!(written.old_files.is_empty());
    }

    /// The second start cannot take the lock the first one holds, so it never gets to write or delete:
    /// the type of `write_launch_file` leaves it nothing to lend.
    #[test]
    fn a_refused_second_start_leaves_the_first_ones_file() {
        let p = place();
        let lock = held(&p.store);
        let first = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap();
        assert!(matches!(lock::acquire(&p.store), LockOutcome::Held));
        assert_eq!(fs::read(first.file.path()).unwrap(), CONTENT);
        assert_eq!(names_in(&p.folder).len(), 1);
    }

    #[test]
    fn the_folder_never_follows_store_dir() {
        let p = place();
        // A launch-shaped file in the store folder is not in the launch folder's reach.
        let in_store = p.store.join(launch_name(3));
        fs::write(&in_store, b"not yours").unwrap();
        let lock = held(&p.store);
        let written = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap();
        assert_eq!(written.file.path().parent().unwrap(), p.folder);
        assert!(in_store.exists(), "a file in the store folder was deleted");
        let own = in_store.file_name().unwrap().to_str().unwrap().to_owned();
        let found = names_in(&p.store);
        assert!(
            found.iter().all(|n| n == "store.lock" || *n == own),
            "the store folder gained something: {found:?}"
        );
    }

    #[test]
    fn the_file_is_gone_after_use_and_after_expiry() {
        let p = place();
        let lock = held(&p.store);
        let t0 = Instant::now();
        let file = write_launch_file(&lock, &p.folder, CONTENT, t0)
            .unwrap()
            .file;
        let almost = t0 + LAUNCH_LIFETIME - Duration::from_secs(1);
        assert_eq!(file.expire(almost).unwrap(), Expiry::NotYet);
        assert!(file.path().exists());
        assert_eq!(file.expire(t0 + LAUNCH_LIFETIME).unwrap(), Expiry::Removed);
        assert!(!file.path().exists());
        file.remove().unwrap(); // already gone: not an error

        let again = write_launch_file(&lock, &p.folder, CONTENT, Instant::now())
            .unwrap()
            .file;
        again.remove().unwrap();
        assert!(!again.path().exists(), "gone after use");
    }

    #[test]
    fn a_failure_to_delete_is_reported() {
        let p = place();
        let lock = held(&p.store);
        let t0 = Instant::now();
        let file = write_launch_file(&lock, &p.folder, CONTENT, t0)
            .unwrap()
            .file;
        let path = file.path().to_path_buf();
        fs::remove_file(&path).unwrap();
        // A folder in the file's place cannot be removed as a file, whoever runs the test.
        fs::create_dir(&path).unwrap();
        assert!(file.expire(t0 + LAUNCH_LIFETIME).is_err());
        assert!(file.remove().is_err());
    }

    #[test]
    fn only_launch_files_are_deleted() {
        let p = place();
        let _judged = meep_durable::private_folder(&p.folder).unwrap();
        let good = launch_name(4);
        let keep_files = [
            "notes.txt".to_owned(),
            "meep-launch-.html".to_owned(),
            format!("{good}.bak"),
            format!("x{good}"),
            good.to_uppercase(),
            good.replace(".html", ".htm"),
        ];
        for n in &keep_files {
            fs::write(p.folder.join(n), b"mine").unwrap();
        }
        let folder_named_like_one = p.folder.join(launch_name(5));
        fs::create_dir(&folder_named_like_one).unwrap();
        fs::write(folder_named_like_one.join("inside"), b"mine").unwrap();
        let victim = p._root.path().join("victim");
        fs::write(&victim, b"mine").unwrap();
        let link_named_like_one = p.folder.join(launch_name(6));
        symlink(&victim, &link_named_like_one).unwrap();
        let old = p.folder.join(&good);
        fs::write(&old, b"old").unwrap();

        let lock = held(&p.store);
        let written = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap();

        assert!(!old.exists(), "the old launch file is deleted");
        for n in &keep_files {
            assert!(p.folder.join(n).exists(), "{n} was deleted");
        }
        assert!(folder_named_like_one.join("inside").exists());
        assert_eq!(fs::read(&victim).unwrap(), b"mine");
        assert!(fs::symlink_metadata(&link_named_like_one).is_ok());
        assert!(written.file.path().exists());
        assert!(written.old_files.is_empty());
    }

    /// The folder is judged before anything is deleted: a refused folder keeps its old files.
    #[test]
    fn a_refused_folder_is_judged_before_anything_is_deleted() {
        let p = place();
        fs::create_dir(&p.folder).unwrap();
        let old = p.folder.join(launch_name(7));
        fs::write(&old, b"old").unwrap();
        fs::set_permissions(&p.folder, fs::Permissions::from_mode(0o755)).unwrap();
        let lock = held(&p.store);
        let err = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap_err();
        assert!(
            matches!(
                err,
                LaunchFileError::Folder(meep_durable::PrivateFolderError::TooWide(_))
            ),
            "{err:?}"
        );
        assert_eq!(names_in(&p.folder), vec![launch_name(7)]);
    }

    // The folder flush is made to fail with meep-durable's own test feature `probe` (a dev-only edge
    // of meep-web, no new package): the next flush of that exact folder on this thread fails, once.

    #[test]
    fn a_failed_write_that_is_cleaned_up_says_removed() {
        let p = place();
        let lock = held(&p.store);
        meep_durable::probe::fail_next_sync(&p.folder);
        let err = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap_err();
        let LaunchFileError::Write {
            cleanup, old_files, ..
        } = err
        else {
            panic!("expected Write");
        };
        assert!(matches!(cleanup, Cleanup::Removed), "{cleanup:?}");
        assert!(old_files.is_empty());
        assert!(names_in(&p.folder).is_empty(), "the failed file remains");
    }

    #[test]
    fn a_failed_write_whose_cleanup_flush_also_fails_says_removed_not_flushed() {
        let p = place();
        let lock = held(&p.store);
        meep_durable::probe::fail_next_sync(&p.folder);
        meep_durable::probe::fail_next_sync(&p.folder);
        let err = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap_err();
        let LaunchFileError::Write { cleanup, .. } = err else {
            panic!("expected Write");
        };
        assert!(
            matches!(cleanup, Cleanup::RemovedNotFlushed(_)),
            "{cleanup:?}"
        );
        assert!(
            names_in(&p.folder).is_empty(),
            "the file is gone either way"
        );
    }

    #[test]
    fn a_failed_flush_after_removing_an_old_file_comes_back_beside_the_new_one() {
        let p = place();
        let _judged = meep_durable::private_folder(&p.folder).unwrap();
        fs::write(p.folder.join(launch_name(9)), b"old").unwrap();
        let lock = held(&p.store);
        meep_durable::probe::fail_next_sync(&p.folder);
        let written = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap();
        assert_eq!(written.old_files.len(), 1);
        assert_eq!(written.old_files[0].stage, OldFileStage::Remove);
        assert!(written.file.path().exists());
    }
}

/// Where permissions are not judged, the answer is an error of its own, and nothing is written or deleted.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_folder_that_is_not_judged_is_an_error_and_nothing_is_written() {
    let p = place();
    fs::create_dir(&p.folder).unwrap();
    // Private on Unix, so that macOS reaches the answer under test and not `TooWide`.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p.folder, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let old = p.folder.join(launch_name(8));
    fs::write(&old, b"old").unwrap();
    let lock = held(&p.store);
    let err = write_launch_file(&lock, &p.folder, CONTENT, Instant::now()).unwrap_err();
    assert!(matches!(err, LaunchFileError::FolderNotJudged), "{err:?}");
    assert_eq!(names_in(&p.folder), vec![launch_name(8)]);
}
