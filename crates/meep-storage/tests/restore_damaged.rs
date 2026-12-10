//! A restore over damaged live data, on the product's own stack (owner decision D197, known issue XDL12;
//! spec 002 T093, T095, T097, T143; addendum 2 section A). Each store is made by using the product and then
//! damaged outside it (`support::damage_kit`): a page that does not read, the same with a write-ahead log
//! still pending, and a history that does not verify. Each goes through the preview, prepare, commit and
//! the next start. The owner must type "Replace everything", the earlier files are kept byte for byte and
//! marked as not verified, and the new store is live and writable.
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

use damage_kit::{DB, KEYS, LOG, store_bytes};
use faulty_fs::{Fault, FaultyFs};
use kit::{Kit, Plenty};
use meep_backup::restore_check::History;
use meep_backup::restore_import::StreamingImport;
use meep_core::clock::Clock;
use meep_core::errors::Error;
use meep_core::failpoint::{Action, armed};
use meep_core::fragment::{BackupFragment, Snapshot};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Provenance, Record};
use meep_core::restore::{LiveHead, PreviewPin, ReplaceConfirmation};
use meep_storage::records::Records;
use meep_storage::restore::commit::CleanupStep;
use meep_storage::restore::fs::{RestoreFs, StdFs};
use meep_storage::restore::prepare::restore_prepare_with;
use meep_storage::restore::{Prepared, RestoreRefusal, Restored, restore_commit};
use meep_storage::startup::{self, OpenStore, Recovery, Started};
use std::collections::BTreeMap;
use std::io::{self, Cursor};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// One test at a time in this binary, so an armed failpoint is never hit by another test.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Damage {
    /// A page of the change log that does not read: no snapshot can be taken.
    Page,
    /// The same, with a write-ahead log still pending.
    PageWithLog,
    /// One change-log entry edited: every page reads, and the history does not verify.
    History,
}

/// A store, a backup of it, and what the backup holds.
struct Case {
    kit: Kit,
    backup: Vec<u8>,
    in_backup: Vec<Record>,
}

impl Case {
    /// A store made by using the product, with enough records that its change log fills several pages; a
    /// backup of it; then one more note. Closed, with its log folded in.
    fn sound(data_key: [u8; 32]) -> Case {
        let kit = Kit::with_data_key(data_key);
        let records = kit.records();
        kit::seed(&records, &kit.clock);
        let filler = |n: usize| {
            for i in 0..n {
                let text = ["synthetic filler ", &i.to_string(), &" x".repeat(400)].concat();
                kit::save(&records, kit::NOTES, &text, Provenance::Entered);
            }
        };
        filler(4);
        let in_backup = kit::all(&records);
        let backup = kit::backup(&records);
        filler(60);
        drop(records);
        Case {
            kit,
            backup,
            in_backup,
        }
    }

    /// `sound`, then damaged outside Meep.
    fn damaged(damage: Damage) -> Case {
        let data_key: [u8; 32] = rand::random();
        let case = Case::sound(data_key);
        let dir = &case.kit.dir;
        if damage == Damage::PageWithLog {
            damage_kit::leave_log(dir, &case.kit.keys, &case.clock(), |records| {
                kit::register(records);
                let text = "synthetic note still in the log";
                kit::save(records, kit::NOTES, text, Provenance::Entered);
            });
        }
        match damage {
            Damage::Page | Damage::PageWithLog => {
                damage_kit::damage_page(dir, &case.kit.keys, &case.clock(), |records| {
                    records.snapshot().is_err()
                });
            }
            Damage::History => damage_kit::break_history(dir, &data_key),
        }
        let log = store_bytes(dir).contains_key(LOG);
        assert_eq!(log, damage == Damage::PageWithLog, "{damage:?}");
        case
    }

    fn clock(&self) -> Arc<dyn Clock> {
        self.kit.clock.clone()
    }

    fn pin(&self, records: &Records) -> PreviewPin {
        kit::pin(records, &self.backup)
    }

    /// Prepare restoring the backup into `records`, over the file-system port `fs`.
    fn prepare<'k>(
        &'k self,
        fs: &'k dyn RestoreFs,
        records: Records,
        pin: &PreviewPin,
        confirm: ReplaceConfirmation,
    ) -> Result<Prepared<'k>, RestoreRefusal> {
        let (notes, tasks) = kit::fragments();
        let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
        let mut source = Cursor::new(self.backup.clone());
        let mut import = StreamingImport::new(&mut source, &fragments);
        restore_prepare_with(
            fs,
            records,
            &self.kit.keys,
            &mut import,
            pin,
            confirm,
            self.kit.clock.clone(),
            &Plenty,
        )
    }

    /// Start the store, preview, type "Replace everything" and prepare.
    fn prepared<'k>(&'k self, fs: &'k dyn RestoreFs) -> Prepared<'k> {
        let records = self.kit.records();
        let pin = self.pin(&records);
        self.prepare(fs, records, &pin, kit::replace())
            .expect("prepared")
    }

    /// A start of the store in this process.
    fn start(&self) -> OpenStore {
        let clock = self.kit.clock.as_ref();
        match startup::start(&self.kit.dir, &self.kit.keys, Recovery::NotGiven, clock) {
            Ok(Started::Opened(open)) => open,
            Ok(_) => panic!("opened with the keychain"),
            Err(refusal) => panic!("{refusal:?}"),
        }
    }

    /// The safety copy in `folder` holds `files`, byte for byte, and the empty mark of a copy that did not
    /// verify, and nothing else.
    fn kept_and_marked(&self, folder: &str, files: &BTreeMap<String, Vec<u8>>) {
        let copy = self.kit.dir.join(folder);
        assert_eq!(&store_bytes(&copy), files, "kept byte for byte");
        let mark = std::fs::read(copy.join("did-not-verify")).expect("the mark");
        assert!(mark.is_empty());
        let names = StdFs.list(&copy).unwrap();
        assert_eq!(names.len(), files.len() + 1, "{names:?}");
    }

    /// The new store is live with the backup's records and takes a save, and no old log is beside it.
    fn new_store_is_live_and_writable(&self, open: OpenStore) {
        let records = self.kit.records_of(open);
        assert_eq!(kit::all(&records), self.in_backup);
        kit::save(
            &records,
            kit::NOTES,
            "synthetic note after the restore",
            Provenance::Entered,
        );
        drop(records);
        assert!(!self.kit.dir.join(LOG).exists(), "no log once closed");
    }

    /// After a refusal or a rollback: the earlier files byte for byte, nothing of a restore but the list
    /// of ids, and only the earlier store's keychain entry.
    fn nothing_changed(&self, files: &BTreeMap<String, Vec<u8>>, old: meep_core::ids::StoreId) {
        assert_eq!(&store_bytes(&self.kit.dir), files, "byte for byte");
        assert!(self.kit.restore_names().is_empty());
        assert!(!self.kit.dir.join("safety").exists());
        assert_eq!(self.kit.keys.store_ids(), vec![old]);
    }
}

/// Show the new key, type it back as shown (D165), and commit.
fn commit(prepared: Prepared<'_>) -> Result<Restored, RestoreRefusal> {
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared.confirm_recovery_key(&shown).expect("as shown");
    restore_commit(prepared, confirmed)
}

/// What `refusal`'s reason is, when the restore went no further.
fn reason<T>(result: Result<T, RestoreRefusal>) -> Error {
    match result {
        Ok(_) => panic!("the restore must be refused"),
        Err(refusal) => refusal.reason,
    }
}

fn ids(messages: &[OwnerMessage]) -> Vec<MessageId> {
    messages.iter().map(|m| m.id).collect()
}

/// The whole way over a damaged live store: the preview, the typed confirmation, prepare, commit, and the
/// next start.
fn restores_over(damage: Damage, history: &History, head: fn(LiveHead) -> bool) {
    let _serial = serial();
    let case = Case::damaged(damage);
    let old = case.kit.store_id();
    let files = store_bytes(&case.kit.dir);

    let records = case.kit.records();
    let preview = kit::preview(&records, &case.backup);
    assert!(preview.needs_replace_everything, "{damage:?}");
    assert_eq!(preview.history.as_ref(), Some(history), "{damage:?}");
    let pin = preview.pin.expect("a ready backup");
    assert!(head(pin.head_seq), "{damage:?}: {:?}", pin.head_seq);

    let refused = case.prepare(&StdFs, records, &pin, ReplaceConfirmation::NotNeeded);
    assert_eq!(reason(refused), Error::RestoreNeedsReplaceEverything);
    case.nothing_changed(&files, old);

    let records = case.kit.records();
    let prepared = case.prepare(&StdFs, records, &pin, kit::replace());
    let prepared = prepared.expect("prepared");
    let folder = prepared.safety_folder();
    let restored = commit(prepared).expect("restored");
    assert!(!restored.verified, "{damage:?}");
    assert_eq!(restored.cleanup_pending, None);
    assert_eq!(
        restored.message(),
        OwnerMessage {
            id: MessageId::RestoreReplacedUnverified,
            args: vec![("folder", folder.clone())],
        }
    );
    let open = restored.open.expect("the new store opens");
    assert!(open.warnings().is_empty(), "{:?}", open.warnings());
    case.kept_and_marked(&folder, &files);
    case.new_store_is_live_and_writable(open);
    assert_ne!(case.kit.store_id(), old);

    let open = case.start();
    assert!(open.warnings().is_empty(), "{:?}", open.warnings());
    let records = case.kit.records_of(open);
    kit::save(
        &records,
        kit::NOTES,
        "synthetic note at the next start",
        Provenance::Entered,
    );
    drop(records);
    case.kept_and_marked(&folder, &files);
    assert!(case.kit.restore_names().is_empty());
}

/// D197, XDL12 (break DM1: a store that cannot be read counts as empty at P1): a live store with a page
/// that does not read, and no log, is restored over and kept.
#[test]
fn a_restore_over_a_damaged_page_keeps_it_exactly() {
    restores_over(Damage::Page, &History::LiveUnreadable, |head| {
        head == LiveHead::Unreadable
    });
}

/// D197 (break DM2: a damaged store's log refuses as a busy one): the same with a write-ahead log still
/// pending, which is part of the owner's data: it is kept with the other files.
#[test]
fn a_restore_over_a_damaged_page_keeps_its_pending_log_too() {
    restores_over(Damage::PageWithLog, &History::LiveUnreadable, |head| {
        head == LiveHead::Unreadable
    });
}

/// D197, M13 (break DM3: a copy that did not verify not marked): a live store whose history does not verify
/// still reads, so the preview says how far back the backup goes. The copy is kept and marked.
#[test]
fn a_restore_over_a_broken_history_keeps_it_exactly() {
    restores_over(Damage::History, &History::Back(60), |head| {
        matches!(head, LiveHead::At(Some(_)))
    });
}

/// D197, amending 7c2a Q4 (break DM4: prepare does not read the history where the preview did): damage in
/// the one change-log page the preview compares at leaves the snapshot and the head readable, and the
/// preview says the live data could not be read. Prepare reads the same entry, meets the same damage and
/// goes on, so the owner is not told "your data changed" every time.
#[test]
fn damage_where_the_histories_are_compared_does_not_stop_the_restore() {
    let _serial = serial();
    let case = Case::sound(rand::random());
    let records = case.kit.records();
    let compared_at = case.pin(&records).compared_at.expect("a backup head");
    drop(records);
    damage_kit::damage_page(&case.kit.dir, &case.kit.keys, &case.clock(), |records| {
        records
            .snapshot()
            .is_ok_and(|s| s.log_head().is_some() && s.log_hash_at(compared_at).is_err())
    });
    let files = store_bytes(&case.kit.dir);
    let records = case.kit.records();
    let preview = kit::preview(&records, &case.backup);
    assert_eq!(preview.history, Some(History::LiveUnreadable));
    let pin = preview.pin.unwrap();
    assert_eq!(pin.head_seq, LiveHead::Unreadable);
    let prepared = case.prepare(&StdFs, records, &pin, kit::replace());
    let prepared = prepared.expect("prepared");
    let folder = prepared.safety_folder();
    let restored = commit(prepared).expect("restored");
    assert!(!restored.verified);
    case.kept_and_marked(&folder, &files);
}

/// D197, N11 (break DM5: the pin's "unreadable" not compared): a store that could be read at the preview
/// and cannot now has changed since, and so has one that could not and now can. Each refuses, and nothing
/// is changed.
#[test]
fn a_store_that_reads_differently_than_at_the_preview_refuses() {
    let _serial = serial();
    let case = Case::sound(rand::random());
    let old = case.kit.store_id();
    let records = case.kit.records();
    let readable = case.pin(&records);
    let unreadable = PreviewPin {
        head_seq: LiveHead::Unreadable,
        ..readable
    };
    let files = store_bytes(&case.kit.dir);
    let refused = case.prepare(&StdFs, records, &unreadable, kit::replace());
    assert_eq!(reason(refused), Error::RestoreStoreChanged);
    case.nothing_changed(&files, old);

    damage_kit::damage_page(&case.kit.dir, &case.kit.keys, &case.clock(), |records| {
        records.snapshot().is_err()
    });
    let files = store_bytes(&case.kit.dir);
    let records = case.kit.records();
    let refused = case.prepare(&StdFs, records, &readable, kit::replace());
    assert_eq!(reason(refused), Error::RestoreStoreChanged);
    case.nothing_changed(&files, old);
}

/// D197, DMG-02 (break DM6: a file that cannot be hashed reported as a failed save): a file of the live
/// store that the drive cannot read to hash it, whichever it is, cannot be kept exactly, so the restore
/// refuses with `E-RESTORE-NO-SAFETY-COPY` before anything is written.
#[test]
fn a_file_that_cannot_be_read_refuses_before_anything_is_written() {
    let _serial = serial();
    let case = Case::damaged(Damage::PageWithLog);
    let old = case.kit.store_id();
    let files = store_bytes(&case.kit.dir);
    let before = case.kit.listing();
    for path in ["store/store.db", "store/store.keys", "store/store.db-wal"] {
        let records = case.kit.records();
        let pin = case.pin(&records);
        let fs = FaultyFs::new(path, Fault::HashFails);
        case.kit.keys.take_calls();
        let refused = case.prepare(&fs, records, &pin, kit::replace());
        assert!(fs.fired(), "{path}");
        assert_eq!(reason(refused), Error::RestoreNoSafetyCopy, "{path}");
        case.nothing_changed(&files, old);
        assert_eq!(case.kit.listing(), before, "{path}: nothing is written");
        let calls = case.kit.keys.take_calls();
        assert!(!calls.iter().any(|c| c.starts_with("set")), "{calls:?}");
    }
}

/// M13 as amended by D197 (break M13: the set-aside files' hashes not checked before Committed): no restore
/// reaches Committed unless every file set aside still has its recorded hash, the log included. One that
/// does not refuses with `E-RESTORE-NO-SAFETY-COPY` and rolls back in the call.
#[test]
fn no_commit_without_an_exact_safety_copy() {
    let _serial = serial();
    let case = Case::damaged(Damage::PageWithLog);
    let old = case.kit.store_id();
    let files = store_bytes(&case.kit.dir);
    for path in [
        "restore.old/store.db",
        "restore.old/store.keys",
        "restore.old/store.db-wal",
    ] {
        let fs = FaultyFs::new(path, Fault::HashDiffers);
        let refused = commit(case.prepared(&fs));
        assert!(fs.fired(), "{path}");
        assert_eq!(reason(refused), Error::RestoreNoSafetyCopy, "{path}");
        case.nothing_changed(&files, old);
    }
}

/// D197 item 6, X10 (break DM7: a failed C1 move reported as a failed save): a file that cannot be set
/// aside keeps no exact copy, so the restore refuses with `E-RESTORE-NO-SAFETY-COPY` and rolls back, whether
/// the move fails or only may not last. A volume without hard links keeps its own refusal.
#[test]
fn a_file_that_cannot_be_set_aside_is_no_safety_copy() {
    let _serial = serial();
    let case = Case::damaged(Damage::PageWithLog);
    let old = case.kit.store_id();
    let files = store_bytes(&case.kit.dir);
    for (fault, expected) in [
        (
            Fault::MoveFails(io::ErrorKind::PermissionDenied),
            Error::RestoreNoSafetyCopy,
        ),
        (Fault::MoveNotDurable, Error::RestoreNoSafetyCopy),
        (
            Fault::MoveFails(io::ErrorKind::Unsupported),
            Error::RestoreNoHardLinks,
        ),
    ] {
        let fs = FaultyFs::new("store/store.db-wal", fault);
        let refused = commit(case.prepared(&fs));
        assert!(fs.fired(), "{fault:?}");
        assert_eq!(reason(refused), expected, "{fault:?}");
        case.nothing_changed(&files, old);
    }
}

/// D197 item 6 (break DM8: the store folder not checked for a log before C2): a write-ahead log that stands
/// in the store folder once the earlier files are set aside stops the restore before the new store's files
/// are put beside it, whoever made it.
#[test]
fn a_log_still_in_the_folder_stops_before_the_new_store_is_there() {
    let _serial = serial();
    let case = Case::sound(rand::random());
    let files = store_bytes(&case.kit.dir);
    let fs = FaultyFs::new("store/store.keys", Fault::LogAppears);
    let refused = commit(case.prepared(&fs));
    assert!(fs.fired());
    assert_eq!(reason(refused), Error::RestoreNoSafetyCopy);
    let now = store_bytes(&case.kit.dir);
    assert_eq!((&now[DB], &now[KEYS]), (&files[DB], &files[KEYS]));
}

/// M8, D197 item 8 (break DM9: the log not moved back): a restore over damaged data that fails after the new
/// files are in place rolls back in the call. The damaged store is byte-identical, its log included, and
/// opens again as it was, read-only with the damage told, and nothing about the restore beside its own
/// refusal. A later restore over it goes ahead.
#[test]
fn a_rolled_back_damaged_store_is_byte_identical() {
    let _serial = serial();
    let case = Case::damaged(Damage::PageWithLog);
    let old = case.kit.store_id();
    let files = store_bytes(&case.kit.dir);
    let prepared = case.prepared(&StdFs);
    let refusal = {
        let _full = armed(
            "restore.new.moved",
            Action::ErrorAt(io::ErrorKind::StorageFull, 2),
        );
        match commit(prepared) {
            Err(refusal) => refusal,
            Ok(_) => panic!("the restore must roll back"),
        }
    };
    let open = refusal.reopened.expect("rolled back").expect("opens");
    assert_eq!(
        ids(&open.warnings()),
        [MessageId::StoreDamagedReadonlyInterim]
    );
    drop(open);
    case.nothing_changed(&files, old);
    let restored = commit(case.prepared(&StdFs)).expect("restored");
    case.kept_and_marked(&restored.safety_folder, &files);
}

/// D197 item 9, section D item 2 (break DM10: the start's text chosen as if the copy verified): a restore
/// over damaged data whose last steps fail is finished by the next start, which says the earlier data could
/// not be checked and names the folder. The log and the mark are in the copy by then.
#[test]
fn a_start_that_finishes_over_damaged_data_says_so() {
    let _serial = serial();
    let case = Case::damaged(Damage::PageWithLog);
    let files = store_bytes(&case.kit.dir);
    let prepared = case.prepared(&StdFs);
    let folder = prepared.safety_folder();
    {
        let _full = armed(
            "restore.safety.moved",
            Action::Error(io::ErrorKind::StorageFull),
        );
        let restored = commit(prepared).expect("committed");
        assert_eq!(restored.cleanup_pending, Some(CleanupStep::SafetyMove));
        assert_eq!(restored.message().id, MessageId::RestoreFinishedReadOnly);
    }
    let open = case.start();
    assert_eq!(
        open.warnings(),
        vec![OwnerMessage {
            id: MessageId::RestoreFinishedAtStartUnverified,
            args: vec![("folder", folder.clone())],
        }]
    );
    case.kept_and_marked(&folder, &files);
    case.new_store_is_live_and_writable(open);
}

/// D197 (break DM11: a move that is not durable taken as made, so tidying removes the log's last name): the
/// log's move into the safety copy, or back beside its store, may not survive a power loss when its folder
/// cannot be flushed. Its old name is then kept, the step is left for later, and the log is never lost.
#[test]
fn a_log_whose_move_is_not_durable_is_never_lost() {
    let _serial = serial();
    // Into the safety copy: the same call's own start finishes the step, and says nothing beside the
    // restore's own message.
    let case = Case::damaged(Damage::PageWithLog);
    let files = store_bytes(&case.kit.dir);
    let fs = FaultyFs::new("restore.old/store.db-wal", Fault::MoveNotDurable);
    let restored = commit(case.prepared(&fs)).expect("committed");
    assert!(fs.fired());
    assert_eq!(restored.cleanup_pending, None);
    assert_eq!(restored.message().id, MessageId::RestoreReplacedUnverified);
    assert!(restored.open.expect("opens").warnings().is_empty());
    case.kept_and_marked(&restored.safety_folder, &files);

    // Back beside its store: the rollback is left for the next start, which finishes it and says so.
    let case = Case::damaged(Damage::PageWithLog);
    let old = case.kit.store_id();
    let files = store_bytes(&case.kit.dir);
    let fs = FaultyFs::new("restore.old/store.db-wal", Fault::MoveNotDurable);
    let prepared = case.prepared(&fs);
    let refusal = {
        let _full = armed(
            "restore.new.moved",
            Action::Error(io::ErrorKind::StorageFull),
        );
        match commit(prepared) {
            Err(refusal) => refusal,
            Ok(_) => panic!("the restore must roll back"),
        }
    };
    assert!(fs.fired());
    assert!(refusal.reopened.is_none(), "the rollback did not finish");
    let open = case.start();
    assert_eq!(
        ids(&open.warnings()),
        [
            MessageId::RestoreUndoneAtStart,
            MessageId::StoreDamagedReadonlyInterim
        ]
    );
    drop(open);
    case.nothing_changed(&files, old);
}

/// The kit itself: the damage each case makes is what the product's start-up check says it is, and the
/// store's files are the three a restore must keep.
#[test]
fn each_damaged_store_opens_read_only_with_its_own_warning() {
    let _serial = serial();
    for (damage, told, names) in [
        (
            Damage::Page,
            vec![MessageId::StoreDamagedReadonlyInterim],
            vec![DB, KEYS],
        ),
        (
            Damage::PageWithLog,
            vec![MessageId::StoreDamagedReadonlyInterim],
            vec![DB, LOG, KEYS],
        ),
        (
            Damage::History,
            vec![MessageId::HistoryDoesNotVerify, MessageId::StoreReadOnly],
            vec![DB, KEYS],
        ),
    ] {
        let case = Case::damaged(damage);
        let files = store_bytes(&case.kit.dir);
        assert_eq!(files.keys().collect::<Vec<_>>(), names, "{damage:?}");
        assert_eq!(ids(&case.start().warnings()), told, "{damage:?}");
        assert_eq!(store_bytes(&case.kit.dir), files, "{damage:?}: untouched");
    }
}
