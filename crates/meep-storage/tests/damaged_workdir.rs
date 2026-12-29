//! T102, FR-045, SC-017. Exit without running destructors to leave a real stale copy.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_storage::damaged::{with_fixture_copy, with_working_copy};
use meep_storage::lock::{self, LockOutcome};
use std::{fs, io, path::Path, process::Command};

const WORK: &str = ".meep-damaged";

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("store.db"), b"synthetic").unwrap();
    fs::write(dir.path().join("store.keys"), b"synthetic slots").unwrap();
    dir
}

#[test]
fn owner_only_or_refuse() {
    let temp = fixture();
    let dir = temp.path();
    let result = with_working_copy(dir, |copy| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(copy)?.permissions().mode() & 0o777, 0o700);
            assert_eq!(
                fs::metadata(copy.join("store.db"))?.permissions().mode() & 0o777,
                0o600
            );
        }
        #[cfg(windows)]
        assert!(fs::rename(copy, dir.join("moved")).is_err());
        assert_eq!(fs::read_dir(copy)?.count(), 1);
        Ok(())
    });
    if cfg!(target_os = "macos") {
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    } else {
        result.unwrap();
    }
    assert!(!dir.join(WORK).exists());
}

#[test]
fn interrupted_copy_is_removed_only_after_lock() {
    const CHILD: &str = "MEEP_TEST_INTERRUPTED_COPY";
    if let Some(path) = std::env::var_os(CHILD) {
        with_fixture_copy(Path::new(&path), |copy| {
            fs::write(copy.join("store.db-shm"), b"temporary index")?;
            std::process::exit(42);
        })
        .unwrap();
        return;
    }
    let temp = fixture();
    let dir = temp.path();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "interrupted_copy_is_removed_only_after_lock"])
        .env(CHILD, dir)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(42));
    let stale = dir.join(WORK).join("store.db-shm");
    let LockOutcome::Acquired(held) = lock::acquire(dir) else {
        panic!("lock after exit")
    };
    assert!(with_fixture_copy(dir, |_| Ok(())).is_err());
    assert!(stale.is_file());
    drop(held);
    with_fixture_copy(dir, |_| {
        assert!(!stale.exists());
        Ok(())
    })
    .unwrap();
    assert!(!dir.join(WORK).exists());
    assert_eq!(fs::read(dir.join("store.db")).unwrap(), b"synthetic");
    assert_eq!(
        fs::read(dir.join("store.keys")).unwrap(),
        b"synthetic slots"
    );
}

#[test]
fn unrelated_contents_are_never_swept() {
    let temp = fixture();
    let dir = temp.path();
    let work = dir.join(WORK);
    fs::create_dir(&work).unwrap();
    fs::write(work.join("store.db"), b"keep").unwrap();
    fs::write(work.join("unknown"), b"keep").unwrap();
    assert!(with_fixture_copy(dir, |_| Ok(())).is_err());
    assert_eq!(fs::read_dir(work).unwrap().count(), 2);
}

#[test]
fn interrupted_empty_owner_probe_is_swept() {
    let temp = fixture();
    let dir = temp.path();
    let work = dir.join(WORK);
    fs::create_dir(&work).unwrap();
    let probe = work.join(".meep-owner-probe-123-0");
    fs::File::create(&probe).unwrap();
    with_fixture_copy(dir, |_| {
        assert!(!probe.exists());
        Ok(())
    })
    .unwrap();
    assert!(!work.exists());
}

#[test]
fn probe_lookalikes_are_preserved() {
    for (name, contents) in [
        (".meep-owner-probe-1-2", "unrelated"),
        (".meep-owner-probe-1-2-more", ""),
        (".meep-owner-probe-0-2", ""),
        (".meep-owner-probe-11-00", ""),
    ] {
        let temp = fixture();
        let dir = temp.path();
        let work = dir.join(WORK);
        fs::create_dir(&work).unwrap();
        fs::write(work.join(name), contents).unwrap();
        assert!(with_fixture_copy(dir, |_| Ok(())).is_err());
        assert!(work.join(name).exists());
    }
}

#[test]
fn full_disk_after_copy_does_not_prevent_cleanup() {
    let temp = fixture();
    let dir = temp.path();
    let copy = if cfg!(target_os = "linux") {
        with_working_copy
    } else {
        with_fixture_copy
    };
    copy(dir, |work: &Path| {
        meep_durable::probe::fail_creations_in(work);
        let result = meep_durable::create_owner_only(&work.join("test"));
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
        Ok(())
    })
    .unwrap();
    assert!(!dir.join(WORK).exists());
}

#[test]
fn linked_folder_never_touches_the_target() {
    let temp = fixture();
    let target = fixture();
    let work = temp.path().join(WORK);
    #[cfg(unix)]
    std::os::unix::fs::symlink(target.path(), &work).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // A junction needs no elevated token on Windows.
        assert!(Command::new("powershell.exe").creation_flags(0x08000000)
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "New-Item -ItemType Junction -Path $env:WORK_LINK -Target $env:WORK_TARGET -ErrorAction Stop | Out-Null"])
            .env("WORK_LINK", &work).env("WORK_TARGET", target.path()).status().unwrap().success());
    }
    fs::remove_file(target.path().join("store.keys")).unwrap();
    assert!(with_fixture_copy(temp.path(), |_| Ok(())).is_err());
    assert!(target.path().join("store.db").is_file());
    assert!(work.symlink_metadata().is_ok());
}
