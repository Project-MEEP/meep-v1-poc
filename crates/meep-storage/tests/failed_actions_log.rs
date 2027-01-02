//! Every failed action leaves one line with its code and no content (spec 002 FR-046, LOG-01; owner,
//! 2027-01-01; contracts/logging.md, "Failed actions"), on the product's own stack. Synthetic values only.
//!
//! Needs the test-only `failpoints` feature. Every test takes one lock, so a failpoint one test arms is never
//! hit by another.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A refusal hands back the opened store (W4), so its `Err` is large by design.
#![allow(clippy::result_large_err)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture};
use kit::{Kit, NOTES, Plenty};
use meep_backup::restore_import::StreamingImport;
use meep_backup::{write_backup, write_rescue};
use meep_core::errors::{Cause, Error};
use meep_core::failpoint::{Action, armed};
use meep_core::fragment::{BackupFragment, Snapshot};
use meep_core::ids::RecordId;
use meep_core::log::LogQuery;
use meep_core::messages::Severity;
use meep_core::ports::{
    BackupLedger, Change, EventKind, FoundationLog, KeyCustody, Provenance, RecordStore,
};
use meep_core::restore::ReplaceConfirmation;
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::diagnostic::{DiagnosticLog, LoggedEntry, SizeCap};
use meep_storage::holder::Stage;
use meep_storage::keychain::KeyStore;
use meep_storage::keys::DataKey;
use meep_storage::records::Records;
use meep_storage::restore::{RestoreRefusal, Restored, restore_commit, restore_prepare};
use meep_storage::startup::Started;
use std::io::{Cursor, ErrorKind};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Content and typed text that must never reach a log.
const CANARY: &str = "canary-content";
const BROKEN: &str = "W-HISTORY-UNVERIFIED";

fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn entries(records: &Records) -> Vec<LoggedEntry> {
    let reading = records.diagnostics().read().expect("the log reads");
    assert!(!format!("{reading:?}").contains(CANARY));
    reading.entries
}

fn codes(records: &Records) -> Vec<&'static str> {
    let entries = entries(records);
    entries.iter().map(|l| l.entry.event().code()).collect()
}

fn note(text: &str) -> Change {
    Change::Save {
        address: NOTES.to_string(),
        content: text.as_bytes().to_vec(),
        provenance: Provenance::Entered,
        events: Vec::new(),
    }
}

/// The codes of `fail`'s own lines in a fresh store; `fail` gives the code of the error it met.
fn lines_of(fail: impl FnOnce(&Records) -> &'static str) {
    let _serial = serial();
    let kit = Kit::new();
    let records = kit.records();
    assert!(codes(&records).is_empty(), "a sound store opens silently");
    let met = fail(&records);
    assert_eq!(codes(&records), [met]);
}

#[test]
fn a_refused_save_leaves_one_line() {
    lines_of(|records| {
        let content = CANARY.as_bytes().to_vec();
        let address = "Alpha.Meep.Sample.Notes.Unregistered";
        let refused = records.save(address, content, Provenance::Entered, Vec::new());
        refused.unwrap_err().diagnostic_code()
    });
}

#[test]
fn a_failed_save_says_the_cause() {
    let _serial = serial();
    let kit = Kit::new();
    let records = kit.records();
    {
        let _full = armed("save.after_log", Action::Error(ErrorKind::StorageFull));
        let refused = records.save(NOTES, CANARY.into(), Provenance::Entered, Vec::new());
        assert!(matches!(refused, Err(Error::StoreFailed { .. })));
    }
    let entries = entries(&records);
    let [line] = entries.as_slice() else {
        panic!("one line, not {entries:?}");
    };
    assert_eq!(line.entry.event().code(), "E-STORE-WRITE-FAILED");
    assert_eq!(line.entry.cause(), Cause::Io(ErrorKind::StorageFull));
    assert_eq!(line.entry.level(), Severity::Error);
}

/// The refusal is right, and it is told and logged all the same.
#[test]
fn a_change_to_a_record_that_changed_meanwhile_leaves_one_line() {
    lines_of(|records| {
        let id = kit::save(records, NOTES, CANARY, Provenance::Entered);
        let other = meep_core::clock::parse_rfc3339("2020-01-01T00:00:00Z").unwrap();
        let refused = records.update(id, other, b"later".to_vec(), Vec::new());
        refused.unwrap_err().diagnostic_code()
    });
}

#[test]
fn a_refused_delete_leaves_one_line() {
    lines_of(|records| {
        let refused = records.delete(RecordId::new(), Vec::new());
        refused.unwrap_err().diagnostic_code()
    });
}

/// A batch is one action, whichever of its changes is refused.
#[test]
fn a_refused_batch_leaves_one_line() {
    lines_of(|records| {
        let id = RecordId::new();
        let events = Vec::new();
        let batch = vec![note(CANARY), Change::Delete { id, events }, note(CANARY)];
        records.apply(batch).unwrap_err().error.diagnostic_code()
    });
}

#[test]
fn a_refused_entry_of_the_history_leaves_one_line() {
    lines_of(|records| {
        let unknown = EventKind::new("synthetic_unregistered");
        let refused = records.append(unknown, None, Vec::new());
        refused.unwrap_err().diagnostic_code()
    });
}

#[test]
fn a_record_key_that_cannot_be_destroyed_leaves_one_line() {
    lines_of(|records| {
        let refused = records.destroy_record_key(RecordId::new());
        refused.unwrap_err().diagnostic_code()
    });
}

/// A record that is not there is an answer. One that does not read is counted, however often a page asks,
/// and told once as the store closes; `left_out` stays what lists left out.
#[test]
fn what_does_not_read_is_counted_into_one_line() {
    let _serial = serial();
    let kit = Kit::new();
    let records = kit.records();
    let id = kit::save(&records, NOTES, CANARY, Provenance::Entered);
    records.destroy_record_key(id).unwrap();
    for _ in 0..3 {
        records.read(id).unwrap_err();
    }
    assert_eq!(records.read(RecordId::new()), Err(Error::NotFound));
    assert!(codes(&records).is_empty());
    let left_out = records.left_out();
    assert_eq!(left_out, 0);
    drop(records);
    let entries = entries(&kit.records());
    let counted: Vec<_> = entries
        .iter()
        .filter(|l| l.entry.event().code() == "E-RECORD-UNREADABLE")
        .map(|l| l.entry.count())
        .collect();
    assert_eq!(counted, [Some(3)]);
}

#[test]
fn a_failed_backup_leaves_one_line_in_the_stores_log() {
    lines_of(|records| {
        let dir = tempfile::tempdir().unwrap();
        let (notes, tasks) = kit::fragments();
        let snapshot = records.snapshot().unwrap();
        let target = dir.path().join(CANARY);
        let clock = kit::clock();
        let failed = write_backup(
            &snapshot,
            &[&notes, &tasks],
            records,
            clock.as_ref(),
            &target,
        );
        failed.unwrap_err().diagnostic_code()
    });
}

/// One line for each opening that can only read, with the cause, and a second one when a change is tried.
#[test]
fn a_store_that_opens_for_reading_only_says_why() {
    let _serial = serial();
    for (case, code, count) in [
        (Case::History, BROKEN, None),
        (Case::MissingRow, "W-RECORDS-MISSING", Some(1)),
        (Case::RecordIndex, "W-STORE-DAMAGED", None),
    ] {
        let f = Fixture::new(case);
        let first = f.kit.records();
        let lines = entries(&first);
        let [line] = lines.as_slice() else {
            panic!("one line for {code}, not {lines:?}");
        };
        assert_eq!(line.entry.event().code(), code);
        assert_eq!(line.entry.count(), count, "{code}");
        assert_eq!(line.entry.level(), Severity::Warning, "{code}");
        drop(first);
        let second = f.kit.records();
        let refused = second.apply(vec![note(CANARY)]).unwrap_err().error;
        assert_eq!(refused, Error::StoreReadOnly);
        let found = codes(&second);
        assert_eq!(found.iter().filter(|c| **c == code).count(), 2, "{found:?}");
        assert_eq!(found.last(), Some(&"E-STORE-READ-ONLY"));
    }
}

/// Spec 010 FR-050: the log page works in a store that can only be read. Asking for it changes no byte of the
/// store, so no History entry either, and adds no line.
#[test]
fn the_log_page_works_in_a_store_that_can_only_be_read_and_changes_nothing() {
    let _serial = serial();
    let f = Fixture::new(Case::History);
    let records = f.kit.records();
    let store =
        || ["store.db", "store.db-wal"].map(|name| std::fs::read(f.kit.dir.join(name)).ok());
    let before = store();
    assert!(before[0].is_some(), "there is a store to compare");
    let page = records.diagnostics().page(&LogQuery::default());
    let page = page.expect("a page");
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].code.as_str(), BROKEN);
    assert!(store() == before, "the store changed");
    assert_eq!(codes(&records), [BROKEN]);
}

/// FR-028: a damaged store that its one owner keeps for the rescue has no Diagnostic log, so the boot log says why.
/// (Break: the codes of the opening are dropped.)
#[test]
fn a_damaged_store_kept_for_its_rescue_leaves_one_line_in_the_boot_log() {
    let _serial = serial();
    for (case, code) in [
        (Case::History, BROKEN),
        (Case::MissingRow, "W-RECORDS-MISSING"),
        (Case::RecordIndex, "W-STORE-DAMAGED"),
    ] {
        let f = Fixture::new(case);
        let holder = damaged::holder(&f);
        assert_eq!(holder.stage(), Stage::Damaged, "{code}");
        drop(holder.close());
        assert_one_boot_line(&f.kit, code);
    }
}

/// A store that opened and cannot be used after all: one line, as for a refused start. On a drive that fails it goes
/// to standard error (`failed_actions_stderr.rs`).
#[test]
fn an_opened_store_that_gives_no_records_leaves_one_line_in_the_boot_log() {
    let _serial = serial();
    let f = Fixture::new(Case::Healthy);
    let started = support::start(&f.kit.dir, &f.kit.keys, f.kit.clock.as_ref());
    let Ok(Started::Opened(open)) = started else {
        panic!("a sound store opens");
    };
    support::keyed(&f.kit.dir, &f.data_key)
        .execute_batch("DROP TABLE store_header")
        .unwrap();
    let failed = open.into_records(f.kit.clock.clone()).err();
    assert_one_boot_line(&f.kit, failed.expect("no records").diagnostic_code());
}

fn assert_one_boot_line(kit: &Kit, code: &str) {
    let boot = std::fs::read_to_string(kit.dir.join(BOOT_FILE)).unwrap();
    assert_eq!(boot.lines().count(), 1, "{boot}");
    assert!(boot.trim_end().ends_with(code), "{boot}");
}

/// A store with records, and a restore of its own backup prepared with what the owner typed.
fn prepared(
    kit: &Kit,
    confirm: ReplaceConfirmation,
) -> Result<meep_storage::restore::Prepared<'_>, RestoreRefusal> {
    prepared_after(kit, confirm, || ())
}

/// As `prepared`, with `meanwhile` done just before the restore starts.
fn prepared_after(
    kit: &Kit,
    confirm: ReplaceConfirmation,
    meanwhile: impl FnOnce(),
) -> Result<meep_storage::restore::Prepared<'_>, RestoreRefusal> {
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let bytes = kit::backup(&records);
    meanwhile();
    prepared_from(kit, records, bytes, confirm)
}

fn prepared_from(
    kit: &Kit,
    records: Records,
    backup: Vec<u8>,
    confirm: ReplaceConfirmation,
) -> Result<meep_storage::restore::Prepared<'_>, RestoreRefusal> {
    let pin = kit::pin(&records, &backup);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(backup);
    let mut import = StreamingImport::new(&mut source, &fragments);
    restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        confirm,
        kit.clock.clone(),
        &Plenty,
    )
}

fn commit(prepared: meep_storage::restore::Prepared<'_>) -> Result<Restored, RestoreRefusal> {
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared.confirm_recovery_key(&shown).unwrap();
    restore_commit(prepared, confirmed)
}

fn reopened(kit: &Kit, refusal: RestoreRefusal) -> Records {
    let Some(Ok(open)) = refusal.reopened else {
        panic!("not open again: {:?}", refusal.reason);
    };
    kit.records_of(open)
}

#[test]
fn a_refused_restore_leaves_one_line_in_the_store_that_opens_again() {
    let _serial = serial();
    let kit = Kit::new();
    let typed = ReplaceConfirmation::Typed(CANARY.to_string());
    let refusal = prepared(&kit, typed).expect_err("refused");
    assert_eq!(
        codes(&reopened(&kit, refusal)),
        ["W-RESTORE-NEEDS-REPLACE-EVERYTHING"]
    );
    assert!(!kit.dir.join(BOOT_FILE).exists());
}

/// The store does not open again either: why the restore failed, then why the store stays closed. (Break: only the
/// second is written.)
#[test]
fn a_refused_restore_whose_store_stays_closed_leaves_two_lines_in_the_boot_log() {
    let _serial = serial();
    let kit = Kit::new();
    let keep_no_key = || kit.keys.delete(&kit.store_id()).expect("deleted");
    let typed = ReplaceConfirmation::Typed(CANARY.to_string());
    let refusal = prepared_after(&kit, typed, keep_no_key).expect_err("refused");
    assert!(matches!(refusal.reopened, Some(Err(_))));
    let boot = std::fs::read_to_string(kit.dir.join(BOOT_FILE)).unwrap();
    let codes: Vec<&str> = boot
        .lines()
        .map(|line| line.split_once(' ').expect("a time and a code").1)
        .collect();
    let refused = "W-RESTORE-NEEDS-REPLACE-EVERYTHING";
    assert_eq!(codes, [refused, "E-STORE-NEEDS-RECOVERY-KEY"]);
}

/// The private copy a damaged store is read from stays as a restore closes the store: the line is the restore's
/// alone. (Break: the closing store writes one as well.)
#[test]
fn a_working_copy_that_stops_a_restore_leaves_one_line() {
    let _serial = serial();
    let data_key: [u8; 32] = rand::random();
    let kit = Kit::with_data_key(data_key);
    let sound = kit.records();
    kit::seed(&sound, &kit.clock);
    let backup = kit::backup(&sound);
    drop(sound);
    damage_kit::break_history(&kit.dir, &data_key);
    let refusal = {
        let denied = Action::ErrorAt(ErrorKind::PermissionDenied, 1);
        let _armed = armed("damaged.removed", denied);
        prepared_from(&kit, kit.records(), backup, kit::replace()).expect_err("refused")
    };
    let met = refusal.reason.diagnostic_code();
    let records = reopened(&kit, refusal);
    assert_eq!(met, "E-WORK-COPY-REMOVE-FAILED");
    assert_eq!(codes(&records), [BROKEN, BROKEN, met]);
}

/// FR-013 of spec 010: the tray's read of the History fails. The plain read counts it (`left_out`).
#[test]
fn a_history_that_cannot_be_read_leaves_one_line() {
    let _serial = serial();
    let data_key: [u8; 32] = rand::random();
    let kit = Kit::with_data_key(data_key);
    let records = kit.records();
    support::keyed(&kit.dir, &data_key)
        .execute_batch("DROP TABLE change_log")
        .unwrap();
    let failed = meep_core::ui::tray::entries(&records).unwrap_err();
    assert_eq!(codes(&records), [failed.diagnostic_code()]);
}

/// The one line of a read that fails for lack of `table`, in a store that holds one record; `read` gives the
/// error it met.
fn a_line_without(table: &str, read: impl FnOnce(&Records, RecordId) -> Error) {
    let _serial = serial();
    let data_key: [u8; 32] = rand::random();
    let kit = Kit::with_data_key(data_key);
    let records = kit.records();
    let id = kit::save(&records, NOTES, CANARY, Provenance::Entered);
    support::keyed(&kit.dir, &data_key)
        .execute_batch(&format!("DROP TABLE {table}"))
        .unwrap();
    assert!(codes(&records).is_empty());
    let met = read(&records, id);
    assert_eq!(codes(&records), [met.diagnostic_code()], "{table}");
}

#[test]
fn a_snapshot_that_cannot_be_taken_leaves_one_line() {
    a_line_without("change_log", |records, _| {
        records.snapshot().err().expect("no snapshot")
    });
}

#[test]
fn a_history_that_cannot_be_checked_leaves_one_line() {
    a_line_without("change_log", |records, _| records.verify().unwrap_err());
}

#[test]
fn a_head_of_the_history_that_cannot_be_read_leaves_one_line() {
    a_line_without("change_log", |records, _| {
        records.history_head().unwrap_err()
    });
}

#[test]
fn a_time_of_the_last_backup_that_cannot_be_read_leaves_one_line() {
    a_line_without("store_header", |records, _| {
        records.last_successful_backup().unwrap_err()
    });
}

#[test]
fn a_purpose_value_that_cannot_be_made_leaves_one_line() {
    a_line_without("record_keys", |records, id| {
        records
            .purpose_value(id, "fingerprint", CANARY.as_bytes())
            .unwrap_err()
    });
}

/// A page asks for the tray at every view. The first failure is a line at once, the later ones are one line
/// with their number as the store closes, so they never push the log's other entries out. (Break: a line each.)
#[test]
fn a_history_that_stays_unreadable_leaves_two_lines_however_often_it_is_asked_for() {
    let _serial = serial();
    let data_key: [u8; 32] = rand::random();
    let kit = Kit::with_data_key(data_key);
    let records = kit.records();
    support::keyed(&kit.dir, &data_key)
        .execute_batch("DROP TABLE change_log")
        .unwrap();
    let met = meep_core::ui::tray::entries(&records).unwrap_err();
    for _ in 0..3 {
        meep_core::ui::tray::entries(&records).unwrap_err();
    }
    let code = met.diagnostic_code();
    assert_eq!(codes(&records), [code]);
    drop(records);
    // The store may not open without its History, so its log is read with the log's own key.
    let key = DataKey::from_bytes(data_key).diagnostic_key().unwrap();
    let log = DiagnosticLog::open(&kit.dir, key, SizeCap::default(), kit.clock.clone());
    let told: Vec<_> = log
        .read()
        .expect("the log reads")
        .entries
        .iter()
        .map(|l| (l.entry.event().code(), l.entry.count()))
        .collect();
    assert_eq!(told, [(code, None), (code, Some(3))]);
}

/// #273: a copy an earlier check left holds more than the store, so it is kept: one line, in a sound store too.
#[test]
fn a_working_copy_that_is_kept_leaves_one_line() {
    let _serial = serial();
    let f = Fixture::new(Case::Healthy);
    let live = std::fs::read(f.kit.dir.join(damage_kit::DB)).unwrap();
    let work = f.kit.dir.join(".meep-damaged");
    std::fs::create_dir(&work).unwrap();
    std::fs::write(work.join(damage_kit::DB), [&live[..], b"more"].concat()).unwrap();
    assert_eq!(codes(&f.kit.records()), ["W-WORK-COPY-KEPT"]);
}

/// A restore over a damaged store is refused, and the owner goes on to the rescue backup. That way opens no
/// Diagnostic log, so the boot log says why the restore did not go ahead. (Break: the reason is dropped.)
#[test]
fn a_refused_restore_before_a_rescue_leaves_one_line_in_the_boot_log() {
    let _serial = serial();
    let data_key: [u8; 32] = rand::random();
    let kit = Kit::with_data_key(data_key);
    let sound = kit.records();
    kit::seed(&sound, &kit.clock);
    let backup = kit::backup(&sound);
    drop(sound);
    damage_kit::break_history(&kit.dir, &data_key);
    let typed = ReplaceConfirmation::Typed(CANARY.to_string());
    let refusal = prepared_from(&kit, kit.records(), backup, typed).expect_err("refused");
    let code = refusal.reason.diagnostic_code();
    let Some(Ok(open)) = refusal.reopened else {
        panic!("not open again: {code}");
    };
    assert!(!kit.dir.join(BOOT_FILE).exists());
    let session = open
        .into_damaged_session(|_| Vec::new(), kit.clock.as_ref())
        .unwrap();
    session.expect("a damaged store").close().unwrap();
    let boot = std::fs::read_to_string(kit.dir.join(BOOT_FILE)).unwrap();
    assert_eq!(boot.lines().count(), 1, "{boot}");
    assert!(boot.trim_end().ends_with(code), "{boot}");
    assert!(!boot.contains(CANARY));
}

#[test]
fn a_restore_undone_at_its_commit_leaves_one_line() {
    let _serial = serial();
    let kit = Kit::new();
    let ready = prepared(&kit, kit::replace()).unwrap_or_else(|r| panic!("{:?}", r.reason));
    let refusal = {
        let _denied = armed(
            "restore.old.created",
            Action::Error(ErrorKind::PermissionDenied),
        );
        commit(ready).map(|_| "committed")
    }
    .expect_err("undone");
    let code = refusal.reason.diagnostic_code();
    assert_eq!(codes(&reopened(&kit, refusal)), [code]);
}

/// The new store opens for reading only: the cause, and what the last step met.
#[test]
fn a_restore_with_a_step_left_says_so_at_each_opening() {
    let _serial = serial();
    let kit = Kit::new();
    let ready = prepared(&kit, kit::replace()).unwrap_or_else(|r| panic!("{:?}", r.reason));
    let _denied = armed(
        "restore.safety.created",
        Action::Error(ErrorKind::PermissionDenied),
    );
    let restored = commit(ready).unwrap_or_else(|r| panic!("{:?}", r.reason));
    let open = restored
        .open
        .unwrap_or_else(|refusal| panic!("{refusal:?}"));
    let records = kit.records_of(open);
    let pending = "W-RESTORE-FINISH-PENDING";
    assert_eq!(codes(&records), [pending, "E-STORE-WRITE-FAILED"]);
    drop(records);
    let again = codes(&kit.records());
    assert_eq!(again.iter().filter(|c| **c == pending).count(), 2);
}

/// The view of a damaged store has no log of its own, so the boot log takes the line, and the next store that
/// opens here takes it over.
#[test]
fn a_failed_rescue_leaves_one_line_in_the_boot_log() {
    let _serial = serial();
    let f = Fixture::new(Case::History);
    let open = damaged::session(&f);
    let clock = f.kit.clock.as_ref();
    let (notes, tasks) = kit::fragments();
    let source = open.rescue_source(clock).unwrap();
    assert!(source.opened_read_only_for_damage());
    let target = f.kit.dir.join(CANARY);
    let error = write_rescue(&source, &[&notes, &tasks], clock, &target).unwrap_err();
    drop(source);
    open.close().unwrap();
    let boot = std::fs::read_to_string(f.kit.dir.join(BOOT_FILE)).unwrap();
    assert_eq!(boot.lines().count(), 1, "{boot}");
    assert!(boot.trim_end().ends_with(error.diagnostic_code()), "{boot}");
    assert!(!boot.contains(CANARY));
}
