//! A missing local time offset reaches the Diagnostic log (spec 002 T133; D99-A, LOG-01 item 3,
//! contracts/logging.md). The flag the clock's sink sets is one per process, so the tests take turns.
#![cfg(feature = "in-memory-key-store")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::clock::CLOCK_NO_LOCAL_OFFSET;
use meep_core::log::{self, DiagnosticCode};
use meep_storage::diagnostic::note_clock_code;
use meep_storage::records::Records;
use meep_storage::startup::Recovery;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use support::startup_kit::{Keys, made_store, open_store, start};

const OTHER: &str = "W-WAL-REMINDER-SKIPPED";

static TURN: Mutex<()> = Mutex::new(());

fn take_turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn opened(dir: &Path, keys: &Keys) -> Records {
    open_store(start(dir, keys, Recovery::NotGiven).unwrap())
        .into_records(Arc::new(support::clock()))
        .unwrap()
}

fn codes(records: &Records) -> Vec<&'static str> {
    let reading = records.diagnostics().read().expect("the log reads");
    reading
        .entries
        .iter()
        .map(|logged| logged.entry.event().code())
        .collect()
}

fn keep_other(records: &Records) {
    let code = DiagnosticCode::find(OTHER).unwrap();
    log::write_code(|entry| records.diagnostics().append(entry), code);
}

/// The code stands in the log before the entry that came after it.
#[test]
fn the_code_is_kept_before_the_next_entry() {
    let _turn = take_turn();
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(root.path(), &keys);
    let records = opened(root.path(), &keys);
    note_clock_code(CLOCK_NO_LOCAL_OFFSET);
    keep_other(&records);
    keep_other(&records);
    assert_eq!(codes(&records), [CLOCK_NO_LOCAL_OFFSET, OTHER, OTHER]);
}

/// With no entry after it, the code is kept as the log closes.
#[test]
fn the_code_is_kept_as_the_log_closes() {
    let _turn = take_turn();
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(root.path(), &keys);
    let records = opened(root.path(), &keys);
    note_clock_code(CLOCK_NO_LOCAL_OFFSET);
    drop(records);
    assert_eq!(codes(&opened(root.path(), &keys)), [CLOCK_NO_LOCAL_OFFSET]);
}

/// Only the clock's own code is taken, and one code is one entry.
#[test]
fn no_other_text_is_taken_and_a_code_is_kept_once() {
    let _turn = take_turn();
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(root.path(), &keys);
    let records = opened(root.path(), &keys);
    note_clock_code("E-PANIC");
    note_clock_code("not a code");
    keep_other(&records);
    note_clock_code(CLOCK_NO_LOCAL_OFFSET);
    keep_other(&records);
    keep_other(&records);
    assert_eq!(
        codes(&records),
        [OTHER, CLOCK_NO_LOCAL_OFFSET, OTHER, OTHER]
    );
}

/// A start makes the connection, so the sink is taken: a second one is refused.
#[test]
fn a_start_sets_the_clock_sink() {
    let _turn = take_turn();
    let root = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(root.path(), &keys);
    drop(opened(root.path(), &keys));
    assert!(!meep_core::clock::set_diagnostic_sink(ignore));
}

fn ignore(_: &'static str) {}
