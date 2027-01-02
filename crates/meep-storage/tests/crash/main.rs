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

use meep_core::clock::SystemClock;
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_storage::keychain::{FileKeyStore, KeyStore, KeychainKey};
use meep_storage::slots;
use meep_storage::startup::{Refusal, Started, discard_unfinished_first_run};
use meep_storage::store::Store;
use std::path::PathBuf;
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
        for name in ["store.keys.new", "store.keys.making"] {
            assert!(!dir.path().join(name).exists(), "{point} {name}");
        }
        assert_eq!(
            dir.path().join("store.creating").exists(),
            point != "released",
            "{point}"
        );
    }
}

/// The refusing test keychain leaves synthetic staged slots just before
/// undo starts. Every interruption must have a marker or no files left.
/// FIRST-01 (break: the database goes before the slot file): slots never stay without their database.
#[test]
fn first_setup_undo_removes_the_marker_last() {
    for point in [
        "undo.entry",
        "discard.slots",
        "discard.file@1",
        "discard.file@2",
        "discard.file@3",
        "discard.file@4",
        "discard.file@5",
        "discard.file@6",
        "undo.flushed",
        "undo.released",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (step, hit) = point.split_once('@').unwrap_or((point, "1"));
        let spec = format!("first.{step}=terminate@{hit}");
        assert_eq!(
            run_child("first-undo", dir.path(), 0, &spec),
            child_exit::TERMINATED,
            "{point}"
        );
        assert_eq!(
            dir.path().join("store.creating").exists(),
            point != "undo.released",
            "{point}"
        );
        assert_eq!(
            dir.path().join("store.keys.new").exists(),
            matches!(point, "undo.entry" | "discard.slots"),
            "{point}"
        );
        assert_eq!(
            dir.path().join("store.keys").exists(),
            point == "undo.entry",
            "{point}"
        );
        if matches!(point, "undo.flushed" | "undo.released") {
            for name in [
                "store.db",
                "store.db-wal",
                "store.db-shm",
                "store.keys",
                "store.keys.making",
            ] {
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
/// (Break: the slot file is written under its own name, so a stop at `slots.begun` leaves a torn one.)
#[test]
fn a_stopped_setup_can_be_discarded() {
    for (action, point, expected) in [
        ("first-run", "first.marker=terminate", Ok(())),
        ("first-run", "first.database=terminate", Ok(())),
        ("first-run", "first.checkpoint=terminate", Ok(())),
        ("first-run", "slots.begun=terminate", Ok(())),
        ("first-run", "first.slots.written=terminate", Ok(())),
        ("first-run", "first.slots.linked=terminate", Ok(())),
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
        ("first-undo", "first.discard.file=terminate@1", Ok(())),
        ("first-undo", "first.discard.file=terminate@2", Ok(())),
        ("first-undo", "first.discard.file=terminate@6", Ok(())),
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
        assert!(!dir.path().join("store.keys.making").exists(), "{point}");
    }
}

/// The names the discard removes, in its order.
const DISCARDED: [&str; 5] = [
    "store.keys",
    "store.db",
    "store.db-wal",
    "store.db-shm",
    "store.creating",
];

/// Each step of the discard, and how many of `DISCARDED` are gone after it. `file@1` is the staged slot file, which a
/// setup never makes, `file@5` the slot file again, and `file@6` the one of a stop before it was whole. The
/// computer's key goes first.
const DISCARD_STOPS: [(&str, usize); 10] = [
    ("entry", 0),
    ("slots", 1),
    ("file@1", 1),
    ("file@2", 2),
    ("file@3", 3),
    ("file@4", 4),
    ("file@5", 4),
    ("file@6", 4),
    ("flushed", 4),
    ("released", 5),
];

/// Files in the store folder that the discard has no business with.
const NEIGHBORS: [&str; 2] = ["boot.log", "someone-elses.txt"];

/// An unfinished setup, beside `NEIGHBORS`. Its keychain is a file outside the store folder, and holds the key of
/// another store too.
struct StoppedSetup {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    keychain: PathBuf,
    other: StoreId,
}

impl StoppedSetup {
    /// A first start that is stopped at `point`.
    fn at(point: &str) -> StoppedSetup {
        let tmp = tempfile::tempdir().unwrap();
        let setup = StoppedSetup {
            dir: tmp.path().join("store"),
            keychain: tmp.path().join("keychain.json"),
            _tmp: tmp,
            other: StoreId::new(),
        };
        std::fs::create_dir(&setup.dir).unwrap();
        for name in NEIGHBORS {
            std::fs::write(setup.dir.join(name), name).unwrap();
        }
        let key = KeychainKey::from_bytes(rand::random());
        setup.keys().set(&setup.other, &key).unwrap();
        setup.stop("restore-start", point);
        setup
    }

    fn keys(&self) -> FileKeyStore {
        FileKeyStore::at(&self.keychain)
    }

    fn has(&self, name: &str) -> bool {
        self.dir.join(name).exists()
    }

    /// Run the child's `op`, which ends at `point`.
    fn stop(&self, op: &str, point: &str) {
        let (name, hit) = point.split_once('@').unwrap_or((point, "1"));
        let code = support::exit_code(
            std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
                .arg(op)
                .arg(&self.dir)
                .arg("0")
                .arg("-")
                .arg(&self.keychain)
                .env(
                    meep_core::failpoint::FAILPOINTS_ENV,
                    format!("{name}=terminate@{hit}"),
                ),
        );
        assert_eq!(code, child_exit::TERMINATED, "{op} {point}");
    }

    fn stop_discard(&self, step: &str) {
        self.stop("discard", &format!("first.discard.{step}"));
    }

    /// Whether the next start makes a new setup. The only other answer it may give is that the one it found is
    /// unproven: a store that opens, or any other refusal, fails the test.
    fn starts_anew(&self, case: &str) -> bool {
        let started = support::start(&self.dir, &self.keys(), &SystemClock);
        let anew = matches!(started, Ok(Started::Created { .. }));
        let refused = started.err();
        let unproven = Some(Refusal::Failed(Error::StoreFirstRunUnproven));
        assert!(anew || refused == unproven, "{case}: {refused:?}");
        anew
    }

    /// The next start makes a new setup, if need be after the discard is asked for again. What is not of the
    /// unfinished setup is still there.
    fn has_a_way_on(&self, case: &str) {
        if !self.starts_anew(case) {
            let again = support::alone(|| discard_unfinished_first_run(&self.dir, &self.keys()));
            assert_eq!(again, Ok(()), "{case}");
            assert!(self.starts_anew(case), "{case}");
        }
        for name in NEIGHBORS {
            let kept = std::fs::read(self.dir.join(name)).unwrap();
            assert_eq!(kept, name.as_bytes(), "{case} {name}");
        }
        assert!(
            self.keys().get(&self.other).unwrap().is_some(),
            "{case}: the other store's key"
        );
    }

    /// The keychain holds the other store's key and that of the new setup, and none of the discarded one.
    fn left_no_key(&self, case: &str) {
        self.left_only(&[], case);
    }

    /// As `left_no_key`, with the keys of `stay` too.
    fn left_only(&self, stay: &[StoreId], case: &str) {
        let mut expected = vec![self.other, slots::read(&self.dir).unwrap().store_id];
        expected.extend_from_slice(stay);
        expected.sort();
        assert_eq!(self.keys().store_ids().unwrap(), expected, "{case}");
    }
}

/// FIRST-01, FOUND-02 (breaks: the marker goes before a file; the key stays until after its slots): the discard is
/// stopped after each of its steps, over a setup stopped before its slot file, before its key and after it. The
/// next start finds an unfinished setup that can be discarded again, or a folder where a new one begins.
#[test]
fn a_stop_at_any_step_of_the_discard_leaves_a_way_on() {
    for stopped in ["first.database", "first.slots", "first.keychain"] {
        for (step, gone) in DISCARD_STOPS {
            let case = format!("{stopped}, {step}");
            let setup = StoppedSetup::at(stopped);
            let had_slots = setup.has("store.keys");
            setup.stop_discard(step);
            for name in &DISCARDED[..gone] {
                assert!(!setup.has(name), "{case} {name}");
            }
            for name in &DISCARDED[gone..] {
                // The side files come and go with the connections, and the earliest stop has no slots yet.
                let stays = match *name {
                    "store.keys" => had_slots,
                    "store.db" | "store.creating" => true,
                    _ => continue,
                };
                assert_eq!(setup.has(name), stays, "{case} {name}");
            }
            let keys = setup.keys().store_ids().unwrap();
            assert_eq!(keys, [setup.other], "{case}: the key goes first");
            setup.has_a_way_on(&case);
            setup.left_no_key(&case);
        }
    }
}

/// FIRST-01: the discard that is asked for again is stopped too, at the same step or at the next one.
#[test]
fn two_stops_of_the_discard_in_a_row_leave_a_way_on() {
    for pair in DISCARD_STOPS.windows(2) {
        let (first, next) = (pair[0].0, pair[1].0);
        for second in [first, next] {
            let case = format!("{first}, then {second}");
            let setup = StoppedSetup::at("first.keychain");
            setup.stop_discard(first);
            setup.stop_discard(second);
            setup.has_a_way_on(&case);
            setup.left_no_key(&case);
        }
    }
}

/// FIRST-01 (break: the database goes before the slot file): a power cut can also undo a removal that was not
/// flushed. The computer's key comes back after each step, or one of the files does before the flush. Only the slot
/// file names that key: while it is there the key goes again, and after that the key stays and opens nothing.
#[test]
fn a_removal_that_a_power_cut_undoes_leaves_a_way_on() {
    for stopped in ["first.database", "first.keychain"] {
        for (step, _) in DISCARD_STOPS {
            let setup = StoppedSetup::at(stopped);
            let keychain = std::fs::read(&setup.keychain).unwrap();
            let mut back = setup.keys().store_ids().unwrap();
            back.retain(|id| *id != setup.other);
            setup.stop_discard(step);
            std::fs::write(&setup.keychain, keychain).unwrap();
            if setup.has("store.keys") {
                back.clear();
            }
            let case = format!("{stopped}, {step}, the key is back");
            setup.has_a_way_on(&case);
            setup.left_only(&back, &case);
        }
        for name in ["store.db", "store.db-wal", "store.db-shm"] {
            let setup = StoppedSetup::at(stopped);
            let path = setup.dir.join(name);
            let before = std::fs::read(&path).unwrap();
            setup.stop_discard("file@6");
            std::fs::write(&path, before).unwrap();
            setup.has_a_way_on(&format!("{stopped}, {name} is back"));
        }
    }
}
