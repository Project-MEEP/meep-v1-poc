//! Durable folder changes (spec 002 FOUND-06, FR-043; WDP-7c Revision 3, N1 and N8). A function
//! that did nothing would pass a test that only expects `Ok`, so each one is also shown failing
//! where it must: a no-op cannot pass these.

// ERR-01: tests may unwrap and expect.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_durable::{
    Moved, NoLinks, create_owner_only, links_unsupported, remove_durably, remove_empty_dir_durably,
    remove_if_present, rename_no_replace, sync_dir,
};
use std::fs;
use std::io::ErrorKind;

#[test]
fn a_real_folder_is_flushed() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a"), b"synthetic").unwrap();
    sync_dir(dir.path()).unwrap();
}

/// N1 (break: `sync_dir` as a no-op): flushing opens a handle on the folder, so a missing folder
/// is an error, not a silent success.
#[test]
fn a_missing_folder_cannot_be_flushed() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    assert_eq!(sync_dir(&missing).unwrap_err().kind(), ErrorKind::NotFound);
}

/// N1: why the Windows branch needs its own flags. A plain read-only open of a folder is refused
/// there, so the Unix way would fail on Windows, and the old code skipped it instead.
#[cfg(windows)]
#[test]
fn on_windows_a_plain_open_of_a_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert!(fs::File::open(dir.path()).is_err());
    sync_dir(dir.path()).unwrap();
}

#[test]
fn a_file_is_removed_durably_and_a_missing_one_is_fine() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("marker");
    fs::write(&path, b"").unwrap();
    remove_durably(dir.path(), &path).unwrap();
    assert!(!path.exists());
    remove_durably(dir.path(), &path).unwrap();
}

/// N1 (break: the flush skipped after a removal): the folder is flushed even when the file is
/// already gone, so a folder that cannot be opened is an error.
#[test]
fn a_removal_in_a_missing_folder_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    assert!(remove_durably(&missing, &missing.join("marker")).is_err());
}

#[test]
fn a_file_is_renamed() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    fs::write(&from, b"synthetic").unwrap();
    let moved = rename_no_replace(&from, &to, NoLinks::Refuse).unwrap();
    assert_eq!(
        moved,
        Moved {
            linked: true,
            source_kept: false,
            flushed: true
        }
    );
    assert!(!from.exists());
    assert_eq!(fs::read(&to).unwrap(), b"synthetic");
}

/// N8 (break: `std::fs::rename`, which replaces): an existing name is never replaced, and both
/// files are left as they were.
#[test]
fn an_existing_name_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    fs::write(&from, b"new").unwrap();
    fs::write(&to, b"earlier").unwrap();
    assert_eq!(
        rename_no_replace(&from, &to, NoLinks::CheckThenRename)
            .unwrap_err()
            .kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&from).unwrap(), b"new");
    assert_eq!(fs::read(&to).unwrap(), b"earlier");
}

#[test]
fn a_missing_source_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("to");
    for no_links in [NoLinks::Refuse, NoLinks::CheckThenRename] {
        assert!(rename_no_replace(&dir.path().join("from"), &to, no_links).is_err());
        assert!(!to.exists());
    }
}

/// N1: a flush is recorded with the names it made durable (the probe the callers' tests use).
#[cfg(feature = "probe")]
#[test]
fn a_flush_is_recorded_with_the_names_it_made_durable() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("b"), b"").unwrap();
    fs::write(dir.path().join("a"), b"").unwrap();
    meep_durable::probe::take();
    sync_dir(dir.path()).unwrap();
    assert_eq!(
        meep_durable::probe::take_for(dir.path()),
        [vec!["a".to_string(), "b".to_string()]]
    );
    assert!(sync_dir(&dir.path().join("missing")).is_err());
    assert!(
        meep_durable::probe::take().is_empty(),
        "a failed flush is not recorded"
    );
}

/// WDP-7c Revision 4, X3 (breaks: no flush between the link and the removal; no flush after the
/// removal): the new name is flushed before the old one is removed, so the file has a durable name
/// at every point, then the removal is flushed. Across two folders, as a restore moves files.
#[cfg(feature = "probe")]
#[test]
fn a_rename_flushes_the_new_name_before_removing_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old");
    fs::create_dir(&old).unwrap();
    let from = dir.path().join("store.keys");
    let to = old.join("store.keys");
    fs::write(&from, b"synthetic").unwrap();
    meep_durable::probe::take();
    rename_no_replace(&from, &to, NoLinks::Refuse).unwrap();
    let flushes: Vec<(std::path::PathBuf, Vec<String>)> = meep_durable::probe::take()
        .into_iter()
        .map(|f| (f.dir, f.names))
        .collect();
    assert_eq!(
        flushes,
        [
            (old.clone(), vec!["store.keys".to_string()]),
            (dir.path().to_path_buf(), vec!["old".to_string()]),
        ],
        "first the target folder with the new name, while the old name still exists; then the source folder without it"
    );
}

/// Only an unsupported link takes the `CheckThenRename` fallback (moved from the writer, review F35): a
/// real permission or I/O error never does.
#[test]
fn only_an_unsupported_link_takes_the_fallback() {
    assert!(links_unsupported(&std::io::Error::from(
        ErrorKind::Unsupported
    )));
    for kind in [
        ErrorKind::AlreadyExists,
        ErrorKind::NotFound,
        ErrorKind::PermissionDenied,
        ErrorKind::CrossesDevices,
        ErrorKind::Other,
    ] {
        assert!(!links_unsupported(&std::io::Error::from(kind)), "{kind:?}");
    }
    #[cfg(windows)]
    {
        assert!(links_unsupported(&std::io::Error::from_raw_os_error(50)));
        assert!(!links_unsupported(&std::io::Error::from_raw_os_error(5)));
    }
}

/// FR-003 (review F7): an owner-only file is new, never an existing name opened.
#[test]
fn an_owner_only_file_is_always_new() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.keys");
    drop(create_owner_only(&path).unwrap());
    assert_eq!(
        create_owner_only(&path).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
}

/// FR-003: on Unix only its owner can read it, whatever the umask allows.
#[cfg(unix)]
#[test]
fn an_owner_only_file_has_mode_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store.keys");
    drop(create_owner_only(&path).unwrap());
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn removing_a_missing_file_is_fine_and_a_folder_is_not_removed() {
    let dir = tempfile::tempdir().unwrap();
    remove_if_present(&dir.path().join("missing")).unwrap();
    assert!(remove_if_present(dir.path()).is_err());
    assert!(dir.path().exists());
}

/// Review of #140, S1 (break: the old name removed though the new one was not flushed): when the target
/// folder cannot be flushed, the old name is kept, so the file has a durable name at every point.
#[cfg(feature = "probe")]
#[test]
fn a_failed_target_flush_keeps_the_old_name() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old");
    fs::create_dir(&old).unwrap();
    let from = dir.path().join("store.keys");
    let to = old.join("store.keys");
    fs::write(&from, b"synthetic").unwrap();
    meep_durable::probe::fail_next_sync(&old);
    let moved = rename_no_replace(&from, &to, NoLinks::Refuse).unwrap();
    assert_eq!(
        moved,
        Moved {
            linked: true,
            source_kept: true,
            flushed: false
        }
    );
    assert_eq!(fs::read(&from).unwrap(), b"synthetic");
    assert_eq!(fs::read(&to).unwrap(), b"synthetic");
}

/// D158 option (a), review of #140 N2 (break: the fallback's own name check removed): where links are
/// unsupported, `CheckThenRename` still never replaces an existing name.
#[cfg(feature = "probe")]
#[test]
fn the_fallback_never_replaces_an_existing_name() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    fs::write(&from, b"new").unwrap();
    fs::write(&to, b"earlier").unwrap();
    meep_durable::probe::no_links_next();
    assert_eq!(
        rename_no_replace(&from, &to, NoLinks::CheckThenRename)
            .unwrap_err()
            .kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&from).unwrap(), b"new");
    assert_eq!(fs::read(&to).unwrap(), b"earlier");
}

/// D158 option (a): where links are unsupported, `CheckThenRename` renames to a free name; `Refuse`
/// changes nothing. A move across volumes (EXDEV) is an error that is not "unsupported", so it never takes
/// the fallback (`only_an_unsupported_link_takes_the_fallback`); a real second volume is not tested here.
#[cfg(feature = "probe")]
#[test]
fn the_fallback_renames_and_refuse_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    fs::write(&from, b"new").unwrap();
    meep_durable::probe::no_links_next();
    assert_eq!(
        rename_no_replace(&from, &to, NoLinks::Refuse)
            .unwrap_err()
            .kind(),
        ErrorKind::Unsupported
    );
    assert!(from.exists() && !to.exists());
    meep_durable::probe::no_links_next();
    let moved = rename_no_replace(&from, &to, NoLinks::CheckThenRename).unwrap();
    assert_eq!(
        moved,
        Moved {
            linked: false,
            source_kept: false,
            flushed: true
        }
    );
    assert!(!from.exists());
    assert_eq!(fs::read(&to).unwrap(), b"new");
}

/// DUR-01 (break: a recursive removal): an empty folder is removed, and a folder that holds
/// anything, at any depth, is refused and left exactly as it was. A folder already gone is fine.
#[test]
fn only_an_empty_folder_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    remove_empty_dir_durably(dir.path(), &empty).unwrap();
    assert!(!empty.exists());
    remove_empty_dir_durably(dir.path(), &empty).unwrap();

    let full = dir.path().join("full");
    fs::create_dir_all(full.join("inner")).unwrap();
    fs::write(full.join("inner").join("kept"), b"synthetic").unwrap();
    assert!(remove_empty_dir_durably(dir.path(), &full).is_err());
    assert_eq!(
        fs::read(full.join("inner").join("kept")).unwrap(),
        b"synthetic"
    );

    let nested_empty = dir.path().join("nested");
    fs::create_dir_all(nested_empty.join("inner")).unwrap();
    assert!(
        remove_empty_dir_durably(dir.path(), &nested_empty).is_err(),
        "a folder holding an empty folder is not empty"
    );
    assert!(nested_empty.join("inner").is_dir());
}

/// DUR-01 (break: no flush after the removal): the removal is flushed in the parent folder, with
/// the removed name gone from what the flush made durable.
#[cfg(feature = "probe")]
#[test]
fn an_empty_folder_removal_is_flushed() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    fs::write(dir.path().join("other"), b"").unwrap();
    meep_durable::probe::take();
    remove_empty_dir_durably(dir.path(), &empty).unwrap();
    assert_eq!(
        meep_durable::probe::take_for(dir.path()),
        [vec!["other".to_string()]]
    );
}

// F1, FR-052, FOUND-11, N8: the private folder check. On macOS permissions are not judged and
// the answer is `NotJudged` after the other checks, so a good folder is never called private there.

/// A `..` is refused before anything is looked at or created, on every system.
#[test]
fn a_parent_dir_in_the_path_is_refused_and_creates_nothing() {
    use meep_durable::{PrivateFolderError, private_folder};
    let dir = tempfile::tempdir().unwrap();
    let sneaky = dir.path().join("a").join("..").join("private");
    fs::create_dir(dir.path().join("a")).unwrap();
    let err = private_folder(&sneaky).unwrap_err();
    assert!(matches!(err, PrivateFolderError::ParentDir), "{err:?}");
    assert!(!dir.path().join("private").exists());
}

#[cfg(unix)]
mod private_folder_check {
    use meep_durable::{JudgedFolder, PrivateFolderError, private_folder};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::{Path, PathBuf};

    fn mode_of(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn make_dir(path: &Path, mode: u32) {
        fs::create_dir(path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    /// A good folder: judged on Linux; on macOS the answer is `NotJudged` (an inherited ACL is not seen).
    fn accepted(result: Result<JudgedFolder, PrivateFolderError>) {
        if cfg!(target_os = "macos") {
            assert!(
                matches!(result, Err(PrivateFolderError::NotJudged)),
                "{result:?}"
            );
        } else {
            let _judged = result.unwrap();
        }
    }

    #[test]
    fn a_new_private_folder_is_0700() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("private");
        accepted(private_folder(&folder));
        assert_eq!(mode_of(&folder), 0o700);
        // Accepted again, and the probe file is gone.
        accepted(private_folder(&folder));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }

    #[test]
    fn a_wider_mode_is_refused_and_left_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("wide");
        make_dir(&folder, 0o755);
        let err = private_folder(&folder).unwrap_err();
        assert!(matches!(err, PrivateFolderError::TooWide(0o755)), "{err:?}");
        assert_eq!(mode_of(&folder), 0o755);
    }

    #[test]
    fn a_folder_its_own_user_cannot_use_is_refused_and_left_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        for mode in [0o000, 0o300, 0o500, 0o600] {
            let folder = dir.path().join(format!("shut-{mode:o}"));
            make_dir(&folder, mode);
            let err = private_folder(&folder).unwrap_err();
            assert!(
                matches!(err, PrivateFolderError::OwnerShutOut(found) if found == mode),
                "{mode:o}: {err:?}"
            );
            assert_eq!(mode_of(&folder), mode);
            // So that the temporary folder can be removed.
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    /// The umask belongs to the whole process, so a child of its own runs this same test under the umask that
    /// takes every right away, and makes the folder; the variable tells the child where.
    #[test]
    fn a_new_folder_a_umask_shuts_its_user_out_of_is_refused() {
        const NAME: &str =
            "private_folder_check::a_new_folder_a_umask_shuts_its_user_out_of_is_refused";
        const FOLDER: &str = "MEEP_TEST_UMASK_FOLDER";
        if let Some(folder) = std::env::var_os(FOLDER) {
            let err = private_folder(Path::new(&folder)).unwrap_err();
            assert!(
                matches!(err, PrivateFolderError::OwnerShutOut(0)),
                "{err:?}"
            );
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("private");
        let child = std::process::Command::new("sh")
            .args(["-c", "umask 0777; exec \"$0\" \"$@\""])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", NAME])
            .env(FOLDER, &folder)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success(), "{said}");
        assert!(said.contains("1 passed"), "the child ran no test: {said}");
        let found = mode_of(&folder);
        // Put back first, so that a failed run leaves no folder that cannot be removed.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(found, 0o000, "the umask was not in force");
    }

    #[test]
    fn a_link_in_the_folders_place_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        make_dir(&real, 0o700);
        let link = dir.path().join("link");
        symlink(&real, &link).unwrap();
        assert!(private_folder(&link.join("child")).is_err());
        assert!(!real.join("child").exists());
        let err = private_folder(&link).unwrap_err();
        assert!(matches!(err, PrivateFolderError::IsALink), "{err:?}");
    }

    #[test]
    fn a_file_in_the_folders_place_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        fs::write(&file, b"synthetic").unwrap();
        let err = private_folder(&file).unwrap_err();
        assert!(matches!(err, PrivateFolderError::NotAFolder), "{err:?}");
    }

    #[test]
    fn a_trailing_slash_does_not_hide_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        make_dir(&real, 0o700);
        let link = dir.path().join("link");
        symlink(&real, &link).unwrap();
        let with_slash = PathBuf::from(format!("{}/", link.display()));
        let err = private_folder(&with_slash).unwrap_err();
        assert!(matches!(err, PrivateFolderError::IsALink), "{err:?}");
    }

    /// The folder it lives in: others can write to it, so it is refused, and no folder is made.
    #[test]
    fn a_parent_others_can_write_to_is_refused_and_leaves_no_folder() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("parent");
        make_dir(&parent, 0o777);
        let err = private_folder(&parent.join("private")).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
        assert!(!parent.join("private").exists());
    }

    /// A shared temporary folder (sticky, others may write) as the parent: others could block the name.
    #[test]
    fn a_sticky_parent_others_can_write_to_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("parent");
        make_dir(&parent, 0o1777);
        let err = private_folder(&parent.join("private")).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
        assert!(!parent.join("private").exists());
    }

    #[test]
    fn a_parent_only_its_owner_can_write_to_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("parent");
        make_dir(&parent, 0o755);
        accepted(private_folder(&parent.join("private")));
    }

    /// Higher up: a folder others can write to, without the sticky bit, lets them swap the one below it.
    #[test]
    fn a_higher_ancestor_others_can_write_to_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let high = dir.path().join("high");
        let mid = high.join("mid");
        make_dir(&high, 0o777);
        make_dir(&mid, 0o700);
        let err = private_folder(&mid.join("private")).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
        assert!(!mid.join("private").exists());
    }

    /// Higher up, a sticky shared folder (as /tmp is) is fine: others cannot rename what is not theirs.
    #[test]
    fn a_higher_sticky_ancestor_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let high = dir.path().join("high");
        let mid = high.join("mid");
        make_dir(&high, 0o1777);
        make_dir(&mid, 0o700);
        accepted(private_folder(&mid.join("private")));
    }

    /// A link on the way, owned by this user, is followed and its target judged too.
    #[test]
    fn a_link_on_the_way_to_an_unsafe_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let high = dir.path().join("high");
        make_dir(&high, 0o777);
        make_dir(&high.join("mid"), 0o700);
        let link = dir.path().join("link");
        symlink(&high, &link).unwrap();
        let err = private_folder(&link.join("mid").join("private")).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
    }

    /// A link whose target goes through a folder others can write to is refused, though the target is safe.
    #[test]
    fn a_link_through_a_writable_folder_to_a_safe_target_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let open = dir.path().join("open");
        make_dir(&open, 0o777);
        let safe = open.join("safe");
        make_dir(&safe, 0o700);
        let link = dir.path().join("link");
        symlink(&safe, &link).unwrap();
        let err = private_folder(&link.join("private")).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
    }

    /// Two links: the first stands in a safe folder, the middle one in a folder others can write to, and the
    /// last target is safe. The middle link could be repointed by whoever may write there.
    #[test]
    fn a_chain_of_links_whose_middle_one_stands_in_a_writable_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let safe = dir.path().join("safe");
        make_dir(&safe, 0o700);
        let open = dir.path().join("open");
        make_dir(&open, 0o777);
        let middle = open.join("middle");
        symlink(&safe, &middle).unwrap();
        let first = dir.path().join("first");
        symlink(&middle, &first).unwrap();
        let err = private_folder(&first.join("private")).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
    }

    /// A chain of links whose whole route is safe is taken, with absolute and relative targets.
    #[test]
    fn a_chain_of_links_on_a_safe_route_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let safe = dir.path().join("safe");
        make_dir(&safe, 0o700);
        symlink("safe", dir.path().join("middle")).unwrap();
        symlink(dir.path().join("middle"), dir.path().join("first")).unwrap();
        accepted(private_folder(&dir.path().join("first").join("private")));
    }

    /// A `..` inside a link's target is refused (the smaller choice than walking up).
    #[test]
    fn a_dot_dot_in_a_links_target_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let safe = dir.path().join("safe");
        make_dir(&safe, 0o700);
        let sub = dir.path().join("sub");
        make_dir(&sub, 0o700);
        symlink("../safe", sub.join("link")).unwrap();
        let err = private_folder(&sub.join("link").join("private")).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
    }

    /// The same link to a safe target is taken: a link as such is not the fault.
    #[test]
    fn a_link_on_the_way_to_a_safe_folder_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let safe = dir.path().join("safe");
        make_dir(&safe, 0o700);
        let link = dir.path().join("link");
        symlink(&safe, &link).unwrap();
        accepted(private_folder(&link.join("private")));
    }
}

#[cfg(windows)]
mod windows_folders {
    use meep_durable::{PrivateFolderError, private_folder};
    use std::fs;

    #[test]
    fn guard_holds_a_new_folder_then_an_existing_one() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("private");
        for _ in 0..2 {
            let held = private_folder(&folder).unwrap();
            assert!(fs::rename(&folder, dir.path().join("moved")).is_err());
            drop(held);
        }
        fs::rename(&folder, dir.path().join("moved")).unwrap();
    }

    #[test]
    fn paths_are_refused_before_creation() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            private_folder(&dir.path().join("missing/../other")),
            Err(PrivateFolderError::ParentDir)
        ));
        assert!(matches!(
            private_folder(std::path::Path::new(r"\\example.invalid\share\test")),
            Err(PrivateFolderError::NotOnThisComputer)
        ));
        assert!(!dir.path().join("other").exists());
    }

    #[test]
    fn a_file_in_the_folders_place_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        fs::write(&file, b"synthetic").unwrap();
        let err = private_folder(&file).unwrap_err();
        assert!(matches!(err, PrivateFolderError::NotAFolder), "{err:?}");
    }

    /// A junction needs no rights (`mklink /J`). If it cannot be made here the test fails and says so:
    /// a silent pass would hide that the case did not run.
    #[test]
    fn a_junction_in_the_folders_place_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        fs::create_dir(&real).unwrap();
        let link = dir.path().join("link");
        let output = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&link)
            .arg(&real)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "mklink /J failed, so this case did not run: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(private_folder(&link.join("child")).is_err());
        assert!(!real.join("child").exists());
        let err = private_folder(&link).unwrap_err();
        assert!(matches!(err, PrivateFolderError::IsALink), "{err:?}");
    }
}
