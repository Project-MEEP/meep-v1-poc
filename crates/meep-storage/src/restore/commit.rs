//! `restore_commit`, the second half of a restore (spec 002 T093, T095, T097; directive 7c2b section 4;
//! owner decisions D156 a, D160, D161 S2, D165, D197; WDP-7c Revisions 5 and 6). From a prepare recorded as
//! Staged, with the new recovery key typed back (D165):
//! - **The live files proven again**, before any record or move: every file the record names still has its
//!   recorded hash, so one that changed or became unreadable since prepare is found with nothing moved and
//!   the rollback from Staged finishes in the call (D197, DMG-02).
//! - **Swapping** record; an empty `-wal` removed only if it is still 0 bytes, else "store busy" (R3);
//!   the `-shm` removed by its fixed name (V6).
//! - **C0** `restore.old/` made and flushed; **C1** `store.db` and `store.keys` moved into it, and a
//!   damaged store's pending log with them (D197); **C2**, once no log is left in the store folder, the
//!   staged files moved into it and checked there by hash (N9). Every move is `rename_no_replace` (X3):
//!   never a replacing rename.
//! - **The safety copy** (M13 as amended by D197): `restore.old/` opened `immutable=1` with the old
//!   keychain entry and its checks run (`safety`), which says whether the copy verified; then every file
//!   set aside must still have its recorded hash, or the restore rolls back.
//! - **Committed**, the commit point, naming the safety copy `safety/<UTC>` (Q7), its hashes and whether it
//!   verified. The old store's keychain entry stays while the copy is kept (D161), so it is never pending.
//! - **F-s1** `safety/` and `safety/<UTC>/` made if absent, each parent flushed; the earlier store's
//!   Diagnostic log moved into it from the store folder, where it stays until then (`take_log_along`; the
//!   owner, 2026-12-30), a step that never fails the restore; **F-s2** the old files moved into it
//!   (identified by fixed name and, where both names exist, by hash), and the mark
//!   `did-not-verify` beside a copy that did not verify; **F-s3**
//!   `restore.old/` and `restore.staging/` emptied of their fixed names only (Z9) and removed when empty;
//!   a name outside them stays, with its folder, which the next restore names (V3 b).
//! - **Done**; the store then opens through the normal start, whose `FinishDone` removes the record once
//!   its keychain work is done (Z6, V1).
//!
//! Before Committed any failure rolls back in the call (`rollback::undo`), and the live store opens
//! again (W4). After Committed nothing is rolled back: a failed F-step leaves the Committed record, the
//! new store opens read-only, and the next start finishes (W2, Z5, DL34 (ii)). Start recovery's
//! `RollForward` runs the same F-steps (`roll_forward`). It all runs over ports, so the model check runs
//! this same code over the persistence model. No path here deletes a safety copy (M14).

use super::fs::RestoreFs;
use super::observe::{DB_FILE, KEYS_FILE, LOG_FILE, folder_path};
use super::prepare::{Failed, RestoreRefusal, Undo};
use super::record::{self, Hashes, Phase, RecordRead, RestoreRecord, SafetyCopy};
use super::rollback;
use super::safety::{SafetyVerify, SqliteSafety};
use crate::diagnostic::DIAGNOSTIC_FILE;
use crate::keychain::KeyStore;
use crate::shred;
use crate::startup::{self, OpenStore, Refusal};
use meep_core::errors::{Cause, Error, RestoreFolder};
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::restore::RescueNotice;
use std::io;
use std::path::{Path, PathBuf};

pub use super::confirm::KeyConfirmed;

/// The folder every safety copy is kept in, inside the store folder (D161 S2).
pub const SAFETY_DIR: &str = meep_core::errors::CopyFolder::Safety.name();

/// The empty file beside a safety copy that did not verify (D197), so the mark outlives the restore's
/// record. 7c2c reads it.
pub const DID_NOT_VERIFY: &str = "did-not-verify";

/// The store's write-ahead log and shared-memory files, by their fixed names (V6, Z9).
pub const SIDE_FILES: [&str; 2] = [LOG_FILE, "store.db-shm"];

/// A staged store's two files: it is closed with no side file left (N7).
const STAGED_FILES: [&str; 2] = [DB_FILE, KEYS_FILE];

/// The ports commit runs over.
pub struct CommitPorts<'a> {
    pub fs: &'a dyn RestoreFs,
    pub keys: &'a dyn KeyStore,
    pub verify: &'a dyn SafetyVerify,
}

/// The F-step a commit or a roll forward could not finish; the next start finishes it (W2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupStep {
    /// Making the Committed record durable and removing the older ones, after a step failed just past the
    /// commit point (#228).
    Record,
    /// F-s1: making `safety/<UTC>/`.
    SafetyFolder,
    /// F-s2: moving the old files into it, and marking a copy that did not verify.
    SafetyMove,
    /// F-s3: emptying and removing `restore.old/` and `restore.staging/`.
    Tidy,
    /// Writing the Done record.
    Done,
}

/// What a commit past its commit point left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Committed {
    /// The Done record is written; only keychain work, if any, is left.
    Done(RestoreRecord),
    /// The Committed record stays: `step` failed with `reason`, and the next start finishes.
    CleanupPending {
        record: RestoreRecord,
        step: CleanupStep,
        reason: Error,
    },
}

/// A finished restore (W2): the new store opened, the safety copy's folder, whether that copy verified
/// (D197), and the F-step still to finish, if any. When a step is left, the store opens read-only until
/// the next start finishes it (Z5, DL34 (ii)). This is the owner's one message for the restore: `open`
/// carries no start-up message of its own.
pub struct Restored {
    pub open: Result<OpenStore, Refusal>,
    pub safety_folder: String,
    pub verified: bool,
    pub cleanup_pending: Option<CleanupStep>,
    /// What the owner is told again after the restore of a rescue backup, beside `message` (FR-030).
    pub rescue: Option<RescueNotice>,
}

impl Restored {
    /// `restore-replaced`, or `restore-replaced-unverified` for a copy that did not verify, naming the
    /// safety copy's folder; `restore-finished-read-only` while a step is left (texts Confirmed,
    /// D199). While a step is left and the store did not open, neither is true yet, so the owner is told why
    /// it did not open, as the next start will say (#228).
    pub fn message(&self) -> OwnerMessage {
        match (&self.open, self.cleanup_pending) {
            (_, None) => {}
            (Err(refusal), Some(_)) => return refusal.message(),
            (Ok(_), Some(_)) => {
                return OwnerMessage {
                    id: MessageId::RestoreFinishedReadOnly,
                    args: Vec::new(),
                };
            }
        }
        let id = if self.verified {
            MessageId::RestoreReplaced
        } else {
            MessageId::RestoreReplacedUnverified
        };
        OwnerMessage {
            id,
            args: vec![("folder", self.safety_folder.clone())],
        }
    }
}

fn io_failed(e: &io::Error) -> Error {
    Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// A move whose hard link the volume refused maps to the restore's own refusal (X10).
fn move_failed(e: &io::Error) -> Error {
    if meep_durable::links_unsupported(e) {
        return Error::RestoreNoHardLinks;
    }
    io_failed(e)
}

fn failpoint(name: &str) -> Result<(), Error> {
    shred::failpoint(name)
}

/// `record` as the next generation in `phase`.
fn next(record: &RestoreRecord, phase: Phase) -> Result<RestoreRecord, Error> {
    Ok(RestoreRecord {
        generation: record
            .generation
            .checked_add(1)
            .ok_or(Error::RestoreInconsistent)?,
        phase,
        ..record.clone()
    })
}

/// A file's SHA-256, or `None` when there is no such file.
pub(crate) fn hash_of(fs: &dyn RestoreFs, path: &Path) -> Result<Option<[u8; 32]>, Error> {
    match fs.sha256(path) {
        Ok(h) => Ok(Some(h)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_failed(&e)),
    }
}

/// The length of the write-ahead log in `folder`: 0 when there is none.
fn log_len(fs: &dyn RestoreFs, folder: &Path) -> io::Result<u64> {
    match fs.len(&folder.join(LOG_FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        len => len,
    }
}

/// The SHA-256 of a store's files in `folder`, as a record names them: its log only when it holds anything;
/// `None` when a file every store has is absent.
fn hashes_in(fs: &dyn RestoreFs, folder: &Path) -> Result<Option<Hashes>, Error> {
    let db = hash_of(fs, &folder.join(DB_FILE))?;
    let keys = hash_of(fs, &folder.join(KEYS_FILE))?;
    let log = if log_len(fs, folder).map_err(|e| io_failed(&e))? == 0 {
        None
    } else {
        hash_of(fs, &folder.join(LOG_FILE))?
    };
    Ok(db.zip(keys).map(|(db, keys)| Hashes { db, keys, log }))
}

/// The safety copy's folder for `stamp`, `safety/<UTC>` (Q7).
pub fn safety_folder(stamp: &str) -> String {
    [SAFETY_DIR, "/", stamp].concat()
}

/// The path of a safety copy's folder, from the record's `safety/<UTC>`.
fn safety_path(dir: &Path, folder: &str) -> PathBuf {
    folder
        .split('/')
        .fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// Commit the restore `staged` records (phase Staged) in the store folder `dir`, naming its safety
/// copy for `stamp`. The model check's entry; the shell's is `restore_commit`.
pub fn commit_staged(
    ports: &CommitPorts<'_>,
    dir: &Path,
    staged: &RestoreRecord,
    stamp: &str,
) -> Result<Committed, Failed> {
    if staged.phase != Phase::Staged || staged.staged_files.is_none() {
        return Err(Failed {
            reason: Error::RestoreInconsistent,
            undo: Undo::Unfinished,
        });
    }
    match swap(ports, dir, staged, stamp) {
        Ok(committed) => Ok(finish(ports, dir, committed)),
        Err(reason) => after_failure(ports, dir, staged, reason),
    }
}

/// The steps after the commit point, for a durable Committed record.
fn finish(ports: &CommitPorts<'_>, dir: &Path, committed: RestoreRecord) -> Committed {
    match roll_forward(ports, dir, &committed) {
        Ok(done) => Committed::Done(done),
        Err((step, reason)) => Committed::CleanupPending {
            record: committed,
            step,
            reason,
        },
    }
}

/// Swapping to Committed. After an `Err` the record on disk says how far it came (`after_failure`).
fn swap(
    ports: &CommitPorts<'_>,
    dir: &Path,
    staged: &RestoreRecord,
    stamp: &str,
) -> Result<RestoreRecord, Error> {
    let fs = ports.fs;
    let new_files = staged.staged_files.ok_or(Error::RestoreInconsistent)?;
    // R3: a sound store's log with anything in it is "store busy", not a changed file.
    if staged.old_files.log.is_none() && log_len(fs, dir).is_ok_and(|len| len > 0) {
        return Err(Error::RestoreStoreBusy);
    }
    prove_exact(fs, dir, &staged.old_files)?;
    let swapping = next(staged, Phase::Swapping)?;
    record::write_next(fs, dir, &swapping)?;
    failpoint("restore.record.swapping")?;
    // R3, V6: the log goes only while it is still empty; the shared-memory file by its fixed name. A
    // damaged store's log is set aside with its other files instead (D197).
    if staged.old_files.log.is_none() {
        remove_empty_log(fs, dir)?;
    }
    fs.remove_file(&dir.join(SIDE_FILES[1]))
        .map_err(|e| io_failed(&e))?;
    fs.flush_dir(dir).map_err(|e| io_failed(&e))?;
    // C0.
    let old = folder_path(dir, RestoreFolder::Old);
    fs.create_dir(&old).map_err(|e| io_failed(&e))?;
    fs.flush_dir(dir).map_err(|e| io_failed(&e))?;
    failpoint("restore.old.created")?;
    // C1.
    for (name, _) in staged.old_files.files() {
        set_aside(fs, &dir.join(name), &old.join(name))?;
        failpoint("restore.old.moved")?;
    }
    no_log_left(fs, dir)?;
    // C2, then N9: the new store's files in place, by hash, both stores closed.
    let staging = folder_path(dir, RestoreFolder::Staging);
    for name in STAGED_FILES {
        let moved = fs
            .rename_no_replace(&staging.join(name), &dir.join(name))
            .map_err(|e| move_failed(&e))?;
        // Committed must never outlive a name it relies on. A name left in staging is F-s3's.
        if !moved.flushed {
            return Err(Error::StoreFailed { cause: Cause::None });
        }
        failpoint("restore.new.moved")?;
    }
    if hashes_in(fs, dir)? != Some(new_files) {
        return Err(Error::RestoreInconsistent);
    }
    let verified = safety_copy_verifies(ports, &old, staged);
    prove_exact(fs, &old, &staged.old_files)?;
    failpoint("restore.safety.verified")?;
    // The commit point. The old store's entry is kept while its copy is (D161): never pending.
    let mut committed = next(&swapping, Phase::Committed)?;
    committed.safety = Some(SafetyCopy {
        folder: safety_folder(stamp),
        old_store_id: staged.old_store_id,
        hashes: staged.old_files,
        verified,
    });
    committed
        .keychain_pending
        .retain(|id| *id != staged.old_store_id && *id != staged.new_store_id);
    record::write_next(fs, dir, &committed)?;
    failpoint("restore.record.committed")?;
    Ok(committed)
}

/// R3: the sound live store's write-ahead log, removed only while it is still 0 bytes; one with anything
/// in it is "store busy".
fn remove_empty_log(fs: &dyn RestoreFs, dir: &Path) -> Result<(), Error> {
    let log = dir.join(LOG_FILE);
    match fs.len(&log) {
        Ok(0) => fs.remove_file(&log).map_err(|e| io_failed(&e)),
        Ok(_) => Err(Error::RestoreStoreBusy),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_failed(&e)),
    }
}

/// Move one of the earlier store's files. `Ok` only once its new name is durable and its old name gone:
/// until then the old name may be the only one a power loss keeps, and for the log it is a name the folder's
/// tidying would remove (Z9, D197).
pub(super) fn move_whole(fs: &dyn RestoreFs, from: &Path, to: &Path) -> io::Result<()> {
    let moved = fs.rename_no_replace(from, to)?;
    if moved.source_kept || !moved.flushed {
        return Err(io::Error::other("a move that may not survive a power loss"));
    }
    Ok(())
}

/// C1 for one file. A move that fails keeps no exact copy (D197); a volume without hard links has its own
/// refusal (X10).
fn set_aside(fs: &dyn RestoreFs, from: &Path, to: &Path) -> Result<(), Error> {
    move_whole(fs, from, to).map_err(|e| {
        if meep_durable::links_unsupported(&e) {
            Error::RestoreNoHardLinks
        } else {
            Error::RestoreNoSafetyCopy
        }
    })
}

/// D197: an old log must never stand beside a new store, which SQLite would take it for, so there must be
/// none in the store folder before C2 puts the new `store.db` there.
fn no_log_left(fs: &dyn RestoreFs, dir: &Path) -> Result<(), Error> {
    match fs.len(&dir.join(LOG_FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Ok(_) | Err(_) => Err(Error::RestoreNoSafetyCopy),
    }
}

/// Whether the earlier store set aside in `old` opens with its own keys and passes its checks (Q3). With a
/// log beside it the answer is no: an immutable open ignores the log, so it could not see all of the data
/// (D197).
fn safety_copy_verifies(ports: &CommitPorts<'_>, old: &Path, staged: &RestoreRecord) -> bool {
    staged.old_files.log.is_none() && ports.verify.verify(old, &staged.old_store_id, ports.keys)
}

/// M13 (D197): the earlier store's files in `folder` are exactly the recorded ones, proven by hash. The one
/// place that decides it, asked twice: of the store folder before anything moves, and of `restore.old/`
/// before Committed, which no restore reaches without it.
fn prove_exact(fs: &dyn RestoreFs, folder: &Path, recorded: &Hashes) -> Result<(), Error> {
    match hashes_in(fs, folder) {
        Ok(Some(found)) if found == *recorded => Ok(()),
        Ok(_) | Err(_) => Err(Error::RestoreNoSafetyCopy),
    }
}

/// F-s1 to F-s3, then Done, for a Committed record (directive 7c2b section 4; start recovery's
/// `RollForward`, Z7, V9). Every step is by presence and fixed name, so it can be run again after a
/// crash at any point. On failure, the step and why.
pub fn roll_forward(
    ports: &CommitPorts<'_>,
    dir: &Path,
    committed: &RestoreRecord,
) -> Result<RestoreRecord, (CleanupStep, Error)> {
    let fs = ports.fs;
    let Some(safety) = committed
        .safety
        .as_ref()
        .filter(|_| committed.phase == Phase::Committed)
    else {
        return Err((CleanupStep::SafetyFolder, Error::RestoreInconsistent));
    };
    let at = |step: CleanupStep| move |e: Error| (step, e);
    // F-s1.
    let root = dir.join(SAFETY_DIR);
    let copy = safety_path(dir, &safety.folder);
    ensure_dir(fs, dir, &root).map_err(at(CleanupStep::SafetyFolder))?;
    ensure_dir(fs, &root, &copy).map_err(at(CleanupStep::SafetyFolder))?;
    failpoint("restore.safety.created").map_err(at(CleanupStep::SafetyFolder))?;
    // Before F-s2: when a later step fails, the new store opens, and its first start replaces this log. A log
    // that cannot come along stays where it is, and that start says the gap; the restore goes on.
    let old = folder_path(dir, RestoreFolder::Old);
    let _ = take_log_along(ports, dir, &old, &copy, &safety.old_store_id);
    // F-s2.
    for (name, hash) in safety.hashes.files() {
        move_into_safety(fs, &old, &copy, name, hash).map_err(at(CleanupStep::SafetyMove))?;
        failpoint("restore.safety.moved").map_err(at(CleanupStep::SafetyMove))?;
    }
    if !safety.verified {
        mark_unverified(fs, &copy).map_err(at(CleanupStep::SafetyMove))?;
        failpoint("restore.safety.marked").map_err(at(CleanupStep::SafetyMove))?;
    }
    // F-s3.
    tidy(fs, dir).map_err(at(CleanupStep::Tidy))?;
    // Done.
    let done = next(committed, Phase::Done).map_err(at(CleanupStep::Done))?;
    record::write_next(fs, dir, &done).map_err(at(CleanupStep::Done))?;
    failpoint("restore.record.done").map_err(at(CleanupStep::Done))?;
    Ok(done)
}

/// Make the folder `path` in `parent` if it is not there, and flush `parent` (folder creation is a name
/// operation, V10).
pub(super) fn ensure_dir(fs: &dyn RestoreFs, parent: &Path, path: &Path) -> Result<(), Error> {
    match fs.list(path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs.create_dir(path).map_err(|e| io_failed(&e))?;
        }
        Err(e) => return Err(io_failed(&e)),
    }
    fs.flush_dir(parent).map_err(|e| io_failed(&e))
}

/// Move the earlier store's Diagnostic log from the store folder `dir` into the copy's folder. The record
/// names no hash of it, and by now the log there may be the new store's, from a start that could not finish
/// the restore; so only a log that the earlier store's own key opens goes. Its `store.keys` is in
/// `restore.old/` until F-s2 has moved it.
fn take_log_along(
    ports: &CommitPorts<'_>,
    dir: &Path,
    old: &Path,
    copy: &Path,
    old_store_id: &StoreId,
) -> Result<(), Error> {
    let fs = ports.fs;
    let slots_in = if fs.len(&old.join(KEYS_FILE)).is_ok() {
        old
    } else {
        copy
    };
    let whole = |folder: &Path| {
        ports
            .verify
            .log_is_whole(folder, slots_in, old_store_id, ports.keys)
    };
    let nothing_in_copy = matches!(
        fs.len(&copy.join(DIAGNOSTIC_FILE)),
        Err(e) if e.kind() == io::ErrorKind::NotFound
    );
    // Before anything is hashed: what is no plain file could block the restore for ever.
    if !whole(dir) || !(nothing_in_copy || whole(copy)) {
        return Ok(());
    }
    let Some(hash) = hash_of(fs, &dir.join(DIAGNOSTIC_FILE))? else {
        return Ok(());
    };
    // Tried twice: a move that did not last, or whose old name stayed, leaves both names, and the second
    // try finishes it.
    let once = || move_into_safety(fs, dir, copy, DIAGNOSTIC_FILE, hash);
    once().or_else(|_| once())?;
    failpoint("restore.log.moved")
}

/// One file moved from the folder `old` into the copy's folder by its fixed name (F-s2, V9). Where
/// both names hold it (a move cut short after its link), the name in `old` goes, once both are
/// proven by `hash` (in F-s2 the record's) and the copy's folder is flushed: the move may have been cut
/// short before that flush, and then the name that goes is the only one a power loss keeps (#226). A file
/// in neither place is not a safety copy: refused, never guessed.
fn move_into_safety(
    fs: &dyn RestoreFs,
    old: &Path,
    copy: &Path,
    name: &str,
    hash: [u8; 32],
) -> Result<(), Error> {
    let from = old.join(name);
    let to = copy.join(name);
    match (hash_of(fs, &from)?, hash_of(fs, &to)?) {
        (Some(_), None) => move_whole(fs, &from, &to).map_err(|e| move_failed(&e)),
        (Some(a), Some(b)) if a == hash && b == hash => {
            fs.flush_dir(copy).map_err(|e| io_failed(&e))?;
            fs.remove_file(&from).map_err(|e| io_failed(&e))?;
            fs.flush_dir(old).map_err(|e| io_failed(&e))
        }
        (None, Some(_)) => Ok(()),
        _ => Err(Error::RestoreInconsistent),
    }
}

/// F-s2's mark (D197): the empty file `did-not-verify` in the copy's folder, durable before Done, so it
/// outlives the record. One already there, from a roll forward cut short, is fine.
fn mark_unverified(fs: &dyn RestoreFs, copy: &Path) -> Result<(), Error> {
    match fs.write_new(&copy.join(DID_NOT_VERIFY), &[]) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(io_failed(&e)),
        Ok(()) | Err(_) => {}
    }
    fs.flush_dir(copy).map_err(|e| io_failed(&e))
}

/// F-s3 (Z9, V3 b): `restore.old/`'s side files and `restore.staging/`'s fixed names removed, then each
/// folder removed if empty. A name outside them stays, with its folder.
fn tidy(fs: &dyn RestoreFs, dir: &Path) -> Result<(), Error> {
    let old = folder_path(dir, RestoreFolder::Old);
    match fs.list(&old) {
        Ok(_) => {
            for name in SIDE_FILES {
                fs.remove_file(&old.join(name)).map_err(|e| io_failed(&e))?;
            }
            fs.flush_dir(&old).map_err(|e| io_failed(&e))?;
            rollback::remove_if_empty(fs, dir, &old)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_failed(&e)),
    }
    rollback::remove_staging(fs, dir)
}

/// A step failed with `reason`: go on from the record on disk, read once (W4, #228).
/// - Below Committed, everything is undone; a rollback that cannot finish leaves the record for the next start.
/// - Committed: its name was there before the step failed, so the restore stands. It is made durable first, as
///   a start does: without that, a power loss could bring the Swapping record back after the earlier files
///   have moved on.
/// - A record that cannot be read says neither, so nothing is done and nothing is claimed.
fn after_failure(
    ports: &CommitPorts<'_>,
    dir: &Path,
    ours: &RestoreRecord,
    reason: Error,
) -> Result<Committed, Failed> {
    let undo = match record::read_highest(ports.fs, dir) {
        Ok(RecordRead::Valid(r)) if r.new_store_id == ours.new_store_id => {
            if r.phase == Phase::Committed {
                return Ok(match record::remove_below(ports.fs, dir, r.generation) {
                    Ok(()) => finish(ports, dir, r),
                    Err(reason) => Committed::CleanupPending {
                        record: r,
                        step: CleanupStep::Record,
                        reason,
                    },
                });
            }
            Undo::of(&rollback::undo(ports.fs, dir, ports.keys, &r))
        }
        Ok(RecordRead::Unreadable) | Err(_) => Undo::Unknown,
        Ok(_) => Undo::Contradicted,
    };
    Err(Failed { reason, undo })
}

/// Whether no step of a committed restore is left: its record is Done, or gone.
fn tidied(fs: &dyn RestoreFs, dir: &Path) -> bool {
    match record::read_highest(fs, dir) {
        Ok(RecordRead::None) => true,
        Ok(RecordRead::Valid(r)) => r.phase == Phase::Done,
        _ => false,
    }
}

/// The UTC second as `YYYYMMDDTHHMMSSZ` (Q7: no colons, valid on Windows).
pub fn utc_stamp(at: time::OffsetDateTime) -> String {
    let utc = at.to_offset(time::UtcOffset::UTC);
    let pad = |n: u32, width: usize| {
        let digits = n.to_string();
        ["0".repeat(width.saturating_sub(digits.len())), digits].concat()
    };
    let year = u32::try_from(utc.year()).unwrap_or(0);
    [
        pad(year, 4),
        pad(u32::from(u8::from(utc.month())), 2),
        pad(u32::from(utc.day()), 2),
        "T".to_string(),
        pad(u32::from(utc.hour()), 2),
        pad(u32::from(utc.minute()), 2),
        pad(u32::from(utc.second()), 2),
        "Z".to_string(),
    ]
    .concat()
}

/// Commit a prepared restore (directive 7c2b section 4). `confirmed` must be this restore's: the
/// type-back of its own new key (D165); another's refuses with `RestoreKeyNotConfirmed` and rolls back
/// (Q6). Before Committed a failure rolls back in the call and the live store opens again; after it, the
/// new store opens, read-only while an F-step is left (W2, Z5).
/// The refusal is large because it hands back the opened store itself (W4); it is made once per restore.
#[allow(clippy::result_large_err)]
pub fn restore_commit(
    prepared: super::Prepared<'_>,
    confirmed: KeyConfirmed,
) -> Result<Restored, RestoreRefusal> {
    let checked = prepared.check_confirmed(&confirmed);
    let parts = prepared.into_parts();
    let Some(mut parts) = parts else {
        return Err(RestoreRefusal {
            reason: Error::RestoreInconsistent,
            undo: Undo::Unfinished,
            reopened: None,
            key_not_used: None,
        });
    };
    let ports = CommitPorts {
        fs: parts.fs,
        keys: parts.keys,
        verify: &SqliteSafety,
    };
    let outcome = match checked {
        Ok(()) => commit_staged(&ports, &parts.dir, &parts.record, &parts.stamp),
        Err(reason) => after_failure(&ports, &parts.dir, &parts.record, reason),
    };
    let lock = parts.lock.take();
    match (outcome, lock) {
        (Ok(committed), Some(lock)) => {
            let (record, step) = match &committed {
                Committed::Done(record) => (record, None),
                Committed::CleanupPending { record, step, .. } => (record, Some(*step)),
            };
            let verified = record.safety.as_ref().is_some_and(|copy| copy.verified);
            let open = startup::reopen(&parts.dir, parts.keys, parts.clock.as_ref(), lock)
                .map(OpenStore::restore_told);
            let pending = match &open {
                Ok(open) if open.restore_finish_pending() => step.or(Some(CleanupStep::Tidy)),
                Ok(_) => None,
                // The start may have finished the step before its open was refused.
                Err(_) if tidied(parts.fs, &parts.dir) => None,
                Err(_) => step,
            };
            Ok(Restored {
                open,
                safety_folder: safety_folder(&parts.stamp),
                verified,
                cleanup_pending: pending,
                rescue: parts.rescue,
            })
        }
        (Err(failed), Some(lock)) => {
            let reopened = failed
                .undone()
                .then(|| startup::reopen(&parts.dir, parts.keys, parts.clock.as_ref(), lock));
            Err(RestoreRefusal {
                key_not_used: parts.key_not_used.filter(|_| failed.undone()),
                reason: failed.reason,
                undo: failed.undo,
                reopened,
            })
        }
        (_, None) => Err(RestoreRefusal {
            reason: Error::RestoreInconsistent,
            undo: Undo::Unfinished,
            reopened: None,
            key_not_used: None,
        }),
    }
}
