//! Opening a named pipe that nobody writes to waits for ever, so no start opens one under a name of the store's
//! files (spec 002 T051, FR-007). It refuses instead, with the code of a file that does not open, and keeps what
//! it found. Each test runs in a process of its own that is ended after 60 seconds: a start that waits fails it.
#![cfg(all(unix, feature = "in-memory-key-store"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Cause, Error};
use meep_storage::slots::SLOTS_FILE;
use meep_storage::startup::{Recovery, Refusal};
use std::io::ErrorKind;
use std::os::unix::fs::FileTypeExt;
use std::path::Path;
use support::startup_kit::*;
use support::{STORE_FILE, WAL_FILE};

const NOT_A_FILE: Cause = Cause::Io(ErrorKind::InvalidData);

/// The refusal of a start in `dir` with a named pipe at `pipe`. The pipe and the store file stay as they are.
fn refused_with_a_pipe(dir: &Path, keys: &Keys, pipe: &Path, mode: &str) -> Refusal {
    support::make_pipe(pipe, mode);
    let before = std::fs::read(dir.join(STORE_FILE)).unwrap();
    let refusal = start(dir, keys, Recovery::NotGiven).err().unwrap();
    assert!(std::fs::read(dir.join(STORE_FILE)).unwrap() == before);
    let there = pipe.symlink_metadata().unwrap().file_type();
    assert!(there.is_fifo(), "{} {mode}", pipe.display());
    refusal
}

/// A start of a whole store with a named pipe beside it, under `name`, is refused.
fn a_pipe_beside_the_store_is_refused(name: &str) {
    for mode in ["600", "400"] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        made_store(dir.path(), &keys);
        let refusal = refused_with_a_pipe(dir.path(), &keys, &dir.path().join(name), mode);
        let expected = Error::StoreOpenFailed { cause: NOT_A_FILE };
        assert_eq!(refusal, Refusal::Failed(expected), "{name} {mode}");
    }
}

#[test]
fn a_pipe_as_the_write_ahead_log_never_blocks_a_start() {
    if support::in_own_process("a_pipe_as_the_write_ahead_log_never_blocks_a_start") {
        a_pipe_beside_the_store_is_refused(WAL_FILE);
    }
}

#[test]
fn a_pipe_as_the_shared_memory_file_never_blocks_a_start() {
    if support::in_own_process("a_pipe_as_the_shared_memory_file_never_blocks_a_start") {
        a_pipe_beside_the_store_is_refused("store.db-shm");
    }
}

#[test]
fn a_pipe_as_the_rollback_journal_never_blocks_a_start() {
    if support::in_own_process("a_pipe_as_the_rollback_journal_never_blocks_a_start") {
        a_pipe_beside_the_store_is_refused("store.db-journal");
    }
}

/// On Unix, SQLite names these files after what a link at the store file's name leads to.
#[test]
fn a_pipe_beside_what_a_linked_store_file_leads_to_never_blocks_a_start() {
    if !support::in_own_process(
        "a_pipe_beside_what_a_linked_store_file_leads_to_never_blocks_a_start",
    ) {
        return;
    }
    for name in ["real.db-shm", "real.db-journal"] {
        let (dir, elsewhere) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let keys = Keys::new();
        made_store(dir.path(), &keys);
        let (linked, real) = (
            dir.path().join(STORE_FILE),
            elsewhere.path().join("real.db"),
        );
        std::fs::copy(&linked, &real).unwrap();
        std::fs::remove_file(&linked).unwrap();
        std::os::unix::fs::symlink(&real, &linked).unwrap();
        let pipe = elsewhere.path().join(name);
        let refusal = refused_with_a_pipe(dir.path(), &keys, &pipe, "400");
        let expected = Error::StoreOpenFailed { cause: NOT_A_FILE };
        assert_eq!(refusal, Refusal::Failed(expected), "{name}");
    }
}

#[test]
fn a_pipe_as_the_key_file_never_blocks_a_start() {
    if !support::in_own_process("a_pipe_as_the_key_file_never_blocks_a_start") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let slots = dir.path().join(SLOTS_FILE);
    std::fs::remove_file(&slots).unwrap();
    let refusal = refused_with_a_pipe(dir.path(), &keys, &slots, "600");
    let expected = Error::StoreOpenFailed { cause: NOT_A_FILE };
    assert_eq!(refusal, Refusal::Failed(expected));
}

#[test]
fn a_pipe_as_a_restore_record_never_blocks_a_start() {
    if !support::in_own_process("a_pipe_as_a_restore_record_never_blocks_a_start") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let record = dir.path().join("store.restore.1");
    let refusal = refused_with_a_pipe(dir.path(), &keys, &record, "600");
    let expected = Error::RestoreRecoveryFailed { cause: NOT_A_FILE };
    assert_eq!(refusal, Refusal::Failed(expected));
}
