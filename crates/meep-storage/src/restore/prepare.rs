//! `restore_prepare`, the first half of a restore (spec 002 T093, T097, T143; WDP-7c Revision 2 R3 as
//! amended by Revisions 3 to 6; directive 7c2b section 3; owner decisions D154 a, D155 a, D165, D168;
//! build criterion R7 for XDL11). It builds the new store beside the live one and records each phase
//! before its step, so a crash at any point leaves either the live store as it was or a record the next
//! start rolls back. Nothing of the live store moves before commit (7c2b3).
//!
//! - **P1, pre-flight**, touching nothing but a Done record's keychain work: the route of what is on
//!   disk must be "open normally" or "finish Done" (a leftover restore folder refuses, naming it); every
//!   name the restore makes must fit the platform's path limit (N17); a store that holds data needs the
//!   typed "Replace everything" (DL18), typed twice when the backup is another account's (D167 C1 b),
//!   and must be the account's the preview showed (N11); and the free space must hold the estimate plus
//!   D168's margin.
//! - **P2, identity and close:** this computer's id read back from its keychain (X4 c); the new store id
//!   chosen (N5); the live store's head checked against the preview's (N11); the live store
//!   checkpointed and closed, refusing when its write-ahead log is not empty (V6); its two files hashed.
//!   A live store whose start-up check failed is closed as it is, and a log it still has is hashed with
//!   them (owner decision D197).
//! - **P3:** the record, phase Prepared.
//! - **P4, staging:** `restore.staging/`, the hard-link probe (X10), the staged store with the new id
//!   and the backup's account, its key slots, then both store ids added to `restored-keys/` (D198), and
//!   the new store's keychain entry.
//! - **P5, one pass:** the import, in one transaction of the staged store, whose whole-file SHA-256 must
//!   be the preview's (DL22, DL32); then the history verified, the staged store compared with the backup
//!   (R7), and closed, with no side file left (N7).
//! - **P6:** the staged files hashed, the free space checked again with their actual size (D168), and
//!   the record, phase Staged.
//!
//! Any failure after P2 rolls back in the call (`rollback`), then the live store is opened again through
//! the normal start path (W4). Prepare runs over three ports (the file system, the keychain and the free
//! space) and one more for its database work (`PrepareStore`), so the model check runs this same code
//! over the persistence model (WDP-7c V10: the staged build is one opaque, flushed operation).

use super::confirm::{self, KeyConfirmed, KeyMismatch};
use super::fs::{RestoreFs, StdFs};
use super::observe::{DB_FILE, KEYS_FILE, LOG_FILE, Observed, folder_path, observe};
use super::record::{self, Hashes, Phase, RECORD_PREFIX, RecordRead, RestoreRecord, TMP_SUFFIX};
use super::restored_keys;
use super::rollback::{self, LINK_PROBE, LINK_PROBE_2, Undone};
use super::route::{Action, ComputerIdRead, KeychainState, route};
use super::space::{self, D168_MARGIN, FreeSpace};
use super::stage::SqlitePrepare;
use crate::keychain::{ComputerId, KeyStore, KeychainKey};
use crate::keys::DataKey;
use crate::lock::StoreLock;
use crate::records::Records;
use crate::recovery::RecoveryKey;
use crate::shred;
use crate::startup::{OpenStore, Refusal, reopen};
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error, RestoreFolder};
use meep_core::fragment::RestoreSink;
use meep_core::ids::{AccountId, StoreId};
use meep_core::log;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::restore::{
    LiveAccount, LiveHead, OldHistorySink, PreviewPin, ReplaceConfirmation, RescueNotice,
    RestoreImport, RestoredFrom,
};
use std::cell::Cell;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The product's file system, for the restore calls the shell makes.
static STD_FS: StdFs = StdFs;

/// The staged store's side files, which must be gone once it is closed (N7, I38).
const SIDE_FILES: [&str; 2] = [LOG_FILE, "store.db-shm"];

/// N17: the longest names a restore makes inside the store folder: the staged store's write-ahead log,
/// the link probe's second name, a safety copy's files and its mark (`safety/<UTC>/`, D197), and a store
/// id in `restored-keys/` (D198). The record's temporary file is measured for its generation.
const LONGEST_NAMES: [&str; 6] = [
    "restore.staging/store.db-wal",
    "restore.staging/link-probe.2",
    "safety/YYYYMMDDTHHMMSSZ/store.keys",
    "safety/YYYYMMDDTHHMMSSZ/store.db-wal",
    "safety/YYYYMMDDTHHMMSSZ/did-not-verify",
    "restored-keys/00000000-0000-4000-8000-000000000000",
];

/// N17: the platform's longest path. Windows: `MAX_PATH`, 260 UTF-16 units with the terminating null
/// (Microsoft Learn, "Maximum Path Length Limitation"), which SQLite's Windows file layer is built to.
/// Linux: `PATH_MAX`, 4,096 bytes with the null (`linux/limits.h`). macOS: `PATH_MAX`, 1,024 bytes
/// (`sys/syslimits.h`).
#[cfg(windows)]
const MAX_PATH_UNITS: usize = 259;
#[cfg(target_os = "macos")]
const MAX_PATH_UNITS: usize = 1023;
#[cfg(not(any(windows, target_os = "macos")))]
const MAX_PATH_UNITS: usize = 4095;

/// What P5 fills the staged store with: the records, and the old history.
pub type Fill<'f> = dyn FnMut(&dyn RestoreSink, &dyn OldHistorySink) -> Result<(), Error> + 'f;

/// The database work prepare needs (WDP-7c V10: SQLite's staged build is one opaque, flushed operation).
/// The product adapter is `stage::SqlitePrepare`; the model check has its own double.
pub trait PrepareStore {
    /// FR-017, N11: whose data the live store holds, if any, read as the preview read it
    /// (`meep_core::restore::LiveStore`).
    fn live_account(&self) -> Result<LiveAccount, Error>;
    /// N11: the live store's change-log head, read as the preview read it (`meep_core::restore::LiveStore`).
    fn live_head(&self, compared_at: Option<u64>) -> Result<LiveHead, Error>;
    /// The live store's id: the restore's old store.
    fn live_store_id(&self) -> Result<StoreId, Error>;
    /// Whether the start-up check found the live store damaged, so it is open read-only (D197).
    fn live_failed_check(&self) -> bool;
    /// P2 (V6): checkpoint the live store, truncating its write-ahead log, and close it. A damaged one is
    /// only closed: its log is part of the owner's data.
    fn close_live(&mut self) -> Result<(), Error>;
    /// P4: the staged store in `folder`, with `store_id` and `account`, of the version `from` needs, and its key
    /// slots for `keys`.
    fn create_staged(
        &mut self,
        folder: &Path,
        store_id: StoreId,
        account: AccountId,
        from: RestoredFrom,
        keys: &NewKeys,
    ) -> Result<(), Error>;
    /// P5: one transaction of the staged store; `fill` hands its sink to the import. Nothing is kept
    /// unless `fill` succeeds.
    fn fill_staged(&mut self, from: RestoredFrom, fill: &mut Fill<'_>) -> Result<(), Error>;
    /// P5: the staged store's history verified from its genesis entry (DL35).
    fn verify_staged(&mut self) -> Result<(), Error>;
    /// P5, R7 (XDL11): the staged store compared with what `import` handed it.
    fn compare_staged(&mut self, import: &dyn RestoreImport) -> Result<(), Error>;
    /// P5: checkpoint and close the staged store.
    fn close_staged(&mut self) -> Result<(), Error>;
    /// Before a rollback: close the staged store if it is open, so its files can be removed.
    fn discard_staged(&mut self);
}

/// The keys of a restore's new store (D155 a): a new data key, keychain key and recovery key.
pub struct NewKeys {
    pub(crate) data_key: DataKey,
    pub(crate) keychain_key: KeychainKey,
    pub(crate) recovery_key: RecoveryKey,
}

impl NewKeys {
    fn generate() -> NewKeys {
        NewKeys {
            data_key: DataKey::from_bytes(rand::random()),
            keychain_key: KeychainKey::from_bytes(rand::random()),
            recovery_key: RecoveryKey::generate(),
        }
    }
}

/// The ports prepare runs over.
pub struct Ports<'a> {
    pub fs: &'a dyn RestoreFs,
    pub keys: &'a dyn KeyStore,
    pub space: &'a dyn FreeSpace,
}

/// A prepare that reached Staged: its record and the new store's recovery key.
pub struct Staged {
    pub record: RestoreRecord,
    pub recovery_key: RecoveryKey,
    /// What the restore of a rescue backup repeats (FR-030).
    pub rescue: Option<RescueNotice>,
}

/// How the in-call rollback of a restore that did not go ahead ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undo {
    /// Everything the restore made is gone, and the live store's files are as they were.
    Finished,
    /// A step failed. The restore's record stays, and the next start finishes the rollback (N10).
    Unfinished,
    /// The files, or the record, are not what the restore recorded, so no later start can finish it either.
    Contradicted,
    /// The restore's record could not be read after a step failed, so nothing more was done: Meep cannot tell
    /// whether the restore had already committed (#228).
    Unknown,
}

impl Undo {
    /// What the rollback answered.
    pub(crate) fn of(rollback: &Result<Undone, Error>) -> Undo {
        match rollback {
            Ok(_) => Undo::Finished,
            Err(Error::RestoreInconsistent) => Undo::Contradicted,
            Err(_) => Undo::Unfinished,
        }
    }
}

/// A prepare that did not: why, and how its rollback ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub reason: Error,
    pub undo: Undo,
}

impl Failed {
    fn untouched(reason: Error) -> Failed {
        Failed {
            reason,
            undo: Undo::Finished,
        }
    }

    /// Whether everything the restore made is gone.
    pub fn undone(&self) -> bool {
        self.undo == Undo::Finished
    }
}

/// What P1 found.
struct Preflight {
    next_generation: u64,
    carried: Vec<StoreId>,
    free_before: u64,
}

/// What P2 read and chose.
struct Ids {
    computer: ComputerId,
    old: StoreId,
    new: StoreId,
}

fn io_failed(e: &io::Error) -> Error {
    Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// Prepare a restore over `ports` and `store`, in the store folder `dir`: P1 to P6. The model check's
/// entry; the shell's is `restore_prepare`.
pub fn prepare_staged(
    ports: &Ports<'_>,
    store: &mut dyn PrepareStore,
    import: &mut dyn RestoreImport,
    dir: &Path,
    pin: &PreviewPin,
    confirm: &ReplaceConfirmation,
) -> Result<Staged, Failed> {
    let preflight = preflight(ports, store, dir, pin, confirm).map_err(Failed::untouched)?;
    let ids = identify(ports, store, pin).map_err(Failed::untouched)?;
    let log = close_live(ports.fs, store, dir).map_err(Failed::untouched)?;
    // A file that cannot be read cannot be kept exactly (M13, D197); nothing is written yet.
    let old_files = hash_store(ports.fs, dir)
        .map(|files| Hashes { log, ..files })
        .map_err(|_| Failed::untouched(Error::RestoreNoSafetyCopy))?;
    let mut record = RestoreRecord {
        generation: preflight.next_generation,
        phase: Phase::Prepared,
        old_store_id: ids.old,
        new_store_id: ids.new,
        old_files,
        staged_files: None,
        computer_id: ids.computer,
        adopted_by_recovery_key: false,
        keychain_pending: preflight.carried,
        safety: None,
    };
    match stage(
        ports,
        store,
        import,
        dir,
        pin,
        &mut record,
        preflight.free_before,
    ) {
        Ok((recovery_key, rescue)) => Ok(Staged {
            record,
            recovery_key,
            rescue,
        }),
        Err(reason) => Err(roll_back_in_call(ports, store, dir, &record, reason)),
    }
}

/// P1: the pre-flight. Every refusal here touches nothing; only a Done record's keychain work is
/// retried, last, once every check has passed (V2 carries what still fails).
fn preflight(
    ports: &Ports<'_>,
    store: &dyn PrepareStore,
    dir: &Path,
    pin: &PreviewPin,
    confirm: &ReplaceConfirmation,
) -> Result<Preflight, Error> {
    let found = record::read_highest(ports.fs, dir)?;
    let observed = observe(ports.fs, dir, &found)?;
    let (computer, keychain) = match ports.keys.computer_id() {
        Ok(Some(id)) => (ComputerIdRead::Found(id), KeychainState::Available),
        Ok(None) => (ComputerIdRead::Missing, KeychainState::Available),
        Err(_) => (ComputerIdRead::Missing, KeychainState::Unavailable),
    };
    let action = route(&found, &observed, computer, keychain);
    let done = match (action, &found) {
        (Action::OpenNormally, RecordRead::None) => None,
        (Action::FinishDone, RecordRead::Valid(r)) => Some(r),
        // D3: another computer's Done record stays untouched; that computer finishes it.
        (Action::OpenNormally, RecordRead::Valid(_)) => return Err(Error::RestoreOtherComputer),
        (Action::LeaveStrayFolder { folder }, _) => return Err(Error::RestoreLeftovers { folder }),
        (Action::RefuseOldStranded { folder }, _) => {
            return Err(Error::RestoreOldStranded { folder });
        }
        (Action::RefuseRecordUnreadable, _) => return Err(Error::RestoreRecordUnreadable),
        (Action::RefuseTooNew, _) => return Err(Error::RestoreTooNew),
        (Action::RefuseOtherComputer, _) => return Err(Error::RestoreOtherComputer),
        // The last restore's tidying is still to finish, and the store is open read-only until then (Z5).
        (Action::RollForward, _) => return Err(Error::StoreReadOnly),
        _ => return Err(Error::RestoreInconsistent),
    };
    if let Some(folder) = leftover(&observed) {
        return Err(Error::RestoreLeftovers { folder });
    }
    // The generation the Done record may be rewritten at (one up) is checked now, before anything is
    // written; the restore's own record goes above wherever the cleanup leaves it.
    let after_done = match done {
        Some(r) => r
            .generation
            .checked_add(1)
            .ok_or(Error::RestoreInconsistent)?,
        None => 1,
    };
    if !path_fits(dir, after_done) {
        return Err(Error::RestorePathTooLong);
    }
    confirmation_covers(store.live_account()?, pin, confirm)?;
    let free_before = space::free(ports.space, dir)?;
    let margin = D168_MARGIN.bytes(free_before);
    space::ensure(free_before, 0, pin.known_data_bytes, margin)?;
    let (next_generation, carried) = match done {
        Some(r) => match rollback::finish_done(ports.fs, dir, ports.keys, r)? {
            Undone::Clean => (after_done, Vec::new()),
            Undone::KeychainPending { generation, left } => (
                generation
                    .checked_add(1)
                    .ok_or(Error::RestoreInconsistent)?,
                left,
            ),
        },
        None => (after_done, Vec::new()),
    };
    if !path_fits(dir, next_generation) {
        return Err(Error::RestorePathTooLong);
    }
    Ok(Preflight {
        next_generation,
        carried,
        free_before,
    })
}

/// P1: whether the owner's confirmation covers the data the live store holds now, `live`. Any data needs
/// "Replace everything" (DL18), and the words typed twice on another preview are not typed on this one. Data of another account than the preview showed is a store that changed
/// since (N11). A backup of another account than the data's needs the words typed twice (D167 C1 b).
fn confirmation_covers(
    live: LiveAccount,
    pin: &PreviewPin,
    confirm: &ReplaceConfirmation,
) -> Result<(), Error> {
    if live.holds_data() && !confirm.replaces_everything(pin) {
        return Err(Error::RestoreNeedsReplaceEverything);
    }
    if live != pin.live_account {
        return Err(Error::RestoreStoreChanged);
    }
    if live.is_other_than(pin.account_id) && !confirm.replaces_another_account(pin) {
        return Err(Error::RestoreOtherAccount);
    }
    Ok(())
}

/// The first restore folder beside the store, which blocks a new restore (N4, Rev 3 R7).
fn leftover(observed: &Observed) -> Option<RestoreFolder> {
    if observed.old.is_some() {
        Some(RestoreFolder::Old)
    } else if observed.staging.is_some() {
        Some(RestoreFolder::Staging)
    } else {
        None
    }
}

/// N17: whether every name the restore makes in `dir` fits the platform's path limit.
fn path_fits(dir: &Path, next_generation: u64) -> bool {
    let record_tmp = [
        RECORD_PREFIX,
        &next_generation.saturating_add(1).to_string(),
        TMP_SUFFIX,
    ]
    .concat();
    let longest = LONGEST_NAMES
        .iter()
        .map(|name| name.len())
        .chain(std::iter::once(record_tmp.len()))
        .max()
        .unwrap_or(0);
    path_units(dir).saturating_add(1).saturating_add(longest) <= MAX_PATH_UNITS
}

/// A path's length in the platform's units: UTF-16 units on Windows, bytes elsewhere.
#[cfg(windows)]
fn path_units(dir: &Path) -> usize {
    use std::os::windows::ffi::OsStrExt;
    dir.as_os_str().encode_wide().count()
}

#[cfg(not(windows))]
fn path_units(dir: &Path) -> usize {
    dir.as_os_str().len()
}

/// P2: this computer's id read back (X4 c), the live store's head against the preview's (N11), and the
/// new store id chosen first (N5). A store that could be read at the preview and cannot now, or the other
/// way round, has changed too (D197). Nothing is written.
fn identify(ports: &Ports<'_>, store: &dyn PrepareStore, pin: &PreviewPin) -> Result<Ids, Error> {
    let computer = match ports.keys.computer_id() {
        Ok(Some(id)) => id,
        Ok(None) | Err(_) => return Err(Error::RestoreNoComputerId),
    };
    if store.live_head(pin.compared_at)? != pin.head_seq {
        return Err(Error::RestoreStoreChanged);
    }
    Ok(Ids {
        computer,
        old: store.live_store_id()?,
        new: StoreId::new(),
    })
}

/// P2 (V6, R3): close the live store; a write-ahead log left with anything in it refuses. A damaged
/// store's log is part of the owner's data instead (D197): its SHA-256, to be set aside with the store.
fn close_live(
    fs: &dyn RestoreFs,
    store: &mut dyn PrepareStore,
    dir: &Path,
) -> Result<Option<[u8; 32]>, Error> {
    let damaged = store.live_failed_check();
    store.close_live()?;
    let log = dir.join(LOG_FILE);
    let wal = match fs.len(&log) {
        Ok(len) => len,
        Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
        Err(_) => return Err(Error::RestoreNoSafetyCopy),
    };
    if wal > 0 && damaged {
        return fs
            .sha256(&log)
            .map(Some)
            .map_err(|_| Error::RestoreNoSafetyCopy);
    }
    if wal > 0 {
        return Err(Error::RestoreStoreBusy);
    }
    Ok(None)
}

/// The SHA-256 of a closed store's two files in `folder`. Its log is never among them (V6, N7).
fn hash_store(fs: &dyn RestoreFs, folder: &Path) -> Result<Hashes, Error> {
    let hash = |name: &str| fs.sha256(&folder.join(name)).map_err(|e| io_failed(&e));
    Ok(Hashes {
        db: hash(DB_FILE)?,
        keys: hash(KEYS_FILE)?,
        log: None,
    })
}

/// A crash-test point (PLAN-18); an injected error is a store failure with its I/O kind.
fn failpoint(name: &str) -> Result<(), Error> {
    shred::failpoint(name)
}

/// P3 to P6. Any `Err` is rolled back by the caller.
fn stage(
    ports: &Ports<'_>,
    store: &mut dyn PrepareStore,
    import: &mut dyn RestoreImport,
    dir: &Path,
    pin: &PreviewPin,
    record: &mut RestoreRecord,
    free_before: u64,
) -> Result<(RecoveryKey, Option<RescueNotice>), Error> {
    let fs = ports.fs;
    // P3.
    record::write_next(fs, dir, record)?;
    failpoint("restore.record.prepared")?;
    // P4.
    let staging = folder_path(dir, RestoreFolder::Staging);
    fs.create_dir(&staging).map_err(|e| io_failed(&e))?;
    fs.flush_dir(dir).map_err(|e| io_failed(&e))?;
    probe_links(fs, &staging)?;
    let keys = NewKeys::generate();
    store.create_staged(
        &staging,
        record.new_store_id,
        pin.account_id,
        pin.restored_from,
        &keys,
    )?;
    // D198: both ids listed, durably, before the new entry exists.
    restored_keys::add(fs, dir, &[record.old_store_id, record.new_store_id])?;
    failpoint("restore.restored_keys.listed")?;
    ports.keys.set(&record.new_store_id, &keys.keychain_key)?;
    failpoint("restore.keychain.set")?;
    // P5: one pass, whose whole-file hash must be the preview's.
    let mut rescue = None;
    store.fill_staged(pin.restored_from, &mut |sink, old_history| {
        let imported = import.import(sink, old_history)?;
        if imported.archive_sha256 != pin.archive_sha256 {
            return Err(Error::RestoreBackupChanged);
        }
        if imported.store.account_id != pin.account_id {
            return Err(Error::RestoreBackupChanged);
        }
        rescue = imported.rescue;
        Ok(())
    })?;
    failpoint("restore.staged.filled")?;
    store.verify_staged()?;
    store.compare_staged(import)?;
    failpoint("restore.staged.compared")?;
    store.close_staged()?;
    no_side_files(fs, &staging)?;
    failpoint("restore.staged.closed")?;
    // P6.
    let staged = hash_store(fs, &staging)?;
    let staged_bytes = staged_size(fs, &staging)?;
    let free_now = space::free(ports.space, dir)?;
    space::ensure(
        free_now,
        staged_bytes,
        staged_bytes,
        D168_MARGIN.bytes(free_before),
    )?;
    record.generation = record
        .generation
        .checked_add(1)
        .ok_or(Error::RestoreInconsistent)?;
    record.phase = Phase::Staged;
    record.staged_files = Some(staged);
    record::write_next(fs, dir, record)?;
    failpoint("restore.record.staged")?;
    Ok((keys.recovery_key, rescue))
}

/// X10: hard links in the store folder's volume, probed inside `restore.staging/` before anything is
/// moved: `link-probe` is made, linked as `link-probe.2`, and both names are removed by name.
fn probe_links(fs: &dyn RestoreFs, staging: &Path) -> Result<(), Error> {
    let first = staging.join(LINK_PROBE);
    let second = staging.join(LINK_PROBE_2);
    fs.write_new(&first, &[]).map_err(|e| io_failed(&e))?;
    let linked = fs.rename_no_replace(&first, &second);
    let removed = fs
        .remove_file(&second)
        .and_then(|()| fs.remove_file(&first))
        .and_then(|()| fs.flush_dir(staging));
    match linked {
        Err(e) if meep_durable::links_unsupported(&e) => Err(Error::RestoreNoHardLinks),
        Err(e) => Err(io_failed(&e)),
        // A folder that does not flush now would not at the swap either.
        Ok(moved) if !moved.flushed => Err(Error::StoreFailed { cause: Cause::None }),
        Ok(_) => removed.map_err(|e| io_failed(&e)),
    }
}

/// N7, I38: the closed staged store left no side file.
fn no_side_files(fs: &dyn RestoreFs, staging: &Path) -> Result<(), Error> {
    let names = fs.list(staging).map_err(|e| io_failed(&e))?;
    if names.iter().any(|n| SIDE_FILES.contains(&n.as_str())) {
        return Err(Error::RestoreStoreBusy);
    }
    Ok(())
}

/// The staged store's size: its two files.
fn staged_size(fs: &dyn RestoreFs, staging: &Path) -> Result<u64, Error> {
    let len = |name: &str| fs.len(&staging.join(name)).map_err(|e| io_failed(&e));
    Ok(len(DB_FILE)?.saturating_add(len(KEYS_FILE)?))
}

/// The in-call rollback (before Swapping): the staged store closed, then everything prepare made
/// undone from the record on disk. A rollback that cannot finish leaves the record for the next start.
fn roll_back_in_call(
    ports: &Ports<'_>,
    store: &mut dyn PrepareStore,
    dir: &Path,
    ours: &RestoreRecord,
    reason: Error,
) -> Failed {
    store.discard_staged();
    // P3 never gave the record its name: only its temporary file can be there, removed by its name.
    let only_temporary = || {
        let tmp = dir.join(record::tmp_name(ours.generation));
        if ports.fs.remove_file(&tmp).is_ok() && ports.fs.flush_dir(dir).is_ok() {
            Undo::Finished
        } else {
            Undo::Unfinished
        }
    };
    let undo = match record::read_highest(ports.fs, dir) {
        Ok(RecordRead::None) => only_temporary(),
        Ok(RecordRead::Valid(r)) if r.new_store_id == ours.new_store_id => {
            Undo::of(&rollback::undo_prepare(ports.fs, dir, ports.keys, &r))
        }
        // An earlier restore's Done record, whose keychain work is still to do, stays for the next start.
        Ok(RecordRead::Valid(r)) if r.generation < ours.generation => only_temporary(),
        Ok(RecordRead::Unreadable) => Undo::Unknown,
        Ok(_) => Undo::Contradicted,
        Err(_) => Undo::Unfinished,
    };
    Failed { reason, undo }
}

/// Why a restore did not go ahead (W4, N10): the reason, and the live store opened again through the
/// normal start path, or `None` when the rollback did not finish; `undo` says whether the next start can
/// finish it (the owner is told to restart Meep: `message`, `restore-not-undone`).
pub struct RestoreRefusal {
    pub reason: Error,
    pub undo: Undo,
    pub reopened: Option<Result<OpenStore, Refusal>>,
    /// `restore-key-not-used`, when the new recovery key had been shown and everything is undone (N19).
    pub key_not_used: Option<OwnerMessage>,
}

/// What the owner is told when a restore's own undo did not finish, so the store was not opened again.
fn not_undone_message(undo: Undo) -> Option<OwnerMessage> {
    match undo {
        Undo::Contradicted => Error::RestoreInconsistent.message(),
        Undo::Unknown => Error::RestoreRecordUnreadable.message(),
        Undo::Finished | Undo::Unfinished => Some(OwnerMessage {
            id: MessageId::RestoreNotUndone,
            args: Vec::new(),
        }),
    }
}

/// What the owner is told when everything is undone and the store is open again, `read_only` while an earlier
/// restore is still to finish. A reason whose own text says that the store could not be read or opened, that its
/// history does not verify, or that Meep has stopped at files that do not match, is untrue by then: it came from
/// the restore's own files. So is "read-only" once the store opened writable. The owner is then told that nothing
/// was saved or changed, and to try again.
fn undone_message(reason: &Error, read_only: bool) -> Option<OwnerMessage> {
    let nothing_saved = |cause| Error::StoreFailed { cause }.message();
    match reason {
        Error::StoreOpenFailed { cause } => nothing_saved(*cause),
        Error::RestoreInconsistent
        | Error::StoreKeyRejected
        | Error::StoreMissing
        | Error::ChainBroken { .. } => nothing_saved(Cause::None),
        Error::StoreReadOnly if !read_only => nothing_saved(Cause::None),
        other => other.message(),
    }
}

impl RestoreRefusal {
    /// The refusal of a restore that `failed`. Its line is in the log of the store that was opened again
    /// (`startup::reopen`); where no store was, the undo is unfinished and its code goes to standard error
    /// (contracts/logging.md, "Failed actions").
    pub(super) fn of(
        failed: Failed,
        reopened: Option<Result<OpenStore, Refusal>>,
        key_not_used: Option<OwnerMessage>,
    ) -> RestoreRefusal {
        if reopened.is_none() {
            log::last_resort((&failed.reason).into());
        }
        RestoreRefusal {
            reason: failed.reason,
            undo: failed.undo,
            reopened,
            key_not_used,
        }
    }

    /// The refusal of a restore that has no lock to open the store again with.
    pub(super) fn not_reopened(reason: Error) -> RestoreRefusal {
        let undo = Undo::Unfinished;
        RestoreRefusal::of(Failed { reason, undo }, None, None)
    }

    /// The owner message for this refusal. When the store was not opened again, because the
    /// restore's own undo could not finish (N10), that is what the owner is told
    /// (`restore-not-undone`), never the reason's "nothing was changed, try again" (the desk's
    /// condition on #159). When the files no longer match the record, that message's "unchanged" and its
    /// promise that the next start finishes would both be untrue, so the owner is told what the next start
    /// will say too (`restore-inconsistent`, D199). When the restore's record could not be read, Meep cannot
    /// tell whether the restore had committed, so the owner is told just that (`restore-record-unreadable`,
    /// #228). When the store was opened again but its start refused,
    /// that start's own message; otherwise the reason's.
    pub fn message(&self) -> Option<OwnerMessage> {
        match &self.reopened {
            None => not_undone_message(self.undo),
            Some(Err(refusal)) => Some(refusal.message()),
            Some(Ok(open)) => undone_message(&self.reason, open.restore_finish_pending()),
        }
    }
}

impl fmt::Debug for RestoreRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reopened = self.reopened.as_ref().map(|r| r.as_ref().err());
        f.debug_struct("RestoreRefusal")
            .field("reason", &self.reason)
            .field("undo", &self.undo)
            .field("reopened_refusal", &reopened)
            .finish()
    }
}

/// Prepare a restore of the archive `import` reads into the store `records` holds (directive 7c2b
/// section 3). `records` is consumed and its lock kept; `pin` is what the confirmed preview pinned;
/// `confirm` is the owner's "Replace everything", typed twice for another account's backup;
/// `space` reads the volume's free space (D168). On success the new store is staged and recorded, and `Prepared` holds the new recovery key to show once.
/// The refusal is large because it hands back the opened store itself (W4); it is made once per restore.
#[allow(clippy::result_large_err)]
pub fn restore_prepare<'a>(
    records: Records,
    key_store: &'a dyn KeyStore,
    import: &mut dyn RestoreImport,
    pin: &PreviewPin,
    confirm: ReplaceConfirmation,
    clock: Arc<dyn Clock>,
    space: &dyn FreeSpace,
) -> Result<Prepared<'a>, RestoreRefusal> {
    restore_prepare_with(
        &STD_FS, records, key_store, import, pin, confirm, clock, space,
    )
}

/// `restore_prepare` over the file-system port `fs`, so a test can watch every file operation.
#[allow(clippy::too_many_arguments, clippy::result_large_err)]
pub fn restore_prepare_with<'a>(
    fs: &'a dyn RestoreFs,
    records: Records,
    key_store: &'a dyn KeyStore,
    import: &mut dyn RestoreImport,
    pin: &PreviewPin,
    confirm: ReplaceConfirmation,
    clock: Arc<dyn Clock>,
    space: &dyn FreeSpace,
) -> Result<Prepared<'a>, RestoreRefusal> {
    let mut store =
        SqlitePrepare::new(records, clock.clone()).map_err(RestoreRefusal::not_reopened)?;
    let dir = store.dir().to_path_buf();
    let ports = Ports {
        fs,
        keys: key_store,
        space,
    };
    // Q7: the safety copy is named for this second (P2's clock); a folder of that name already there (the
    // clock set back) refuses, touching nothing, rather than adding a suffix.
    let stamp = super::commit::utc_stamp(clock.now());
    let copy = dir.join(super::commit::SAFETY_DIR).join(&stamp);
    let prepared = match fs.list(&copy) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            prepare_staged(&ports, &mut store, import, &dir, pin, &confirm)
        }
        Ok(_) => Err(Failed::untouched(Error::RestoreSafetyFolderExists)),
        Err(e) => Err(Failed::untouched(io_failed(&e))),
    };
    let lock = store.into_lock();
    match prepared {
        Ok(staged) => Ok(Prepared {
            fs,
            keys: key_store,
            clock,
            dir,
            lock: Some(lock),
            record: staged.record,
            recovery_key: staged.recovery_key,
            rescue: staged.rescue,
            shown: Cell::new(false),
            stamp,
        }),
        Err(failed) => {
            let reopened = failed
                .undone()
                .then(|| reopen(&dir, key_store, clock.as_ref(), lock, Some(&failed.reason)));
            Err(RestoreRefusal::of(failed, reopened, None))
        }
    }
}

/// A restore prepared and recorded as Staged, holding the store's lock and the new recovery key
/// (D155 a). The shell shows the key once, the owner types it back (D165), then commit (7c2b3). A
/// `Prepared` that is cancelled, or dropped unused, rolls back (N14).
pub struct Prepared<'a> {
    fs: &'a dyn RestoreFs,
    keys: &'a dyn KeyStore,
    clock: Arc<dyn Clock>,
    dir: PathBuf,
    /// `None` once cancelled.
    lock: Option<StoreLock>,
    record: RestoreRecord,
    recovery_key: RecoveryKey,
    rescue: Option<RescueNotice>,
    shown: Cell<bool>,
    /// The safety copy's name, `YYYYMMDDTHHMMSSZ` from the clock at prepare (Q7).
    stamp: String,
}

/// What commit takes over from a `Prepared` (7c2b3): its ports, folder, lock, record and the safety
/// copy's name. Taking them leaves the `Prepared` without its lock, so its `Drop` does nothing.
pub(super) struct Parts<'a> {
    pub fs: &'a dyn RestoreFs,
    pub keys: &'a dyn KeyStore,
    pub clock: Arc<dyn Clock>,
    pub dir: PathBuf,
    pub lock: Option<StoreLock>,
    pub record: RestoreRecord,
    pub stamp: String,
    pub rescue: Option<RescueNotice>,
    /// `restore-key-not-used`, when the new key has been shown: for the owner if commit undoes it all.
    pub key_not_used: Option<OwnerMessage>,
}

/// What a cancel left (N14, N19): how the undo ended; the live store opened again, or `None` when the undo
/// did not finish (its record stays, and the next start finishes); and, when everything is undone and the new
/// key had been shown, `restore-key-not-used` naming it, so the owner can discard it.
pub struct Cancelled {
    pub undo: Undo,
    pub reopened: Option<Result<OpenStore, Refusal>>,
    pub key_not_used: Option<OwnerMessage>,
}

impl Cancelled {
    /// Why the store is not open, if it is not: the undo did not finish, or the store's own refusal.
    pub fn message(&self) -> Option<OwnerMessage> {
        match &self.reopened {
            None => not_undone_message(self.undo),
            Some(Err(refusal)) => Some(refusal.message()),
            Some(Ok(_)) => None,
        }
    }
}

impl fmt::Debug for Prepared<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prepared")
            .field("record", &self.record)
            .finish_non_exhaustive()
    }
}

impl<'a> Prepared<'a> {
    /// The new recovery key, to be shown once (D155 a). Showing it is remembered: a rollback after it
    /// says the key was not used (N19).
    pub fn recovery_key(&self) -> &RecoveryKey {
        self.shown.set(true);
        &self.recovery_key
    }

    /// D165: the owner types the key back. A match gives the confirmation commit needs; a mismatch names
    /// the first group that differs.
    pub fn confirm_recovery_key(&self, typed: &str) -> Result<KeyConfirmed, KeyMismatch> {
        confirm::compare(&self.recovery_key, typed)?;
        Ok(KeyConfirmed {
            key_id: self.recovery_key.key_id(),
            new_store_id: self.record.new_store_id,
        })
    }

    /// Whether `confirmed` is this restore's: its key and its new store (Q6). Commit (7c2b3) refuses any
    /// other with `RestoreKeyNotConfirmed`.
    pub fn check_confirmed(&self, confirmed: &KeyConfirmed) -> Result<(), Error> {
        let ours = confirmed.key_id == self.recovery_key.key_id()
            && confirmed.new_store_id == self.record.new_store_id;
        if !ours {
            return Err(Error::RestoreKeyNotConfirmed);
        }
        Ok(())
    }

    /// The restore's record, phase Staged.
    pub fn record(&self) -> &RestoreRecord {
        &self.record
    }

    /// What the owner is told again of a rescue backup before the restore goes on (FR-030).
    pub fn rescue(&self) -> Option<&RescueNotice> {
        self.rescue.as_ref()
    }

    /// The safety copy's folder this restore will make, `safety/<UTC>` (Q7).
    pub fn safety_folder(&self) -> String {
        super::commit::safety_folder(&self.stamp)
    }

    /// Hand this restore to commit: `None` once cancelled.
    pub(super) fn into_parts(mut self) -> Option<Parts<'a>> {
        let lock = self.lock.take()?;
        Some(Parts {
            fs: self.fs,
            keys: self.keys,
            clock: self.clock.clone(),
            dir: self.dir.clone(),
            lock: Some(lock),
            record: self.record.clone(),
            stamp: self.stamp.clone(),
            rescue: self.rescue.clone(),
            key_not_used: self.key_not_used(),
        })
    }

    /// Roll the restore back and open the live store again (N14, W4).
    pub fn cancel(mut self) -> Cancelled {
        let undo = self.undo();
        let undone = undo == Undo::Finished;
        let lock = self.lock.take().filter(|_| undone);
        Cancelled {
            undo,
            reopened: lock
                .map(|lock| reopen(&self.dir, self.keys, self.clock.as_ref(), lock, None)),
            key_not_used: self.key_not_used().filter(|_| undone),
        }
    }

    /// N19: `restore-key-not-used` with the key's ID, once the key was shown.
    fn key_not_used(&self) -> Option<OwnerMessage> {
        self.shown.get().then(|| OwnerMessage {
            id: MessageId::RestoreKeyNotUsed,
            args: vec![("key_id", self.recovery_key.key_id().to_string())],
        })
    }

    /// Undo this restore from its record on disk.
    fn undo(&self) -> Undo {
        match record::read_highest(self.fs, &self.dir) {
            Ok(RecordRead::Valid(r)) if r.new_store_id == self.record.new_store_id => {
                Undo::of(&rollback::undo_prepare(self.fs, &self.dir, self.keys, &r))
            }
            Ok(RecordRead::Unreadable) => Undo::Unknown,
            Ok(_) => Undo::Contradicted,
            Err(_) => Undo::Unfinished,
        }
    }
}

/// N14: a `Prepared` dropped without commit or cancel rolls back, best effort; a rollback that fails
/// leaves the record, and the next start rolls back.
impl Drop for Prepared<'_> {
    fn drop(&mut self) {
        if self.lock.is_some() {
            let _ = self.undo();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LONGEST_NAMES, MAX_PATH_UNITS, RestoreRefusal, Undo, path_fits, undone_message};
    use meep_core::errors::{Cause, Error};
    use meep_core::messages::MessageId;
    use std::path::PathBuf;

    /// The desk's condition on #159 (D185, D188; break NU1): a refusal whose own undo could not finish
    /// leaves the store unopened, so the owner is told so by name, never shown the reason's "nothing
    /// was changed, try again" while the data cannot be opened. One whose files no longer match the record
    /// (break NU2) is told that instead: no later start can finish it (D199). One whose record could not be
    /// read (break NU4) is told just that: Meep cannot tell whether the restore had committed (#228).
    #[test]
    fn a_refusal_that_could_not_reopen_says_so() {
        for reason in [
            Error::RestoreNoSpace { needed: 1 },
            Error::RestoreInconsistent,
            Error::RestoreStoreChanged,
        ] {
            for (undo, told) in [
                (Undo::Unfinished, MessageId::RestoreNotUndone),
                (Undo::Contradicted, MessageId::RestoreInconsistent),
                (Undo::Unknown, MessageId::RestoreRecordUnreadable),
            ] {
                let refusal = RestoreRefusal {
                    reason: reason.clone(),
                    undo,
                    reopened: None,
                    key_not_used: None,
                };
                let message = refusal.message().expect("a message");
                assert_eq!(message.id, told, "{reason:?}");
                assert!(message.args.is_empty());
            }
        }
    }

    /// The independent review of #215, F6 and F12 (break UM1): everything is undone and the store is open, so
    /// no reason is told as a data file that cannot be read, nor as a stop at files that do not match.
    #[test]
    fn an_undone_restore_never_says_the_open_store_cannot_be_read() {
        let unread = Error::StoreOpenFailed { cause: Cause::None };
        for (reason, read_only, told) in [
            (unread, false, MessageId::SaveFailed),
            (Error::RestoreInconsistent, false, MessageId::SaveFailed),
            (Error::StoreKeyRejected, false, MessageId::SaveFailed),
            (Error::StoreMissing, false, MessageId::SaveFailed),
            (
                Error::ChainBroken { first_seq: 2 },
                false,
                MessageId::SaveFailed,
            ),
            (Error::StoreReadOnly, false, MessageId::SaveFailed),
            (Error::StoreReadOnly, true, MessageId::StoreReadOnly),
            (
                Error::RestoreStoreChanged,
                false,
                MessageId::RestoreStoreChanged,
            ),
        ] {
            let message = undone_message(&reason, read_only).expect("a message");
            assert_eq!(message.id, told, "{reason:?}");
        }
    }

    /// N17 (break: the limit not checked): a store folder whose path leaves room for the longest name
    /// fits; one unit longer does not.
    #[test]
    fn every_name_must_fit_the_platform_path_limit() {
        let longest = LONGEST_NAMES.iter().map(|n| n.len()).max().unwrap_or(0);
        let room = MAX_PATH_UNITS - 1 - longest;
        let at = |len: usize| PathBuf::from("a".repeat(len));
        assert!(path_fits(&at(room), 1));
        assert!(!path_fits(&at(room + 1), 1));
    }

    /// N17, D197, D198 (break PATH2: the list's names not measured): the longest name a restore now makes
    /// is a store id in `restored-keys/`: that folder's 13 characters, a separator and the id's 36. A store
    /// folder with room for exactly those 50 fits; one unit longer does not.
    #[test]
    fn a_listed_store_id_is_the_longest_name() {
        let at = |len: usize| PathBuf::from("a".repeat(len));
        assert!(path_fits(&at(MAX_PATH_UNITS - 1 - 50), 1));
        assert!(!path_fits(&at(MAX_PATH_UNITS - 50), 1));
    }
}
