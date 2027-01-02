//! A restore's commit, the safety copy and Done, on the product's own stack (spec 002 T093, T095, T097;
//! directive 7c2b section 4 and the 7c2b3 rows of sections 5 and 10; owner decisions D156 a, D160,
//! D161 S2, D165; DL31, DL34 (ii)). Each store is made by using the product
//! (`support::prepare_kit`); each backup by the product's builder, previewed by the product's preview and
//! read by meep-backup's streaming import; the new key is typed back as the owner types it (D165).
//!
//! Needs the test-only `failpoints` feature. Every test takes one lock, so the failpoints a test arms
//! are never hit by another. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A refusal hands back the opened store (W4), so its `Err` is large by design.
#![allow(clippy::result_large_err)]

#[path = "support/prepare_kit.rs"]
mod kit;

use kit::{Kit, Plenty};
use meep_backup::restore_import::StreamingImport;
use meep_core::clock::Clock;
use meep_core::errors::Error;
use meep_core::failpoint::{Action, armed};
use meep_core::fragment::BackupFragment;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Provenance, Record, RecordStore};
use meep_storage::keychain::KeyStore;
use meep_storage::records::Records;
use meep_storage::restore::commit::CleanupStep;
use meep_storage::restore::{Prepared, RestoreRefusal, Restored, restore_commit, restore_prepare};
use meep_storage::slots;
use meep_storage::startup::{self, Offered, Recovery, Started};
use sha2::{Digest, Sha256};
use std::io::{self, Cursor};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// One test at a time in this binary, so an armed failpoint is never hit by another test.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A store made by using the product, holding the seeded records; a backup of it; then one more note
/// saved after the backup. The store is opened again, so its files stay as they are while nothing
/// writes. Returns the kit, the record store, the backup's bytes, and the records the backup holds.
fn kit_with_backup() -> (Kit, Records, Vec<u8>, Vec<Record>) {
    let kit = Kit::new();
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let in_backup = kit::all(&records);
    let bytes = kit::backup(&records);
    kit::save(
        &records,
        kit::NOTES,
        "synthetic later note",
        Provenance::Entered,
    );
    drop(records);
    let records = kit.records();
    (kit, records, bytes, in_backup)
}

/// Prepare restoring `bytes` into `records`, with "Replace everything" typed.
fn prepare<'k>(
    kit: &'k Kit,
    records: Records,
    bytes: &[u8],
) -> Result<Prepared<'k>, RestoreRefusal> {
    let pin = kit::pin(&records, bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes.to_vec());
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
}

/// Show the new key, type it back as shown (D165), and commit.
fn commit(prepared: Prepared<'_>) -> Result<Restored, RestoreRefusal> {
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared
        .confirm_recovery_key(&shown)
        .expect("the key as shown");
    restore_commit(prepared, confirmed)
}

/// The SHA-256 of `folder`'s two store files.
fn store_files(folder: &Path) -> (String, String) {
    let hash = |name: &str| {
        let bytes = std::fs::read(folder.join(name)).expect("store file");
        data_encoding::HEXLOWER.encode(&Sha256::digest(&bytes))
    };
    (hash("store.db"), hash("store.keys"))
}

/// The records of the store in `folder`, opened read-only with the key its keychain entry holds.
fn records_in(kit: &Kit, folder: &Path) -> Vec<Record> {
    let data_key = slots::unwrap_with_keychain(folder, &kit.keys)
        .expect("slots")
        .expect("the store's keychain entry");
    let store =
        meep_storage::store::Store::open_read_only(folder, &data_key.db_key().expect("db key"))
            .expect("the store opens with its own keys");
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().expect("subkey"),
        kit.clock.clone(),
        meep_storage::records::Access::ReadOnly,
    )
    .expect("record store");
    kit::all(&records)
}

/// T093, D161 S2, A1 (break CM2: a copy that verified told as one that did not): a confirmed restore
/// replaces the store with the backup's records, keeps the earlier store as a safety copy named for the
/// second (Q7), leaves nothing else of the restore but the list of ids (D198), keeps both stores' keychain
/// entries (D161), and says so with `restore-replaced`, naming the copy.
#[test]
fn a_confirmed_restore_replaces_the_store_and_keeps_a_safety_copy() {
    let _serial = serial();
    let (kit, records, bytes, in_backup) = kit_with_backup();
    let old = kit.store_id();
    let old_files = store_files(&kit.dir);
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let folder = prepared.safety_folder();
    assert!(folder.starts_with("safety/20261209T1011"), "{folder}");
    assert_eq!(folder.len(), "safety/YYYYMMDDTHHMMSSZ".len());
    let restored = commit(prepared).expect("restored");
    assert_eq!(restored.cleanup_pending, None);
    assert_eq!(restored.safety_folder, folder);
    assert!(restored.verified, "a sound store's copy verifies");
    let copy = kit.listing().into_keys().filter(|n| n.starts_with(&folder));
    assert_eq!(copy.count(), 3, "its folder and its two files, and no mark");
    let message = restored.message();
    assert_eq!(message.id, MessageId::RestoreReplaced);
    assert_eq!(message.args, vec![("folder", folder.clone())]);
    let open = restored.open.expect("the new store opens");
    assert!(open.warnings().is_empty(), "{:?}", open.warnings());
    let records = kit.records_of(open);
    assert_eq!(
        kit::all(&records),
        in_backup,
        "the backup's records, kept exactly"
    );
    let new = kit.store_id();
    assert_ne!(new, old);
    drop(records);
    assert_eq!(store_files(&kit.dir.join(&folder)), old_files);
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
    let mut ids = kit.keys.store_ids();
    ids.sort();
    let mut both = vec![old, new];
    both.sort();
    assert_eq!(ids, both, "the live store's entry and the safety copy's");
    // The next start opens the new store with nothing left to do.
    match startup::start(&kit.dir, &kit.keys, Recovery::NotGiven, kit.clock.as_ref()) {
        Ok(Started::Opened(open)) => assert!(open.warnings().is_empty()),
        Ok(_) => panic!("opened with the keychain"),
        Err(refusal) => panic!("{refusal:?}"),
    }
}

/// A whole restore (prepare, key typed back, commit) on a thread with a stack of 1 MB, which is what
/// Windows gives the main thread of the real program: the large `Err` of a refusal and the prepared
/// restore must not need more (T108: the acceptance program overflowed that stack, cause not measured,
/// and runs on a larger one, so this keeps the product honest about it).
#[test]
fn a_whole_restore_fits_the_stack_of_a_main_thread_on_windows() {
    let _serial = serial();
    let ran = std::thread::Builder::new()
        .name("one-megabyte".to_string())
        .stack_size(1024 * 1024)
        .spawn(|| {
            let (kit, records, bytes, in_backup) = kit_with_backup();
            let prepared = prepare(&kit, records, &bytes).expect("prepared");
            let restored = commit(prepared).expect("restored");
            let records = kit.records_of(restored.open.expect("the new store opens"));
            assert_eq!(kit::all(&records), in_backup);
        })
        .expect("the thread")
        .join();
    assert!(ran.is_ok(), "the restore overflowed or failed on 1 MB");
}

/// DL31, M13 (break SC2: only one of the two files moved into the copy): the safety copy opens with the
/// earlier store's own keychain entry and holds the earlier records, the note saved after the backup
/// included, and its files are the earlier store's, byte for byte.
#[test]
fn the_safety_copy_opens_with_the_old_keys_and_matches_the_old_hashes() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let live_before = kit::all(&records);
    let old_files = store_files(&kit.dir);
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let folder = kit.dir.join(prepared.safety_folder());
    let restored = commit(prepared).expect("restored");
    drop(restored);
    assert_eq!(store_files(&folder), old_files);
    assert_eq!(records_in(&kit, &folder), live_before);
}

/// FR-042, T021, D208 (break: the settings are not kept when the words are not typed): a restore over a store that
/// holds only settings, with no typed words, still sets the whole earlier store aside, so the settings are in the
/// safety copy, and the new store holds the backup's records.
#[test]
fn a_restore_over_only_settings_keeps_them_in_the_safety_copy() {
    use meep_core::address::Address;
    use meep_core::ui::settings::{self, Choice, Theme};
    let _serial = serial();
    let kit = Kit::new();
    let records = kit.records();
    records
        .register_address(Address::parse(settings::ADDRESS).unwrap())
        .unwrap();
    settings::change(&records, Choice::Theme(Theme::Dark)).unwrap();
    let settings_before = kit::all(&records);
    assert_eq!(settings_before.len(), 1);
    let other = Kit::new();
    let other_records = other.records();
    kit::seed(&other_records, &other.clock);
    let in_backup = kit::all(&other_records);
    let bytes = kit::backup(&other_records);
    drop(other_records);
    drop(records);
    let records = kit.records();
    let pin = kit::pin(&records, &bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes.clone());
    let mut import = StreamingImport::new(&mut source, &fragments);
    let prepared = restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        meep_core::restore::ReplaceConfirmation::NotNeeded,
        kit.clock.clone(),
        &Plenty,
    )
    .expect("prepared with no typed words");
    let folder = kit.dir.join(prepared.safety_folder());
    let restored = commit(prepared).expect("restored");
    let records = kit.records_of(restored.open.expect("the new store opens"));
    assert_eq!(kit::all(&records).len(), in_backup.len());
    assert_eq!(
        records_in(&kit, &folder),
        settings_before,
        "the settings are in the safety copy"
    );
}

/// M14 (break SC3: the sweep passes over safety copies, so an earlier copy's keychain entry goes): a
/// later restore keeps every earlier safety copy, byte for byte, and the keychain entry that opens it.
#[test]
fn a_later_restore_keeps_every_earlier_safety_copy() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let first_old = kit.store_id();
    let prepared = prepare(&kit, records, &bytes).expect("first prepared");
    let first = kit.dir.join(prepared.safety_folder());
    let restored = commit(prepared).expect("first restore");
    let first_files = store_files(&first);
    let records = kit.records_of(restored.open.expect("opens"));
    let second_before = kit::all(&records);
    kit.clock.set(kit.clock.now() + time::Duration::seconds(2));
    let bytes = kit::backup(&records);
    let prepared = prepare(&kit, records, &bytes).expect("second prepared");
    let second = kit.dir.join(prepared.safety_folder());
    assert_ne!(first, second);
    let restored = commit(prepared).expect("second restore");
    drop(restored);
    // The next start sweeps (M6b) and must keep both copies' entries.
    drop(kit.records());
    assert_eq!(store_files(&first), first_files, "the earlier copy is kept");
    assert!(kit.keys.store_ids().contains(&first_old));
    assert_eq!(records_in(&kit, &second), second_before);
    assert!(!records_in(&kit, &first).is_empty());
}

/// Q6, D165 (break CK1: commit takes any confirmation): a confirmation made for another prepared
/// restore is refused, and the restore rolls back in the call: the live store is as it was.
#[test]
fn a_confirmation_for_another_prepare_is_refused_and_rolled_back() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let live = kit::all(&records);
    let before = kit.listing();
    let first = prepare(&kit, records, &bytes).expect("first prepared");
    let shown = first.recovery_key().printed();
    let stale = first.confirm_recovery_key(&shown).expect("typed back");
    let cancelled = first.cancel();
    let records = kit.records_of(cancelled.reopened.expect("undone").expect("opened again"));
    let second = prepare(&kit, records, &bytes).expect("second prepared");
    let refusal = match restore_commit(second, stale) {
        Err(refusal) => refusal,
        Ok(_) => panic!("a confirmation for another prepare must be refused"),
    };
    assert_eq!(refusal.reason, Error::RestoreKeyNotConfirmed);
    let records = kit.records_of(refusal.reopened.expect("rolled back").expect("opens"));
    assert_eq!(kit::all(&records), live);
    drop(records);
    assert_eq!(kit.listing_but_restored_keys(), before);
    assert_eq!(kit.keys.store_ids(), vec![kit.store_id()]);
}

/// M13 as amended by D197 (break MV1: the verify's answer not kept): a safety copy that does not open with
/// its own keys (here its keychain entry is gone) does not verify, and no longer refuses the restore: it is
/// kept byte for byte, its files proven by hash, and marked, and the owner is told it could not be checked.
#[test]
fn a_copy_that_does_not_open_is_kept_and_marked() {
    let _serial = serial();
    let (kit, records, bytes, in_backup) = kit_with_backup();
    let old = kit.store_id();
    let old_files = store_files(&kit.dir);
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    kit.keys.delete(&old).unwrap();
    let restored = commit(prepared).expect("restored");
    assert!(!restored.verified);
    assert_eq!(restored.message().id, MessageId::RestoreReplacedUnverified);
    let copy = kit.dir.join(&restored.safety_folder);
    let open = restored.open.expect("the new store opens");
    assert_eq!(kit::all(&kit.records_of(open)), in_backup);
    assert_eq!(store_files(&copy), old_files);
    assert_eq!(std::fs::read(copy.join("did-not-verify")).unwrap(), b"");
}

/// Addendum 2 section D item 1 (break IC1: the store a restore call opens told as a start's): an F-step that
/// fails once in the commit is finished by the same call's own start. The owner gets the restore's own
/// message and no start-up message beside it.
#[test]
fn a_restore_finished_in_the_same_call_has_one_message() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let restored = {
        let _once = armed(
            "restore.safety.moved",
            Action::ErrorAt(io::ErrorKind::PermissionDenied, 1),
        );
        commit(prepared).expect("committed")
    };
    assert_eq!(restored.cleanup_pending, None);
    assert_eq!(restored.message().id, MessageId::RestoreReplaced);
    let open = restored.open.expect("the new store opens");
    assert!(open.warnings().is_empty(), "{:?}", open.warnings());
}

/// M8 (break C6: the in-call rollback after the swap began skipped): a full disk after the first new
/// file is in place rolls back in the call; the earlier store's files are back, byte for byte, nothing
/// of the restore is left, and the earlier store opens.
#[test]
fn rollback_restores_the_old_files_byte_identical() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let live = kit::all(&records);
    let before = kit.listing();
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let refusal = {
        let _full = armed(
            "restore.new.moved",
            Action::ErrorAt(io::ErrorKind::StorageFull, 1),
        );
        match commit(prepared) {
            Err(refusal) => refusal,
            Ok(_) => panic!("the restore must roll back"),
        }
    };
    assert_eq!(
        refusal.reason,
        Error::StoreFailed {
            cause: meep_core::errors::Cause::Io(io::ErrorKind::StorageFull)
        }
    );
    let records = kit.records_of(refusal.reopened.expect("rolled back").expect("opens"));
    assert_eq!(kit::all(&records), live);
    drop(records);
    assert_eq!(kit.listing_but_restored_keys(), before);
    assert_eq!(kit.keys.store_ids(), vec![kit.store_id()]);
}

/// DL34 (ii), Z5, V8 (break C1: the store opened writable): a full disk after Committed, while the
/// earlier files move into the safety copy, leaves the restore committed: the new store opens read-only
/// with `restore-finished-read-only`, and the next start finishes, opening it read-write with
/// `restore-finished-at-start`.
#[test]
fn a_full_disk_after_committed_opens_read_only_and_finishes_next_start() {
    let _serial = serial();
    let (kit, records, bytes, in_backup) = kit_with_backup();
    let old_files = store_files(&kit.dir);
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let named = prepared.safety_folder();
    let folder = kit.dir.join(&named);
    let restored = {
        let _full = armed(
            "restore.safety.moved",
            Action::Error(io::ErrorKind::StorageFull),
        );
        commit(prepared).expect("committed")
    };
    assert_eq!(restored.cleanup_pending, Some(CleanupStep::SafetyMove));
    assert_eq!(restored.message().id, MessageId::RestoreFinishedReadOnly);
    let open = restored.open.expect("the new store opens");
    assert!(open.restore_finish_pending());
    // FR-028: read-only, and not because of damage, so no rescue backup is offered (T104).
    assert_eq!(open.offered(), Offered::ViewOnly);
    assert!(
        open.warnings().is_empty(),
        "the restore's own message says it"
    );
    let records = kit.records_of(open);
    assert_eq!(kit::all(&records), in_backup);
    let refused = records.save(
        kit::NOTES,
        b"synthetic note while read-only".to_vec(),
        Provenance::Entered,
        Vec::new(),
    );
    assert_eq!(refused.err(), Some(Error::StoreReadOnly));
    drop(records);
    match startup::start(&kit.dir, &kit.keys, Recovery::NotGiven, kit.clock.as_ref()) {
        Ok(Started::Opened(open)) => {
            assert!(!open.restore_finish_pending());
            // The folder is carried though the text does not show it yet (section D item 2).
            let told = OwnerMessage {
                id: MessageId::RestoreFinishedAtStart,
                args: vec![("folder", named)],
            };
            assert_eq!(open.warnings(), vec![told]);
            let records = kit.records_of(open);
            kit::save(
                &records,
                kit::NOTES,
                "synthetic note after",
                Provenance::Entered,
            );
        }
        Ok(_) => panic!("opened with the keychain"),
        Err(refusal) => panic!("{refusal:?}"),
    }
    assert_eq!(store_files(&folder), old_files);
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
}

/// W2, I26 (break C7: a start's failed roll forward refuses the start instead of opening read-only): an
/// F-step that fails in the commit and again at the first start leaves the new store open read-only
/// each time, never refused; the start after the fault is gone finishes the restore.
#[test]
fn a_failed_f_step_returns_cleanup_pending_and_the_next_start_finishes() {
    let _serial = serial();
    let (kit, records, bytes, in_backup) = kit_with_backup();
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let folder = kit.dir.join(prepared.safety_folder());
    {
        let _denied = armed(
            "restore.safety.created",
            Action::Error(io::ErrorKind::PermissionDenied),
        );
        let restored = commit(prepared).expect("committed");
        assert_eq!(restored.cleanup_pending, Some(CleanupStep::SafetyFolder));
        drop(restored);
        match startup::start(&kit.dir, &kit.keys, Recovery::NotGiven, kit.clock.as_ref()) {
            Ok(Started::Opened(open)) => assert!(open.restore_finish_pending()),
            Ok(_) => panic!("opened with the keychain"),
            Err(refusal) => panic!("the start must open read-only: {refusal:?}"),
        }
    }
    let records = kit.records();
    assert_eq!(kit::all(&records), in_backup);
    drop(records);
    assert!(folder.join("store.db").exists());
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
}

/// #228 (break TL5): a step that fails just past the commit point does not make a restore that happened
/// look like one that did not. The call goes on, the new store opens, and the owner is told it was restored.
#[test]
fn a_failure_just_after_the_commit_point_finishes_the_restore() {
    let _serial = serial();
    let (kit, records, bytes, in_backup) = kit_with_backup();
    let old_files = store_files(&kit.dir);
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let folder = kit.dir.join(prepared.safety_folder());
    let restored = {
        let _failing = armed(
            "restore.record.committed",
            Action::Error(io::ErrorKind::StorageFull),
        );
        commit(prepared).expect("the restore stands")
    };
    assert_eq!(restored.message().id, MessageId::RestoreReplaced);
    assert_eq!(restored.cleanup_pending, None);
    let open = restored.open.expect("the new store opens");
    assert!(open.warnings().is_empty());
    assert_eq!(kit::all(&kit.records_of(open)), in_backup);
    assert_eq!(store_files(&folder), old_files);
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
}

/// #228, D199 (break TL4: the copy called kept while its move is still to do): the earlier files could not
/// be moved into the safety copy, and the new store did not open either, because its keychain entry is gone.
/// The owner is not told that the copy is in its folder, nor that the data is open: only why it is not. With
/// nothing left to move, the same refused open still says the restore happened.
#[test]
fn an_unfinished_restore_that_did_not_open_claims_neither() {
    let _serial = serial();
    for stuck in [true, false] {
        let (kit, records, bytes, _) = kit_with_backup();
        let old_id = kit.store_id();
        let prepared = prepare(&kit, records, &bytes).expect("prepared");
        let folder = kit.dir.join(prepared.safety_folder());
        for id in kit.keys.store_ids().into_iter().filter(|id| *id != old_id) {
            kit.keys.delete(&id).expect("deleted");
        }
        let restored = {
            let _stuck = stuck.then(|| {
                armed(
                    "restore.safety.created",
                    Action::Error(io::ErrorKind::StorageFull),
                )
            });
            commit(prepared).expect("committed")
        };
        let refusal = restored.open.as_ref().err().expect("the key is gone");
        if stuck {
            assert!(!folder.join("store.db").exists(), "not moved yet");
            assert_eq!(restored.cleanup_pending, Some(CleanupStep::SafetyFolder));
            assert_eq!(restored.message(), refusal.message());
        } else {
            assert!(folder.join("store.db").exists());
            assert_eq!(restored.cleanup_pending, None);
            assert_eq!(restored.message().id, MessageId::RestoreReplaced);
        }
    }
}

/// N19 (break KN1: a refused commit silent about the key): by commit the owner has saved the new recovery key
/// and typed it back. A commit that is undone says that key was not used, and which it is.
#[test]
fn a_commit_that_is_undone_names_the_key_not_used() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let key_id = prepared.recovery_key().key_id();
    let refusal = {
        let _failing = armed(
            "restore.new.moved",
            Action::Error(io::ErrorKind::StorageFull),
        );
        match commit(prepared) {
            Err(refusal) => refusal,
            Ok(_) => panic!("undone"),
        }
    };
    assert!(matches!(refusal.reopened, Some(Ok(_))), "{refusal:?}");
    assert_eq!(
        refusal.key_not_used,
        Some(OwnerMessage {
            id: MessageId::RestoreKeyNotUsed,
            args: vec![("key_id", key_id.to_string())],
        })
    );
}

/// The independent review of #215, F6 (break UM2: the reason told as it is): the password store refuses the
/// new store's key, so the restore is undone, and the owner's data is open and sound. The owner is told that
/// nothing was saved or changed, never that Meep cannot read the data file.
#[test]
fn a_key_that_cannot_be_kept_is_not_told_as_an_unread_data_file() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let live = kit::all(&records);
    kit.keys.refuse_set.set(true);
    let refusal = match prepare(&kit, records, &bytes) {
        Err(refusal) => refusal,
        Ok(_) => panic!("the key cannot be kept"),
    };
    assert!(matches!(refusal.reason, Error::StoreOpenFailed { .. }));
    assert_eq!(refusal.message().expect("told").id, MessageId::SaveFailed);
    let open = refusal.reopened.expect("undone").expect("opens");
    assert_eq!(kit::all(&kit.records_of(open)), live);
}

/// The independent review of #215, F8 (breaks AG1: called files that do not match; AG2: the finished
/// restore not told): a restore is started while the last one's tidying is still to do, with the store open
/// read-only. It is refused for that reason. The store then opens again, which finishes the last restore, and
/// the owner is told that.
#[test]
fn another_restore_while_the_last_is_unfinished_is_refused_as_read_only() {
    let _serial = serial();
    let (kit, records, bytes, _) = kit_with_backup();
    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let restored = {
        let _stuck = armed(
            "restore.safety.moved",
            Action::Error(io::ErrorKind::StorageFull),
        );
        commit(prepared).expect("committed")
    };
    let records = kit.records_of(restored.open.expect("opens read-only"));
    kit.clock.set(kit.clock.now() + time::Duration::seconds(2));
    let refusal = match prepare(&kit, records, &bytes) {
        Err(refusal) => refusal,
        Ok(_) => panic!("the last restore is not finished"),
    };
    assert_eq!(refusal.reason, Error::StoreReadOnly);
    // The store opened writable, so it is not called read-only (break AG3).
    assert_eq!(refusal.message().expect("told").id, MessageId::SaveFailed);
    let open = refusal.reopened.expect("untouched").expect("opens");
    assert!(!open.restore_finish_pending());
    let told: Vec<MessageId> = open.warnings().into_iter().map(|m| m.id).collect();
    assert_eq!(told, [MessageId::RestoreFinishedAtStart]);
}
