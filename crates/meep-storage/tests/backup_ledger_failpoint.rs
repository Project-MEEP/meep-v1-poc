//! Recording a backup fails as one unit (spec 002 T091, FR-044; owner decisions D97-A, D98-A;
//! WDP-7b revision 1, S6, and revision 3): with the failpoint inside the transaction, after the
//! header update and the `backup_made` append and before the commit, both writes roll back, the
//! chain still verifies, and the next record takes the next dense seq. This test arms a
//! failpoint in-process, so it lives alone in its own file (its own process) and runs only with
//! the test-only `failpoints` feature (CI: `cargo test -p meep-storage --features failpoints`).
//! Synthetic values only.

#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::clock::parse_rfc3339;
use meep_core::errors::{Cause, Error};
use meep_core::failpoint::{self, Action};
use meep_core::ports::BackupLedger;
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::sync::Arc;

#[test]
fn a_failed_record_rolls_back_both_writes_and_leaves_no_gap() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(support::clock());
    let data_key = DataKey::from_bytes(rand::random());
    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock,
        Access::ReadWrite,
    )
    .unwrap();
    let head = records.read_log(0..u64::MAX).last().unwrap().seq;
    let as_of = parse_rfc3339("2026-12-07T14:30:00Z").unwrap();

    {
        let _armed = failpoint::armed(
            "ledger.record_backup.before_commit",
            Action::Error(std::io::ErrorKind::Other),
        );
        assert_eq!(
            records.record_backup(as_of, 1),
            Err(Error::StoreFailed { cause: Cause::None })
        );
    }

    assert_eq!(records.last_successful_backup().unwrap(), None);
    let log = records.read_log(0..u64::MAX);
    assert_eq!(log.last().unwrap().seq, head, "the head seq is unchanged");
    assert!(log.iter().all(|e| e.kind.as_str() != "backup_made"));
    records.verify().unwrap();

    let own = records.record_backup(as_of, 1).unwrap();
    assert_eq!(own, head + 1, "the next record takes the next dense seq");
    assert_eq!(records.last_successful_backup().unwrap(), Some(as_of));
}
