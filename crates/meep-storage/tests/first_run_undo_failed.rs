//! A first run that failed and could not take back all it made (spec 002 T133; LOG-01 item 3,
//! FR-046; contracts/ports.md, start-up). Synthetic values only. The failpoint is armed for the
//! whole program, so this file holds this one test.
#![cfg(all(feature = "failpoints", feature = "in-memory-key-store"))]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Cause, Error};
use meep_core::failpoint::{Action, armed};
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::startup::{CREATING_FILE, Recovery, Refusal};
use std::io::ErrorKind;
use support::startup_kit::{Keys, names, start};

/// The keychain refuses the first run's key, and the undo then fails at its first step, so
/// `store.creating` stays. That folder is evidence for the next start: no line is added to the
/// boot log beside it, where an undone first run (`refused_start_log.rs`) does leave one.
#[test]
fn a_first_run_whose_undo_failed_leaves_its_marker_and_no_boot_line() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    keys.refuse_set.set(true);
    let _armed = armed(
        "first.undo.entry",
        Action::Error(ErrorKind::PermissionDenied),
    );
    let refused = start(dir.path(), &keys, Recovery::NotGiven).err();
    assert_eq!(
        refused,
        Some(Refusal::Failed(Error::StoreOpenFailed {
            cause: Cause::None
        }))
    );
    let left = names(dir.path());
    assert!(left.iter().any(|n| n == CREATING_FILE), "{left:?}");
    assert!(!left.iter().any(|n| n == BOOT_FILE), "{left:?}");
}
