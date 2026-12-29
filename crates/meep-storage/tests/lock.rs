//! One running copy (spec 002 T045; FR-024, FR-035, SC-013, FOUND-04, PLAN-19).
//! The second program is this test binary started again with `MEEP_LOCK_CHILD_DIR` set. It runs
//! only the ignored `lock_child` test, which takes the lock, writes a ready line and holds the
//! lock until its stdin closes. No test-only feature is needed, so every CI job runs these tests.
// `spawn_holder` hands the child to its caller, which waits for it (or kills it and waits).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::zombie_processes
)]

use meep_core::messages::MessageId;
use meep_storage::lock::{self, LOCK_FILE, LockOutcome};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

const CHILD_DIR_ENV: &str = "MEEP_LOCK_CHILD_DIR";
const READY: &str = "meep-lock-child-ready";
/// How long the operating system may take to release a killed holder's lock.
const RELEASE_DEADLINE: Duration = Duration::from_secs(10);

/// The child side: take the lock, say so, hold it until stdin closes.
#[test]
#[ignore = "runs only as the child process of the two-process tests"]
fn lock_child() {
    let Some(dir) = std::env::var_os(CHILD_DIR_ENV) else {
        return;
    };
    let outcome = lock::acquire(Path::new(&dir));
    let LockOutcome::Acquired(held) = outcome else {
        panic!("the child could not take the lock: {outcome:?}");
    };
    let mut out = std::io::stdout();
    writeln!(out, "{READY}").expect("write the ready line");
    out.flush().expect("flush the ready line");
    let mut sink = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut sink);
    drop(held);
}

/// Start a child that holds the lock on `dir`, and return once it holds it.
fn spawn_holder(dir: &Path) -> (Child, BufReader<ChildStdout>) {
    let mut child = Command::new(std::env::current_exe().expect("the test binary path"))
        .args(["lock_child", "--exact", "--ignored", "--nocapture"])
        .env(CHILD_DIR_ENV, dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the lock child");
    let mut out = BufReader::new(child.stdout.take().expect("the child's stdout"));
    let mut line = String::new();
    loop {
        line.clear();
        let read = out.read_line(&mut line).expect("read the child's stdout");
        assert!(read > 0, "the lock child ended before it took the lock");
        if line.trim() == READY {
            return (child, out);
        }
    }
}

#[test]
fn a_second_program_is_refused_while_the_first_holds_the_store() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let (mut child, _out) = spawn_holder(dir.path());

    let second = lock::acquire(dir.path());
    assert!(matches!(second, LockOutcome::Held), "{second:?}");
    assert_eq!(second.refusal(), Some(MessageId::StoreAlreadyOpen));
    assert_eq!(MessageId::StoreAlreadyOpen.as_str(), "store-already-open");

    drop(child.stdin.take());
    assert!(child.wait().expect("wait for the child").success());
}

#[test]
fn the_first_program_keeps_the_store_and_is_never_asked_to_prove_ownership() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let (mut child, mut out) = spawn_holder(dir.path());

    // Two refused attempts: the holder is not contacted and keeps the store.
    for _ in 0..2 {
        assert!(matches!(lock::acquire(dir.path()), LockOutcome::Held));
    }
    drop(child.stdin.take());
    let mut rest = String::new();
    out.read_to_string(&mut rest)
        .expect("read the rest of the child's stdout");
    assert!(child.wait().expect("wait for the child").success());
    assert!(
        !rest.contains(READY),
        "the child was asked to take the lock again"
    );

    // Once the first program has ended normally, the store is free.
    assert!(matches!(
        lock::acquire(dir.path()),
        LockOutcome::Acquired(_)
    ));
}

#[test]
fn a_hard_killed_first_program_releases_the_store() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let (mut child, _out) = spawn_holder(dir.path());
    assert!(matches!(lock::acquire(dir.path()), LockOutcome::Held));

    child.kill().expect("kill the child");
    let _ = child.wait();

    // No marker to remove by hand: the operating system releases the lock (SC-013).
    let start = Instant::now();
    loop {
        match lock::acquire(dir.path()) {
            LockOutcome::Acquired(_) => break,
            other => assert!(
                start.elapsed() < RELEASE_DEADLINE,
                "the lock was not released after a hard kill: {other:?}"
            ),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn an_unreadable_lock_state_refuses_with_store_already_open() {
    let dir = tempfile::tempdir().expect("temporary directory");
    // A directory where the lock file belongs cannot be opened as the lock.
    std::fs::create_dir(dir.path().join(LOCK_FILE)).expect("make the lock path a directory");

    let outcome = lock::acquire(dir.path());
    assert!(matches!(outcome, LockOutcome::CannotTell(_)), "{outcome:?}");
    // Refused with the fixed message; there is no outcome that asks the owner to confirm.
    assert_eq!(outcome.refusal(), Some(MessageId::StoreAlreadyOpen));
}

#[test]
fn a_second_attempt_in_the_same_program_is_refused_and_the_lock_file_stays_empty() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let first = lock::acquire(dir.path());
    assert!(matches!(first, LockOutcome::Acquired(_)), "{first:?}");
    assert_eq!(first.refusal(), None);

    assert!(matches!(lock::acquire(dir.path()), LockOutcome::Held));
    let len = std::fs::metadata(dir.path().join(LOCK_FILE))
        .expect("the lock file exists")
        .len();
    assert_eq!(len, 0, "the lock file holds nothing");

    drop(first);
    // Another test in this binary may be starting its child process at this moment. On Linux the
    // child gets a copy of every open file, this lock's included, until its exec closes them, so
    // the release can lag for a moment. Wait for it, as the hard-kill test does.
    let start = Instant::now();
    loop {
        match lock::acquire(dir.path()) {
            LockOutcome::Acquired(_) => break,
            other => assert!(start.elapsed() < RELEASE_DEADLINE, "{other:?}"),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn lock_debug_does_not_include_the_filename_or_parent() {
    let parent = tempfile::tempdir().unwrap();
    let store = parent.path().join("synthetic-private-folder");
    std::fs::create_dir(&store).unwrap();
    let LockOutcome::Acquired(held) = lock::acquire(&store) else {
        panic!("test lock")
    };
    assert_eq!(format!("{held:?}"), "StoreLock(..)");
}
