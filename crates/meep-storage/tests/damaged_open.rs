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
use meep_core::clock::Clock;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::damaged::{Unlock, view_fixture, with_fixture_copy};
use meep_storage::lock::{self, LockOutcome};
use meep_storage::startup::{self, FolderOutcome, Offered, Started};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, sync::Arc};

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

/// #273, the first state again, later: the copy holds saves the live data lost, the owner goes on working, and a
/// hard stop leaves a live log as long as the copy's. The copy still stays.
#[test]
fn a_copy_survives_later_saves_and_a_hard_stop() {
    let fixture = Fixture::new(Case::PendingLog);
    let kit = &fixture.kit;
    let work = leave_copy(&kit.dir);
    let copied = hashes(&work);
    fs::remove_file(kit.dir.join(LOG)).unwrap();
    let clock: Arc<dyn Clock> = kit.clock.clone();
    damage_kit::leave_log(&kit.dir, &kit.keys, &clock, |open| {
        kit::register(open);
        for i in 0..10 {
            let text = format!("synthetic later note {i}").into_bytes();
            open.save(kit::NOTES, text, Provenance::Entered, vec![])
                .unwrap();
        }
    });
    let length = |dir: &Path, name: &str| fs::metadata(dir.join(name)).unwrap().len();
    for name in [DB, LOG] {
        assert!(
            length(&kit.dir, name) >= length(&work, name),
            "{name}: the live file must be at least as long for this case"
        );
    }
    assert!(start_tells(kit).contains(&kept_copy()));
    assert!(hashes(&work) == copied);
}

/// #273: a live file that was zeroed or overwritten is as long as the copy's, and not the same.
#[test]
fn a_copy_of_equal_length_with_other_content_survives() {
    for name in [DB, LOG] {
        let fixture = Fixture::new(Case::PendingLog);
        let kit = &fixture.kit;
        let work = leave_copy(&kit.dir);
        let copied = hashes(&work);
        let live = kit.dir.join(name);
        fs::write(&live, vec![0; fs::read(&live).unwrap().len()]).unwrap();
        let told = start_tells(kit);
        assert!(told.contains(&kept_copy()), "{name}: {told:?}");
        assert!(hashes(&work) == copied, "{name}");
    }
}

/// #273: a copy that cannot be read is kept and told, and so is one whose live file cannot be read.
#[test]
fn a_copy_that_cannot_be_compared_survives() {
    for unreadable in ["the copy", "the live file"] {
        let fixture = Fixture::new(Case::Healthy);
        let kit = &fixture.kit;
        let work = leave_copy(&kit.dir);
        let (spoilt, other) = match unreadable {
            "the copy" => (work.join(DB), kit.dir.join(DB)),
            _ => (kit.dir.join(DB), work.join(DB)),
        };
        // A folder at the file's name is no plain file to anyone.
        fs::remove_file(&spoilt).unwrap();
        fs::create_dir(&spoilt).unwrap();
        let told = start_tells(kit);
        assert!(told.contains(&kept_copy()), "{unreadable}: {told:?}");
        assert!(spoilt.is_dir() && other.is_file(), "{unreadable}");
    }
}

/// What a check that was cut off leaves while the live files stay as they were: the whole copy with the index
/// SQLite made beside it, or as much as was copied by then.
fn leave_cut_off_copy(dir: &Path, how: &str) -> std::path::PathBuf {
    let work = leave_copy(dir);
    let halve = |name: &str| {
        let whole = fs::read(work.join(name)).unwrap();
        fs::write(work.join(name), &whole[..whole.len() / 2]).unwrap();
    };
    match how {
        "whole" => fs::write(work.join("store.db-shm"), b"temporary index").unwrap(),
        "half the log" => halve(LOG),
        _ => {
            halve(DB);
            fs::remove_file(work.join(LOG)).unwrap();
        }
    }
    work
}

const CUT_OFF: [&str; 3] = ["whole", "half the log", "half the database"];

/// FR-045: the ordinary leftover, whole or half-made, makes room for the next check.
#[test]
fn a_cut_off_copy_makes_room_for_the_next_check() {
    for how in CUT_OFF {
        let fixture = Fixture::new(Case::PendingLog);
        let dir = &fixture.kit.dir;
        let before = hashes(dir);
        let work = leave_cut_off_copy(dir, how);
        with_fixture_copy(dir, |copy| {
            assert!(hashes(copy) == [before[0], before[1], None, None], "{how}");
            Ok(())
        })
        .unwrap();
        assert!(!work.exists(), "{how}");
        assert!(hashes(dir) == before, "{how}");
    }
}

/// FR-045: the ordinary leftover is gone after the next start, and the owner is told nothing about it.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_cut_off_copy_is_swept_at_the_next_start_without_a_word() {
    for how in CUT_OFF {
        let fixture = Fixture::new(Case::PendingLog);
        let kit = &fixture.kit;
        let work = leave_cut_off_copy(&kit.dir, how);
        // The folder as the check makes it: for this account only.
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&work, fs::Permissions::from_mode(0o700)).unwrap();
        let told = start_tells(kit);
        assert!(!told.contains(&kept_copy()), "{how}: {told:?}");
        assert!(!work.exists(), "{how}");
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

/// DMG-02: an original that does not read as a leftover copy is looked at does not refuse the start. The copy
/// stays for a later start that can read, and a sound store opens as it would without a copy.
#[test]
fn an_original_that_does_not_read_leaves_the_copy_and_the_start_goes_on() {
    let fixture = Fixture::new(Case::Healthy);
    let kit = &fixture.kit;
    let work = kit.dir.join(".meep-damaged");
    fs::create_dir(&work).unwrap();
    fs::create_dir(kit.dir.join("store.keys.new")).unwrap();
    let Ok(Started::Opened(open)) = support::start(&kit.dir, &kit.keys, kit.clock.as_ref()) else {
        panic!("the start must go on")
    };
    assert_eq!(open.offered(), Offered::Everything);
    assert!(work.is_dir());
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
