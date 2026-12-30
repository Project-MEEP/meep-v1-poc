//! A full disk under the Diagnostic log (spec 002 T132; LOG-01, FR-046). In a file of its own: the
//! armed failpoint is process-wide. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::errors::Error;
use meep_core::failpoint::{Action, armed};
use meep_core::log::{self, Level};
use meep_storage::diagnostic::{DiagnosticLog, SizeCap};
use meep_storage::keys::DataKey;
use std::io::ErrorKind;
use std::sync::Arc;

#[test]
fn a_full_disk_loses_entries_that_the_log_then_admits_to() {
    let dir = tempfile::tempdir().unwrap();
    let key = DataKey::from_bytes([0x5A; 32]).diagnostic_key().unwrap();
    let log = DiagnosticLog::open(
        dir.path(),
        key,
        SizeCap::default(),
        Arc::new(support::clock()),
    );
    let write = |error: &Error| {
        log::write(
            |entry| log.append(entry),
            Level::Error,
            error,
            None,
            None,
            None,
            None,
        );
    };
    write(&Error::Stale);
    let full = armed("diagnostic.append", Action::Error(ErrorKind::StorageFull));
    write(&Error::NotFound);
    write(&Error::NotFound);
    drop(full);
    assert_eq!(log.lost(), 2);
    write(&Error::KindExists);
    let codes: Vec<&str> = log
        .read()
        .unwrap()
        .entries
        .iter()
        .map(|logged| logged.entry.event().code())
        .collect();
    assert_eq!(
        codes,
        ["E-RECORD-STALE", "E-LOG-ENTRIES-LOST", "E-KIND-EXISTS"]
    );
}
