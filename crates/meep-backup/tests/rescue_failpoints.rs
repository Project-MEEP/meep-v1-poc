//! A rescue backup that fails before its file is named leaves nothing of its own, as an ordinary one (spec 002 T101;
//! FR-043; `write_failpoints.rs`). Every test here arms a failpoint, so none can meet another's. Run with
//! `--features failpoints`. Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::write_rescue;
use meep_core::errors::{Cause, Error};
use meep_core::failpoint::{Action, armed};
use rescue_source::Damaged;
use std::io::ErrorKind::StorageFull;

#[test]
fn a_failure_before_the_file_is_named_leaves_only_what_was_there() {
    for point in [
        "backup.partial.write",
        "backup.partial.sync",
        "backup.partial.written",
        "backup.verified",
        "backup.publish",
    ] {
        let _armed = armed(point, Action::Error(StorageFull));
        let dir = tempfile::tempdir().unwrap();
        // The name this rescue would have used first.
        let leftover = "meep-rescue-backup-20261122T080000Z.zip.partial";
        std::fs::write(dir.path().join(leftover), b"synthetic").unwrap();
        let source = Damaged::with_notes(2);
        let (notes, tasks) = support::fragments();
        let result = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path());
        let cause = Cause::Io(StorageFull);
        assert_eq!(result, Err(Error::BackupFailed { cause }), "{point}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "{point}");
        let left = std::fs::read(dir.path().join(leftover)).unwrap();
        assert_eq!(left, b"synthetic", "{point}");
    }
}
