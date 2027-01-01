//! The model check of a restore's prepare half (spec 002 T095; WDP-7c Revision 5 section 5, V10, V11;
//! directive 7c2b section 0, 7c2b2: crash points up to Staged; 7c2b1 ruling 17). Prepare's own code,
//! `prepare_staged`, runs over the persistence model and the model keychain, with doubles only for its
//! database work (one opaque, flushed operation, V10) and the import:
//! - **every crash point:** prepare stopped after each of its steps; every disk and keychain a power loss
//!   may leave then; the next start (`at_start`) run on each. Every one must open the live store with its
//!   two files byte-identical (M8), nothing of the restore left beside it but, at most, a Done record
//!   that lists every keychain entry it still has to delete (M6: no entry is orphaned, the live entry is
//!   never deleted, Z1), and a second start must change nothing;
//! - **every injected failure** (a full disk, a failed flush, a keychain that refuses): prepare must roll
//!   back in the call, leaving the same, at once.
//!
//! Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;
#[path = "support/model_keys.rs"]
mod model_keys;
#[path = "support/restore_kit.rs"]
mod restore_kit;

use meep_core::errors::{Cause, Error};
use meep_core::fragment::{FormatVersion, RestoreSink, RestoredRecord, Snapshot};
use meep_core::ids::{AccountId, StoreId};
use meep_core::rescue::{OldEntry, OldImport};
use meep_core::restore::{
    Imported, LiveAccount, LiveHead, OldHistorySink, PreviewPin, REPLACE_EVERYTHING,
    ReplaceConfirmation, RestoreImport, RestoredFrom, StoreData,
};
use meep_storage::restore::at_start::{Proceed, at_start};
use meep_storage::restore::fs::RestoreFs;
use meep_storage::restore::prepare::{
    Failed, Fill, NewKeys, Ports, PrepareStore, Staged, Undo, prepare_staged,
};
use meep_storage::restore::record::{Phase, RecordRead, encode, file_name, read_highest};
use meep_storage::restore::space::{D168_MARGIN, FreeSpace};
use model_fs::{ModelFs, Op};
use model_keys::ModelKeys;
use restore_kit::{NEW_DB, NEW_KEYS, OLD_DB, OLD_KEYS, THIS};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use time::OffsetDateTime;

fn root() -> &'static Path {
    Path::new("store")
}

fn io_failed(e: &io::Error) -> Error {
    Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// The double of prepare's database work: the staged store is two opaque files, written and flushed as
/// one operation (V10); the live store closes with nothing left in its log.
struct ModelStore<'a> {
    fs: &'a ModelFs,
    old: StoreId,
    mismatch: bool,
}

impl PrepareStore for ModelStore<'_> {
    fn live_account(&self) -> Result<LiveAccount, Error> {
        Ok(LiveAccount::Of(account()))
    }
    fn live_head(&self, _: Option<u64>) -> Result<LiveHead, Error> {
        Ok(LiveHead::At(Some(7)))
    }
    fn live_failed_check(&self) -> bool {
        false
    }
    fn live_store_id(&self) -> Result<StoreId, Error> {
        Ok(self.old)
    }
    fn close_live(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn create_staged(
        &mut self,
        folder: &Path,
        _: StoreId,
        _: AccountId,
        _: RestoredFrom,
        _: &NewKeys,
    ) -> Result<(), Error> {
        self.fs
            .write_new(&folder.join("store.db"), NEW_DB)
            .and_then(|()| self.fs.write_new(&folder.join("store.keys"), NEW_KEYS))
            .and_then(|()| self.fs.flush_dir(folder))
            .map_err(|e| io_failed(&e))
    }
    fn fill_staged(&mut self, _: RestoredFrom, fill: &mut Fill<'_>) -> Result<(), Error> {
        fill(&Nothing, &Nothing)
    }
    fn verify_staged(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn compare_staged(&mut self, _: &dyn RestoreImport) -> Result<(), Error> {
        if self.mismatch {
            return Err(Error::RestoreMismatch { count: 1 });
        }
        Ok(())
    }
    fn close_staged(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn discard_staged(&mut self) {}
}

struct Nothing;

impl RestoreSink for Nothing {
    fn restore(&self, _: RestoredRecord) -> Result<(), Error> {
        Ok(())
    }
}

impl OldHistorySink for Nothing {
    fn imported_at(&self) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH
    }
    fn import(&self, _: &OldImport) -> Result<(), Error> {
        Ok(())
    }
    fn entry(&self, _: u64, _: OldEntry) -> Result<(), Error> {
        Ok(())
    }
}

/// The import double: the pinned archive, read once.
struct ModelImport {
    pin: PreviewPin,
    passes: Cell<u32>,
}

impl RestoreImport for ModelImport {
    fn import(&mut self, _: &dyn RestoreSink, _: &dyn OldHistorySink) -> Result<Imported, Error> {
        self.passes.set(self.passes.get() + 1);
        Ok(Imported {
            archive_sha256: self.pin.archive_sha256,
            store: StoreData {
                account_id: self.pin.account_id,
                format_version: FormatVersion::new(1, 0),
            },
            warnings: Vec::new(),
            rescue: None,
        })
    }
    fn compare(&self, _: &dyn Snapshot) -> Result<(), Error> {
        Ok(())
    }
}

struct Room;

impl FreeSpace for Room {
    fn free_bytes(&self, _: &Path) -> io::Result<u64> {
        Ok(1 << 40)
    }
}

/// The one account of every run: the backup is the live store's own.
fn account() -> AccountId {
    static ACCOUNT: OnceLock<AccountId> = OnceLock::new();
    *ACCOUNT.get_or_init(AccountId::new)
}

fn pin() -> PreviewPin {
    PreviewPin {
        archive_sha256: [0x5e; 32],
        head_seq: LiveHead::At(Some(7)),
        compared_at: Some(5),
        live_account: LiveAccount::Of(account()),
        account_id: account(),
        known_data_bytes: 4096,
        restored_from: RestoredFrom::OwnerBackup,
    }
}

/// A store folder holding the live store's two files, durably.
fn live_folder() -> ModelFs {
    let fs = ModelFs::new(root());
    fs.put("store.db", OLD_DB);
    fs.put("store.keys", OLD_KEYS);
    fs
}

/// Prepare over `fs` and `keys`.
fn prepare(fs: &ModelFs, keys: &ModelKeys<'_>, old: StoreId, mismatch: bool) -> Result<(), Failed> {
    let ports = Ports {
        fs,
        keys,
        space: &Room,
    };
    let mut store = ModelStore { fs, old, mismatch };
    let pin = pin();
    let mut import = ModelImport {
        pin,
        passes: Cell::new(0),
    };
    let confirm = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    let result = prepare_staged(&ports, &mut store, &mut import, root(), &pin, &confirm).map(drop);
    assert!(import.passes.get() <= 1, "one pass over the archive");
    result
}

/// Prepare over `fs` and `keys`, keeping what it staged.
fn prepare_kept(fs: &ModelFs, keys: &ModelKeys<'_>, old: StoreId) -> Result<Staged, Failed> {
    let ports = Ports {
        fs,
        keys,
        space: &Room,
    };
    let mut store = ModelStore {
        fs,
        old,
        mismatch: false,
    };
    let pin = pin();
    let mut import = ModelImport {
        pin,
        passes: Cell::new(0),
    };
    let confirm = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    prepare_staged(&ports, &mut store, &mut import, root(), &pin, &confirm)
}

/// What every outcome must leave, after its start: the live store's files as they were (M8); nothing of
/// the restore beside them but `restored-keys/` with empty files in it (D198) and, at most, a Done record;
/// the live store's keychain entry kept (Z1); and every other entry listed by that record, so none is
/// orphaned (M6).
fn holds(fs: &ModelFs, entries: &BTreeSet<StoreId>, old: StoreId, case: &str) {
    holds_with(fs, entries, old, case, true);
}

/// `holds`, and with `tmp_allowed` false no temporary record file either: what an in-call rollback, which
/// knows its own generation, must leave.
fn holds_with(
    fs: &ModelFs,
    entries: &BTreeSet<StoreId>,
    old: StoreId,
    case: &str,
    tmp_allowed: bool,
) {
    let tree = fs.tree();
    if !tmp_allowed {
        let tmp: Vec<&String> = tree.keys().filter(|n| n.ends_with(".tmp")).collect();
        assert!(tmp.is_empty(), "{case}: {tmp:?}");
    }
    assert_eq!(
        tree.get("store.db").map(Vec::as_slice),
        Some(OLD_DB),
        "{case}"
    );
    assert_eq!(
        tree.get("store.keys").map(Vec::as_slice),
        Some(OLD_KEYS),
        "{case}"
    );
    // R5: a record's temporary file is never read, and the next record write removes it by its name.
    let others: Vec<&String> = tree
        .keys()
        .filter(|n| *n != "store.db" && *n != "store.keys" && !n.ends_with(".tmp"))
        .filter(|n| !n.starts_with("restored-keys/") || !tree[*n].is_empty())
        .collect();
    assert!(entries.contains(&old), "{case}: the live entry is kept");
    let extra: BTreeSet<StoreId> = entries.iter().copied().filter(|id| *id != old).collect();
    match read_highest(fs, root()).unwrap() {
        RecordRead::None => {
            assert!(others.is_empty(), "{case}: {others:?}");
            assert!(
                extra.is_empty(),
                "{case}: an orphaned keychain entry; folder {:?}",
                tree.keys().collect::<Vec<_>>()
            );
        }
        RecordRead::Valid(r) => {
            assert_eq!(r.phase, Phase::Done, "{case}");
            assert_eq!(others.len(), 1, "{case}: {others:?}");
            let pending: BTreeSet<StoreId> = r.keychain_pending.iter().copied().collect();
            assert!(
                extra.is_subset(&pending),
                "{case}: an orphaned keychain entry"
            );
            assert!(!pending.contains(&old), "{case}: the live entry pending");
        }
        other => panic!("{case}: {other:?}"),
    }
}

/// The next start on `fs` with a keychain holding `entries`: it must open the live store, and a second
/// start must open it again and change nothing.
fn start_and_check(fs: &ModelFs, entries: &BTreeSet<StoreId>, old: StoreId, case: &str) {
    let list: Vec<StoreId> = entries.iter().copied().collect();
    let keys = ModelKeys::new(None, Some(THIS), &list);
    let first = at_start(fs, root(), &keys);
    assert!(
        // 7c2b3: a start that rolls back says so (`RolledBack`); changed on purpose.
        matches!(
            first,
            Ok(Proceed::Normally | Proceed::BesideRecord | Proceed::RolledBack { .. })
        ),
        "{case}: {first:?}"
    );
    holds(fs, &keys.entries(), old, case);
    let tree = fs.tree();
    let second = at_start(fs, root(), &keys);
    assert!(
        matches!(second, Ok(Proceed::Normally | Proceed::BesideRecord)),
        "{case}: {second:?}"
    );
    assert_eq!(fs.tree(), tree, "{case}: a second start changes nothing");
}

/// The steps a prepare that reaches Staged makes.
fn steps_to_staged() -> usize {
    let fs = live_folder();
    let old = StoreId::new();
    let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old]);
    prepare(&fs, &keys, old, false).expect("prepare reaches Staged");
    fs.steps()
}

/// T095, M6, M8, Z1 over V10 (the prepare half; 7c2b1 ruling 17): a crash after every step of prepare,
/// with every subset of its unflushed name operations and keychain calls kept, is rolled back by the next
/// start to the live store and nothing else.
#[test]
fn model_check_every_crash_point_up_to_staged() {
    let total = steps_to_staged();
    assert!(total > 20, "{total} steps");
    let mut checked = 0usize;
    for n in 0..=total {
        let fs = live_folder();
        let old = StoreId::new();
        let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old]);
        fs.crash_after(n);
        let _ = prepare(&fs, &keys, old, false);
        for state in fs.crash_states() {
            for entries in keys.crash_states() {
                // Each keychain state starts from the same disk, untouched by the starts before it.
                start_and_check(&state.clone(), &entries, old, &format!("crash after {n}"));
                checked += 1;
            }
        }
    }
    assert!(checked > total, "{checked} states");
}

/// DL34 (i), M8, 7c2b1 ruling 17 (a full disk, a failed flush): one step of prepare fails and every
/// other runs, so prepare's own handling is seen: it rolls back in the call, completely, at once.
#[test]
fn model_check_every_injected_failure_rolls_back_in_the_call() {
    let total = steps_to_staged();
    for index in 0..total {
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::Other] {
            let fs = live_folder();
            let old = StoreId::new();
            let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old]);
            fs.fail_once_at(index, kind);
            let case = format!("step {index} fails with {kind:?}");
            let Err(failed) = prepare(&fs, &keys, old, false) else {
                // A move's old name that could not go: it is removed again by its name, so nothing failed.
                assert!(matches!(fs.log()[index - 1], Op::FlushDir(_)), "{case}");
                start_and_check(&fs, &keys.entries(), old, &case);
                continue;
            };
            // A move whose folder flush failed says only that it did, not why.
            let causes = [Cause::Io(kind), Cause::None];
            assert!(
                causes
                    .map(|cause| Error::StoreFailed { cause })
                    .contains(&failed.reason),
                "{case}: {:?}",
                failed.reason
            );
            assert!(failed.undone(), "{case}: the rollback finished in the call");
            holds_with(&fs, &keys.entries(), old, &case, false);
            start_and_check(&fs, &keys.entries(), old, &case);
        }
    }
}

/// N6, D27-A, Z1 (7c2b1 ruling 17, the keychain): a keychain that refuses to set the new entry rolls
/// back in the call; one that refuses to delete it leaves a Done record naming it, which every start
/// retries without blocking, and which goes once the delete works.
#[test]
fn a_keychain_that_refuses_is_rolled_back_or_left_pending() {
    let fs = live_folder();
    let old = StoreId::new();
    let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old]);
    keys.refuse_set.set(true);
    let failed = prepare(&fs, &keys, old, false).unwrap_err();
    assert!(failed.undone());
    holds(&fs, &keys.entries(), old, "set refused");
    assert_eq!(read_highest(&fs, root()).unwrap(), RecordRead::None);

    let fs = live_folder();
    let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old]);
    keys.refuse_delete.set(true);
    let failed = prepare(&fs, &keys, old, true).unwrap_err();
    assert_eq!(failed.reason, Error::RestoreMismatch { count: 1 });
    assert!(failed.undone());
    holds(&fs, &keys.entries(), old, "delete refused");
    let RecordRead::Valid(done) = read_highest(&fs, root()).unwrap() else {
        panic!("a Done record keeps the keychain work");
    };
    assert_eq!(done.phase, Phase::Done);
    assert_eq!(keys.entries().len(), 2);
    assert_eq!(done.keychain_pending, vec![done.new_store_id]);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::BesideRecord));
    keys.refuse_delete.set(false);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(read_highest(&fs, root()).unwrap(), RecordRead::None);
    assert_eq!(keys.entries().into_iter().collect::<Vec<_>>(), vec![old]);
}

/// Codex on #159 (breaks FD1, FD2): a Done record whose keychain work only partly succeeds is
/// rewritten one generation up with what is left. Prepare then writes its own record above that
/// rewrite, so it proceeds, and carries only what is still pending, never an id it just deleted.
#[test]
fn a_partly_finished_done_record_is_carried_above_its_rewrite() {
    let fs = live_folder();
    let old = StoreId::new();
    let (gone, stays) = (StoreId::new(), StoreId::new());
    let mut done = restore_kit::record(3, Phase::Done, THIS);
    done.keychain_pending = vec![gone, stays];
    fs.put(&file_name(3), &encode(&done).unwrap());
    let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old, gone, stays]);
    keys.refuse_delete_of.borrow_mut().insert(stays);
    let staged = prepare_kept(&fs, &keys, old).expect("prepare proceeds past a partial cleanup");
    assert!(staged.record.generation > 4, "{}", staged.record.generation);
    assert!(staged.record.keychain_pending.contains(&stays));
    assert!(!staged.record.keychain_pending.contains(&gone));
    assert!(!keys.entries().contains(&gone));
}

/// The independent review of #215, F3 (break ED1: an older record called contradicted): an earlier restore's
/// Done record is still there when a new restore fails at any step. That restore is undone in the call; the
/// older record is never taken for a sign that the files do not match.
#[test]
fn a_failed_prepare_beside_an_earlier_done_record_is_undone() {
    for index in 0..steps_to_staged() {
        let fs = live_folder();
        let (old, stays) = (StoreId::new(), StoreId::new());
        let mut done = restore_kit::record(3, Phase::Done, THIS);
        done.keychain_pending = vec![stays];
        fs.put(&file_name(3), &encode(&done).unwrap());
        let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old, stays]);
        keys.refuse_delete_of.borrow_mut().insert(stays);
        fs.fail_once_at(index, io::ErrorKind::StorageFull);
        if let Err(failed) = prepare(&fs, &keys, old, false) {
            assert_eq!(failed.undo, Undo::Finished, "step {index}: {failed:?}");
            let next = at_start(&fs, root(), &keys);
            assert_eq!(next, Ok(Proceed::BesideRecord), "step {index}");
        }
    }
}

/// The other side (break FD2): when every delete fails, nothing is rewritten, so prepare writes at the
/// next generation and carries the whole list, as before.
#[test]
fn a_done_record_whose_cleanup_all_fails_is_carried_whole() {
    let fs = live_folder();
    let old = StoreId::new();
    let (first, second) = (StoreId::new(), StoreId::new());
    let mut done = restore_kit::record(3, Phase::Done, THIS);
    done.keychain_pending = vec![first, second];
    fs.put(&file_name(3), &encode(&done).unwrap());
    let keys = ModelKeys::new(Some(&fs), Some(THIS), &[old, first, second]);
    keys.refuse_delete_of.borrow_mut().extend([first, second]);
    let staged = prepare_kept(&fs, &keys, old).expect("prepare proceeds beside the pending work");
    assert!(staged.record.keychain_pending.contains(&first));
    assert!(staged.record.keychain_pending.contains(&second));
}

/// D168 (Confirmed; break MG1: the share of the free space not taken): the margin is the larger of
/// 512 MiB and 10% of the free space before the restore.
#[test]
fn the_d168_margin_is_the_larger_of_512_mib_and_a_tenth_of_the_free_space() {
    const MIB: u64 = 1024 * 1024;
    assert_eq!(D168_MARGIN.bytes(0), 512 * MIB);
    assert_eq!(D168_MARGIN.bytes(5120 * MIB), 512 * MIB);
    assert_eq!(D168_MARGIN.bytes(5130 * MIB), 513 * MIB);
    assert_eq!(D168_MARGIN.bytes(100 * 1024 * MIB), 10 * 1024 * MIB);
    assert_eq!(D168_MARGIN.bytes(u64::MAX), u64::MAX / 10);
}
