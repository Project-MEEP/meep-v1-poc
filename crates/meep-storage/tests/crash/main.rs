//! Crash and fault tests: the single target PLAN-18 names (`tests/crash/`). These first tests
//! prove the crash harness itself (spec 002 T031; FR-015, PLAN-18, PLAN-27); the stored log and
//! record operations add theirs here. Built only with the test-only `failpoints` feature.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../support/damage_kit.rs"]
mod damage_kit;
#[path = "../support/mod.rs"]
mod support;

mod apply;
mod backup;
mod damaged;
mod delete;
mod missing;
mod restore;
mod save;
mod unexpected_stop;

use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::startup::discard_unfinished_first_run;
use meep_storage::store::Store;
use support::{HeldStore, child_exit, key, run_child, temp_store};

/// PLAN-18: a child stopped by a `terminate` failpoint ends with the failpoint exit code, and the
/// store it had open still opens with its key and keeps its header.
#[test]
fn a_child_terminated_at_a_failpoint_exits_with_its_code_and_the_store_still_opens() {
    let dir = temp_store(0x11);
    let before = Store::open(dir.path(), &key(0x11))
        .unwrap()
        .header()
        .unwrap();
    let code = run_child("open", dir.path(), 0x11, "crash_child.after=terminate");
    assert_eq!(code, child_exit::TERMINATED);
    let after = Store::open(dir.path(), &key(0x11))
        .unwrap()
        .header()
        .unwrap();
    assert_eq!(after.store_id.to_string(), before.store_id.to_string());
}

/// PLAN-27: with no failpoint armed, the child completes its operation.
#[test]
fn a_child_with_no_failpoint_completes_its_operation() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(run_child("create", dir.path(), 0x22, ""), child_exit::OK);
    assert!(Store::open(dir.path(), &key(0x22)).is_ok());
}

/// PLAN-18 analysis fix: an injected I/O error is reported by its own exit code, and an error
/// before `create` leaves the directory empty.
#[test]
fn an_injected_io_error_is_reported_and_nothing_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let code = run_child("create", dir.path(), 0x22, "crash_child.before=disk-full");
    assert_eq!(code, child_exit::INJECTED);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// The child reports a store refusal (a wrong key) by its own exit code, not as a crash.
#[test]
fn a_store_refusal_in_the_child_has_its_own_exit_code() {
    let dir = temp_store(0x11);
    assert_eq!(
        run_child("open", dir.path(), 0x33, ""),
        child_exit::STORE_ERROR
    );
}

/// FR-024, PLAN-27: the two-process helper holds the store open in a second process until it is
/// released, and the child then exits cleanly.
#[test]
fn a_second_process_holds_the_store_until_released() {
    let dir = temp_store(0x11);
    let held = HeldStore::start(dir.path(), 0x11);
    assert_eq!(held.release(), child_exit::OK);
    assert!(Store::open(dir.path(), &key(0x11)).is_ok());
}

/// #223: a lock let go just after a launch is free. Several threads each take a file lock, launch a
/// child, let go of the lock and take it again (under `alone`, as a store start does). A child launched
/// by another thread can hold a copy of the open file, on Linux for about 1 ms after `spawn` returns,
/// and with it the lock; `launch` must not return before the child has its own program. Counts the
/// locks still held after the launches; expected 0. With the unmended `launch`, 60 of 60 runs failed on
/// Linux, with about 90 to 126 of 400 still held (Unix only: Windows files are not inherited).
#[cfg(unix)]
#[test]
fn a_lock_released_just_after_a_launch_is_free() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    const THREADS: usize = 8;
    const PER_THREAD: usize = 50;
    let dir = tempfile::tempdir().unwrap();
    let held = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for t in 0..THREADS {
            let (dir, held) = (dir.path(), &held);
            scope.spawn(move || {
                let path = dir.join(format!("lock-{t}"));
                for _ in 0..PER_THREAD {
                    let file = std::fs::File::create(&path).unwrap();
                    file.lock().unwrap();
                    let mut child = support::launch(
                        std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
                            .arg("open")
                            .arg(dir)
                            .arg("0")
                            .env(meep_core::failpoint::FAILPOINTS_ENV, ""),
                    );
                    drop(file); // let go of the lock
                    let taken = support::alone(|| {
                        let again = std::fs::File::open(&path).unwrap();
                        again.try_lock().is_ok()
                    });
                    if !taken {
                        held.fetch_add(1, Ordering::SeqCst);
                    }
                    child.wait().unwrap();
                }
            });
        }
    });
    assert_eq!(held.load(Ordering::SeqCst), 0, "locks still held");
}

/// FR-002, #175: first creation never stages a slot rewrite. Terminate at each
/// setup boundary, including both sides of the durable confirmation.
#[test]
fn first_setup_never_leaves_staged_slots() {
    for point in [
        "marker",
        "database",
        "checkpoint",
        "slots",
        "keychain",
        "shown",
        "matched",
        "version",
        "confirmed",
        "released",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let code = run_child(
            "first-run",
            dir.path(),
            0,
            &format!("first.{point}=terminate"),
        );
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        assert!(!dir.path().join("store.keys.new").exists(), "{point}");
        assert_eq!(
            dir.path().join("store.creating").exists(),
            point != "released",
            "{point}"
        );
    }
}

/// The refusing test keychain leaves synthetic staged slots just before
/// undo starts. Every interruption must have a marker or no files left.
#[test]
fn first_setup_undo_removes_the_marker_last() {
    for point in [
        "entry", "file@1", "file@2", "file@3", "file@4", "file@5", "flushed", "released",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (step, hit) = point.split_once('@').unwrap_or((point, "1"));
        let spec = format!("first.undo.{step}=terminate@{hit}");
        assert_eq!(
            run_child("first-undo", dir.path(), 0, &spec),
            child_exit::TERMINATED,
            "{point}"
        );
        assert_eq!(
            dir.path().join("store.creating").exists(),
            point != "released",
            "{point}"
        );
        assert_eq!(
            dir.path().join("store.keys.new").exists(),
            point == "entry",
            "{point}"
        );
        if matches!(point, "flushed" | "released") {
            for name in ["store.db", "store.db-wal", "store.db-shm", "store.keys"] {
                assert!(!dir.path().join(name).exists(), "{point} {name}");
            }
        }
    }
}

/// The keychain of a computer that never got the key of the stopped child.
struct NoKeys;

impl KeyStore for NoKeys {
    fn get(&self, _: &StoreId) -> Result<Option<KeychainKey>, Error> {
        Ok(None)
    }
    fn set(&self, _: &StoreId, _: &KeychainKey) -> Result<(), Error> {
        Ok(())
    }
    fn delete(&self, _: &StoreId) -> Result<(), Error> {
        Ok(())
    }
}

/// FIRST-01, FOUND-02: what a stopped setup or its stopped clean-up leaves can be discarded. One stop is refused:
/// between the owner's match and its checkpoint the log is not folded in, and no log is taken as proof.
#[test]
fn a_stopped_setup_can_be_discarded() {
    for (action, point, expected) in [
        ("first-run", "first.marker=terminate", Ok(())),
        ("first-run", "first.database=terminate", Ok(())),
        ("first-run", "first.checkpoint=terminate", Ok(())),
        ("first-run", "first.slots=terminate", Ok(())),
        ("first-run", "first.keychain=terminate", Ok(())),
        ("first-run", "first.shown=terminate", Ok(())),
        ("first-run", "first.matched=terminate", Ok(())),
        (
            "first-run",
            "first.version=terminate",
            Err(Error::StoreFirstRunUnproven),
        ),
        ("first-run", "first.confirmed=terminate", Ok(())),
        ("first-undo", "first.undo.file=terminate@1", Ok(())),
        ("first-undo", "first.undo.file=terminate@2", Ok(())),
        ("first-undo", "first.undo.file=terminate@5", Ok(())),
        ("first-undo", "first.undo.flushed=terminate", Ok(())),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let code = run_child(action, dir.path(), 0, point);
        assert_eq!(code, child_exit::TERMINATED, "{point}");
        let discarded = discard_unfinished_first_run(dir.path(), &NoKeys);
        assert_eq!(discarded, expected, "{point}");
        for name in ["store.creating", "store.db", "store.keys"] {
            let stays = dir.path().join(name).exists();
            assert_eq!(stays, expected.is_err(), "{point} {name}");
        }
    }
}
