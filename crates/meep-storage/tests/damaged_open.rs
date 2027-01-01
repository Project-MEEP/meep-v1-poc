//! T099, SC-012. Exercise the copy boundary independently of the later classification.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damage_kit::{DB, KEYS, LOG};
use damaged::{Case, Fixture};
use meep_storage::damaged::{Unlock, view_fixture, with_fixture_copy};
use meep_storage::lock::{self, LockOutcome};
use meep_storage::startup::{self, FolderOutcome, Started};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

fn hashes(dir: &Path) -> [Option<[u8; 32]>; 4] {
    [DB, LOG, KEYS, "store.keys.new"].map(|name| {
        let path = dir.join(name);
        path.try_exists()
            .unwrap()
            .then(|| Sha256::digest(fs::read(path).unwrap()).into())
    })
}

#[test]
fn pending_wal_and_database_are_copied_under_lock() {
    let fixture = Fixture::new(Case::PendingLog);
    let dir = &fixture.kit.dir;
    let before = hashes(dir);
    assert!(before[1].is_some());
    with_fixture_copy(dir, |copy| {
        assert!(matches!(lock::acquire(dir), LockOutcome::Held));
        assert_eq!(copy.parent(), Some(dir.as_path()));
        assert_eq!(fs::read_dir(copy)?.count(), 2);
        assert!(hashes(copy) == [before[0], before[1], None, None]);
        fs::write(copy.join(DB), b"synthetic checkpoint")?;
        fs::remove_file(copy.join(LOG))?;
        assert!(hashes(dir) == before);
        Ok(())
    })
    .unwrap();
    assert!(hashes(dir) == before);
}

#[test]
fn refusal_preserves_database_and_key_slots() {
    for case in [Case::History, Case::Record, Case::Unreadable, Case::BadKey] {
        let fixture = Fixture::new(case);
        let dir = &fixture.kit.dir;
        let before = hashes(dir);
        let result = with_fixture_copy(dir, |copy| {
            assert!(copy.join(DB).is_file());
            assert!(!copy.join(KEYS).exists());
            Err(io::ErrorKind::InvalidInput.into())
        });
        assert!(hashes(dir) == before);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert!(!dir.join(".meep-damaged").exists());
    }
}

#[test]
fn changed_original_overrides_even_a_refusal() {
    for name in [DB, LOG, KEYS, "store.keys.new"] {
        let fixture = Fixture::new(Case::PendingLog);
        let dir = &fixture.kit.dir;
        let result = with_fixture_copy(dir, |_| {
            fs::write(dir.join(name), b"external change to synthetic fixture")?;
            Err(io::ErrorKind::InvalidInput.into())
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(!dir.join(".meep-damaged").exists());
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn normal_start_clears_a_stale_copy_even_when_refused() {
    let fixture = Fixture::new(Case::Unreadable);
    let kit = &fixture.kit;
    let before = hashes(&kit.dir);
    let work = kit.dir.join(".meep-damaged");
    let _judged = meep_durable::private_folder(&work).unwrap();
    fs::copy(kit.dir.join(DB), work.join(DB)).unwrap();
    assert!(support::start(&kit.dir, &kit.keys, kit.clock.as_ref()).is_err());
    assert!(!work.exists());
    assert!(hashes(&kit.dir) == before);
}

/// Leaves the live files as the working copy of an earlier check that was stopped.
fn leave_copy(dir: &Path) -> std::path::PathBuf {
    let work = dir.join(".meep-damaged");
    fs::create_dir(&work).unwrap();
    for name in [DB, LOG] {
        if dir.join(name).exists() {
            fs::copy(dir.join(name), work.join(name)).unwrap();
        }
    }
    work
}

/// What a start tells the owner, as message ids with their folder: its refusal, or the open store's warnings.
fn start_tells(kit: &kit::Kit) -> Vec<(&'static str, Option<String>)> {
    let messages = match support::start(&kit.dir, &kit.keys, kit.clock.as_ref()) {
        Err(refusal) => vec![refusal.message()],
        Ok(Started::Opened(open)) => open.warnings(),
        Ok(_) => panic!("the store was there"),
    };
    messages
        .into_iter()
        .map(|m| {
            let folder = m.args.iter().find(|(name, _)| *name == "folder");
            (m.id.as_str(), folder.map(|(_, folder)| folder.clone()))
        })
        .collect()
}

fn kept_copy() -> (&'static str, Option<String>) {
    ("work-copy-kept", Some(".meep-damaged".to_owned()))
}

/// #273, first state (owner, 2026-12-31): the live log is gone and the copy still has the saves that waited in
/// it. The copy survives each start, the store opens, and the owner is told every time.
#[test]
fn a_copy_whose_log_is_longer_survives_and_the_owner_is_told() {
    let fixture = Fixture::new(Case::PendingLog);
    let kit = &fixture.kit;
    let work = leave_copy(&kit.dir);
    let copied = hashes(&work);
    assert!(copied[1].is_some());
    fs::remove_file(kit.dir.join(LOG)).unwrap();
    for start in ["first", "second"] {
        assert!(start_tells(kit).contains(&kept_copy()), "{start} start");
        assert!(hashes(&work) == copied, "{start} start");
    }
}

/// #273, second state: the live data file was emptied or cut short and the copy is whole. The copy survives, the
/// live file stays as it was, and a start that cannot open the file names the copy, not an older backup.
#[test]
fn a_copy_whose_database_is_longer_survives_and_the_owner_is_told() {
    for cut in ["emptied", "cut short"] {
        let fixture = Fixture::new(Case::Healthy);
        let kit = &fixture.kit;
        let work = leave_copy(&kit.dir);
        let copied = hashes(&work);
        let live = fs::read(kit.dir.join(DB)).unwrap();
        let left = if cut == "emptied" { 0 } else { live.len() / 2 };
        fs::write(kit.dir.join(DB), &live[..left]).unwrap();
        let before = hashes(&kit.dir);
        let told = start_tells(kit);
        assert!(told.contains(&kept_copy()), "{cut}: {told:?}");
        assert!(
            !told.iter().any(|(id, _)| *id == "store-unreadable"),
            "{cut}: {told:?}"
        );
        assert!(hashes(&work) == copied, "{cut}");
        assert!(hashes(&kit.dir) == before, "{cut}");
    }
}

/// #273: a new check needs the copy's place, so it is refused and the copy is not replaced.
#[test]
fn a_new_check_does_not_replace_a_copy_that_holds_more() {
    let fixture = Fixture::new(Case::PendingLog);
    let kit = &fixture.kit;
    let work = leave_copy(&kit.dir);
    let copied = hashes(&work);
    fs::remove_file(kit.dir.join(LOG)).unwrap();
    let before = hashes(&kit.dir);
    let FolderOutcome::Locked(folder) = startup::try_lock(&kit.dir).unwrap() else {
        panic!("lock")
    };
    let refusal = view_fixture(folder, Unlock::Keychain(&kit.keys), |_| Vec::new())
        .err()
        .expect("the copy is in the way");
    assert_eq!(refusal.message().id.as_str(), "work-copy-kept");
    assert!(hashes(&work) == copied);
    assert!(hashes(&kit.dir) == before);
}

#[test]
fn shared_index_can_change_only_at_unchanged_length() {
    let fixture = Fixture::new(Case::PendingLog);
    let dir = &fixture.kit.dir;
    let index = dir.join("store.db-shm");
    fs::write(&index, b"old").unwrap();
    with_fixture_copy(dir, |_| fs::write(&index, b"new")).unwrap();
    let changed = with_fixture_copy(dir, |_| fs::write(&index, b"shorter?"));
    assert_eq!(changed.unwrap_err().kind(), io::ErrorKind::InvalidData);
}

#[test]
fn blocked_cleanup_before_healthy_open_names_copy_not_database() {
    let fixture = Fixture::new(Case::Healthy);
    let kit = &fixture.kit;
    let before = hashes(&kit.dir);
    let work = kit.dir.join(".meep-damaged");
    fs::create_dir(&work).unwrap();
    fs::write(work.join("unknown"), b"keep").unwrap();
    let refusal = support::start(&kit.dir, &kit.keys, kit.clock.as_ref())
        .err()
        .unwrap();
    let message = refusal.message();
    assert_eq!(message.id.as_str(), "work-copy-cleanup-failed");
    assert_eq!(message.args, vec![("folder", ".meep-damaged".to_owned())]);
    assert!(hashes(&kit.dir) == before);
    assert!(work.join("unknown").is_file());
}

#[test]
fn original_read_failure_is_not_reported_as_cleanup() {
    let fixture = Fixture::new(Case::Healthy);
    let kit = &fixture.kit;
    fs::create_dir(kit.dir.join(".meep-damaged")).unwrap();
    fs::create_dir(kit.dir.join("store.keys.new")).unwrap();
    let refusal = support::start(&kit.dir, &kit.keys, kit.clock.as_ref())
        .err()
        .unwrap();
    assert_eq!(refusal.message().id.as_str(), "store-unreadable");
}

#[test]
fn no_work_sweep_without_the_live_database() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join(".meep-damaged");
    std::fs::create_dir(&work).unwrap();
    let only = work.join("store.db");
    fs::write(&only, b"only").unwrap();
    assert!(with_fixture_copy(dir.path(), |_| Ok(())).is_err());
    assert!(only.is_file());
}
