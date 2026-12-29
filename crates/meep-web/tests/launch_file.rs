//! The launch file on disk (SHELL work order slice 6; FR-052, FOUND-11, F1, F9, T138 and T139, file
//! part). Made-up bytes only; nothing here sleeps or reads a clock. The
//! clean-up's failures, one at a time, are tested in the module with a disk that fails on demand.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_storage::lock::{self, LockOutcome, StoreLock};
use meep_web::launch_file::{
    LaunchFileError, SIGN_AGE_LIMIT, has_waiting_launch, write_launch_file,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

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
    use meep_web::launch_file::{Cleanup, OldFileStage, is_launch_file_name};
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn the_file_holds_the_bytes_and_is_exactly_0600() {
        let p = place();
        let lock = held(&p.store);
        let written = write_launch_file(&lock, &p.folder, CONTENT).unwrap();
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
        let written = write_launch_file(&lock, &p.folder, CONTENT).unwrap();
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
        let first = write_launch_file(&lock, &p.folder, CONTENT).unwrap();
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
        let written = write_launch_file(&lock, &p.folder, CONTENT).unwrap();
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
    fn the_file_stays_however_old_until_it_is_removed() {
        let p = place();
        let lock = held(&p.store);
        let file = write_launch_file(&lock, &p.folder, CONTENT).unwrap().file;
        // The type has no way to remove by time and no clock: only `remove` takes the file away
        // (SEC-08: the caller removes it after the store has closed, under the lock).
        let aged = std::fs::FileTimes::new()
            .set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1));
        fs::File::options()
            .write(true)
            .open(file.path())
            .unwrap()
            .set_times(aged)
            .unwrap();
        assert!(file.path().exists(), "an old file is still there");
        assert_eq!(fs::read(file.path()).unwrap(), CONTENT);
        file.remove().unwrap();
        assert!(!file.path().exists(), "gone after `remove`");
        file.remove().unwrap(); // already gone: not an error
    }

    #[test]
    fn a_failure_to_delete_is_reported() {
        let p = place();
        let lock = held(&p.store);
        let file = write_launch_file(&lock, &p.folder, CONTENT).unwrap().file;
        let path = file.path().to_path_buf();
        fs::remove_file(&path).unwrap();
        // A folder in the file's place cannot be removed as a file, whoever runs the test.
        fs::create_dir(&path).unwrap();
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
        let written = write_launch_file(&lock, &p.folder, CONTENT).unwrap();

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
        let err = write_launch_file(&lock, &p.folder, CONTENT).unwrap_err();
        assert!(
            matches!(
                err,
                LaunchFileError::Folder(meep_durable::PrivateFolderError::TooWide(_))
            ),
            "{err:?}"
        );
        assert_eq!(names_in(&p.folder), vec![launch_name(7)]);
    }

    /// FOUND-11: under a umask that takes the owner's read right away (0777), or only the write right
    /// (0200, mode 0400), the file would be made with a mode other than 0600. The umask belongs to the whole process, so a child of its own runs this same test under
    /// umask 0777 and then 0200 (as the umask test of `meep-durable` does); the variable tells it where. The parent
    /// makes the folder and the lock file first, since the child's umask would shut its own user out.
    #[test]
    fn a_file_that_is_not_exactly_0600_is_refused_and_removed() {
        const NAME: &str = "judged::a_file_that_is_not_exactly_0600_is_refused_and_removed";
        const ROOT: &str = "MEEP_TEST_UMASK_LAUNCH_ROOT";
        if let Some(root) = std::env::var_os(ROOT) {
            let root = PathBuf::from(root);
            let lock = held(&root.join("store"));
            let folder = root.join("launch");
            let err = write_launch_file(&lock, &folder, CONTENT).unwrap_err();
            let LaunchFileError::NotOwnerOnly { cleanup, old_files } = err else {
                panic!("expected NotOwnerOnly, found {err:?}");
            };
            assert!(matches!(cleanup, Cleanup::Removed), "{cleanup:?}");
            assert!(old_files.is_empty());
            assert!(names_in(&folder).is_empty(), "the unreadable file remains");
            return;
        }
        for umask in ["0777", "0200"] {
            let p = place();
            drop(held(&p.store)); // makes `store.lock` under the normal umask
            let _judged = meep_durable::private_folder(&p.folder).unwrap();
            let child = std::process::Command::new("sh")
                .args(["-c", &format!("umask {umask}; exec \"$0\" \"$@\"")])
                .arg(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env(ROOT, p._root.path())
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success(), "umask {umask}: {said}");
            assert!(said.contains("1 passed"), "the child ran no test: {said}");
        }
    }

    // The folder flush is made to fail with meep-durable's own test feature `probe` (a dev-only edge
    // of meep-web, no new package): the next flush of that exact folder on this thread fails, once.

    #[test]
    fn a_failed_write_that_is_cleaned_up_says_removed() {
        let p = place();
        let lock = held(&p.store);
        meep_durable::probe::fail_next_sync(&p.folder);
        let err = write_launch_file(&lock, &p.folder, CONTENT).unwrap_err();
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
        let err = write_launch_file(&lock, &p.folder, CONTENT).unwrap_err();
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
        let written = write_launch_file(&lock, &p.folder, CONTENT).unwrap();
        assert_eq!(written.old_files.len(), 1);
        assert_eq!(written.old_files[0].stage, OldFileStage::Remove);
        assert!(written.file.path().exists());
    }
}

/// SEC-08, "How a second start waits": which files say that a Meep still waits for its sign-in. The
/// time is the test's own, counted from the file's date.
#[test]
fn launch_file_does_not_count_when_its_kind_name_or_date_is_wrong() {
    let p = place();
    let now = SystemTime::now();
    assert!(!has_waiting_launch(&p.folder, now), "no folder");
    fs::create_dir(&p.folder).unwrap();
    assert!(!has_waiting_launch(&p.folder, now), "an empty folder");
    fs::create_dir(p.folder.join(launch_name(1))).unwrap();
    fs::write(p.folder.join("meep-message.html"), b"text").unwrap();
    #[cfg(unix)]
    {
        let elsewhere = p.store.join(launch_name(2));
        fs::write(&elsewhere, b"x").unwrap();
        std::os::unix::fs::symlink(&elsewhere, p.folder.join(launch_name(2))).unwrap();
    }
    assert!(
        !has_waiting_launch(&p.folder, SystemTime::now()),
        "a folder, a link and another name"
    );

    let file = p.folder.join(launch_name(3));
    fs::write(&file, b"x").unwrap();
    let date = fs::metadata(&file).unwrap().modified().unwrap();
    let after = |seconds| has_waiting_launch(&p.folder, date + Duration::from_secs(seconds));
    assert!(after(0));
    assert!(after(70));
    assert!(!after(71), "too old");
    let tick = Duration::from_millis(1);
    assert!(!has_waiting_launch(&p.folder, date + SIGN_AGE_LIMIT + tick));
    assert!(!has_waiting_launch(&p.folder, date - tick), "in the future");
}

/// Where permissions are not judged, the answer is an error of its own, and nothing is written or deleted.
#[cfg(target_os = "macos")]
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
    let err = write_launch_file(&lock, &p.folder, CONTENT).unwrap_err();
    assert!(matches!(err, LaunchFileError::FolderNotJudged), "{err:?}");
    assert_eq!(names_in(&p.folder), vec![launch_name(8)]);
}

#[cfg(windows)]
#[test]
fn both_launch_folders_stay_in_place_through_removal() {
    let p = place();
    let lock = held(&p.store);
    let parent = p._root.path().join("Meep");
    let folder = parent.join("launch");
    let written = write_launch_file(&lock, &folder, CONTENT).unwrap();
    let held_in_place = || {
        assert!(fs::rename(&folder, parent.join("renamed")).is_err());
        assert!(fs::rename(&parent, p._root.path().join("moved")).is_err());
    };
    assert_eq!(fs::read(written.file.path()).unwrap(), CONTENT);
    held_in_place();
    let kept = written.file.keep();
    held_in_place();
    kept.remove(&lock).unwrap();
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    held_in_place();
    drop(kept);
    fs::rename(&folder, parent.join("renamed")).unwrap();
    fs::rename(&parent, p._root.path().join("moved")).unwrap();
}

#[cfg(windows)]
#[test]
fn a_refused_launch_path_leaves_old_files_alone() {
    let p = place();
    let lock = held(&p.store);
    fs::create_dir(&p.folder).unwrap();
    let old = p.folder.join(launch_name(8));
    fs::write(&old, b"old").unwrap();
    let path = p.store.join("..").join("launch");
    assert!(matches!(
        write_launch_file(&lock, &path, CONTENT),
        Err(LaunchFileError::Folder(_))
    ));
    assert_eq!(fs::read(old).unwrap(), b"old");
    assert_eq!(names_in(&p.folder).len(), 1);
}
