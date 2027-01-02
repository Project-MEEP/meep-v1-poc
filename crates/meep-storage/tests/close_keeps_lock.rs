//! The store closes and its lock stays, so that a last step can happen under it (SEC-08, "The order at
//! the end"; FR-024). And a start goes on only in the folder it has locked.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::Error;
use meep_storage::keychain::KeyStore;
use meep_storage::lock::{self, LockOutcome, StoreLock};
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{
    self, CREATING_FILE, ConfirmationError, FirstRun, FolderOutcome, Recovery, Refusal, Started,
};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::startup_kit::*;

fn records_of(dir: &Path, keys: &Keys) -> Records {
    let started = start(dir, keys, Recovery::NotGiven).unwrap();
    let clock = Arc::new(support::clock());
    open_store(started).into_records(clock).unwrap()
}

fn is_held(dir: &Path) -> bool {
    matches!(lock::acquire(dir), LockOutcome::Held)
}

/// The lock is free. On Linux a child that another test of this binary launches at that moment has a copy
/// of every open file, this lock's included, until its exec closes them, so the release can lag. The wait
/// is `lock.rs`'s for the same effect; a lock that is never released fails at its end.
fn assert_released(dir: &Path) {
    const RELEASE_DEADLINE: Duration = Duration::from_secs(10);
    let start = Instant::now();
    loop {
        match lock::acquire(dir) {
            LockOutcome::Acquired(_) => return,
            other => assert!(
                start.elapsed() < RELEASE_DEADLINE,
                "the lock was not released within {RELEASE_DEADLINE:?}: {other:?}"
            ),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The log beside the database is folded in and removed when the last connection closes, so its
/// absence shows that the store is closed.
fn is_closed(dir: &Path) -> bool {
    !dir.join("store.db-wal").exists()
}

#[test]
fn a_closed_store_still_has_its_lock_until_the_lock_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let records = records_of(dir.path(), &keys);
    assert!(records.store_lock().is_some());
    assert!(!is_closed(dir.path()));

    let lock: StoreLock = records.close().expect("the lock");
    assert!(is_closed(dir.path()));
    assert!(is_held(dir.path()), "still this Meep's");
    drop(lock);
    assert_released(dir.path());
}

/// A start under a lock that was taken before is the same start.
#[test]
fn a_start_goes_on_under_the_lock_it_was_given() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let FolderOutcome::Locked(folder) = startup::try_lock(dir.path()).unwrap() else {
        panic!("the lock is free");
    };
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::AlreadyOpen)
    );
    let started = startup::start_holding(folder, &keys, Recovery::NotGiven, &support::clock());
    let Ok(Started::Opened(open)) = started else {
        panic!("the store opens");
    };
    assert!(is_held(dir.path()));
    drop(open);
    assert_released(dir.path());
}

/// FR-004, FR-024 (break: a refused start drops the lock): the folder comes back locked, and the next try, with
/// the recovery key, goes on in it.
#[test]
fn a_refused_start_gives_the_locked_folder_back() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();
    let FolderOutcome::Locked(folder) = startup::try_lock(dir.path()).unwrap() else {
        panic!("the lock is free");
    };
    let clock = support::clock();
    let refused = startup::start_holding(folder, &keys, Recovery::NotGiven, &clock)
        .err()
        .expect("no key on this computer");
    assert_eq!(refused.refusal, Refusal::NeedsRecoveryKey);
    assert!(is_held(dir.path()), "still this Meep's");

    let typed = RecoveryKey::from_bytes(RECOVERY_KEY);
    let started = startup::start_holding(refused.folder, &keys, Recovery::Key(&typed), &clock);
    assert!(matches!(started, Ok(Started::Recovered { .. })));
    assert!(is_held(dir.path()));
    drop(started);
    assert_released(dir.path());
}

/// The same refusal, dropped: nothing else keeps the store.
#[test]
fn a_refused_start_that_is_dropped_releases_the_store() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(CREATING_FILE), b"unexpected").unwrap();
    let FolderOutcome::Locked(folder) = startup::try_lock(dir.path()).unwrap() else {
        panic!("the lock is free");
    };
    let refused =
        startup::start_holding(folder, &Keys::new(), Recovery::NotGiven, &support::clock());
    assert!(refused.is_err());
    assert!(is_held(dir.path()));
    drop(refused);
    assert_released(dir.path());
}

fn first_run(dir: &Path, keys: &Keys) -> FirstRun {
    let Started::Created { setup } = start(dir, keys, Recovery::NotGiven).unwrap() else {
        panic!("a first run");
    };
    setup
}

/// FR-002, FR-024 (breaks: setup lends no lock; closing it releases the store at once; its store stays open).
#[test]
fn an_unfinished_setup_lends_its_lock_and_gives_it_back_when_closed() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let setup = first_run(dir.path(), &keys);
    assert!(setup.store_lock().is_some());
    drop(setup);
    assert_released(dir.path());

    let lock = first_run(dir.path(), &keys).close().expect("the lock");
    assert!(is_closed(dir.path()));
    assert!(is_held(dir.path()), "still this Meep's");
    drop(lock);
    assert_released(dir.path());
    assert!(dir.path().join(CREATING_FILE).exists(), "still unfinished");
}

/// The confirmed store takes the lock over, so setup has none left to lend or to release.
#[test]
fn a_finished_setup_has_no_lock_left() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = first_run(dir.path(), &Keys::new());
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    assert!(setup.store_lock().is_none());
    assert!(setup.close().is_none());
    assert!(is_held(dir.path()), "the open store's");
    drop(open);
    assert_released(dir.path());
}

/// FR-002 (break: the lock goes with the store that a failed commit closes): the page that tells the failure
/// is still served, so nobody else may open the folder meanwhile.
#[test]
fn a_setup_whose_commit_failed_keeps_the_lock_until_it_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut setup = first_run(dir.path(), &Keys::new());
    let printed = setup.show_once().unwrap().printed();
    meep_durable::probe::fail_next_sync(dir.path());
    assert!(matches!(
        setup.confirm_first_run(&printed),
        Err(ConfirmationError::Failed(_))
    ));
    assert!(is_closed(dir.path()));
    assert!(setup.store_lock().is_some());
    assert!(is_held(dir.path()));
    drop(setup);
    assert_released(dir.path());
}

/// The first try makes the folder, as a start does: without it the lock could not be told.
#[test]
fn the_first_try_makes_the_store_folder() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("Meep").join("store");
    assert!(matches!(
        startup::try_lock(&dir),
        Ok(FolderOutcome::Locked(_))
    ));
}

const CHILD_ENV: &str = "MEEP_TEST_START_CHILD_ROOT";

/// Runs one ignored test of this file in a process of its own, because the working folder and the
/// environment belong to a whole process. `root` is its working folder.
fn run_child(name: &str, root: &Path, change: impl FnOnce(&mut Command)) {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([name, "--exact", "--ignored"])
        .env(CHILD_ENV, root)
        .current_dir(root);
    change(&mut child);
    let output = child.output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the child ran no test: {said}");
}

fn child_root() -> Option<std::path::PathBuf> {
    std::env::var_os(CHILD_ENV).map(Into::into)
}

/// Two stores. The start locks A and goes on in A, although "store" means B by then. B is held by
/// another program and holds an unfinished first run, which a start in B would remove.
#[test]
fn a_start_never_goes_on_in_another_folder_than_it_locked() {
    let root = tempfile::tempdir().unwrap();
    let b = root.path().join("b").join("store");
    std::fs::create_dir(root.path().join("a")).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    made_store(&b, &Keys::new());
    std::fs::write(b.join(CREATING_FILE), b"").unwrap();
    let held = lock::acquire(&b);
    assert!(matches!(held, LockOutcome::Acquired(_)));
    let files_of_b = || {
        let mut files = Vec::new();
        for name in names(&b).into_iter().filter(|name| name != lock::LOCK_FILE) {
            let bytes = std::fs::read(b.join(&name)).unwrap();
            files.push((name, bytes));
        }
        files
    };
    let before = files_of_b();
    assert!(before.len() > 2);

    run_child("two_stores_child", root.path(), |_| {});

    assert_eq!(files_of_b(), before);
    assert!(
        root.path()
            .join("a")
            .join("store")
            .join("store.db")
            .exists()
    );
    drop(held);
}

#[test]
#[ignore = "runs only as the child process of the test of two stores"]
fn two_stores_child() {
    let Some(root) = child_root() else {
        return;
    };
    std::env::set_current_dir(root.join("a")).unwrap();
    let FolderOutcome::Locked(folder) = startup::try_lock(Path::new("store")).unwrap() else {
        panic!("the lock of A is free");
    };
    std::env::set_current_dir(root.join("b")).unwrap();
    let keys = Keys::new();
    let started = startup::start_holding(folder, &keys, Recovery::NotGiven, &support::clock());
    assert!(matches!(started, Ok(Started::Created { .. })));
}

/// FIRST-01 (break: the discard opens the store by a relative path, which never opens): a discard asked for by a
/// relative path looks into the store as any other, and goes on when it finds nothing.
#[test]
fn a_discard_by_a_relative_path_looks_into_the_store() {
    let root = tempfile::tempdir().unwrap();
    run_child("relative_discard_child", root.path(), |_| {});
    assert_eq!(names(&root.path().join("store")), vec!["store.lock"]);
}

#[test]
#[ignore = "runs only as the child process of the test of a relative path"]
fn relative_discard_child() {
    let Some(root) = child_root() else {
        return;
    };
    let keys = Keys::new();
    drop(first_run(&root.join("store"), &keys));
    assert_eq!(
        startup::discard_unfinished_first_run(Path::new("store"), &keys),
        Ok(())
    );
}

/// FOUND-07 item 3: without the test variable this build refuses on every way to a started store, and
/// makes nothing. `start_holding` has no way past `try_lock`: it takes only what that gives.
#[test]
fn a_test_build_refuses_every_start_and_makes_nothing() {
    let root = tempfile::tempdir().unwrap();
    run_child("test_build_child", root.path(), |child| {
        child.env_remove(meep_storage::test_features::ALLOW_VAR);
    });
    assert!(names(root.path()).is_empty());
}

#[test]
#[ignore = "runs only as the child process of the test of the test-build guard"]
fn test_build_child() {
    let Some(root) = child_root() else {
        return;
    };
    let store = root.join("store");
    let refused = Refusal::Failed(Error::TestBuildRefused);
    assert_eq!(startup::try_lock(&store).err(), Some(refused.clone()));
    let started = start(&store, &Keys::new(), Recovery::NotGiven);
    assert_eq!(started.err(), Some(refused));
}
