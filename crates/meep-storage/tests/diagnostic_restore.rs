//! What becomes of a Diagnostic log that has entries when its store is restored (spec 002 T133,
//! contracts/logging.md "As built"), on the product's own stack. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A refusal hands back the opened store (W4), so its `Err` is large by design.
#![allow(clippy::result_large_err)]

#[path = "support/prepare_kit.rs"]
mod kit;

use kit::{Kit, Plenty};
use meep_backup::restore_import::StreamingImport;
use meep_core::fragment::BackupFragment;
use meep_core::log::{self, DiagnosticCode};
use meep_storage::records::Records;
use meep_storage::restore::{Prepared, restore_commit, restore_prepare};
use std::io::Cursor;

/// The code of issue #176.
const FLUSH: &str = "E-BACKUP-FLUSH-UNCONFIRMED";

fn log_flush(records: &Records) {
    let code = DiagnosticCode::find(FLUSH).unwrap();
    log::write_code(|entry| records.diagnostics().append(entry), code);
}

fn logged(records: &Records) -> Vec<&'static str> {
    let reading = records.diagnostics().read().expect("the log reads");
    let codes = reading.entries.iter().map(|l| l.entry.event().code());
    codes.collect()
}

/// A store with records and one log entry, with a restore of its own backup prepared.
fn prepared(kit: &Kit) -> Prepared<'_> {
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let bytes = kit::backup(&records);
    log_flush(&records);
    let pin = kit::pin(&records, &bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &Plenty,
    )
    .unwrap_or_else(|refusal| panic!("{:?}", refusal.reason))
}

/// The restored store has another key: the earlier log is replaced and the new one says that
/// something is missing. The safety copy holds the two store files and no log.
#[test]
fn a_restored_store_starts_a_new_log_that_admits_the_gap() {
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let folder = prepared.safety_folder();
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared.confirm_recovery_key(&shown).unwrap();
    let Ok(restored) = restore_commit(prepared, confirmed) else {
        panic!("restored");
    };
    let copy: Vec<String> = kit
        .listing()
        .into_keys()
        .filter_map(|name| Some(name.strip_prefix(&folder)?.to_owned()))
        .collect();
    assert_eq!(copy, ["/", "/store.db", "/store.keys"]);
    let records = kit.records_of(restored.open.unwrap());
    assert_eq!(logged(&records), ["E-LOG-ENTRIES-LOST"]);
    log_flush(&records);
    assert_eq!(logged(&records), ["E-LOG-ENTRIES-LOST", FLUSH]);
}

#[test]
fn a_cancelled_restore_leaves_the_log_with_its_entries() {
    let kit = Kit::new();
    let cancelled = prepared(&kit).cancel();
    let records = kit.records_of(cancelled.reopened.unwrap().unwrap());
    assert_eq!(logged(&records), [FLUSH]);
}
