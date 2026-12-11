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
mod delete;
mod restore;
mod save;
mod unexpected_stop;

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
