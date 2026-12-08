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

    // Steps 3 to 5: write, close, verify from disk, publish. Only the partial this call created is
    // ever removed: `PartialFile` owns it (D150).
    let file_name = final_name(as_of);
    let final_path = target_dir.join(&file_name);
    let partial = target_dir.join(format!("{file_name}.partial"));
    let (manifest, partial_kept) = write_verify_publish(&bytes, fragments, &partial, &final_path)?;
    if partial_kept && !diagnostics.contains(&codes::BACKUP_STALE_PARTIAL_KEPT) {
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
        key_destroyed_skipped: u64::try_from(snapshot.key_destroyed().len()).unwrap_or(u64::MAX),
        messages,
        diagnostics,
    })
}

/// The `.partial` file this backup created, and nothing else (D150; Codex P2 on #134). Only a
/// successful `create_new` makes one, so no path can remove a name this call did not create: a
/// link, folder or file that already held the name is left alone. Dropped while armed (an error
/// or an early return before publishing, or an unwinding panic in a test build) it removes the
/// file, best effort: the name never looks like a finished backup (FR-043). A release build aborts
/// on panic without running Drop, and a crash or kill does not run it either: there the next
/// backup's D103-A sweep removes the stale partial.
///
/// Durability: these steps give process-crash ordering. Power-loss durability rests on the order
/// `sync_all` on the partial, then the hard link, then the folder sync on POSIX, checked by
/// review (WDP-7b 7b2c Revision 1, item 5).
struct PartialFile<'a> {
    path: &'a Path,
    armed: bool,
}

impl<'a> PartialFile<'a> {
    /// Create `path` with `create_new` (mode 0600 on POSIX), returning the guard and the handle.
    fn create(path: &'a Path) -> Result<(PartialFile<'a>, fs::File), Error> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // The backup is plain (FOUND-02): on POSIX only its owner may read it, whatever the
        // umask allows (review round 2). The hard link shares these permissions.
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(path).map_err(|e| io_failed(e.kind()))?;
        Ok((PartialFile { path, armed: true }, file))
    }

    /// After a hard-link publish the partial is a second name for the finished file: remove it
    /// now. Returns whether it is still there (reported, never a failure).
    fn release_linked(mut self) -> bool {
        self.armed = false;
        fs::remove_file(self.path).is_err() && self.path.exists()
    }

    /// After a rename publish the partial name no longer exists, so there is nothing to own.
    fn release_renamed(mut self) {
        self.armed = false;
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
/// close; verify on a fresh open; publish by hard link. Returns the manifest and whether the
/// partial could not be removed after publishing.
fn write_verify_publish(
    bytes: &[u8],
    fragments: &[&dyn BackupFragment],
    partial: &Path,
    final_path: &Path,
) -> Result<(crate::manifest::Manifest, bool), Error> {
    // Fail fast, before writing a large file, when the name is already taken. This is only an
    // early exit: `publish` is what guarantees no file is ever replaced.
    if final_path.exists() {
        return Err(io_failed(io::ErrorKind::AlreadyExists));
    }
    let (owned, mut file) = PartialFile::create(partial)?;
    for chunk in bytes.chunks(CHUNK) {
        point("backup.partial.write")?;
        file.write_all(chunk).map_err(|e| io_failed(e.kind()))?;
    }
    file.flush().map_err(|e| io_failed(e.kind()))?;
    // An injected error here stands for a failed fsync (WDP-7b 7b2c Revision 1).
    point("backup.partial.sync")?;
    file.sync_all().map_err(|e| io_failed(e.kind()))?;
    drop(file);
    point("backup.partial.written")?;

    let manifest = verify_file(partial, fragments)?;
    point("backup.verified")?;

    point("backup.publish")?;
    let published = publish(partial, final_path)?;
    sync_folder(final_path);
    let _ = point("backup.published");
    let kept = match published {
        Published::Linked => owned.release_linked(),
        Published::Renamed => {
            owned.release_renamed();
            false
        }
    };
    Ok((manifest, kept))
}

/// How `publish` gave the file its final name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Published {
    /// A hard link: the partial is a second name for the same file.
    Linked,
    /// A rename, where the file system has no hard links: the partial name is gone.
    Renamed,
}

/// Give the verified file its final name without ever replacing a file (FR-043). A hard link
/// fails if the name exists (link(2), CreateHardLinkW). Where the file system has no hard links
/// (FAT32 and exFAT, for example a USB stick), the name is checked and the file renamed; the
/// window left is another program creating that exact name in between. Meep cannot race itself:
/// the store lock admits one running copy (FR-024).
fn publish(partial: &Path, final_path: &Path) -> Result<Published, Error> {
    match fs::hard_link(partial, final_path) {
        Ok(()) => Ok(Published::Linked),
        Err(e) if links_unsupported(&e) => {
            if final_path.exists() {
                return Err(io_failed(io::ErrorKind::AlreadyExists));
            }
            fs::rename(partial, final_path)
                .map(|()| Published::Renamed)
                .map_err(|e| io_failed(e.kind()))
        }
        // The name is taken, the partial vanished, permission, I/O: the backup did not finish.
        Err(e) => Err(io_failed(e.kind())),
    }
}

/// Whether a failed `hard_link` means this file system has no hard links (review S1), so the
/// fallback may run, and nothing else: `ErrorKind::Unsupported`, or the operating system's own
/// "not supported" code. Linux returns EPERM for a link on FAT (link(2)); a real permission
/// problem then fails again at the rename, so the fallback never hides it.
fn links_unsupported(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::Unsupported {
        return true;
    }
    let Some(code) = e.raw_os_error() else {
        return false;
    };
    // Windows: ERROR_INVALID_FUNCTION (1) and ERROR_NOT_SUPPORTED (50), as FAT and exFAT return.
    #[cfg(windows)]
    let unsupported = [1, 50];
    // EPERM (1) and EOPNOTSUPP (95) on Linux; EPERM (1) and ENOTSUP (45) on macOS.
    #[cfg(target_os = "linux")]
    let unsupported = [1, 95];
    #[cfg(target_os = "macos")]
    let unsupported = [1, 45];
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    let unsupported: [i32; 0] = [];
    unsupported.contains(&code)
}

/// On POSIX, flush the folder so the new name survives a crash. Windows cannot open a folder to
/// flush it, and NTFS makes the name durable once the call returns. A failure here leaves a
/// verified file in place, so it is not an error.
fn sync_folder(final_path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = final_path.parent()
        && let Ok(folder) = std::fs::File::open(dir)
    {
        let _ = folder.sync_all();
    }
    #[cfg(not(unix))]
    let _ = final_path;
}

/// Remove `meep-backup-<8 digits>T<6 digits>Z.zip.partial` files in `target_dir`, and nothing
/// else (D103-A). This is the one place a backup deletes files it did not create, on purpose, and
/// it is bounded (D150 sweep): the exact name pattern Meep makes, regular files only (never a link
/// or folder), and only `target_dir` itself, never below it. A folder that cannot be read fails the backup before anything is written; a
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
        // Regular files only, never following a link: a directory or a symbolic link that
        // happens to carry the name is left alone (review S2). `DirEntry::file_type` does not
        // follow links.
        let regular = entry.file_type().is_ok_and(|t| t.is_file());
        if regular
            && name.to_str().is_some_and(is_stale_partial)
            && fs::remove_file(entry.path()).is_err()
        {
            kept = true;
        }
    }
    if kept {
        diagnostics.push(codes::BACKUP_STALE_PARTIAL_KEPT);
    }
    Ok(())
}

/// Exactly `meep-backup-YYYYMMDDTHHMMSSZ.zip.partial`.
fn is_stale_partial(name: &str) -> bool {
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
enum Class {
    /// A record could not be read: the backup is refused (D145-C).
    LeftOut,
    /// Kept as it is: a programmer error, or already a backup refusal.
    AsIs,
    /// Anything else: the backup did not finish.
    Failed,
}

fn classify(e: &Error) -> Class {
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

    use super::{Class, classify, count_unreadable, is_stale_partial, links_unsupported, publish};
    use meep_core::address::Address;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::detail::DetailKey;
    use meep_core::errors::{AddressReason, Cause, Error};
    use meep_core::fragment::{LogHead, Snapshot};
    use meep_core::ids::{AccountId, RecordId};
    use meep_core::ports::{ChangeLog, Envelope, Provenance, Record, RecordStore};
    use meep_core::testing::{FakeSnapshot, FakeStore};
    use std::io::ErrorKind;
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
            Error::StoreMissing,
            Error::StoreExists,
            Error::StoreOpenFailed { cause: Cause::None },
            Error::TestBuildRefused,
            Error::StoreTooNew,
            Error::BackupTooNew,
            Error::BackupDamaged,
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

    /// Review S1: only "this file system has no hard links" lets the fallback run.
    #[test]
    fn only_an_unsupported_link_takes_the_fallback() {
        use std::io;
        assert!(links_unsupported(&io::Error::from(
            io::ErrorKind::Unsupported
        )));
        for kind in [
            io::ErrorKind::NotFound,
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::AlreadyExists,
            io::ErrorKind::StorageFull,
        ] {
            assert!(!links_unsupported(&io::Error::from(kind)), "{kind:?}");
        }
        #[cfg(windows)]
        {
            assert!(links_unsupported(&io::Error::from_raw_os_error(50)));
            // ERROR_ACCESS_DENIED: a real refusal, not a missing feature.
            assert!(!links_unsupported(&io::Error::from_raw_os_error(5)));
        }
    }

    /// Review S1: a partial that vanished before publishing fails the backup; the fallback rename
    /// is not tried.
    #[test]
    fn a_vanished_partial_fails_publishing() {
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join("b.zip.partial");
        let final_path = dir.path().join("b.zip");
        assert_eq!(
            publish(&partial, &final_path),
            Err(Error::BackupFailed {
                cause: Cause::Io(ErrorKind::NotFound)
            })
        );
        assert!(!final_path.exists());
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
        fn left_out(&self) -> u64 {
            self.left_out
        }
        fn key_destroyed(&self) -> &[RecordId] {
            self.inner.key_destroyed()
        }
    }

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
