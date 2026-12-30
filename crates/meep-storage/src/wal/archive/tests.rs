//! FOUND-16, #262. All files here are synthetic. Exercise the production folder check.
#![allow(clippy::unwrap_used, clippy::panic)]
use super::*;
use crate::lock::{self, LockOutcome};

fn lock(dir: &Path) -> StoreLock {
    let LockOutcome::Acquired(held) = lock::acquire(dir) else {
        panic!("lock")
    };
    held
}

fn source() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700)).unwrap();
    }
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sqlcipher-4.20/pending-log");
    fs::copy(fixture.join(DB), tmp.path().join(DB)).unwrap();
    let mut wal = crate::wal::tests::fixture();
    *wal.last_mut().unwrap() ^= 1;
    fs::write(tmp.path().join(WAL), wal).unwrap();
    fs::write(tmp.path().join("store.keys"), b"synthetic").unwrap();
    tmp
}

fn pair(dir: &Path) -> [Vec<u8>; 2] {
    [DB, WAL].map(|name| fs::read(dir.join(name)).unwrap())
}

#[test]
fn exactly_two_files_no_replacement_and_no_changes_to_the_live_pair() {
    let tmp = source();
    let dir = tmp.path();
    let before = pair(dir);
    let held = lock(dir);
    let kept = keep_if_needed(dir, &held).unwrap().unwrap();
    assert!(
        kept.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("pending-")
    );
    assert_eq!(kept.parent(), Some(dir.join(ROOT).as_path()));
    assert_eq!(fs::read_dir(&kept).unwrap().count(), 2);
    assert!(pair(&kept) == before && pair(dir) == before);
    let old = kept.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        retain(dir, &held, old, |_, _| Ok(())).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(pair(&kept) == before);
    assert_eq!(fs::read_dir(dir.join(ROOT)).unwrap().count(), 1);
    assert!(!dir.join("store.db-shm").exists());
}

#[test]
fn healthy_log_creates_nothing() {
    let tmp = source();
    fs::write(tmp.path().join(WAL), crate::wal::tests::fixture()).unwrap();
    assert!(
        keep_if_needed(tmp.path(), &lock(tmp.path()))
            .unwrap()
            .is_none()
    );
    assert!(!tmp.path().join(ROOT).exists());
}

#[test]
fn no_space_even_after_the_database_copy_refuses_publication() {
    for step in [Step::Reserved, Step::DbSynced] {
        let tmp = source();
        let dir = tmp.path();
        let before = pair(dir);
        let result = retain(dir, &lock(dir), "test", |at, path| {
            if at == step {
                meep_durable::probe::fail_creations_in(path);
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert!(pair(dir) == before);
        assert!(!dir.join(ROOT).join("test").join(WAL).exists());
    }
}

#[test]
fn corrupted_copy_or_changed_original_is_never_published() {
    for (live, name) in [(false, DB), (false, WRITING), (true, WAL), (true, DB)] {
        let tmp = source();
        let dir = tmp.path();
        let result = retain(dir, &lock(dir), "test", |at, path| {
            if at == Step::WalSynced {
                let file = (if live { dir } else { path }).join(name);
                let mut bytes = fs::read(&file)?;
                bytes[0] ^= 1;
                fs::write(file, bytes)?;
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(!dir.join(ROOT).join("test").join(WAL).exists());
    }
}

#[test]
fn failed_publication_flush_cannot_authorize_an_open() {
    let tmp = source();
    let dir = tmp.path();
    let before = pair(dir);
    let result = retain(dir, &lock(dir), "test", |at, path| {
        if at == Step::Verified {
            meep_durable::probe::fail_next_sync(path);
        }
        Ok(())
    });
    assert!(result.is_err());
    assert!(pair(&dir.join(ROOT).join("test")) == before);
    assert!(pair(dir) == before);
}

#[test]
fn kill_at_each_step_leaves_originals_and_never_publishes_partial_bytes() {
    const CHILD: &str = "MEEP_TEST_WAL_STOP";
    const ID: &str = "pending-11111111111111111111111111111111";
    if let Ok(index) = std::env::var(CHILD) {
        let dir = std::env::current_dir().unwrap();
        let i = std::cell::Cell::new(0usize);
        let _ = retain(&dir, &lock(&dir), ID, |_, _| {
            if i.get().to_string() == index {
                std::process::exit(37);
            }
            i.set(i.get() + 1);
            Ok(())
        });
        panic!("did not reach the requested stop");
    }
    for index in 0..=Step::Published as usize {
        let tmp = source();
        let dir = tmp.path();
        let before = pair(dir);
        let mut child=std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact","wal::archive::tests::kill_at_each_step_leaves_originals_and_never_publishes_partial_bytes"])
            .env(CHILD,index.to_string()).current_dir(dir).spawn().unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(status.code(), Some(37));
                break;
            }
            if std::time::Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                panic!("timeout");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(pair(dir) == before);
        let kept = dir.join(ROOT).join(ID);
        if kept.join(WAL).exists() {
            assert!(pair(&kept) == before);
        }
        let next = keep_if_needed(dir, &lock(dir)).unwrap().unwrap();
        assert_eq!(next == kept, index >= Step::Linked as usize);
        assert!(pair(&next) == before);
    }
}

#[test]
fn a_partial_write_is_not_published_and_the_slot_file_is_unmodified() {
    let tmp = source();
    let dir = tmp.path();
    let before = pair(dir);
    let result = retain(dir, &lock(dir), "test", |step, path| {
        if step == Step::WalWritten {
            fs::OpenOptions::new()
                .write(true)
                .open(path.join(WRITING))?
                .set_len(10)?;
            return Err(io::ErrorKind::StorageFull.into());
        }
        Ok(())
    });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
    assert!(pair(dir) == before);
    assert!(fs::read(dir.join("store.keys")).unwrap() == b"synthetic");
    assert!(!dir.join(ROOT).join("test").join(WAL).exists());
}

#[test]
fn an_occupied_archive_root_is_not_overwritten() {
    let tmp = source();
    let dir = tmp.path();
    let root = dir.join(ROOT);
    fs::write(&root, b"unrelated").unwrap();
    assert!(keep_if_needed(dir, &lock(dir)).is_err());
    assert!(fs::read(root).unwrap() == b"unrelated");
}

#[cfg(unix)]
#[test]
fn no_copy_through_a_link() {
    let tmp = source();
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), tmp.path().join(ROOT)).unwrap();
    assert!(keep_if_needed(tmp.path(), &lock(tmp.path())).is_err());
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

#[test]
fn insufficient_space_creates_nothing() {
    let tmp = source();
    let dir = tmp.path();
    let [db, wal] = pair(dir);
    let free = (db.len() + wal.len()) as u64 + 512 * 1024 * 1024 - 1;
    let err = with_space(dir, &lock(dir), |_| Ok(free)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::StorageFull);
    assert!(!dir.join(ROOT).exists());
}
#[test]
fn proven_identical_copy_reused_changed_pair_preserved_separately() {
    let tmp = source();
    let dir = tmp.path();
    let held = lock(dir);
    let first = keep_if_needed(dir, &held).unwrap().unwrap();
    let old = pair(&first);
    assert_eq!(with_space(dir, &held, |_| Ok(0)).unwrap().unwrap(), first);
    let mut db = old[0].clone();
    db[20] ^= 1;
    fs::write(dir.join(DB), db).unwrap();
    let next = keep_if_needed(dir, &held).unwrap().unwrap();
    assert_ne!(first, next);
    assert!(pair(&first) == old && pair(&next) == pair(dir));
    assert_eq!(fs::read_dir(dir.join(ROOT)).unwrap().count(), 2);
}
#[test]
fn failed_attempt_reclaims_only_its_own_unpublished_bytes() {
    let tmp = source();
    let dir = tmp.path();
    let held = lock(dir);
    let first = keep_if_needed(dir, &held).unwrap().unwrap();
    let before = pair(&first);
    for step in [
        Step::Reserved,
        Step::DbSynced,
        Step::WalWritten,
        Step::Verified,
    ] {
        let result = retain(dir, &held, "failed", |at, _| {
            if step == at {
                return Err(io::ErrorKind::StorageFull.into());
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert!(!dir.join(ROOT).join("failed").exists());
        assert!(pair(&first) == before);
    }
}
#[test]
fn unsupported_hard_links_and_prepublication_flush_fail_closed() {
    for links in [false, true] {
        let tmp = source();
        let dir = tmp.path();
        let result = retain(dir, &lock(dir), "failed", |at, path| {
            if links && at == Step::Verified {
                meep_durable::probe::no_links_next();
            }
            if !links && at == Step::WalSynced {
                meep_durable::probe::fail_next_sync(path);
            }
            Ok(())
        });
        assert!(result.is_err());
        assert!(!dir.join(ROOT).join("failed").join(WAL).exists());
    }
}
#[test]
fn a_clean_pair_swapped_in_after_the_first_inspection_is_refused() {
    let tmp = source();
    let dir = tmp.path();
    let result = with_space(dir, &lock(dir), |_| {
        fs::write(dir.join(WAL), crate::wal::tests::fixture())?;
        Ok(u64::MAX)
    });
    assert!(result.is_err());
}
#[cfg(unix)]
#[test]
fn archive_and_payload_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = source();
    let dir = tmp.path();
    let path = keep_if_needed(dir, &lock(dir)).unwrap().unwrap();
    for item in [dir.join(ROOT), path.clone(), path.join(DB), path.join(WAL)] {
        assert_eq!(fs::metadata(item).unwrap().permissions().mode() & 0o077, 0);
    }
}

#[cfg(windows)]
#[test]
fn junction_as_archive_root_refuses_without_writing_through_it() {
    let tmp = source();
    let dir = tmp.path();
    let real = dir.join("real");
    fs::create_dir(&real).unwrap();
    let output = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(dir.join(ROOT))
        .arg(&real)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(keep_if_needed(dir, &lock(dir)).is_err());
    assert_eq!(fs::read_dir(real).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn held_staging_name_after_publication_refuses_but_keeps_both_files() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = source();
    let dir = tmp.path();
    let hold = std::cell::RefCell::new(None);
    let result = retain(dir, &lock(dir), "held", |step, path| {
        if step == Step::Linked {
            *hold.borrow_mut() = Some(
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(3)
                    .open(path.join(WRITING))?,
            );
        }
        Ok(())
    });
    assert!(hold.borrow().is_some());
    assert!(result.is_err());
    let kept = dir.join(ROOT).join("held");
    assert!(kept.join(WRITING).exists());
    assert!(pair(&kept) == pair(dir));
}

#[test]
fn a_failed_space_probe_never_authorizes_copying() {
    let tmp = source();
    let dir = tmp.path();
    let error = with_space(dir, &lock(dir), |_| {
        Err(io::ErrorKind::PermissionDenied.into())
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(!dir.join(ROOT).exists());
}

#[test]
fn matching_even_after_acknowledgement_is_reused_and_pending_again() {
    let tmp = source();
    let dir = tmp.path();
    let held = lock(dir);
    let path = keep_if_needed(dir, &held).unwrap().unwrap();
    acknowledge(dir, &mut vec![path.clone()]).unwrap();
    assert!(!path.exists());
    assert_eq!(with_space(dir, &held, |_| Ok(0)).unwrap().unwrap(), path);
    assert!(pair(&path) == pair(dir));
    assert_eq!(fs::read_dir(dir.join(ROOT)).unwrap().count(), 1);
}

#[test]
fn a_hard_link_to_either_live_file_is_not_an_independent_copy() {
    for name in [DB, WAL] {
        let tmp = source();
        let dir = tmp.path();
        let held = lock(dir);
        let archived = keep_if_needed(dir, &held).unwrap().unwrap();
        fs::remove_file(archived.join(name)).unwrap();
        fs::hard_link(dir.join(name), archived.join(name)).unwrap();
        let fresh = keep_if_needed(dir, &held).unwrap().unwrap();
        assert_ne!(fresh, archived);
        let expected = pair(dir);
        fs::write(dir.join(name), b"changed").unwrap();
        assert!(pair(&fresh) == expected);
        assert_eq!(fs::read(archived.join(name)).unwrap(), b"changed");
    }
}
