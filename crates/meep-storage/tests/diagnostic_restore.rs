//! What becomes of a Diagnostic log that has entries when its store is restored (spec 002 T133,
//! contracts/logging.md "As built"; the owner, 2026-12-30: it is kept in the safety copy), on the product's
//! own stack. A log that cannot come along never holds the restore up, and the new log says the gap.
//!
//! Needs the test-only `failpoints` feature. Every test takes one lock, so the failpoints a test arms
//! are never hit by another. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A refusal hands back the opened store (W4), so its `Err` is large by design.
#![allow(clippy::result_large_err)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/faulty_fs.rs"]
mod faulty_fs;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use faulty_fs::{Fault, FaultyFs};
use kit::{Kit, Plenty};
use meep_backup::restore_import::StreamingImport;
use meep_core::errors::Error;
use meep_core::failpoint::{Action, armed};
use meep_core::fragment::BackupFragment;
use meep_core::log::{self, DiagnosticCode};
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, SizeCap};
use meep_storage::records::Records;
use meep_storage::restore::commit::CleanupStep;
use meep_storage::restore::fs::{RestoreFs, StdFs};
use meep_storage::restore::prepare::restore_prepare_with;
use meep_storage::restore::{Prepared, RestoreRefusal, Restored, restore_commit};
use meep_storage::slots;
use std::io::{Cursor, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The code of issue #176.
const FLUSH: &str = "W-BACKUP-FLUSH-UNCONFIRMED";
const LOST: &str = "E-LOG-ENTRIES-LOST";
/// The line of a step that an armed failpoint stopped, and of a store whose restore has a step left.
const FULL: &str = "E-STORE-WRITE-FAILED";
const PENDING: &str = "W-RESTORE-FINISH-PENDING";

/// One test at a time in this binary, so an armed failpoint is never hit by another test.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn log_flush(records: &Records) {
    let code = DiagnosticCode::find(FLUSH).unwrap();
    log::write_code(|entry| records.diagnostics().append(entry), code);
}

fn codes(log: &DiagnosticLog) -> Vec<&'static str> {
    let reading = log.read().expect("the log reads");
    let codes = reading.entries.iter().map(|l| l.entry.event().code());
    codes.collect()
}

fn logged(records: &Records) -> Vec<&'static str> {
    codes(records.diagnostics())
}

/// A store with records and, when `with_log`, one log entry, with a restore of its own backup prepared
/// over the file-system port `fs`.
fn prepared_over<'k>(kit: &'k Kit, fs: &'k dyn RestoreFs, with_log: bool) -> Prepared<'k> {
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let bytes = kit::backup(&records);
    if with_log {
        log_flush(&records);
    }
    let pin = kit::pin(&records, &bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    restore_prepare_with(
        fs,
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

fn prepared(kit: &Kit) -> Prepared<'_> {
    prepared_over(kit, &StdFs, true)
}

fn commit(prepared: Prepared<'_>) -> Result<Restored, RestoreRefusal> {
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared.confirm_recovery_key(&shown).unwrap();
    restore_commit(prepared, confirmed)
}

/// Commit, which must finish with nothing left to do, whatever becomes of the log.
fn finished(prepared: Prepared<'_>) -> Restored {
    let restored = commit(prepared).unwrap_or_else(|refusal| panic!("{:?}", refusal.reason));
    assert_eq!(restored.cleanup_pending, None);
    assert!(restored.verified, "the log is no part of the data's checks");
    restored
}

/// The names in the safety copy's folder.
fn names_in_copy(kit: &Kit, folder: &str) -> Vec<String> {
    StdFs.list(&kit.dir.join(folder)).unwrap()
}

/// The codes in the safety copy's log, read with the earlier store's own key from the one file, so that
/// nothing is made in the copy.
fn logged_in_copy(kit: &Kit, folder: &str) -> Vec<&'static str> {
    let copy = kit.dir.join(folder);
    let key = slots::unwrap_with_keychain(&copy, &kit.keys)
        .unwrap()
        .expect("the earlier store's entry")
        .diagnostic_key()
        .unwrap();
    let apart = tempfile::tempdir().unwrap();
    std::fs::copy(
        copy.join(DIAGNOSTIC_FILE),
        apart.path().join(DIAGNOSTIC_FILE),
    )
    .unwrap();
    let log = DiagnosticLog::open(apart.path(), key, SizeCap::default(), kit.clock.clone());
    codes(&log)
}

const STORE_ONLY: [&str; 2] = ["store.db", "store.keys"];
const STORE_AND_LOG: [&str; 3] = [DIAGNOSTIC_FILE, "store.db", "store.keys"];

/// The earlier log is in the safety copy, whole and in one file, and the earlier store's key opens it.
/// Nothing is missing, so the restored store's new log claims no gap.
#[test]
fn a_restore_keeps_the_earlier_log_in_the_safety_copy() {
    let _serial = serial();
    let kit = Kit::new();
    let restored = finished(prepared(&kit));
    let folder = restored.safety_folder.clone();
    assert_eq!(names_in_copy(&kit, &folder), STORE_AND_LOG);
    assert_eq!(logged_in_copy(&kit, &folder), [FLUSH]);
    let records = kit.records_of(restored.open.unwrap());
    assert!(logged(&records).is_empty());
    log_flush(&records);
    drop(records);
    assert_eq!(logged(&kit.records()), [FLUSH]);
    assert_eq!(logged_in_copy(&kit, &folder), [FLUSH], "one entry, not two");
}

/// FR-003: the log is as private in the copy as it was beside the store.
#[cfg(unix)]
#[test]
fn the_log_in_the_copy_is_owner_only_on_unix() {
    use std::os::unix::fs::PermissionsExt;
    let _serial = serial();
    let kit = Kit::new();
    let folder = finished(prepared(&kit)).safety_folder;
    let log = kit.dir.join(folder).join(DIAGNOSTIC_FILE);
    let mode = std::fs::metadata(log).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// A store that logged nothing has no log, and neither has its safety copy, as every copy made before
/// logs were kept: that is no error, and a later restore leaves such a copy as it is.
#[test]
fn a_copy_without_a_log_is_no_error() {
    let _serial = serial();
    let kit = Kit::new();
    let restored = finished(prepared_over(&kit, &StdFs, false));
    let first = restored.safety_folder.clone();
    drop(restored);
    assert_eq!(names_in_copy(&kit, &first), STORE_ONLY);
    let later = meep_core::clock::Clock::now(kit.clock.as_ref()) + time::Duration::seconds(2);
    kit.clock.set(later);
    let second = finished(prepared(&kit)).safety_folder;
    assert_eq!(names_in_copy(&kit, &first), STORE_ONLY);
    assert_eq!(names_in_copy(&kit, &second), STORE_AND_LOG);
    assert!(logged(&kit.records()).is_empty());
}

#[test]
fn a_cancelled_restore_leaves_the_log_with_its_entries() {
    let _serial = serial();
    let kit = Kit::new();
    let cancelled = prepared(&kit).cancel();
    let records = kit.records_of(cancelled.reopened.unwrap().unwrap());
    assert_eq!(logged(&records), [FLUSH]);
}

/// A restore undone at any step of the swap: the earlier store has its log, which never moved, and the line of
/// the restore that failed.
#[test]
fn an_undone_restore_leaves_the_log_with_its_entries() {
    let _serial = serial();
    for step in [
        "restore.old.moved",
        "restore.new.moved",
        "restore.safety.verified",
    ] {
        let kit = Kit::new();
        let prepared = prepared(&kit);
        let refusal = {
            let _full = armed(step, Action::Error(ErrorKind::StorageFull));
            commit(prepared).err().expect(step)
        };
        let records = kit.records_of(refusal.reopened.expect(step).expect(step));
        assert_eq!(logged(&records), [FLUSH, FULL], "{step}");
        assert!(!kit.dir.join("safety").exists(), "{step}");
    }
}

/// The restore of `prepared` is finished although its log cannot come along: the copy holds the store
/// only, and the new log says the gap, once.
fn left_out(kit: &Kit, restored: Restored, case: &str) {
    assert_eq!(
        names_in_copy(kit, &restored.safety_folder),
        STORE_ONLY,
        "{case}"
    );
    drop(kit.records_of(restored.open.expect(case)));
    assert_eq!(logged(&kit.records()), [LOST], "{case}");
}

/// A log damaged since the store was opened is not kept as if it were whole.
#[test]
fn a_damaged_log_is_left_out_and_the_gap_is_said() {
    let _serial = serial();
    let kit = Kit::new();
    let prepared = prepared(&kit);
    damage_kit::flip_byte(&kit.dir.join(DIAGNOSTIC_FILE));
    let restored = finished(prepared);
    left_out(&kit, restored, "damaged");
}

/// Another program's connection to the log of the store under `data_key`, holding its lock.
fn held(dir: &Path, data_key: &[u8; 32]) -> rusqlite::Connection {
    let mut key: [u8; 32] = rand::random();
    hkdf::Hkdf::<sha2::Sha256>::new(None, data_key)
        .expand(meep_storage::keys::DIAGNOSTIC_LOG_LABEL, &mut key)
        .unwrap();
    let conn = rusqlite::Connection::open(dir.join(DIAGNOSTIC_FILE)).unwrap();
    let hex = data_encoding::HEXLOWER.encode(&key);
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{hex}'\"; PRAGMA cipher_compatibility = 4;
         PRAGMA locking_mode = EXCLUSIVE; CREATE TABLE held (x);"
    ))
    .unwrap();
    conn
}

/// Another program has the log open, with entries that are not in the one file yet.
#[test]
fn a_log_held_by_another_program_is_left_out_and_the_gap_is_said() {
    let _serial = serial();
    let data_key: [u8; 32] = rand::random();
    let kit = Kit::with_data_key(data_key);
    let prepared = prepared(&kit);
    let other = held(&kit.dir, &data_key);
    let restored = finished(prepared);
    assert_eq!(names_in_copy(&kit, &restored.safety_folder), STORE_ONLY);
    drop(kit.records_of(restored.open.unwrap()));
    drop(other);
    assert_eq!(logged(&kit.records()), [LOST]);
}

/// The drive does not read the log, or does not move it, however often it is asked.
#[test]
fn a_log_that_cannot_be_moved_is_left_out_and_the_gap_is_said() {
    let _serial = serial();
    for fault in [
        Fault::HashFails,
        Fault::MoveFails(ErrorKind::PermissionDenied),
        Fault::MoveNotDurable,
    ] {
        let kit = Kit::new();
        let fs = FaultyFs::waiting("store/diagnostic.db", fault);
        fs.begin();
        let restored = finished(prepared_over(&kit, &fs, true));
        assert!(fs.fired(), "{fault:?}");
        left_out(&kit, restored, &format!("{fault:?}"));
    }
}

/// A move that a power loss may undo is not taken for a move: it is finished at once, so the log is in the
/// copy only and no gap is claimed.
#[test]
fn a_move_that_did_not_last_is_finished() {
    let _serial = serial();
    for fault in [Fault::MoveNotDurable, Fault::MoveNotFlushed] {
        let kit = Kit::new();
        let fs = FaultyFs::new("store/diagnostic.db", fault);
        let restored = finished(prepared_over(&kit, &fs, true));
        assert!(fs.fired(), "{fault:?}");
        assert!(!kit.dir.join(DIAGNOSTIC_FILE).exists(), "{fault:?}");
        assert_eq!(logged_in_copy(&kit, &restored.safety_folder), [FLUSH]);
        let records = kit.records_of(restored.open.unwrap());
        assert!(logged(&records).is_empty(), "{fault:?}");
    }
}

/// The copy's folder never flushes, so the copy's name of the log may not last: the old name is not removed on
/// the strength of it. The restored store's start replaces the log under that name and says the gap.
#[test]
fn a_log_whose_new_name_may_not_last_keeps_its_old_one() {
    let _serial = serial();
    let kit = Kit::new();
    let fs = FaultyFs::waiting("store/diagnostic.db", Fault::MoveNotFlushed);
    fs.begin();
    let restored = finished(prepared_over(&kit, &fs, true));
    assert!(fs.fired());
    assert!(kit.dir.join(DIAGNOSTIC_FILE).exists(), "the old name stays");
    assert_eq!(logged_in_copy(&kit, &restored.safety_folder), [FLUSH]);
    drop(kit.records_of(restored.open.unwrap()));
    assert_eq!(logged(&kit.records()), [LOST]);
}

/// Put a relative link to `target` at `link`; `false` where this Windows account may not make one.
#[cfg(any(unix, windows))]
fn linked(target: &str, link: &Path) -> bool {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    if let Err(e) = std::os::windows::fs::symlink_file(target, link) {
        assert_eq!(e.raw_os_error(), Some(1314), "{e}");
        eprintln!("File symlinks unavailable on this host. Unix runs this case.");
        return false;
    }
    true
}

/// A link is not the log, though it leads to one that is whole: moved, a relative link would lead nowhere. What
/// it leads to stays as it is.
#[cfg(any(unix, windows))]
#[test]
fn a_link_to_a_log_is_left_out_and_the_gap_is_said() {
    let _serial = serial();
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let (log, real) = (kit.dir.join(DIAGNOSTIC_FILE), kit.dir.join("elsewhere.db"));
    std::fs::rename(&log, &real).unwrap();
    let before = std::fs::read(&real).unwrap();
    if !linked("elsewhere.db", &log) {
        return;
    }
    let restored = finished(prepared);
    left_out(&kit, restored, "a link");
    assert!(std::fs::read(&real).unwrap() == before);
}

/// Opening a named pipe to read it blocks for ever. Neither the commit nor a start that finishes the restore
/// opens one, in the log's place or in the copy's.
#[cfg(unix)]
#[test]
fn a_pipe_in_the_logs_place_never_blocks_the_restore() {
    // Until the child has ended: while it starts it can hold a copy of another test's store lock (#223).
    let _serial = serial();
    if !support::in_own_process("a_pipe_in_the_logs_place_never_blocks_the_restore") {
        return;
    }
    let kit = Kit::new();
    let prepared = prepared_over(&kit, &StdFs, false);
    support::make_pipe(&kit.dir.join(DIAGNOSTIC_FILE), "400");
    let folder = finished(prepared).safety_folder;
    assert_eq!(names_in_copy(&kit, &folder), STORE_ONLY);

    let kit = Kit::new();
    let copy = stuck_at(&kit, "restore.safety.created", CleanupStep::SafetyFolder);
    support::make_pipe(&copy.join(DIAGNOSTIC_FILE), "400");
    assert_eq!(logged(&kit.records()), [LOST]);
    assert!(kit.restore_names().is_empty(), "finished");
}

/// An ordinary start with a pipe in the log's place goes on, with a new log that says the gap.
#[cfg(unix)]
#[test]
fn a_pipe_in_the_logs_place_never_blocks_a_start() {
    // Until the child has ended: while it starts it can hold a copy of another test's store lock (#223).
    let _serial = serial();
    if !support::in_own_process("a_pipe_in_the_logs_place_never_blocks_a_start") {
        return;
    }
    for mode in ["600", "400"] {
        let kit = Kit::new();
        support::make_pipe(&kit.dir.join(DIAGNOSTIC_FILE), mode);
        let records = kit.records();
        log_flush(&records);
        assert_eq!(records.diagnostics().lost(), 0, "{mode}");
        drop(records);
        assert_eq!(logged(&kit.records()), [LOST, FLUSH], "{mode}");
    }
}

/// Something else has the log's name in the copy already: a file that is no log, or an earlier state of the same
/// log. It is kept, and the log stays where it is.
#[test]
fn another_log_in_the_copy_is_never_replaced() {
    let _serial = serial();
    for earlier_state in [false, true] {
        let kit = Kit::new();
        let records = kit.records();
        log_flush(&records);
        drop(records);
        let there = match earlier_state {
            true => std::fs::read(kit.dir.join(DIAGNOSTIC_FILE)).unwrap(),
            false => b"synthetic, no log".to_vec(),
        };
        // `prepared` logs one entry more.
        let copy = stuck_at(&kit, "restore.safety.created", CleanupStep::SafetyFolder);
        std::fs::write(copy.join(DIAGNOSTIC_FILE), &there).unwrap();
        assert_eq!(logged(&kit.records()), [LOST], "{earlier_state}");
        let kept = std::fs::read(copy.join(DIAGNOSTIC_FILE)).unwrap();
        assert!(kept == there, "{earlier_state}");
        assert!(copy.join("store.db").exists(), "finished");
    }
}

/// An error right after the move costs the restore nothing.
#[test]
fn a_failure_after_the_logs_move_does_not_reach_the_restore() {
    let _serial = serial();
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let restored = {
        let _full = armed("restore.log.moved", Action::Error(ErrorKind::StorageFull));
        finished(prepared)
    };
    assert_eq!(logged_in_copy(&kit, &restored.safety_folder), [FLUSH]);
}

/// A restore of `kit`'s store that committed and could not finish at `step`: its safety copy's folder. The
/// new store was opened, and closed before it logged.
fn stuck_at(kit: &Kit, step: &str, pending: CleanupStep) -> PathBuf {
    let prepared = prepared(kit);
    let _full = armed(step, Action::Error(ErrorKind::StorageFull));
    let restored = commit(prepared).unwrap_or_else(|refusal| panic!("{:?}", refusal.reason));
    assert_eq!(restored.cleanup_pending, Some(pending));
    kit.dir.join(restored.safety_folder)
}

/// A stop in the middle of the move leaves the log under both names (one file). The next start finishes it:
/// one log, in the copy, and no gap claimed.
#[test]
fn a_log_under_both_names_ends_in_the_copy_only() {
    let _serial = serial();
    let kit = Kit::new();
    let copy = stuck_at(&kit, "restore.safety.created", CleanupStep::SafetyFolder);
    std::fs::hard_link(kit.dir.join(DIAGNOSTIC_FILE), copy.join(DIAGNOSTIC_FILE)).unwrap();
    let records = kit.records();
    assert!(logged(&records).is_empty());
    let folder = copy.strip_prefix(&kit.dir).unwrap().to_string_lossy();
    assert_eq!(names_in_copy(&kit, &folder), STORE_AND_LOG);
    assert_eq!(logged_in_copy(&kit, &folder), [FLUSH]);
}

/// The log goes first, so it is safe in the copy when the data's own move has to wait for the next start and
/// the new store, open meanwhile, starts a log of its own.
#[test]
fn a_log_is_kept_when_the_datas_move_has_to_wait() {
    let _serial = serial();
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let folder = prepared.safety_folder();
    {
        let _full = armed(
            "restore.safety.moved",
            Action::Error(ErrorKind::StorageFull),
        );
        let restored = commit(prepared).expect("committed");
        assert_eq!(restored.cleanup_pending, Some(CleanupStep::SafetyMove));
        let records = kit.records_of(restored.open.unwrap());
        assert_eq!(logged(&records), [PENDING, FULL]);
        log_flush(&records);
    }
    assert_eq!(
        logged(&kit.records()),
        [PENDING, FULL, FLUSH],
        "its own log stays"
    );
    assert_eq!(logged_in_copy(&kit, &folder), [FLUSH]);
}

/// The log could not be moved, both store files then were, and a failure stopped the steps there. The start
/// that opens the store at the end of the call goes on with them. It finds the earlier store's `store.keys` in
/// the copy, so it can still tell whose log it is and take it along.
#[test]
fn a_log_left_behind_is_taken_along_after_the_store_files() {
    let _serial = serial();
    let kit = Kit::new();
    let denied = Fault::MoveFails(ErrorKind::PermissionDenied);
    let fs = FaultyFs::waiting("store/diagnostic.db", denied);
    fs.begin();
    let prepared = prepared_over(&kit, &fs, true);
    let restored = {
        let second = Action::ErrorAt(ErrorKind::StorageFull, 2);
        let _full = armed("restore.safety.moved", second);
        finished(prepared)
    };
    assert!(fs.fired());
    assert_eq!(names_in_copy(&kit, &restored.safety_folder), STORE_AND_LOG);
    assert_eq!(logged_in_copy(&kit, &restored.safety_folder), [FLUSH]);
    let records = kit.records_of(restored.open.unwrap());
    assert!(
        logged(&records).is_empty(),
        "no gap claimed, and no failure: the step that failed was done at once"
    );
}

/// The new store opened before the restore could be finished, and has a log of its own by then. The start
/// that finishes the restore never puts that one into the safety copy.
#[test]
fn the_new_stores_log_is_never_taken_for_the_earlier_one() {
    let _serial = serial();
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let folder = prepared.safety_folder();
    {
        let _full = armed(
            "restore.safety.created",
            Action::Error(ErrorKind::StorageFull),
        );
        let restored = commit(prepared).expect("committed");
        assert_eq!(restored.cleanup_pending, Some(CleanupStep::SafetyFolder));
        let records = kit.records_of(restored.open.unwrap());
        log_flush(&records);
    }
    let records = kit.records();
    assert_eq!(logged(&records), [LOST, PENDING, FULL, FLUSH]);
    assert_eq!(names_in_copy(&kit, &folder), STORE_ONLY);
    let saved = meep_core::ports::RecordStore::save(
        &records,
        kit::NOTES,
        b"synthetic note after".to_vec(),
        meep_core::ports::Provenance::Entered,
        Vec::new(),
    );
    assert_ne!(saved.err(), Some(Error::StoreReadOnly), "finished");
}
