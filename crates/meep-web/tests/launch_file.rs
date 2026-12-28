//! The launch file on disk (SHELL work order slice 6; FR-052, FOUND-11, F1, F9, T138 and T139, file
//! part). Made-up bytes only; the expiry is driven by handed-in instants, so nothing sleeps.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_web::launch_file::{
    LaunchFileError, is_launch_file_name, launch_file_name, write_launch_file,
};
use meep_web::random::Secret;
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

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn name() -> String {
    launch_file_name(&Secret::generate().unwrap())
}

#[test]
fn a_launch_name_is_a_fixed_shape_with_64_hex_digits() {
    let a = launch_file_name(&Secret::generate().unwrap());
    let b = launch_file_name(&Secret::generate().unwrap());
    assert!(is_launch_file_name(&a));
    assert_ne!(a, b, "two names differ");
    assert_eq!(a.len(), "meep-launch-".len() + 64 + ".html".len());
}

#[test]
fn only_the_whole_shape_counts_as_a_launch_name() {
    let good = name();
    for bad in [
        String::new(),
        "meep-launch-.html".to_owned(),
        good.replace("meep-launch-", "meep-launch2-"),
        format!("{good}.bak"),
        format!("x{good}"),
        good.to_uppercase(),
        good.replace(".html", ".htm"),
        good[..good.len() - 6].to_owned() + ".html",
        format!("meep-launch-{}g.html", "0".repeat(63)),
    ] {
        assert!(!is_launch_file_name(&bad), "{bad}");
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod judged {
    use super::*;
    use meep_web::launch_file::{Expiry, LAUNCH_LIFETIME};
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::time::Duration;

    fn start(p: &Place, now: Instant) -> Result<meep_web::launch_file::Launched, LaunchFileError> {
        write_launch_file(
            &p.store,
            &p.folder,
            &Secret::generate().unwrap(),
            CONTENT,
            now,
        )
    }

    #[test]
    fn the_file_holds_the_bytes_and_only_its_user_can_read_it() {
        let p = place();
        let launched = start(&p, Instant::now()).unwrap();
        let path = launched.file.path();
        assert_eq!(path.parent().unwrap(), p.folder);
        assert!(is_launch_file_name(
            path.file_name().unwrap().to_str().unwrap()
        ));
        assert_eq!(fs::read(path).unwrap(), CONTENT);
        let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode & 0o077, 0, "no group or other rights, found {mode:o}");
    }

    /// A launch-shaped name that is not a regular file survives the clean-up, so the new file's
    /// `create_new` meets it and the launch stops; whatever it points at is not touched.
    #[test]
    fn an_existing_file_stops_the_launch() {
        let p = place();
        let secret = Secret::generate().unwrap();
        let victim = p._root.path().join("victim");
        fs::write(&victim, b"keep").unwrap();
        let _judged = meep_durable::private_folder(&p.folder).unwrap();
        let taken = p.folder.join(launch_file_name(&secret));
        symlink(&victim, &taken).unwrap();
        let err =
            write_launch_file(&p.store, &p.folder, &secret, CONTENT, Instant::now()).unwrap_err();
        assert!(matches!(err, LaunchFileError::AlreadyExists), "{err:?}");
        assert_eq!(fs::read(&victim).unwrap(), b"keep");
        assert!(
            fs::symlink_metadata(&taken)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn old_launch_files_go_before_a_new_one_is_written() {
        let p = place();
        let _judged = meep_durable::private_folder(&p.folder).unwrap();
        let old = [name(), name()];
        for n in &old {
            fs::write(p.folder.join(n), b"old").unwrap();
        }
        let launched = start(&p, Instant::now()).unwrap();
        let now_there = names_in(&p.folder);
        assert_eq!(
            now_there,
            vec![
                launched
                    .file
                    .path()
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned()
            ]
        );
        assert!(old.iter().all(|n| !now_there.contains(n)));
    }

    #[test]
    fn a_refused_second_start_leaves_the_first_ones_file() {
        let p = place();
        let first = start(&p, Instant::now()).unwrap();
        let err = start(&p, Instant::now()).unwrap_err();
        assert!(matches!(err, LaunchFileError::StoreHeld), "{err:?}");
        assert_eq!(fs::read(first.file.path()).unwrap(), CONTENT);
        assert_eq!(names_in(&p.folder).len(), 1);
    }

    #[test]
    fn the_folder_never_follows_store_dir() {
        let p = place();
        // A launch-shaped file in the store folder is not in the launch folder's reach.
        let in_store = p.store.join(name());
        fs::write(&in_store, b"not yours").unwrap();
        let launched = start(&p, Instant::now()).unwrap();
        assert_eq!(launched.file.path().parent().unwrap(), p.folder);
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
        let t0 = Instant::now();
        let launched = start(&p, t0).unwrap();
        let file = &launched.file;
        assert_eq!(
            file.expire(t0 + LAUNCH_LIFETIME - Duration::from_secs(1))
                .unwrap(),
            Expiry::NotYet
        );
        assert!(file.path().exists());
        assert_eq!(file.expire(t0 + LAUNCH_LIFETIME).unwrap(), Expiry::Removed);
        assert!(!file.path().exists());
        file.remove().unwrap(); // already gone: not an error

        let again = start_after(&p, launched);
        again.remove().unwrap();
        assert!(!again.path().exists(), "gone after use");
    }

    /// Drops the first start (and its lock), then starts again.
    fn start_after(
        p: &Place,
        first: meep_web::launch_file::Launched,
    ) -> meep_web::launch_file::LaunchFile {
        drop(first);
        start(p, Instant::now()).unwrap().file
    }

    #[test]
    fn a_failure_to_delete_is_reported() {
        let p = place();
        let t0 = Instant::now();
        let launched = start(&p, t0).unwrap();
        let path = launched.file.path().to_path_buf();
        fs::remove_file(&path).unwrap();
        // A folder in the file's place cannot be removed as a file, whoever runs the test.
        fs::create_dir(&path).unwrap();
        assert!(launched.file.expire(t0 + LAUNCH_LIFETIME).is_err());
        assert!(launched.file.remove().is_err());
    }

    #[test]
    fn only_launch_files_are_deleted() {
        let p = place();
        let _judged = meep_durable::private_folder(&p.folder).unwrap();
        let good = name();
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
        let folder_named_like_one = p.folder.join(name());
        fs::create_dir(&folder_named_like_one).unwrap();
        fs::write(folder_named_like_one.join("inside"), b"mine").unwrap();
        let victim = p._root.path().join("victim");
        fs::write(&victim, b"mine").unwrap();
        let link_named_like_one = p.folder.join(name());
        symlink(&victim, &link_named_like_one).unwrap();
        let old = p.folder.join(&good);
        fs::write(&old, b"old").unwrap();

        // The launch stops at the link or folder only if it carries the new name; here it does not.
        let launched = start(&p, Instant::now()).unwrap();

        assert!(!old.exists(), "the old launch file is deleted");
        for n in &keep_files {
            assert!(p.folder.join(n).exists(), "{n} was deleted");
        }
        assert!(folder_named_like_one.join("inside").exists());
        assert_eq!(fs::read(&victim).unwrap(), b"mine");
        assert!(fs::symlink_metadata(&link_named_like_one).is_ok());
        assert!(launched.file.path().exists());
    }

    #[test]
    fn a_folder_that_is_refused_is_returned_and_nothing_is_written() {
        let p = place();
        fs::create_dir(&p.folder).unwrap();
        fs::set_permissions(&p.folder, fs::Permissions::from_mode(0o755)).unwrap();
        let err = start(&p, Instant::now()).unwrap_err();
        assert!(
            matches!(
                err,
                LaunchFileError::Folder(meep_durable::PrivateFolderError::TooWide(_))
            ),
            "{err:?}"
        );
        assert!(names_in(&p.folder).is_empty());
    }
}

/// Where permissions are not judged, the answer is an error of its own and nothing is written.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_folder_that_is_not_judged_is_an_error_and_nothing_is_written() {
    let p = place();
    let err = write_launch_file(
        &p.store,
        &p.folder,
        &Secret::generate().unwrap(),
        CONTENT,
        Instant::now(),
    )
    .unwrap_err();
    assert!(matches!(err, LaunchFileError::FolderNotJudged), "{err:?}");
    assert!(names_in(&p.folder).is_empty());
}
