//! What a folder must show before a refused start may add a line to it (contracts/ports.md,
//! start-up). The start itself is in `tests/refused_start_log.rs`.
#![allow(clippy::unwrap_used)]

use super::{is_of_unfinished_work, is_unfinished};

/// "Or when that cannot be told": a folder that cannot be listed is never called finished.
#[test]
fn a_folder_that_cannot_be_listed_counts_as_unfinished() {
    let root = tempfile::tempdir().unwrap();
    assert!(!is_unfinished(root.path()), "an empty folder shows nothing");
    assert!(is_unfinished(&root.path().join("not-there")));
}

/// Windows and macOS find `store.creating` under any letter case, so the listing does too.
#[test]
fn letter_case_hides_no_unfinished_work() {
    for name in ["Store.Creating", "RESTORE.OLD", "Store.Restore.3"] {
        assert!(is_of_unfinished_work(name), "{name}");
    }
}

/// What a finished first run or restore leaves holds no line back.
#[test]
fn finished_work_is_not_called_unfinished() {
    for name in [
        "store.db",
        "store.keys",
        "store.lock",
        "boot.log",
        "safety",
        "restored-keys",
        "wal-copies",
    ] {
        assert!(!is_of_unfinished_work(name), "{name}");
    }
}
