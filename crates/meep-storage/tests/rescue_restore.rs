//! T101, T105: a rescue backup, and an owner backup with old history, restored through every step a program takes: the
//! preview, prepare, the new key typed back, commit (FR-017, FR-030, FR-031, FR-038, FR-053; FOUND-03). The old
//! history's own rules are in `old_log.rs`, the kill rows in `crash/restore.rs`. Synthetic values only.
//!
//! Every test takes one lock, so the failpoints a test arms are never hit by another.
#![cfg(feature = "failpoints")]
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

use damaged::{Case, Fixture, session};
use kit::{Kit, Plenty, Scripted};
use meep_backup::restore_check::{Checked, History, Preview};
use meep_backup::restore_import::StreamingImport;
use meep_backup::write_rescue;
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error};
use meep_core::failpoint::{Action, armed};
use meep_core::messages::MessageId;
use meep_core::ports::{BackupLedger, Provenance, Record, RecordStore};
use meep_core::restore::{PreviewPin, ReplaceConfirmation};
use meep_core::ui::tray::entries;
use meep_storage::records::Records;
use meep_storage::restore::space::{D168_MARGIN, FreeSpace};
use meep_storage::restore::{Prepared, RestoreRefusal, Restored, restore_commit, restore_prepare};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::{Mutex, MutexGuard, PoisonError};

fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The rescue backup of a store of three notes, damaged as `case` says, and the notes that read.
fn rescued(case: Case) -> (Vec<u8>, Vec<Record>) {
    rescue_of(&Fixture::new(case))
}

/// The rescue backup of the damaged store `f`, and the records that read.
fn rescue_of(f: &Fixture) -> (Vec<u8>, Vec<Record>) {
    let open = session(f);
    let clock = f.kit.clock.as_ref();
    let source = open.rescue_source(clock).unwrap();
    let out = tempfile::tempdir().unwrap();
    let (notes, tasks) = kit::fragments();
    let _ = write_rescue(&source, &[&notes, &tasks], clock, out.path()).unwrap();
    let listed = open.list(None).unwrap();
    let mut readable: Vec<Record> = listed.iter().map(|e| open.read(e.id).unwrap()).collect();
    readable.sort_by_key(|r| r.envelope.id);
    drop(source);
    open.close().unwrap();
    let file = std::fs::read_dir(out.path()).unwrap().next().unwrap();
    (std::fs::read(file.unwrap().path()).unwrap(), readable)
}

/// The old history in the backup `bytes`.
fn old_history(bytes: &[u8]) -> Value {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let file = zip.by_name("unverified-history/change-log.json").unwrap();
    serde_json::from_reader(file).unwrap()
}

fn prepare<'k>(
    kit: &'k Kit,
    records: Records,
    bytes: &[u8],
    pin: &PreviewPin,
    confirm: ReplaceConfirmation,
    space: &dyn FreeSpace,
) -> Result<Prepared<'k>, RestoreRefusal> {
    let (notes, tasks) = kit::fragments();
    let mut source = Cursor::new(bytes.to_vec());
    let fragments: [&dyn meep_core::fragment::BackupFragment; 2] = [&notes, &tasks];
    let mut import = StreamingImport::new(&mut source, &fragments);
    let clock = kit.clock.clone();
    restore_prepare(records, &kit.keys, &mut import, pin, confirm, clock, space)
}

/// Show the new key, type it back as shown (D165), and commit.
fn commit(prepared: Prepared<'_>) -> Restored {
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared.confirm_recovery_key(&shown).unwrap();
    restore_commit(prepared, confirmed).expect("committed")
}

/// Every step of a restore of `bytes` into `records`, confirmed as `confirm` says; the store it made.
fn restore(
    kit: &Kit,
    records: Records,
    bytes: &[u8],
    confirm: impl FnOnce(&PreviewPin) -> ReplaceConfirmation,
) -> Records {
    let pin = kit::pin(&records, bytes);
    let confirm = confirm(&pin);
    let prepared = prepare(kit, records, bytes, &pin, confirm, &Plenty).expect("prepared");
    kit.records_of(commit(prepared).open.expect("opened"))
}

/// A store with one note, and that note.
fn with_a_note() -> (Kit, Records, Vec<Record>) {
    let kit = Kit::new();
    let records = kit.records();
    kit::save(
        &records,
        kit::NOTES,
        "synthetic live note",
        Provenance::Entered,
    );
    drop(records);
    let records = kit.records();
    let live = kit::all(&records);
    (kit, records, live)
}

/// The refusal's reason, when the restore left everything as it was `before`, with `live` in the store.
fn refused(
    kit: &Kit,
    result: Result<Prepared<'_>, RestoreRefusal>,
    live: &[Record],
    before: &BTreeMap<String, [u8; 32]>,
) -> Error {
    let refusal = result.expect_err("refused");
    let records = kit.records_of(refusal.reopened.expect("undone").expect("opened again"));
    assert_eq!(kit::all(&records), live);
    drop(records);
    assert_eq!(&kit.listing_but_restored_keys(), before);
    assert!(kit.restore_names().is_empty());
    assert_eq!(kit.keys.store_ids(), vec![kit.store_id()]);
    refusal.reason
}

/// FR-030, FR-031, SC-010: the readable records come back as they were, the store verifies, its history starts new,
/// and the warning with the list of unread records is repeated in the preview, before the new key is typed back and
/// after the restore. A later owner backup of it restores the same way, and says nothing of a rescue. (Breaks: the
/// list dropped after the preview; the notice also for an owner backup; the old history lost on the way.)
#[test]
fn a_rescue_backup_restores_and_repeats_its_warning() {
    let _serial = serial();
    let (bytes, readable) = rescued(Case::Both);
    assert_eq!(readable.len(), 2);
    let kit = Kit::new();
    let records = kit.records();
    let preview = kit::preview(&records, &bytes);
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.history, Some(History::Empty));
    let report = preview.rescue.unwrap();
    assert_eq!(report.unread.len(), 1);
    let pin = preview.pin.unwrap();
    let confirm = ReplaceConfirmation::NotNeeded;
    let prepared = prepare(&kit, records, &bytes, &pin, confirm, &Plenty).unwrap();
    let notice = prepared.rescue().unwrap().clone();
    assert_eq!(notice.warning, report.message());
    assert_eq!(notice.warning.id, MessageId::RestoreRescueWarning);
    assert_eq!(notice.unread, report.unread);
    let restored = commit(prepared);
    assert_eq!(restored.rescue, Some(notice));
    let records = kit.records_of(restored.open.unwrap());
    assert_eq!(contents(&records), stripped(&readable));
    assert!(records.verify().is_ok());
    let log = records.read_log(0..2);
    let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["store_created", "restored_from_rescue_backup"]);

    let owner = kit::backup(&records);
    let (given, kept) = (old_history(&bytes), old_history(&owner));
    let entries = |history: &Value, list: &str| history[list].as_array().unwrap().len();
    assert!(entries(&given, "entries") > 0);
    assert_eq!(
        entries(&kept, "earlier_archive"),
        entries(&given, "entries")
    );
    assert_eq!(entries(&kept, "imports"), 1);
    let next = Kit::new();
    let live = next.records();
    let preview = kit::preview(&live, &owner);
    assert_eq!(preview.rescue, None);
    let pin = preview.pin.unwrap();
    let confirm = ReplaceConfirmation::NotNeeded;
    let prepared = prepare(&next, live, &owner, &pin, confirm, &Plenty).unwrap();
    assert!(prepared.rescue().is_none());
    let restored = commit(prepared);
    assert_eq!(restored.rescue, None);
    let records = next.records_of(restored.open.unwrap());
    assert_eq!(contents(&records), stripped(&readable));
    assert_eq!(old_history(&kit::backup(&records)), kept);
}

/// What a restore keeps of each record: all but the alias, which each store makes itself.
fn stripped(records: &[Record]) -> Vec<(String, Vec<u8>)> {
    let kept = |r: &Record| (format!("{:?}", r.envelope), r.content.clone());
    records.iter().map(kept).collect()
}

fn contents(records: &Records) -> Vec<(String, Vec<u8>)> {
    stripped(&kit::all(records))
}

/// Spec 010 FR-013, FR-016: the tray is empty after a restore, and the first backup after it is listed. First from a
/// rescue backup, then from an owner backup of a store whose tray held one. (Breaks: the old History read as the
/// store's own; the detail `notice` not written in a restored store.)
#[test]
fn the_tray_starts_empty_after_a_restore_and_lists_the_first_event() {
    let _serial = serial();
    let mut bytes = rescued(Case::Both).0;
    for _ in 0..2 {
        let kit = Kit::new();
        let records = kit.records();
        let records = restore(&kit, records, &bytes, |_| ReplaceConfirmation::NotNeeded);
        assert!(entries(&records).unwrap().is_empty());
        let first = records.record_backup(kit.clock.now(), 2).unwrap();
        let listed: Vec<u64> = entries(&records).unwrap().iter().map(|e| e.seq).collect();
        assert_eq!(listed, [first]);
        bytes = kit::backup(&records);
    }
}

/// FR-030, FR-053: a record that only breaks a rule its feature checks now is rescued with a warning and restored to
/// the byte. It stays so through a later start, an owner backup and a second restore from that. (Breaks: every warning a
/// problem, so that one such record refuses the whole restore; the record refused, left out or corrected by any of the
/// later steps.)
#[test]
fn a_record_that_breaks_a_current_rule_is_restored_as_it_was() {
    let _serial = serial();
    let f = Fixture::new(Case::Warning);
    damage_kit::break_history(&f.kit.dir, &f.data_key);
    let (bytes, readable) = rescue_of(&f);
    let as_it_was = |records: &Records| {
        let warned = records.read(f.ids[1]).unwrap();
        assert!(warned.content == b"synthetic\0middle");
        assert_eq!(contents(records), stripped(&readable));
    };
    let kit = Kit::new();
    let records = kit.records();
    let report = kit::preview(&records, &bytes).rescue.unwrap();
    assert_eq!(report.record_warnings, 1);
    let records = restore(&kit, records, &bytes, |_| ReplaceConfirmation::NotNeeded);
    as_it_was(&records);
    drop(records);

    let records = kit.records();
    as_it_was(&records);
    let owner = kit::backup(&records);
    drop(records);
    let next = Kit::new();
    let again = restore(&next, next.records(), &owner, |_| {
        ReplaceConfirmation::NotNeeded
    });
    as_it_was(&again);
}

/// FR-017, FOUND-10, D167 C1 b: a store with data is replaced by a rescue backup as by any other. Another account is
/// named first and asks twice; the same one cannot be compared, because a rescue backup names no head, and asks once.
/// (Breaks: the words not asked for; the missing head told before the other account.)
#[test]
fn a_rescue_backup_replaces_data_only_when_confirmed() {
    let _serial = serial();
    let (bytes, readable) = rescued(Case::History);
    let (kit, records, live) = with_a_note();
    let before = kit.listing();
    let asked = |preview: &Preview, history: History| {
        assert!(preview.needs_replace_everything);
        assert_eq!(preview.history, Some(history));
    };
    asked(&kit::preview(&records, &bytes), History::OtherAccount);
    let pin = kit::pin(&records, &bytes);
    let once = prepare(&kit, records, &bytes, &pin, kit::replace(), &Plenty);
    assert_eq!(
        refused(&kit, once, &live, &before),
        Error::RestoreOtherAccount
    );
    let records = restore(&kit, kit.records(), &bytes, kit::replace_twice);
    assert_eq!(contents(&records), stripped(&readable));
    drop(records);

    // The store that is replaced now keeps old history itself. A safety copy is named for its second.
    kit.clock.set(kit.clock.now() + time::Duration::minutes(1));
    let records = kit.records();
    let live = kit::all(&records);
    let before = kit.listing();
    let keys = kit.keys.store_ids();
    asked(&kit::preview(&records, &bytes), History::CannotCompare);
    let pin = kit::pin(&records, &bytes);
    let none = ReplaceConfirmation::NotNeeded;
    let refusal = prepare(&kit, records, &bytes, &pin, none, &Plenty).expect_err("refused");
    assert_eq!(refusal.reason, Error::RestoreNeedsReplaceEverything);
    let records = kit.records_of(refusal.reopened.unwrap().unwrap());
    assert_eq!(kit::all(&records), live);
    drop(records);
    assert_eq!(kit.listing(), before);
    assert_eq!(kit.keys.store_ids(), keys);
    let records = restore(&kit, kit.records(), &bytes, |_| kit::replace());
    assert_eq!(contents(&records), stripped(&readable));
}

/// FR-029, FR-030, D197: what a rescue is for. The damaged store itself is replaced by its own rescue backup, and the
/// new one has every record that still read and verifies. (Break: a live store that does not verify refused.)
#[test]
fn a_damaged_store_is_replaced_by_its_own_rescue_backup() {
    let _serial = serial();
    let f = Fixture::new(Case::Both);
    let (bytes, readable) = rescue_of(&f);
    let records = restore(&f.kit, f.kit.records(), &bytes, |_| kit::replace());
    assert_eq!(contents(&records), stripped(&readable));
    assert!(records.verify().is_ok());
}

/// FR-018, FR-031: old history that is stored other than the backup gave it refuses the restore, and a failure at any
/// point of its import keeps nothing. (Breaks: the old history not compared; kept by a transaction of its own.)
#[test]
fn an_old_history_that_goes_wrong_refuses_the_restore() {
    let _serial = serial();
    let (bytes, _) = rescued(Case::History);
    for (point, expected) in [
        (
            "restore.old_history.tamper",
            Error::RestoreMismatch { count: 1 },
        ),
        ("restore.staged.records_filled", failed()),
        ("restore.staged.history_filled", failed()),
        ("restore.staged.filled", failed()),
    ] {
        let (kit, records, live) = with_a_note();
        let before = kit.listing();
        let pin = kit::pin(&records, &bytes);
        let confirm = kit::replace_twice(&pin);
        let armed = armed(point, Action::Error(std::io::ErrorKind::StorageFull));
        let result = prepare(&kit, records, &bytes, &pin, confirm, &Plenty);
        drop(armed);
        assert_eq!(refused(&kit, result, &live, &before), expected, "{point}");
        // Nothing left over stands in the way.
        let _ = restore(&kit, kit.records(), &bytes, kit::replace_twice);
    }
}

fn failed() -> Error {
    Error::StoreFailed {
        cause: Cause::Io(std::io::ErrorKind::StorageFull),
    }
}

/// N11: another file under the same name after the preview is refused, whether the one or the other brings old
/// history. (Break: the version of the staged store decided by the file, not by the preview.)
#[test]
fn another_file_after_the_preview_is_refused() {
    let _serial = serial();
    let (rescue, _) = rescued(Case::History);
    let (other_rescue, _) = rescued(Case::History);
    // Two rescue backups of one store: the account is the same, so only the file's own hash tells them apart.
    let store = Fixture::new(Case::History);
    let (first, _) = rescue_of(&store);
    let clock = &store.kit.clock;
    clock.set(clock.now() + time::Duration::seconds(1));
    let (second, _) = rescue_of(&store);
    assert_ne!(first, second);
    let plain = kit::backup(&Fixture::new(Case::Healthy).kit.records());
    for (previewed, found) in [
        (&rescue, &plain),
        (&plain, &rescue),
        (&rescue, &other_rescue),
        (&first, &second),
    ] {
        let (kit, records, live) = with_a_note();
        let before = kit.listing();
        let pin = kit::pin(&records, previewed);
        let confirm = kit::replace_twice(&pin);
        let result = prepare(&kit, records, found, &pin, confirm, &Plenty);
        let reason = refused(&kit, result, &live, &before);
        assert_eq!(reason, Error::RestoreBackupChanged);
    }
}

/// D168: the old history takes room in the new store too, so the check before the restore counts it. (Break: only the
/// features' data counted.)
#[test]
fn the_space_for_the_old_history_is_counted() {
    let _serial = serial();
    let (bytes, _) = rescued(Case::History);
    let (kit, records, live) = with_a_note();
    let before = kit.listing();
    let pin = kit::pin(&records, &bytes);
    let manifest = meep_backup::read_archive_manifest(&bytes).unwrap();
    let size = |path: &str| manifest.files.iter().find(|f| f.path == path).unwrap().size;
    let history = size("unverified-history/change-log.json");
    let data = size("data/sample-notes.json") + size("data/sample-tasks.json");
    let space = Scripted::new(&[data + D168_MARGIN.floor_bytes]);
    let confirm = kit::replace_twice(&pin);
    let result = prepare(&kit, records, &bytes, &pin, confirm, &space);
    let reason = refused(&kit, result, &live, &before);
    assert_eq!(reason, Error::RestoreNoSpace { needed: history });
}
