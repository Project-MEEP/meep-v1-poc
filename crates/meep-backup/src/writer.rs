//! Writing an owner backup (spec 002 T091; FR-023, FR-041 to FR-044, FOUND-06, PLAN-21; owner
//! decisions D97-A, D98-A, D99-A, D103-A, D144-A, D145-C, D146-A, D147; WDP-7b, the 7b2b addendum
//! and Revision 1).
//!
//! The file is written under a `.partial` name, closed, read back from disk and verified, then
//! published under its final name with a hard link, which fails if the name is taken, so a good
//! file is never replaced. Only then is the backup recorded. A failure before publishing leaves
//! the store unchanged; whether it is known to leave no file either decides the error (`not_finished`).
//! After publishing, the backup counts as made whatever happens; what could not be done is reported in
//! `diagnostics`. A failure, and each of those codes, leaves a line in the log of the store (`noted`).

use crate::archive::{Built, OwnerBuilt, OwnerReadMe, build_archive_within};
use crate::history_file::CarriedHistory;
use crate::layout::BackupFileName;
use crate::manifest::{FORMAT_VERSION, Kind, Manifest};
use crate::named_file::{self, FileId};
use crate::readme::{render_owner, render_owner_with_old_history};
use crate::size::{Fullness, SizeLimits};
use crate::time_text;
use crate::verify::check_file;
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{BackupFragment, Snapshot};
use meep_core::ids::RecordId;
use meep_core::log::{self, DiagnosticCode};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::BackupLedger;
use meep_durable::NoLinks;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use time::{OffsetDateTime, UtcOffset};

/// Bytes written per `write_all`; the `backup.partial.write` failpoint sits before each one.
const CHUNK: usize = 64 * 1024;

/// What a backup that counts as made returns (T091).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupOutcome {
    /// The final file name, `meep-backup-<as-of compact UTC>.zip` (contracts/backup-archive-format.md).
    pub file_name: String,
    /// The moment the backup shows (FR-041).
    pub as_of: OffsetDateTime,
    /// The records in the backup, summed over its fragments as the manifest counts them.
    pub record_count: u64,
    /// The old, unverified history the backup carries (FR-031); `None` when the store keeps none.
    pub old_history: Option<CarriedHistory>,
    /// Records whose key alone was destroyed, skipped and not in the backup (D147).
    pub key_destroyed_skipped: u64,
    /// In order: `backup-not-encrypted-warning`; `backup-made` with `time`; then, from 80 percent of a
    /// size limit on, `backup-nearly-too-large` with `percent`; then, when old entries lost
    /// their import, `backup-old-history-unknown`, and when old entries are gone,
    /// `backup-old-history-missing`; then, exactly when a
    /// change came after `as_of` or that could not be read, `backup-changes-after` with `time`
    /// and `backup-make-another`.
    pub messages: Vec<OwnerMessage>,
    /// What could not be done after the file was in place, or a stale partial that could not be removed. Each
    /// is a line in the store's log already.
    pub diagnostics: Vec<DiagnosticCode>,
}

/// Write an owner backup of `snapshot` into `target_dir` (steps 0 to 7 of the 7b2b addendum).
pub fn write_backup(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    ledger: &dyn BackupLedger,
    clock: &dyn Clock,
    target_dir: &Path,
) -> Result<BackupOutcome, Error> {
    write_within(
        snapshot,
        fragments,
        ledger,
        clock,
        target_dir,
        &SizeLimits::REAL,
    )
}

/// `write_backup` under other size limits: the test seam for the size check, so no test needs gigabytes
/// (FOUND-07: only with `failpoints`).
#[cfg(feature = "failpoints")]
pub fn write_backup_within(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    ledger: &dyn BackupLedger,
    clock: &dyn Clock,
    target_dir: &Path,
    limits: SizeLimits,
) -> Result<BackupOutcome, Error> {
    write_within(snapshot, fragments, ledger, clock, target_dir, &limits)
}

/// `done`, after its lines are written to the log of the store that `snapshot` was taken from: one for a
/// failure, or one for each code of a backup that was made (LOG-01; contracts/logging.md, "Failed actions").
pub(crate) fn noted<T>(
    snapshot: &(impl Snapshot + ?Sized),
    done: Result<T, Error>,
    codes: impl FnOnce(&T) -> &[DiagnosticCode],
) -> Result<T, Error> {
    match &done {
        Ok(made) => {
            for code in codes(made) {
                log::write_code(|entry| snapshot.note(entry), *code);
            }
        }
        Err(error) => log::write_failure(|entry| snapshot.note(entry), error),
    }
    done
}

fn write_within(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    ledger: &dyn BackupLedger,
    clock: &dyn Clock,
    target_dir: &Path,
    limits: &SizeLimits,
) -> Result<BackupOutcome, Error> {
    let done = write_steps(snapshot, fragments, ledger, clock, target_dir, limits);
    noted(snapshot, done, |made| &made.diagnostics)
}

fn write_steps(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    ledger: &dyn BackupLedger,
    clock: &dyn Clock,
    target_dir: &Path,
    limits: &SizeLimits,
) -> Result<BackupOutcome, Error> {
    // Step 0 (D145-C): a snapshot that could not read every row is refused before anything else.
    if snapshot.left_out() > 0 {
        return Err(Error::BackupRecordsLeftOut {
            count: count_unreadable(snapshot, None),
        });
    }
    // FR-028: from a store opened read-only because of damage the only backup is the rescue backup,
    // so an ordinary one is refused with the read-only refusal (#173).
    if snapshot.opened_read_only_for_damage() {
        return Err(Error::StoreReadOnly);
    }
    let mut diagnostics = Vec::new();
    // Step 1 (D103-A): stale partial files from an earlier crash, and nothing else.
    remove_stale_partials(target_dir, &mut diagnostics)?;
    point("backup.snapshot")?;

    // Step 2: the read-me and the archive, in memory, from the one snapshot.
    let as_of = snapshot.as_of().to_offset(UtcOffset::UTC);
    let offset = clock.offset_at(as_of);
    let mut ordered: Vec<&&dyn BackupFragment> = fragments.iter().collect();
    ordered.sort_by(|a, b| a.fragment_id().cmp(b.fragment_id()));
    let sections: Vec<String> = ordered.iter().map(|f| f.readme_section()).collect();
    let (version, covers) = (
        FORMAT_VERSION.to_string(),
        time_text::read_me(as_of, offset),
    );
    let readme = OwnerReadMe {
        plain: &render_owner(&version, &covers, &sections)?,
        with_old_history: &render_owner_with_old_history(&version, &covers, &sections)?,
    };
    let head = snapshot.log_head().ok_or(Error::BackupBuildRefused)?;
    let built = build_archive_within(snapshot, fragments, readme, limits);
    let OwnerBuilt { built, old_history } = built.map_err(|e| match classify(&e) {
        Class::LeftOut => Error::BackupRecordsLeftOut {
            count: count_unreadable(snapshot, unreadable_id(&e)),
        },
        Class::AsIs => e,
        Class::Failed => Error::BackupFailed { cause: e.cause() },
    })?;

    // Steps 3 to 5: write, close, verify from disk, publish. Only the name of the partial this call created is
    // ever removed: `PartialFile` owns it (D150).
    let name = BackupFileName::at(as_of);
    let file_name = name.file_name();
    let final_path = target_dir.join(&file_name);
    let partial = target_dir.join(name.partial_name());
    let moved = write_verify_publish(&built, fragments, &partial, &final_path)?;
    note_publish(&moved, &mut diagnostics);
    // From here the backup counts as made. Failpoints after publishing are for crash tests
    // (terminate); an injected error there is ignored, as the backup already exists.
    let _ = point("backup.partial.removed");

    // Step 6 (D97-A, D98-A): record it.
    let record_count: u64 = built.manifest.features.iter().map(|f| f.record_count).sum();
    let own = match u32::try_from(record_count)
        .map_err(|_| Error::BackupFailed { cause: Cause::None })
        .and_then(|count| ledger.record_backup(as_of, count))
    {
        Ok(seq) => {
            let _ = point("backup.ledger");
            Some(seq)
        }
        Err(_) => {
            diagnostics.push(DiagnosticCode::BACKUP_RECORD_FAILED);
            None
        }
    };

    // Step 7 (FR-042): a later change, decided by seq; an error shows the pair (the safe way).
    let changed = ledger.changed_after(head.seq, own).unwrap_or_else(|_| {
        diagnostics.push(DiagnosticCode::BACKUP_CHANGES_UNKNOWN);
        true
    });

    let time = time_text::on_screen(as_of, offset);
    let mut messages = made_messages(message(MessageId::BackupMade, Some(&time)), built.fullness);
    let old_history_told = old_history.iter().flat_map(CarriedHistory::messages);
    messages.extend(old_history_told.map(|id| message(id, None)));
    if changed {
        messages.push(message(MessageId::BackupChangesAfter, Some(&time)));
        messages.push(message(MessageId::BackupMakeAnother, None));
    }
    Ok(BackupOutcome {
        file_name,
        as_of,
        record_count,
        old_history,
        key_destroyed_skipped: u64::try_from(snapshot.key_destroyed().len()).unwrap_or(u64::MAX),
        messages,
        diagnostics,
    })
}

/// The messages for a backup that was made: the not-encrypted warning, `made`, and, from 80 percent of a size limit
/// on, how full it is (issue #177).
pub(crate) fn made_messages(made: OwnerMessage, fullness: Fullness) -> Vec<OwnerMessage> {
    let mut messages = vec![message(MessageId::BackupNotEncryptedWarning, None), made];
    if let Fullness::NearlyFull { percent } = fullness {
        messages.push(OwnerMessage {
            id: MessageId::BackupNearlyTooLarge,
            args: vec![("percent", percent.to_string())],
        });
    }
    messages
}

/// The `.partial` file this backup created, and nothing else (D150; Codex P2 on #134). Only a
/// successful `create_new` makes one, so no path can remove a name this call did not create: a
/// link, folder or file that already held the name is left alone. It removes by name, so a file another
/// program puts there in the meantime would go with it (known issue RESCUE-06). After a step that failed,
/// `remove` says whether the file is known to be gone. Dropped while armed (an unwinding panic in a test
/// build) it removes the file, best effort: the name never looks like a finished backup (FR-043). A release
/// build aborts on panic without running Drop, and a crash or kill does not run it either: there the next
/// backup's D103-A sweep removes the stale partial.
///
/// Durability: `sync_all` on the partial, then `meep_durable::rename_no_replace`, which links the final
/// name, flushes the folder, removes the partial and flushes again, on every platform (WDP-7c Revision 3, N1;
/// Revision 4, X3). Microsoft does not document that a folder flush persists names; that residual is stated
/// in WDP-7c.
struct PartialFile<'a> {
    path: &'a Path,
    armed: bool,
}

impl<'a> PartialFile<'a> {
    /// Create `path` new and owner-only (`meep_durable::create_owner_only`): the backup is plain
    /// (FOUND-02), so on POSIX only its owner may read it, whatever the umask allows (review round 2). The
    /// final name shares these permissions.
    fn create(path: &'a Path) -> Result<(PartialFile<'a>, fs::File), Error> {
        let file = meep_durable::create_owner_only(path).map_err(|e| io_failed(e.kind()))?;
        Ok((PartialFile { path, armed: true }, file))
    }

    /// Leave the name alone from here: the file has its final name, and `rename_no_replace` has removed the
    /// partial name (or reported that it could not), or this is a rescue and what has the name may not be
    /// this call's file.
    fn release(mut self) {
        self.armed = false;
    }

    /// Remove the file now. Whether it is known to be gone: on a drive that was removed, it is not.
    fn remove(mut self) -> bool {
        self.armed = false;
        fs::remove_file(self.path).is_ok() || named_file::names_no_file(self.path)
    }
}

impl Drop for PartialFile<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(self.path);
        }
    }
}

/// Steps 3 to 5 on named handles (Revision 1, item 4): write on one handle, flush, `sync_all`,
/// close; verify on a fresh open; publish by `rename_no_replace`. Returns what the publish reported: whether the
/// partial name was kept, and whether every flush succeeded. The kind of backup, which the manifest says, decides
/// what becomes of a partial file that does not verify. Which error tells of a failure does not depend on the kind,
/// only on whether a file may still be there, under either name (`not_finished`).
pub(crate) fn write_verify_publish(
    built: &Built,
    fragments: &[&dyn BackupFragment],
    partial: &Path,
    final_path: &Path,
) -> Result<meep_durable::Moved, Error> {
    // Fail fast, before writing a large file, when the name is already taken. This is only an
    // early exit: `publish` is what guarantees no file is ever replaced.
    if final_path.exists() {
        return Err(io_failed(io::ErrorKind::AlreadyExists));
    }
    let (owned, file) = PartialFile::create(partial)?;
    let written =
        write_and_close(file, &built.bytes).and_then(|()| point("backup.partial.written"));
    if let Err(e) = written {
        return Err(not_finished(e.cause(), owned.remove()));
    }

    if let Err(cause) = verify_as_built(partial, fragments, &built.manifest) {
        let none_left = match built.manifest.kind {
            // The file is not encrypted, and the next ordinary backup would sweep the name anyway (D103-A).
            Kind::OwnerBackup => owned.remove(),
            // What has the name now may be another program's file, and a rescue deletes nothing it finds.
            Kind::RescueBackup => {
                owned.release();
                named_file::names_no_file(partial)
            }
        };
        return Err(not_finished(cause, none_left));
    }
    match publish(partial, final_path) {
        Ok(moved) => {
            owned.release();
            Ok(moved)
        }
        Err(e) => {
            let partial_gone = owned.remove();
            // A network drive can name the file and still report a failure, even "the name is taken" when it
            // repeats the request. So any file there may be this call's, also one that does not match: it may be
            // damaged.
            let none_left = partial_gone && named_file::names_no_file(final_path);
            Err(not_finished(e.cause(), none_left))
        }
    }
}

/// Write `bytes` to the partial file, flush it to disk and close it, also after an error: an open file cannot
/// always be removed.
fn write_and_close(mut file: fs::File, bytes: &[u8]) -> Result<(), Error> {
    for chunk in bytes.chunks(CHUNK) {
        point("backup.partial.write")?;
        file.write_all(chunk).map_err(|e| io_failed(e.kind()))?;
    }
    file.flush().map_err(|e| io_failed(e.kind()))?;
    // An injected error here stands for a failed fsync (WDP-7b 7b2c Revision 1).
    point("backup.partial.sync")?;
    file.sync_all().map_err(|e| io_failed(e.kind()))
}

/// The error of a backup that created a file and did not finish. The owner is told that no backup file was made
/// only when that is known (`none_left`): neither name has a file that this call may have left. Otherwise a file
/// may still be in the folder, not encrypted, and whole or not (T142; for an ordinary backup, BACKUP-01).
pub(crate) fn not_finished(cause: Cause, none_left: bool) -> Error {
    if none_left {
        Error::BackupFailed { cause }
    } else {
        Error::BackupUnconfirmed { cause }
    }
}

/// Give the verified file at `partial` its final name. After an error it has none, as far as the drive says.
fn publish(partial: &Path, final_path: &Path) -> Result<meep_durable::Moved, Error> {
    point("backup.verified")?;
    point("backup.publish")?;
    // FR-043: the final name is never a replaced file. Where the folder has no hard links (a USB stick), the
    // name is checked and the file renamed (owner decision D158). A flush that fails after the name exists
    // leaves a verified file in place, so it is not an error.
    // `backup.published` fires while the file has both names, as before (T8 kills there).
    meep_durable::rename_no_replace_with(partial, final_path, NoLinks::CheckThenRename, || {
        let _ = point("backup.published");
    })
    .map_err(|e| io_failed(e.kind()))
}

/// Verify the file at `path` and that it holds what this call built: the manifest has the SHA-256 of every other
/// part, so an equal one is the same content. Any other file there, however whole, is refused.
fn verify_as_built(
    path: &Path,
    fragments: &[&dyn BackupFragment],
    built: &Manifest,
) -> Result<(), Cause> {
    check_file(path, fragments, |found| found == built).map(|_| ())
}

/// Report what the publish could not do, each code once.
pub(crate) fn note_publish(moved: &meep_durable::Moved, diagnostics: &mut Vec<DiagnosticCode>) {
    if moved.source_kept {
        note_kept(diagnostics);
    }
    if !moved.flushed {
        diagnostics.push(DiagnosticCode::BACKUP_FLUSH_UNCONFIRMED);
    }
}

/// Report, once, that a partial file is still there.
pub(crate) fn note_kept(diagnostics: &mut Vec<DiagnosticCode>) {
    if !diagnostics.contains(&DiagnosticCode::BACKUP_STALE_PARTIAL_KEPT) {
        diagnostics.push(DiagnosticCode::BACKUP_STALE_PARTIAL_KEPT);
    }
}

/// Remove `meep-backup-<8 digits>T<6 digits>Z.zip.partial` files in `target_dir`, and nothing
/// else (D103-A). This is the one place a backup deletes files it did not create, on purpose, and
/// it is bounded (D150 sweep): the exact name pattern Meep makes, regular files only (never a link
/// or folder), and only `target_dir` itself, never below it. A file that a finished backup's name leads to may be
/// the only copy, so it is kept and reported. A folder that cannot be read fails the backup before anything is
/// written; a file that cannot be removed is kept and reported (Revision 1, item 7).
fn remove_stale_partials(
    target_dir: &Path,
    diagnostics: &mut Vec<DiagnosticCode>,
) -> Result<(), Error> {
    let entries: Vec<fs::DirEntry> = fs::read_dir(target_dir)
        .and_then(Iterator::collect)
        .map_err(|e: io::Error| io_failed(e.kind()))?;
    let in_use = linked_from_finished(&entries);
    let mut kept = false;
    for entry in &entries {
        let name = entry.file_name();
        // Regular files only, never following a link: a directory or a symbolic link that
        // happens to carry the name is left alone (review S2). `DirEntry::file_type` does not
        // follow links.
        let regular = entry.file_type().is_ok_and(|t| t.is_file());
        if regular
            && name.to_str().is_some_and(is_stale_partial)
            && (may_be_among(&entry.path(), &in_use) || fs::remove_file(entry.path()).is_err())
        {
            kept = true;
        }
    }
    if kept {
        diagnostics.push(DiagnosticCode::BACKUP_STALE_PARTIAL_KEPT);
    }
    Ok(())
}

/// The files that finished backups' names in `entries` lead to, where such a name is a link. A link that leads
/// nowhere has nothing to lose; an error means that it cannot be told where one leads.
fn linked_from_finished(entries: &[fs::DirEntry]) -> io::Result<Vec<FileId>> {
    let mut found = Vec::new();
    for entry in entries {
        let regular = entry.file_type().is_ok_and(|t| t.is_file());
        if regular || !entry.file_name().to_str().is_some_and(is_finished) {
            continue;
        }
        match named_file::id_of(&entry.path()) {
            Ok(id) => found.push(id),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(found)
}

/// Whether the file at `path` is one of `files`, or that cannot be told.
fn may_be_among(path: &Path, files: &io::Result<Vec<FileId>>) -> bool {
    let Ok(files) = files else {
        return true;
    };
    if files.is_empty() {
        return false;
    }
    match named_file::id_of(path) {
        Ok(id) => files.contains(&id),
        Err(_) => true,
    }
}

/// The name of a finished backup of either kind.
fn is_finished(name: &str) -> bool {
    BackupFileName::parse(name).is_some() || BackupFileName::parse_rescue(name).is_some()
}

/// Exactly `meep-backup-YYYYMMDDTHHMMSSZ.zip.partial` (`BackupFileName::parse_partial`).
fn is_stale_partial(name: &str) -> bool {
    BackupFileName::parse_partial(name).is_some()
}

/// How an error from building the archive is reported (Revision 1, item 8). No wildcard: a new
/// variant does not compile until it is placed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// A record could not be read: the backup is refused (D145-C).
    LeftOut,
    /// Kept as it is: a programmer error, or already a backup refusal.
    AsIs,
    /// Anything else: the backup did not finish.
    Failed,
}

pub(crate) fn classify(e: &Error) -> Class {
    match e {
        Error::Unreadable { .. } => Class::LeftOut,
        Error::BackupBuildRefused
        | Error::BackupTooLarge { .. }
        | Error::BackupRecordsLeftOut { .. }
        | Error::BackupRecordsUnclaimed { .. }
        | Error::BackupUnconfirmed { .. }
        | Error::BackupFailed { .. } => Class::AsIs,
        // A destroyed key never reaches the writer through `read`: the snapshot leaves the record out
        // as damage (D152 B), and a read of it is `Unreadable`. If one did, it did not finish.
        Error::RecordKeyDestroyed
        // Inside one snapshot, a listed id that is not found is a fragment fault.
        | Error::NotFound
        | Error::AddressInvalid { .. }
        | Error::StoreReadOnly
        | Error::RecordsMissing { .. }
        | Error::StoreFailed { .. }
        | Error::Stale
        | Error::KindExists
        | Error::UnknownKind
        | Error::DetailRefused { .. }
        | Error::ChainBroken { .. }
        | Error::StoreKeyRejected
        | Error::WorkCopyFolderRefused { .. }
        | Error::WorkCopyNoSpace { .. }
        | Error::WorkCopyFailed { .. }
        | Error::WorkCopyRemoveFailed { .. }
        | Error::WorkCopyKept { .. }
        | Error::StoreOriginalChanged { .. }
        | Error::WorkCopyCleanupFailed { .. }
        | Error::StoreMissing
        | Error::StoreMissingWithCopy { .. }
        | Error::StoreExists
        | Error::WalCopyFailed { .. }
        | Error::StoreFirstRunUnproven
        | Error::StoreFirstRunHoldsData
        | Error::StoreOpenFailed { .. }
        | Error::StoreFolderUnreadable { .. }
        | Error::TestBuildRefused
        | Error::StoreTooNew
        | Error::BackupTooNew
        | Error::BackupDamaged
        | Error::BackupUnreadable
        // A restore's start-up refusals never come from building a backup; if one did, it did not
        // finish.
        | Error::RestoreRecordUnreadable
        | Error::RestoreTooNew
        | Error::RestoreOtherComputer
        | Error::RestoreInconsistent
        | Error::RestoreOldStranded { .. }
        | Error::RestoreLeftoverFolder { .. }
        | Error::RestoreLeftoverNotEmpty { .. }
        | Error::RestoreLeftoverStoreOpen { .. }
        | Error::RestoreLeftoverRemoveFailed { .. }
        | Error::RestoreLeftovers { .. }
        | Error::RestorePathTooLong
        | Error::RestoreNoComputerId
        | Error::RestoreStoreBusy
        | Error::RestoreStoreChanged
        | Error::RestoreNoHardLinks
        | Error::RestoreBackupChanged
        | Error::RestoreMismatch { .. }
        | Error::RestoreNoSpace { .. }
        | Error::RestoreKeyNotConfirmed
        | Error::RestoreNeedsReplaceEverything
        | Error::RestoreOtherAccount
        | Error::RestoreNoSafetyCopy
        | Error::RestoreCannotTell { .. }
        | Error::RestoreSafetyFolderExists
        | Error::RestoreRecoveryFailed { .. } => Class::Failed,
    }
}

/// The distinct records that could not be read: the rows the snapshot left out, every listed
/// record (other than a destroyed key, D147) whose read fails, and `reported`, the one a fragment
/// found unreadable. Only on the refusal path. It cannot count a row twice: a left-out row is
/// never listed (the `Snapshot` invariant), and listed ids are counted through one set. A fragment
/// that forgets to skip a destroyed key reports it as unreadable, and it is counted here: that
/// fails closed (the backup is refused), which is acceptable.
fn count_unreadable(snapshot: &dyn Snapshot, reported: Option<RecordId>) -> u64 {
    let destroyed: BTreeSet<RecordId> = snapshot.key_destroyed().iter().copied().collect();
    let mut failing: BTreeSet<RecordId> = snapshot
        .list(None)
        .iter()
        .filter(|e| !destroyed.contains(&e.id) && snapshot.read(e.id).is_err())
        .map(|e| e.id)
        .collect();
    failing.extend(reported);
    snapshot
        .left_out()
        .saturating_add(u64::try_from(failing.len()).unwrap_or(u64::MAX))
}

fn unreadable_id(e: &Error) -> Option<RecordId> {
    match e {
        Error::Unreadable { id } => Some(*id),
        _ => None,
    }
}

fn message(id: MessageId, time: Option<&str>) -> OwnerMessage {
    OwnerMessage {
        id,
        args: time
            .map(|t| vec![("time", t.to_string())])
            .unwrap_or_default(),
    }
}

pub(crate) fn io_failed(kind: io::ErrorKind) -> Error {
    Error::BackupFailed {
        cause: Cause::Io(kind),
    }
}

/// A named failpoint (PLAN-18); compiled out without `failpoints`.
fn point(name: &str) -> Result<(), Error> {
    #[cfg(test)]
    meanwhile::run(name).map_err(|e| io_failed(e.kind()))?;
    meep_core::failpoint!(name).map_err(|e| io_failed(e.kind()))
}

/// What another program does at a named point, for this crate's own tests: a failpoint can only stop or fail.
#[cfg(test)]
pub(crate) mod meanwhile {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::cell::RefCell;
    use std::fs;
    use std::io;
    use std::path::Path;

    type Act = Box<dyn FnOnce() -> io::Result<()>>;
    thread_local! {
        static NEXT: RefCell<Option<(&'static str, Act)>> = const { RefCell::new(None) };
    }

    /// Run `act` once, the next time this thread reaches `point`.
    pub(crate) fn at(point: &'static str, act: impl FnOnce() + 'static) {
        NEXT.set(Some((
            point,
            Box::new(|| {
                act();
                Ok(())
            }),
        )));
    }

    /// As `at`, and the step at `point` then fails with `kind`.
    pub(crate) fn failing_at(
        point: &'static str,
        kind: io::ErrorKind,
        act: impl FnOnce() + 'static,
    ) {
        NEXT.set(Some((
            point,
            Box::new(move || {
                act();
                Err(kind.into())
            }),
        )));
    }

    pub(super) fn run(point: &str) -> io::Result<()> {
        match NEXT.with_borrow_mut(|next| next.take_if(|(at, _)| *at == point)) {
            Some((_, act)) => act(),
            None => Ok(()),
        }
    }

    /// The steps before the file is named that can fail, in order.
    pub(crate) const STEPS: [&str; 5] = [
        "backup.partial.write",
        "backup.partial.sync",
        "backup.partial.written",
        "backup.verified",
        "backup.publish",
    ];

    /// Keep the file at `path` from being removed for as long as the answer lives: held by another program that
    /// does not share its deletion.
    #[cfg(windows)]
    pub(crate) fn held(path: &Path) -> fs::File {
        crate::named_file::open(path).unwrap()
    }

    /// Keep the file at `path` from being removed for as long as the answer lives: its folder may not be written
    /// to. Root may do it all the same.
    #[cfg(unix)]
    pub(crate) fn held(path: &Path) -> Held {
        let held = Held(path.parent().unwrap().to_path_buf());
        held.allow(0o500);
        held
    }

    #[cfg(unix)]
    pub(crate) struct Held(std::path::PathBuf);

    #[cfg(unix)]
    impl Held {
        fn allow(&self, mode: u32) {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.0, fs::Permissions::from_mode(mode)).unwrap();
        }
    }

    #[cfg(unix)]
    impl Drop for Held {
        fn drop(&mut self) {
            self.allow(0o700);
        }
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{Class, classify, count_unreadable, is_stale_partial, meanwhile, write_backup};
    use meep_core::address::Address;
    use meep_core::change_log::ChainHash;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::detail::DetailKey;
    use meep_core::errors::{AddressReason, Cause, Error};
    use meep_core::fragment::{LogHead, Snapshot};
    use meep_core::ids::{AccountId, RecordId};
    use meep_core::ports::{BackupLedger, ChangeLog, Envelope, Provenance, Record, RecordStore};
    use meep_core::testing::{FakeSnapshot, FakeStore, SampleFragment};
    use std::cell::RefCell;
    use std::fs;
    use std::io;
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::Arc;

    /// Review item 8: every error from building the archive has one place, and a new variant does
    /// not compile until it is given one (the match in `classify` has no wildcard).
    #[test]
    fn every_build_error_is_classified() {
        let left_out = [Error::Unreadable {
            id: RecordId::new(),
        }];
        let as_is = [
            Error::BackupBuildRefused,
            Error::BackupRecordsLeftOut { count: 1 },
            Error::BackupFailed { cause: Cause::None },
            Error::BackupUnconfirmed { cause: Cause::None },
        ];
        let failed = [
            Error::RecordKeyDestroyed,
            Error::NotFound,
            Error::AddressInvalid {
                reason: AddressReason::BadSegment,
            },
            Error::StoreReadOnly,
            Error::StoreFailed { cause: Cause::None },
            Error::Stale,
            Error::KindExists,
            Error::UnknownKind,
            Error::DetailRefused {
                key: DetailKey::Address,
            },
            Error::ChainBroken { first_seq: 1 },
            Error::StoreKeyRejected,
            Error::WorkCopyFolderRefused { cause: Cause::None },
            Error::WorkCopyNoSpace { cause: Cause::None },
            Error::WorkCopyFailed { cause: Cause::None },
            Error::WorkCopyRemoveFailed { cause: Cause::None },
            Error::WorkCopyKept { cause: Cause::None },
            Error::StoreOriginalChanged { cause: Cause::None },
            Error::WorkCopyCleanupFailed { cause: Cause::None },
            Error::StoreMissing,
            Error::StoreMissingWithCopy {
                folder: meep_core::errors::CopyFolder::Work,
            },
            Error::StoreExists,
            Error::WalCopyFailed { cause: Cause::None },
            Error::StoreFirstRunUnproven,
            Error::StoreFirstRunHoldsData,
            Error::StoreOpenFailed { cause: Cause::None },
            Error::StoreFolderUnreadable { cause: Cause::None },
            Error::TestBuildRefused,
            Error::StoreTooNew,
            Error::BackupTooNew,
            Error::BackupDamaged,
            Error::BackupUnreadable,
        ];
        for e in left_out {
            assert_eq!(classify(&e), Class::LeftOut, "{e}");
        }
        for e in as_is {
            assert_eq!(classify(&e), Class::AsIs, "{e}");
        }
        for e in failed {
            assert_eq!(classify(&e), Class::Failed, "{e}");
        }
    }

    /// An ordinary backup of one note into `folder`, which has to fail; nothing is recorded. How it failed.
    fn failed_into(folder: &Path) -> Error {
        let (store, _) = stub_store();
        let clock = FixedClock::new(parse_rfc3339("2026-12-08T10:00:00Z").unwrap());
        let notes = SampleFragment::notes();
        let result = write_backup(&store.snapshot(), &[&notes], &store, &clock, folder);
        assert_eq!(store.last_successful_backup().unwrap(), None);
        result.unwrap_err()
    }

    /// Break: "no backup file was made" said although the partial file could not be removed, whichever step
    /// failed (BACKUP-01).
    #[test]
    fn a_failure_whose_partial_file_cannot_be_removed_is_not_confirmed() {
        for step in meanwhile::STEPS {
            let dir = tempfile::tempdir().unwrap();
            let partial = dir.path().join(PARTIAL);
            let (path, held) = (partial.clone(), Rc::new(RefCell::new(None)));
            let keep = Rc::clone(&held);
            meanwhile::failing_at(step, io::ErrorKind::StorageFull, move || {
                *keep.borrow_mut() = Some(meanwhile::held(&path));
            });
            let error = failed_into(dir.path());
            assert!(held.take().is_some(), "{step}: held until now");
            if cfg!(unix) && !partial.exists() {
                return; // root
            }
            let cause = Cause::Io(io::ErrorKind::StorageFull);
            assert_eq!(error, Error::BackupUnconfirmed { cause }, "{step}");
            assert!(partial.is_file(), "{step}");
        }
    }

    /// As above, for a file that was changed, so that it is known not to be the backup.
    #[test]
    fn a_changed_partial_file_that_cannot_be_removed_is_not_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join(PARTIAL);
        let (path, held) = (partial.clone(), Rc::new(RefCell::new(None)));
        let keep = Rc::clone(&held);
        meanwhile::at("backup.partial.written", move || {
            cut(&path);
            *keep.borrow_mut() = Some(meanwhile::held(&path));
        });
        let error = failed_into(dir.path());
        assert!(held.take().is_some(), "held until now");
        if cfg!(unix) && !partial.exists() {
            return; // root
        }
        assert!(
            matches!(error, Error::BackupUnconfirmed { .. }),
            "{error:?}"
        );
        assert!(partial.is_file());
    }

    /// Break: a failure told as "may still be in the folder" although the partial file was removed.
    #[test]
    fn a_failure_that_leaves_nothing_did_not_finish() {
        for step in meanwhile::STEPS {
            let dir = tempfile::tempdir().unwrap();
            meanwhile::failing_at(step, io::ErrorKind::StorageFull, || ());
            let cause = Cause::Io(io::ErrorKind::StorageFull);
            let failed = Error::BackupFailed { cause };
            assert_eq!(failed_into(dir.path()), failed, "{step}");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0, "{step}");
        }
    }

    /// Break: "no backup file was made" said although the drive named the file and still reported a failure
    /// (BACKUP-01). Here the name is made just before, so the naming fails.
    #[test]
    fn a_failed_naming_that_did_name_the_file_is_not_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join(PARTIAL);
        let named = partial.with_extension("");
        let (from, to) = (partial.clone(), named.clone());
        meanwhile::at("backup.publish", move || fs::hard_link(from, to).unwrap());
        let cause = Cause::Io(io::ErrorKind::AlreadyExists);
        assert_eq!(failed_into(dir.path()), Error::BackupUnconfirmed { cause });
        assert!(named.is_file(), "the backup stays");
        assert!(!partial.exists());
    }

    /// Break: a file at the final name that does not match taken for another program's, so that "no backup file was
    /// made" is said: it may be this backup's, damaged.
    #[test]
    fn a_failed_naming_that_left_a_damaged_file_is_not_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join(PARTIAL);
        let named = partial.with_extension("");
        let (from, to) = (partial.clone(), named.clone());
        meanwhile::at("backup.publish", move || {
            fs::hard_link(from, &to).unwrap();
            cut(&to);
        });
        let cause = Cause::Io(io::ErrorKind::AlreadyExists);
        assert_eq!(failed_into(dir.path()), Error::BackupUnconfirmed { cause });
        assert!(named.is_file(), "the damaged file stays");
        assert!(!partial.exists());
    }

    /// Break: "the name is taken" believed to prove that the file there is another program's. A network drive that
    /// repeats a request gives the same answer about the file it has just named.
    #[test]
    fn a_failed_naming_beside_another_file_is_not_confirmed_and_the_file_stays() {
        let dir = tempfile::tempdir().unwrap();
        let named = dir.path().join(PARTIAL).with_extension("");
        let to = named.clone();
        meanwhile::at("backup.publish", move || {
            fs::write(to, b"synthetic").unwrap();
        });
        let cause = Cause::Io(io::ErrorKind::AlreadyExists);
        assert_eq!(failed_into(dir.path()), Error::BackupUnconfirmed { cause });
        assert_eq!(fs::read(named).unwrap(), b"synthetic");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// T142, break: "no backup file was made" said of an ordinary backup whose folder goes before its partial file
    /// is read back or named: the file is still in it.
    #[test]
    fn an_ordinary_backup_whose_folder_goes_away_is_not_confirmed() {
        for point in ["backup.partial.written", "backup.publish"] {
            let dir = tempfile::tempdir().unwrap();
            let (folder, moved) = (dir.path().join("folder"), dir.path().join("moved"));
            fs::create_dir(&folder).unwrap();
            let (from, to) = (folder.clone(), moved.clone());
            meanwhile::at(point, move || fs::rename(from, to).unwrap());
            let cause = Cause::Io(io::ErrorKind::NotFound);
            let unconfirmed = Error::BackupUnconfirmed { cause };
            assert_eq!(failed_into(&folder), unconfirmed, "{point}");
            assert_eq!(fs::read_dir(&moved).unwrap().count(), 1, "{point}");
        }
    }

    /// The partial file of a backup of `stub_store`.
    const PARTIAL: &str = "meep-backup-20261208T100000Z.zip.partial";

    /// An ordinary backup into a new folder, while another program does `act` to its partial file just before it
    /// is read back. It has to fail, and nothing is recorded. The folder afterwards.
    fn not_read_back_after(act: impl FnOnce(&Path) + 'static) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join(PARTIAL);
        meanwhile::at("backup.partial.written", move || act(&partial));
        let error = failed_into(dir.path());
        assert!(matches!(error, Error::BackupFailed { .. }), "{error:?}");
        dir
    }

    fn cut(path: &Path) {
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_len(file.metadata().unwrap().len() / 2).unwrap();
    }

    /// Break: an unencrypted file with the owner's records left beside "no backup file was made" (FR-043), as a
    /// rescue leaves its own. The next ordinary backup would remove the name anyway (D103-A).
    #[test]
    fn a_partial_file_that_does_not_verify_is_removed() {
        let changed: [fn(&Path); 2] = [cut, |path| fs::write(path, b"synthetic").unwrap()];
        for act in changed {
            let dir = not_read_back_after(act);
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    /// Break: the rule for a rescue's finished file (owner decision of 2026-12-31) used for an ordinary backup.
    #[cfg(windows)]
    #[test]
    fn a_partial_file_that_a_synchroniser_marked_is_refused_and_removed() {
        use crate::named_file::marks;
        let dir = not_read_back_after(|_| marks::at_next_looks(&[marks::REPARSE_POINT]));
        assert_eq!(marks::not_found(), 0);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// As above, for a file whose bytes cannot be read, though it may be removed.
    #[cfg(windows)]
    #[test]
    fn a_partial_file_that_cannot_be_read_back_is_removed() {
        use std::os::windows::fs::OpenOptionsExt;
        // winnt.h: FILE_SHARE_WRITE and FILE_SHARE_DELETE, without FILE_SHARE_READ.
        const SHARED: u32 = 0x2 | 0x4;
        let held = Rc::new(RefCell::new(None));
        let keep = Rc::clone(&held);
        let dir = not_read_back_after(move |path| {
            let mut options = fs::OpenOptions::new();
            *keep.borrow_mut() = Some(options.read(true).share_mode(SHARED).open(path).unwrap());
        });
        assert!(held.take().is_some(), "held until now");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// As above, for a file that another program holds with delete access, which the read-back does not share: it
    /// cannot be opened, though the holder lets it be removed.
    #[cfg(windows)]
    #[test]
    fn a_partial_file_that_another_program_holds_with_delete_access_is_removed() {
        use std::os::windows::fs::OpenOptionsExt;
        // winnt.h: DELETE and GENERIC_READ; FILE_SHARE_READ, FILE_SHARE_WRITE and FILE_SHARE_DELETE.
        const ACCESS: u32 = 0x0001_0000 | 0x8000_0000;
        const SHARED: u32 = 0x1 | 0x2 | 0x4;
        let held = Rc::new(RefCell::new(None));
        let keep = Rc::clone(&held);
        let dir = not_read_back_after(move |path| {
            let mut options = fs::OpenOptions::new();
            let file = options.access_mode(ACCESS).share_mode(SHARED).open(path);
            *keep.borrow_mut() = Some(file.unwrap());
        });
        assert!(held.take().is_some(), "held until now");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// As above. Root may read any file, so then there is nothing to see.
    #[cfg(unix)]
    #[test]
    fn a_partial_file_that_cannot_be_read_back_is_removed() {
        use std::os::unix::fs::PermissionsExt;
        let probe = tempfile::NamedTempFile::new().unwrap();
        let shut = |path: &Path| {
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        };
        shut(probe.path());
        if fs::File::open(probe.path()).is_ok() {
            return;
        }
        let dir = not_read_back_after(shut);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// Only a file is removed: a folder that took the name stays with what it holds.
    #[test]
    fn a_folder_that_took_the_partials_name_stays() {
        let dir = not_read_back_after(|path| {
            fs::remove_file(path).unwrap();
            fs::create_dir(path).unwrap();
            fs::write(path.join("inside.txt"), b"synthetic").unwrap();
        });
        assert!(dir.path().join(PARTIAL).join("inside.txt").exists());
    }

    /// D103-A: exactly the names Meep makes, and no near miss.
    #[test]
    fn only_meeps_own_partial_names_are_stale() {
        assert!(is_stale_partial("meep-backup-20261122T080000Z.zip.partial"));
        for name in [
            "meep-backup-20261122T080000Z.zip.partial ",
            "MEEP-BACKUP-20261122T080000Z.ZIP.PARTIAL",
            "meep-backup-20261122T0800000Z.zip.partial",
            "meep-backup-2026112T080000Z.zip.partial",
            "meep-backup-20261122X080000Z.zip.partial",
            "meep-backup-20261122T080000Z.zip",
        ] {
            assert!(!is_stale_partial(name), "{name}");
        }
    }

    /// Review: the count is the distinct records that could not be read: the rows left out, every
    /// listed record whose read fails, and the one a fragment reported, counted once.
    #[test]
    fn the_count_adds_left_out_rows_and_distinct_failing_reads() {
        let (store, ids) = stub_store();
        let stub = Stub {
            inner: store.snapshot(),
            failing: ids[0],
            left_out: 1,
        };
        assert_eq!(count_unreadable(&stub, None), 2);
        assert_eq!(count_unreadable(&stub, Some(ids[0])), 2);
        assert_eq!(count_unreadable(&stub, Some(ids[1])), 3);
    }

    fn stub_store() -> (FakeStore, Vec<RecordId>) {
        let clock = Arc::new(FixedClock::new(
            parse_rfc3339("2026-12-08T10:00:00Z").unwrap(),
        ));
        let store = FakeStore::new(clock);
        store
            .register_address(Address::parse("Alpha.Meep.Sample.Notes.Item").unwrap())
            .unwrap();
        for text in ["a", "b"] {
            store
                .save(
                    "Alpha.Meep.Sample.Notes.Item",
                    text.as_bytes().to_vec(),
                    Provenance::Entered,
                    vec![],
                )
                .unwrap();
        }
        let ids = store.list(None).iter().map(|e| e.id).collect();
        (store, ids)
    }

    /// A snapshot that left `left_out` rows out and cannot read `failing`.
    struct Stub {
        inner: FakeSnapshot,
        failing: RecordId,
        left_out: u64,
    }

    impl Snapshot for Stub {
        fn as_of(&self) -> time::OffsetDateTime {
            self.inner.as_of()
        }
        fn list(&self, prefix: Option<&str>) -> Vec<Envelope> {
            self.inner.list(prefix)
        }
        fn read(&self, id: RecordId) -> Result<Record, Error> {
            if id == self.failing {
                return Err(Error::Unreadable { id });
            }
            self.inner.read(id)
        }
        fn account_id(&self) -> AccountId {
            self.inner.account_id()
        }
        fn log_head(&self) -> Option<LogHead> {
            self.inner.log_head()
        }
        fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
            self.inner.log_hash_at(seq)
        }
        fn left_out(&self) -> u64 {
            self.left_out
        }
        fn opened_read_only_for_damage(&self) -> bool {
            self.inner.opened_read_only_for_damage()
        }
        fn key_destroyed(&self) -> &[RecordId] {
            self.inner.key_destroyed()
        }
        fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
            self.inner.old_archive(limit)
        }
        fn note(&self, entry: meep_core::log::Entry) {
            self.inner.note(entry);
        }
    }
}
