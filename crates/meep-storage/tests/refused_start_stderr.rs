//! A refused start whose code has no line to go to (spec 002 T133; LOG-01 item 3, FR-046): the code
//! comes out alone on standard error. The test starts a child process and stands alone for that
//! reason, as `wal_open_crash.rs` does: on macOS and Linux a child shares every open lock file of
//! this program between fork and exec, so another test's start may find its store open
//! (`AlreadyOpen`) for that moment, as `refused_start_log.rs`'s tests start one store twice.
//! Synthetic values only.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::Error;
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots;
use meep_storage::startup::{CREATING_FILE, Recovery, Refusal};
use std::path::{Path, PathBuf};
use support::startup_kit::{Keys, made_store, start};

/// A folder name that must never reach a log, as a user name in a real path must not.
const CANARY: &str = "canary-user-name";

/// A made store in a folder with the canary in its path, without its slot file, which no start opens.
fn made_without_slots(root: &Path, keys: &Keys) -> PathBuf {
    let dir = root.join(CANARY);
    std::fs::create_dir(&dir).unwrap();
    made_store(&dir, keys);
    std::fs::remove_file(dir.join(slots::SLOTS_FILE)).unwrap();
    dir
}

/// The refusal of a start that must fail, with a registered code and not by asking for a key.
fn failure(dir: &Path, keys: &Keys) -> Error {
    match start(dir, keys, Recovery::NotGiven).err() {
        Some(Refusal::Failed(error)) => error,
        other => panic!("{other:?}"),
    }
}

/// A folder has the boot log's name, so a line for this start would go to standard error.
fn mistyped_key_with_no_line_to_write(dir: &Path) {
    std::fs::create_dir(dir).unwrap();
    made_store(dir, &Keys::new());
    std::fs::create_dir(dir.join(BOOT_FILE)).unwrap();
    let wrong = RecoveryKey::from_bytes([0x99; 32]);
    let refused = start(dir, &Keys::new(), Recovery::Key(&wrong)).err();
    assert_eq!(refused, Some(Refusal::WrongKey));
}

const CHILD_ENV: &str = "MEEP_TEST_REFUSED_START_CHILD_ROOT";

/// Where no line may be written, the code still comes out, alone. Standard error belongs to a whole
/// process, so the start runs in one of its own. A mistyped recovery key says nothing there either (owner,
/// 2027-01-01: "Don't log typing slips").
#[test]
fn a_code_with_no_line_goes_to_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["a_start_refused_beside_a_first_run", "--exact", "--ignored"])
        .env(CHILD_ENV, root.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the child ran no test: {said}");
    let errors = String::from_utf8_lossy(&child.stderr);
    assert_eq!(errors.trim_end(), "E-STORE-FIRST-RUN-UNPROVEN");
}

#[test]
#[ignore = "run by a_code_with_no_line_goes_to_standard_error"]
fn a_start_refused_beside_a_first_run() {
    let Some(root) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    mistyped_key_with_no_line_to_write(&Path::new(&root).join("mistyped"));
    let keys = Keys::new();
    let dir = made_without_slots(Path::new(&root), &keys);
    std::fs::write(dir.join(CREATING_FILE), b"").unwrap();
    assert_eq!(failure(&dir, &keys), Error::StoreFirstRunUnproven);
}
