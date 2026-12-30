//! #262, FOUND-16. Real encrypted synthetic store with a committed third note in the log.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture};
use meep_core::errors::Error;
use meep_storage::startup::{self, Recovery, Refusal, Started};
use std::{fs, path::Path};
const ROOT: &str = "wal-copies";
fn open(k: &kit::Kit) -> Result<Started, Refusal> {
    startup::start(&k.dir, &k.keys, Recovery::NotGiven, k.clock.as_ref())
}
/// A keychain with nothing in it, its file outside the store folder.
fn keys_in(folder: &Path) -> kit::LogKeys {
    kit::LogKeys::at(&folder.join("keychain.json"))
}
fn bytes(path: &Path) -> [Vec<u8>; 2] {
    ["store.db", "store.db-wal"].map(|n| fs::read(path.join(n)).unwrap())
}
fn torn() -> Fixture {
    let f = Fixture::new(Case::PendingLog);
    let dir = &f.kit.dir;
    let mut wal = bytes(dir)[1].clone();
    wal.pop();
    fs::write(dir.join("store.db-wal"), wal).unwrap();
    f
}
#[test]
fn ordinary_pending_save_is_quiet() {
    let f = Fixture::new(Case::PendingLog);
    let Started::Opened(store) = open(&f.kit).unwrap() else {
        panic!()
    };
    assert!(store.warnings().is_empty());
    assert!(fs::metadata(f.kit.dir.join("store.db-wal")).unwrap().len() > 0);
    assert!(!f.kit.dir.join(ROOT).exists());
}
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn first_write_preserves_both_files_and_names_the_pair() {
    let f = torn();
    let dir = &f.kit.dir;
    let before = bytes(dir);
    let Started::Opened(store) = open(&f.kit).unwrap() else {
        panic!()
    };
    assert_eq!(fs::metadata(dir.join("store.db-wal")).unwrap().len(), 0);
    let messages = store.warnings();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].id.as_str(), "wal-copy-kept");
    assert_eq!(messages[0].args[0].0, "folder");
    let location = Path::new(&messages[0].args[0].1);
    assert_eq!(location, Path::new(ROOT));
    let pair = fs::read_dir(dir.join(location))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(bytes(&pair) == before);
    assert_eq!(fs::read_dir(dir.join(ROOT)).unwrap().count(), 1);
}
#[test]
fn failure_to_preserve_stops_before_any_checkpoint() {
    let f = torn();
    let dir = &f.kit.dir;
    let before = bytes(dir);
    fs::write(dir.join(ROOT), b"occupied").unwrap();
    let Err(Refusal::Failed(e)) = open(&f.kit) else {
        panic!()
    };
    assert_eq!(e.diagnostic_code(), "E-WAL-COPY-FAILED");
    assert!(bytes(dir) == before);
    assert_eq!(fs::read(dir.join(ROOT)).unwrap(), b"occupied");
}
#[test]
fn archive_evidence_blocks_creation_marker_cleanup_and_explicit_discard() {
    for marked in [false, true] {
        for complete in [false, true] {
            let t = tempfile::tempdir().unwrap();
            let dir = t.path();
            let folder = dir.join(ROOT).join("0123456789abcdef0123456789abcdef");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("store.db"), b"archived").unwrap();
            if complete {
                fs::write(folder.join("store.db-wal"), b"archived").unwrap();
            }
            let marker = dir.join("store.creating");
            if marked {
                fs::write(&marker, []).unwrap();
            }
            let away = tempfile::tempdir().unwrap();
            let keys = keys_in(away.path());
            let Err(Refusal::Failed(e)) =
                startup::start(dir, &keys, Recovery::NotGiven, &support::clock())
            else {
                panic!()
            };
            if marked {
                assert_eq!(e, Error::StoreFirstRunUnproven);
                assert_eq!(
                    startup::discard_unfinished_first_run(dir, &keys),
                    Err(Error::StoreFirstRunUnproven)
                );
                assert!(marker.exists());
            } else if complete {
                let Error::StoreMissingWithCopy { folder } = e else {
                    panic!()
                };
                assert_eq!(folder.name(), ROOT);
            } else {
                assert_eq!(e, Error::StoreMissing);
            }
            assert!(!dir.join("store.db").exists());
            assert_eq!(fs::read(folder.join("store.db")).unwrap(), b"archived");
        }
    }
}
#[test]
fn empty_archive_root_allows_setup() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir(t.path().join(ROOT)).unwrap();
    let away = tempfile::tempdir().unwrap();
    assert!(matches!(
        startup::start(
            t.path(),
            &keys_in(away.path()),
            Recovery::NotGiven,
            &support::clock()
        ),
        Ok(Started::Created { .. })
    ));
}

// After SQLite closes, the live log may already be gone. Seeing a warning
// twice is preferable to losing it before the owner could acknowledge it.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn restart_repeats_until_acknowledged_and_keeps_the_pair() {
    let f = torn();
    let dir = &f.kit.dir;
    let before = bytes(dir);
    drop(open(&f.kit).unwrap());
    assert!(fs::metadata(dir.join("store.db-wal")).map_or(true, |m| m.len() == 0));
    let Started::Opened(mut store) = open(&f.kit).unwrap() else {
        panic!()
    };
    let msgs = store.warnings();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].id.as_str(), "wal-copy-kept");
    assert_eq!(msgs[0].args, [("folder", ROOT.to_owned())]);
    store.acknowledge_wal_warning().unwrap();
    assert!(store.warnings().is_empty());
    drop(store);
    let Started::Opened(store) = open(&f.kit).unwrap() else {
        panic!()
    };
    assert!(store.warnings().is_empty());
    let mut copies = fs::read_dir(dir.join(ROOT)).unwrap();
    let path = copies.next().unwrap().unwrap().path();
    assert_eq!(path.file_name().unwrap().len(), 32);
    assert!(bytes(&path) == before);
    assert!(copies.next().is_none());
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn crashes_on_both_sides_of_writable_open_preserve_the_pair() {
    use meep_core::failpoint::{self, Action};
    const CHILD: &str = "MEEP_TEST_WAL_OPEN";
    if let Ok(point) = std::env::var(CHILD) {
        let dir = std::env::current_dir().unwrap();
        let keys = kit::LogKeys::at(&dir.join("keychain.json"));
        failpoint::set(&point, Action::Terminate);
        let _ = startup::start(
            &dir.join("store"),
            &keys,
            Recovery::NotGiven,
            kit::clock().as_ref(),
        );
        panic!("did not stop");
    }
    for point in ["wal.before_open", "wal.after_open"] {
        let f = torn();
        let dir = &f.kit.dir;
        let before = bytes(dir);
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "crashes_on_both_sides_of_writable_open_preserve_the_pair",
            ])
            .env(CHILD, point)
            .current_dir(dir.parent().unwrap())
            .spawn()
            .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(status.code(), Some(failpoint::FAILPOINT_EXIT_CODE));
                break;
            }
            if std::time::Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                panic!("timeout");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let root = dir.join(ROOT);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let kept = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
        assert!(bytes(&kept) == before);
        if point == "wal.before_open" {
            assert!(bytes(dir) == before);
        }
        let Started::Opened(store) = open(&f.kit).unwrap() else {
            panic!()
        };
        assert_eq!(store.warnings().len(), 1);
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        assert!(bytes(&kept) == before);
    }
}

// #262: even a read-only SQLite open can discard a WAL beside a zero-byte file.
fn short_store(len: u64) -> Fixture {
    let f = Fixture::new(Case::PendingLog);
    let dir = &f.kit.dir;
    assert!(fs::metadata(dir.join("store.db-wal")).unwrap().len() > 32);
    fs::OpenOptions::new()
        .write(true)
        .open(dir.join("store.db"))
        .unwrap()
        .set_len(len)
        .unwrap();
    f
}

#[test]
fn startup_refuses_short_database_and_preserves_every_log_byte() {
    for len in [0, 4095] {
        let f = short_store(len);
        let before = bytes(&f.kit.dir);
        let result = open(&f.kit);
        assert!(bytes(&f.kit.dir) == before);
        assert!(matches!(
            result,
            Err(Refusal::Failed(Error::StoreOpenFailed { .. }))
        ));
    }
}

#[test]
fn read_only_connection_never_hands_a_short_file_to_sqlite() {
    use meep_storage::{slots, store::Store};
    for len in [0, 4095] {
        let f = short_store(len);
        let dir = &f.kit.dir;
        let before = bytes(dir);
        let key = slots::unwrap_with_keychain(dir, &f.kit.keys)
            .unwrap()
            .unwrap();
        let result = Store::open_read_only(dir, &key.db_key().unwrap());
        assert!(bytes(dir) == before);
        assert!(matches!(result, Err(Error::StoreKeyRejected)));
    }
}

#[test]
fn viewing_a_short_database_keeps_the_original_pending_log() {
    use meep_storage::damaged::{Unlock, View, view_fixture};
    let f = short_store(0);
    let dir = &f.kit.dir;
    let before = bytes(dir);
    let startup::FolderOutcome::Locked(folder) = startup::try_lock(dir).unwrap() else {
        panic!()
    };
    let result = view_fixture(folder, Unlock::Keychain(&f.kit.keys), |_| vec![]);
    assert!(bytes(dir) == before);
    assert!(matches!(result, Ok(View::Unreadable(_))));
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn incomplete_reminder_neither_blocks_nor_substitutes_for_a_new_copy() {
    for need_copy in [false, true] {
        let f = if need_copy {
            torn()
        } else {
            Fixture::new(Case::PendingLog)
        };
        let dir = &f.kit.dir;
        let before = bytes(dir);
        let root = dir.join(ROOT);
        let old = root.join("pending-11111111111111111111111111111111");
        let _root = meep_durable::private_folder(&root).unwrap();
        let _guard = meep_durable::private_folder(&old).unwrap();
        fs::write(old.join("store.db-wal"), &before[1]).unwrap();
        let Started::Opened(store) = open(&f.kit).unwrap() else {
            panic!()
        };
        assert!(fs::read(old.join("store.db-wal")).unwrap() == before[1]);
        assert!(!old.join("store.db").exists());
        let other: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| *p != old)
            .collect();
        if need_copy {
            assert_eq!(other.len(), 1);
            assert!(bytes(&other[0]) == before);
            assert_eq!(store.warnings()[0].id.as_str(), "wal-copy-kept");
        } else {
            assert!(other.is_empty());
            assert!(store.warnings().is_empty());
        }
    }
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn missing_database_of_one_reminder_does_not_hide_another() {
    let f = torn();
    let root = f.kit.dir.join(ROOT);
    drop(open(&f.kit).unwrap());
    let good = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
    let broken = root.join("pending-22222222222222222222222222222222");
    let _guard = meep_durable::private_folder(&broken).unwrap();
    fs::copy(good.join("store.db-wal"), broken.join("store.db-wal")).unwrap();
    let Started::Opened(mut store) = open(&f.kit).unwrap() else {
        panic!()
    };
    assert_eq!(store.warnings().len(), 1);
    assert_eq!(store.warnings()[0].id.as_str(), "wal-copy-kept");
    store.acknowledge_wal_warning().unwrap();
    assert!(broken.join("store.db-wal").is_file());
    assert!(!good.exists());
}

// SQLite resolves a Unix file link before appending "-wal". Exercise a
// relative target in place and an absolute target outside the store.
#[cfg(unix)]
fn link_pair(dir: &Path, target: &Path) {
    let real = target.join("real.db");
    fs::rename(dir.join("store.db"), &real).unwrap();
    fs::rename(dir.join("store.db-wal"), target.join("real.db-wal")).unwrap();
    let link = if dir == target {
        Path::new("real.db")
    } else {
        real.as_path()
    };
    std::os::unix::fs::symlink(link, dir.join("store.db")).unwrap();
}

#[cfg(unix)]
#[test]
fn a_torn_commit_beside_the_link_target_refuses_without_touching_either_file() {
    for elsewhere in [false, true] {
        let f = torn();
        let dir = &f.kit.dir;
        let other = tempfile::tempdir().unwrap();
        let target = if elsewhere {
            other.path()
        } else {
            dir.as_path()
        };
        let before = bytes(dir);
        link_pair(dir, target);
        let result = open(&f.kit);
        assert!(matches!(
            result,
            Err(Refusal::Failed(Error::WalCopyFailed { .. }))
        ));
        assert!(fs::read(target.join("real.db")).unwrap() == before[0]);
        assert!(fs::read(target.join("real.db-wal")).unwrap() == before[1]);
        assert!(!dir.join("store.db-wal").try_exists().unwrap());
        assert!(!dir.join(ROOT).try_exists().unwrap());
        assert!(!target.join(ROOT).try_exists().unwrap());
    }
}

#[cfg(unix)]
#[test]
fn healthy_link_ignores_a_suspect_log_beside_the_alias() {
    let f = Fixture::new(Case::PendingLog);
    let dir = &f.kit.dir;
    let mut unrelated = bytes(dir)[1].clone();
    unrelated.pop();
    link_pair(dir, dir);
    fs::write(dir.join("store.db-wal"), &unrelated).unwrap();
    let Started::Opened(store) = open(&f.kit).unwrap() else {
        panic!()
    };
    assert!(store.warnings().is_empty());
    drop(store);
    assert!(fs::read(dir.join("store.db-wal")).unwrap() == unrelated);
    assert!(!dir.join(ROOT).try_exists().unwrap());
}

#[cfg(unix)]
#[test]
fn unresolved_database_link_and_unreadable_target_log_refuse_before_open() {
    let f = Fixture::new(Case::PendingLog);
    let dir = &f.kit.dir;
    link_pair(dir, dir);
    fs::rename(dir.join("real.db-wal"), dir.join("kept")).unwrap();
    fs::create_dir(dir.join("real.db-wal")).unwrap();
    assert!(matches!(
        open(&f.kit),
        Err(Refusal::Failed(Error::WalCopyFailed { .. }))
    ));
    fs::rename(dir.join("real.db"), dir.join("away")).unwrap();
    assert!(matches!(
        open(&f.kit),
        Err(Refusal::Failed(Error::WalCopyFailed { .. }))
    ));
    assert!(!dir.join(ROOT).try_exists().unwrap());
}
