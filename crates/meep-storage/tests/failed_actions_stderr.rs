//! A failed action beside unfinished work, or with no store open, has no log to go to: its code comes out
//! alone on standard error (spec 002 FR-046, LOG-01; contracts/logging.md, "Failed actions"). The test starts
//! a child process and stands alone for that reason, as `refused_start_stderr.rs` does. Synthetic values only.
#![cfg(all(feature = "failpoints", feature = "in-memory-key-store"))]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture};
use meep_core::errors::{Error, RestoreFolder};
use meep_core::ports::Record;
use meep_storage::damaged::{Unlock, view_fixture};
use meep_storage::recovery::RecoveryKey;
use meep_storage::restore::leftover::remove_empty_leftover;
use meep_storage::startup::{
    FolderOutcome, Refusal, Started, discard_unfinished_first_run, try_lock,
};
use std::path::Path;
use support::startup_kit::{Keys, made_store, names};

/// A folder name that must never reach a log, as a user name in a real path must not.
const CANARY: &str = "canary-user-name";
const CHILD_ENV: &str = "MEEP_TEST_FAILED_ACTION_CHILD_ROOT";

#[test]
fn a_failed_action_with_no_log_says_its_code_on_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["actions_that_fail_with_no_log", "--exact", "--ignored"])
        .env(CHILD_ENV, root.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the child ran no test: {said}");
    let errors = String::from_utf8_lossy(&child.stderr);
    let lines: Vec<&str> = errors.lines().collect();
    assert_eq!(
        lines,
        [
            "E-STORE-KEY-REJECTED",
            "E-WORK-COPY-FAILED",
            "E-RESTORE-LEFTOVER-NOT-EMPTY",
            "E-RECORD-NOT-FOUND"
        ]
    );
}

#[test]
#[ignore = "run by a_failed_action_with_no_log_says_its_code_on_standard_error"]
fn actions_that_fail_with_no_log() {
    let Some(root) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    let keys = Keys::new();
    let dir = Path::new(&root).join(CANARY);
    std::fs::create_dir(&dir).unwrap();
    made_store(&dir, &keys);
    let untouched = names(&dir);
    let FolderOutcome::Locked(locked) = try_lock(&dir).unwrap() else {
        panic!("locked");
    };
    let another = RecoveryKey::generate();
    let view = view_fixture(locked, Unlock::Recovery(&another), |_| Vec::new());
    assert!(matches!(view.err(), Some(Refusal::WrongKey)));
    assert_eq!(names(&dir), untouched, "a refused view makes no file");
    no_rescue_view_over_a_lost_copy();
    let folder = RestoreFolder::Old;
    std::fs::create_dir(dir.join(folder.name())).unwrap();
    std::fs::write(dir.join(folder.name()).join("kept.txt"), b"synthetic").unwrap();
    let before = names(&dir);
    assert_eq!(
        remove_empty_leftover(&dir, folder),
        Err(Error::RestoreLeftoverNotEmpty { folder })
    );
    assert_eq!(
        discard_unfinished_first_run(&dir, &keys),
        Err(Error::NotFound)
    );
    assert_eq!(names(&dir), before, "no file is made for the line");
}

/// The private copy a start made is gone while the rescue's view is made from it.
fn no_rescue_view_over_a_lost_copy() {
    let f = Fixture::new(Case::History);
    let started = support::start(&f.kit.dir, &f.kit.keys, f.kit.clock.as_ref());
    let Ok(Started::Opened(open)) = started else {
        panic!("a damaged store opens");
    };
    let copy = f.kit.dir.join(".meep-damaged").join(damage_kit::DB);
    let lose_it = |_: &Record| {
        std::fs::remove_file(&copy).unwrap();
        Vec::new()
    };
    let refused = open.into_damaged_session(lose_it).err();
    assert!(matches!(refused, Some(Error::WorkCopyFailed { .. })));
}
