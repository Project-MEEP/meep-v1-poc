//! Start-up and the one-running-copy lock (spec 002 T145; FR-024, FR-035, CHK044, owner decision
//! D26). A running Meep program is any program that has opened the store through the lock
//! (CHK044). The second program here is this test binary started again with
//! `MEEP_STARTUP_LOCK_CHILD_DIR` set; it runs only the ignored `startup_lock_child` test, which
//! takes the lock, writes a ready line and holds the lock until its stdin closes. While it holds
//! the lock, a start is refused with `store-already-open` and changes nothing, not even a first
//! run that the other program has not finished.
#![cfg(feature = "in-memory-key-store")]
// `spawn_holder` hands the child to its caller, which waits for it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::zombie_processes
)]

mod support;

use meep_core::messages::MessageId;
use meep_storage::keychain::KeyStore;
use meep_storage::lock::{self, LOCK_FILE, LockOutcome};
use meep_storage::startup::{CREATING_FILE, Recovery, Refusal};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use support::startup_kit::*;

const CHILD_DIR_ENV: &str = "MEEP_STARTUP_LOCK_CHILD_DIR";
const READY: &str = "meep-startup-lock-child-ready";

/// The child side: take the lock, say so, hold it until stdin closes.
#[test]
#[ignore = "runs only as the child process of the two-process tests"]
fn startup_lock_child() {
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
        .args(["startup_lock_child", "--exact", "--ignored", "--nocapture"])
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

/// FR-024, FR-035, CHK044: another program that opened the store through the lock holds it; a
/// start is refused with `store-already-open`, and every file is left byte for byte as it was.
#[test]
fn a_start_while_another_program_holds_the_store_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    let before = files_but_the_lock(dir.path());
    let (mut child, _out) = spawn_holder(dir.path());

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::AlreadyOpen);
    assert_eq!(refusal.message().id, MessageId::StoreAlreadyOpen);
    assert_eq!(files_but_the_lock(dir.path()), before);
    assert!(keys.get(&store_id).unwrap().is_some());

    drop(child.stdin.take());
    assert!(child.wait().expect("wait for the child").success());
}

/// D26, CHK044: a first run still being made by another program (its marker is there and it
/// holds the lock) is not this start's to clean up. The start is refused, and the marker, the
/// files and the keychain entry are all left as they were.
#[test]
fn a_first_run_another_program_is_still_making_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    let before = files_but_the_lock(dir.path());
    let (mut child, _out) = spawn_holder(dir.path());

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::AlreadyOpen);
    assert_eq!(files_but_the_lock(dir.path()), before);
    assert!(dir.path().join(CREATING_FILE).exists());
    assert!(
        keys.get(&store_id).unwrap().is_some(),
        "the other program's keychain entry is kept"
    );

    drop(child.stdin.take());
    assert!(child.wait().expect("wait for the child").success());
}

/// The bytes of every file in `dir` but the lock file, sorted by name. On Windows the lock file
/// cannot be read while another program holds it, so only its presence is checked.
fn files_but_the_lock(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    assert!(dir.join(LOCK_FILE).exists(), "the lock file is there");
    let mut out: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file() && p.file_name() != Some(LOCK_FILE.as_ref()))
        .map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect();
    out.sort();
    out
}
