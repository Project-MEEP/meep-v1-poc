//! Writing an owner backup (spec 002 T091; FR-023, FR-041 to FR-044, FOUND-06, PLAN-21; owner
//! decisions D97-A, D98-A, D99-A, D103-A, D144-A, D145-C, D146-A, D147; WDP-7b, the 7b2b addendum
//! and Revision 1).
//!
//! The file is written under a `.partial` name, closed, read back from disk and verified, then
//! published under its final name with a hard link, which fails if the name is taken, so a good
//! file is never replaced. Only then is the backup recorded. A failure before publishing leaves
//! no file with a final name and the store unchanged (`BackupFailed`). After publishing, the
//! backup counts as made whatever happens; what could not be done is reported in `diagnostics`.

use crate::build_archive;
use crate::codes;
use crate::manifest::FORMAT_VERSION;
use crate::readme::render_owner;
use crate::time_text;
use crate::verify::verify_file;
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{BackupFragment, Snapshot};
use meep_core::ids::RecordId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::BackupLedger;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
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
    /// Records whose key alone was destroyed, skipped and not in the backup (D147).
    pub key_destroyed_skipped: u64,
    /// In order: `backup-not-encrypted-warning`; `backup-made` with `time`; then, exactly when a
    /// change came after `as_of` or that could not be read, `backup-changes-after` with `time`
    /// and `backup-make-another`.
    pub messages: Vec<OwnerMessage>,
    /// Content-free codes from `crate::codes` for what could not be done after the file was in
    /// place, or a stale partial that could not be removed.
    pub diagnostics: Vec<&'static str>,
}

/// Write an owner backup of `snapshot` into `target_dir` (steps 0 to 7 of the 7b2b addendum).
pub fn write_backup(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    ledger: &dyn BackupLedger,
    clock: &dyn Clock,
    target_dir: &Path,
) -> Result<BackupOutcome, Error> {
    // Step 0 (D145-C): a snapshot that could not read every row is refused before anything else.
    if snapshot.left_out() > 0 {
        return Err(Error::BackupRecordsLeftOut {
            count: count_unreadable(snapshot, None),
        });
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
    let readme = render_owner(
        &FORMAT_VERSION.to_string(),
        &time_text::read_me(as_of, offset),
        &sections,
    )?;
    let head = snapshot.log_head().ok_or(Error::BackupBuildRefused)?;
    let bytes = build_archive(snapshot, fragments, &readme).map_err(|e| match classify(&e) {
        Class::LeftOut => Error::BackupRecordsLeftOut {
            count: count_unreadable(snapshot, unreadable_id(&e)),
        },
        Class::AsIs => e,
        Class::Failed => Error::BackupFailed { cause: e.cause() },
    })?;

    // Steps 3 to 5: write, close, verify from disk, publish. Any failure removes the partial.
    let file_name = final_name(as_of);
    let final_path = target_dir.join(&file_name);
    let partial = target_dir.join(format!("{file_name}.partial"));
    let manifest = match write_verify_publish(&bytes, fragments, &partial, &final_path) {
        Ok(manifest) => manifest,
        Err(e) => {
            // Best effort: the partial name never looks like a finished backup (FR-043), and the
            // next backup removes it if this does not (D103-A).
            let _ = fs::remove_file(&partial);
            return Err(e);
        }
    };
    if fs::remove_file(&partial).is_err() && partial.exists() {
        diagnostics.push(codes::BACKUP_STALE_PARTIAL_KEPT);
    }
    // From here the backup counts as made. Failpoints after publishing are for crash tests
    // (terminate); an injected error there is ignored, as the backup already exists.
    let _ = point("backup.partial.removed");

    // Step 6 (D97-A, D98-A): record it.
    let record_count: u64 = manifest.features.iter().map(|f| f.record_count).sum();
    let own = match u32::try_from(record_count)
        .map_err(|_| Error::BackupFailed { cause: Cause::None })
        .and_then(|count| ledger.record_backup(as_of, count))
    {
        Ok(seq) => {
            let _ = point("backup.ledger");
            Some(seq)
        }
        Err(_) => {
            diagnostics.push(codes::BACKUP_RECORD_FAILED);
            None
        }
    };

    // Step 7 (FR-042): a later change, decided by seq; an error shows the pair (the safe way).
    let changed = ledger.changed_after(head.seq, own).unwrap_or_else(|_| {
        diagnostics.push(codes::BACKUP_CHANGES_UNKNOWN);
        true
    });

    let time = time_text::on_screen(as_of, offset);
    let mut messages = vec![
        message(MessageId::BackupNotEncryptedWarning, None),
        message(MessageId::BackupMade, Some(&time)),
    ];
    if changed {
        messages.push(message(MessageId::BackupChangesAfter, Some(&time)));
        messages.push(message(MessageId::BackupMakeAnother, None));
    }
    Ok(BackupOutcome {
        file_name,
        as_of,
        record_count,
        key_destroyed_skipped: snapshot.key_destroyed().len() as u64,
        messages,
        diagnostics,
    })
}

/// Steps 3 to 5 on named handles (Revision 1, item 4): write on one handle, flush, `sync_all`,
/// close; verify on a fresh open; publish by hard link.
fn write_verify_publish(
    bytes: &[u8],
    fragments: &[&dyn BackupFragment],
    partial: &Path,
    final_path: &Path,
) -> Result<crate::manifest::Manifest, Error> {
    // Fail fast, before writing a large file, when the name is already taken. This is only an
    // early exit: `publish` is what guarantees no file is ever replaced.
    if final_path.exists() {
        return Err(io_failed(io::ErrorKind::AlreadyExists));
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(partial)
        .map_err(|e| io_failed(e.kind()))?;
    for chunk in bytes.chunks(CHUNK) {
        point("backup.partial.write")?;
        file.write_all(chunk).map_err(|e| io_failed(e.kind()))?;
    }
    file.flush().map_err(|e| io_failed(e.kind()))?;
    file.sync_all().map_err(|e| io_failed(e.kind()))?;
    drop(file);
    point("backup.partial.written")?;

    let manifest = verify_file(partial, fragments)?;
    point("backup.verified")?;

    point("backup.publish")?;
    publish(partial, final_path)?;
    sync_folder(final_path);
    let _ = point("backup.published");
    Ok(manifest)
}

/// Give the verified file its final name without ever replacing a file (FR-043). A hard link
/// fails if the name exists (link(2), CreateHardLinkW). Where the file system has no hard links
/// (FAT32 and exFAT, for example a USB stick), the name is checked and the file renamed; the
/// window left is another program creating that exact name in between. Meep cannot race itself:
/// the store lock admits one running copy (FR-024).
fn publish(partial: &Path, final_path: &Path) -> Result<(), Error> {
    match fs::hard_link(partial, final_path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            Err(io_failed(io::ErrorKind::AlreadyExists))
        }
        Err(_) => {
            if final_path.exists() {
                return Err(io_failed(io::ErrorKind::AlreadyExists));
            }
            fs::rename(partial, final_path).map_err(|e| io_failed(e.kind()))
        }
    }
}

/// On POSIX, flush the folder so the new name survives a crash. Windows cannot open a folder to
/// flush it, and NTFS makes the name durable once the call returns. A failure here leaves a
/// verified file in place, so it is not an error.
fn sync_folder(final_path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = final_path.parent() {
        if let Ok(folder) = std::fs::File::open(dir) {
            let _ = folder.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = final_path;
}

/// Remove `meep-backup-<8 digits>T<6 digits>Z.zip.partial` files in `target_dir`, and nothing
/// else (D103-A). A folder that cannot be read fails the backup before anything is written; a
/// file that cannot be removed is kept and reported (Revision 1, item 7).
fn remove_stale_partials(
    target_dir: &Path,
    diagnostics: &mut Vec<&'static str>,
) -> Result<(), Error> {
    let entries = fs::read_dir(target_dir).map_err(|e| io_failed(e.kind()))?;
    let mut kept = false;
    for entry in entries {
        let entry = entry.map_err(|e| io_failed(e.kind()))?;
        let name = entry.file_name();
        if name.to_str().is_some_and(is_stale_partial) && fs::remove_file(entry.path()).is_err() {
            kept = true;
        }
    }
    if kept {
        diagnostics.push(codes::BACKUP_STALE_PARTIAL_KEPT);
    }
    Ok(())
}

/// Exactly `meep-backup-YYYYMMDDTHHMMSSZ.zip.partial`.
pub fn is_stale_partial(name: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix("meep-backup-")
        .and_then(|rest| rest.strip_suffix("Z.zip.partial"))
    else {
        return false;
    };
    let bytes = stamp.as_bytes();
    bytes.len() == 15
        && bytes[8] == b'T'
        && bytes[..8].iter().all(u8::is_ascii_digit)
        && bytes[9..].iter().all(u8::is_ascii_digit)
}

/// `meep-backup-<as-of compact UTC>.zip`.
fn final_name(as_of: OffsetDateTime) -> String {
    format!(
        "meep-backup-{:04}{:02}{:02}T{:02}{:02}{:02}Z.zip",
        as_of.year(),
        u8::from(as_of.month()),
        as_of.day(),
        as_of.hour(),
        as_of.minute(),
        as_of.second()
    )
}

/// How an error from building the archive is reported (Revision 1, item 8). No wildcard: a new
/// variant does not compile until it is placed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// A record could not be read: the backup is refused (D145-C).
    LeftOut,
    /// Kept as it is: a programmer error, or already a backup refusal.
    AsIs,
    /// Anything else: the backup did not finish.
    Failed,
}

pub fn classify(e: &Error) -> Class {
    match e {
        Error::Unreadable { .. } => Class::LeftOut,
        Error::BackupBuildRefused
        | Error::BackupRecordsLeftOut { .. }
        | Error::BackupFailed { .. } => Class::AsIs,
        // D147: a destroyed key never reaches the writer through `read` (it reads as
        // `Unreadable`, and fragments skip it); if one did, it did not finish.
        Error::RecordKeyDestroyed
        // Inside one snapshot, a listed id that is not found is a fragment fault.
        | Error::NotFound
        | Error::AddressInvalid { .. }
        | Error::StoreReadOnly
        | Error::StoreFailed { .. }
        | Error::Stale
        | Error::KindExists
        | Error::UnknownKind
        | Error::DetailRefused { .. }
        | Error::ChainBroken { .. }
        | Error::StoreKeyRejected
        | Error::StoreMissing
        | Error::StoreExists
        | Error::StoreOpenFailed { .. }
        | Error::TestBuildRefused
        | Error::StoreTooNew
        | Error::BackupTooNew
        | Error::BackupDamaged => Class::Failed,
    }
}

/// The distinct records that could not be read: the rows the snapshot left out, every listed
/// record (other than a destroyed key, D147) whose read fails, and `reported`, the one a fragment
/// found unreadable. Only on the refusal path.
fn count_unreadable(snapshot: &dyn Snapshot, reported: Option<RecordId>) -> u64 {
    let destroyed: BTreeSet<RecordId> = snapshot.key_destroyed().iter().copied().collect();
    let mut failing: BTreeSet<RecordId> = snapshot
        .list(None)
        .iter()
        .filter(|e| !destroyed.contains(&e.id) && snapshot.read(e.id).is_err())
        .map(|e| e.id)
        .collect();
    failing.extend(reported);
    snapshot.left_out() + failing.len() as u64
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

fn io_failed(kind: io::ErrorKind) -> Error {
    Error::BackupFailed {
        cause: Cause::Io(kind),
    }
}

/// A named failpoint (PLAN-18); compiled out without `failpoints`.
fn point(name: &str) -> Result<(), Error> {
    meep_core::failpoint!(name).map_err(|e| io_failed(e.kind()))
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::publish;
    use meep_core::errors::{Cause, Error};
    use std::io::ErrorKind;

    /// FR-043, Revision 1 item 3 (break: `rename` in place of `hard_link`): publishing never
    /// replaces a file that already holds the final name, even when it appears after the early
    /// check, and the file left there is untouched.
    #[test]
    fn publishing_never_replaces_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join("b.zip.partial");
        let final_path = dir.path().join("b.zip");
        std::fs::write(&partial, b"new").unwrap();
        std::fs::write(&final_path, b"earlier").unwrap();
        assert_eq!(
            publish(&partial, &final_path),
            Err(Error::BackupFailed {
                cause: Cause::Io(ErrorKind::AlreadyExists)
            })
        );
        assert_eq!(std::fs::read(&final_path).unwrap(), b"earlier");
    }

    #[test]
    fn publishing_to_a_free_name_gives_the_file_that_name() {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join("b.zip.partial");
        let final_path = dir.path().join("b.zip");
        std::fs::write(&partial, b"new").unwrap();
        publish(&partial, &final_path).unwrap();
        assert_eq!(std::fs::read(&final_path).unwrap(), b"new");
    }
}
