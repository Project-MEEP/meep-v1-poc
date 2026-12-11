//! What start-up sees of a restore on disk (WDP-7c Revision 5 section 3, the `observed` input of
//! `route`): each of the store's two files, `store.db` and `store.keys`, in the store folder, in
//! `restore.old/` and in `restore.staging/`, and whether each restore folder is there. Nothing else
//! is evidence: never `-shm`, never any other name (V6). The one addition (owner decision D197): the
//! write-ahead log of a damaged earlier store, only when the record names its hash, since it is then one
//! of the earlier store's files.
//!
//! A file is identified by SHA-256 only where the hashes are still valid: while the record is below
//! Committed, no store has been opened since they were taken (Revision 5 section 2, X1, X2). From
//! Committed on, and with no record, presence only (Z7). A file that is present but not identified
//! (not hashed, or matching no recorded hash) is `Present`: never deleted or moved over by a
//! recovery, which acts only on fixed names and matched hashes (L11).

use super::fs::RestoreFs;
use super::record::{Hashes, Phase, RecordRead};
use meep_core::errors::{Cause, Error, RestoreFolder};
use std::io;
use std::path::Path;

/// The store's database file.
pub const DB_FILE: &str = "store.db";
/// The store's key-slot file.
pub const KEYS_FILE: &str = "store.keys";
/// The store's write-ahead log.
pub const LOG_FILE: &str = "store.db-wal";

/// The folder of `folder`, inside the store folder.
pub fn folder_path(dir: &Path, folder: RestoreFolder) -> std::path::PathBuf {
    dir.join(folder.name())
}

/// One store file in the store folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DirFile {
    Absent,
    /// Its SHA-256 is the record's old hash for this file.
    Old,
    /// Its SHA-256 is the record's staged hash for this file.
    New,
    /// Present and not identified.
    Present,
}

/// One store file in `restore.old/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OldFile {
    Absent,
    /// Its SHA-256 is the record's old hash for this file.
    Old,
    /// Present and not identified.
    Present,
}

/// One store file in `restore.staging/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StagedFile {
    Absent,
    /// Its SHA-256 is the record's staged hash for this file.
    New,
    /// Present and not identified.
    Present,
}

/// A store's two files, in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StoreFiles<T> {
    pub db: T,
    pub keys: T,
}

/// The earlier store's write-ahead log, where the record names one (D197): in the store folder, and in
/// `restore.old/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LogFile {
    pub dir: DirFile,
    pub old: OldFile,
}

/// Everything `route` decides on, besides the record and the computer id. A restore folder that is
/// not there is `None`, and so is the log when the record names none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Observed {
    pub dir: StoreFiles<DirFile>,
    pub old: Option<StoreFiles<OldFile>>,
    pub staging: Option<StoreFiles<StagedFile>>,
    pub log: Option<LogFile>,
}

fn read_failed(e: &io::Error) -> Error {
    Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// The names in `path`, or `None` when there is no such folder. Any other failure is an error: a
/// start that cannot see is refused, never routed on a guess.
fn names(fs: &dyn RestoreFs, path: &Path) -> Result<Option<Vec<String>>, Error> {
    match fs.list(path) {
        Ok(names) => Ok(Some(names)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(read_failed(&e)),
    }
}

/// The hashes a file may be identified by: the old store's and the staged store's, each when the
/// record holds them and the phase allows hashes.
struct Known {
    old: Option<Hashes>,
    new: Option<Hashes>,
}

/// Where the log whose recorded hash is `hash` stands now. No staged store has a log, so only the old
/// hash can identify it.
fn log_file(fs: &dyn RestoreFs, dir: &Path, hash: [u8; 32]) -> Result<LogFile, Error> {
    let seen = |folder: &Path| match fs.sha256(&folder.join(LOG_FILE)) {
        Ok(found) if found == hash => Ok(Seen::Old),
        Ok(_) => Ok(Seen::Unknown),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Seen::Absent),
        Err(e) => Err(read_failed(&e)),
    };
    Ok(LogFile {
        dir: in_dir(seen(dir)?),
        old: in_old(seen(&folder_path(dir, RestoreFolder::Old))?),
    })
}

/// What one file is: absent, or present and matching the old hash, the new hash, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    Absent,
    Old,
    New,
    Unknown,
}

fn seen(
    fs: &dyn RestoreFs,
    folder: &Path,
    names: &[String],
    file: &str,
    known: &Known,
    pick: fn(&Hashes) -> [u8; 32],
) -> Result<Seen, Error> {
    if !names.iter().any(|n| n == file) {
        return Ok(Seen::Absent);
    }
    if known.old.is_none() && known.new.is_none() {
        return Ok(Seen::Unknown);
    }
    let hash = fs.sha256(&folder.join(file)).map_err(|e| read_failed(&e))?;
    if known.old.as_ref().is_some_and(|h| pick(h) == hash) {
        return Ok(Seen::Old);
    }
    if known.new.as_ref().is_some_and(|h| pick(h) == hash) {
        return Ok(Seen::New);
    }
    Ok(Seen::Unknown)
}

fn files(
    fs: &dyn RestoreFs,
    folder: &Path,
    names: &[String],
    known: &Known,
) -> Result<StoreFiles<Seen>, Error> {
    Ok(StoreFiles {
        db: seen(fs, folder, names, DB_FILE, known, |h| h.db)?,
        keys: seen(fs, folder, names, KEYS_FILE, known, |h| h.keys)?,
    })
}

fn in_dir(s: Seen) -> DirFile {
    match s {
        Seen::Absent => DirFile::Absent,
        Seen::Old => DirFile::Old,
        Seen::New => DirFile::New,
        Seen::Unknown => DirFile::Present,
    }
}

/// In `restore.old/` only the old hash identifies a file.
fn in_old(s: Seen) -> OldFile {
    match s {
        Seen::Absent => OldFile::Absent,
        Seen::Old => OldFile::Old,
        Seen::New | Seen::Unknown => OldFile::Present,
    }
}

/// In `restore.staging/` only the staged hash identifies a file.
fn in_staging(s: Seen) -> StagedFile {
    match s {
        Seen::Absent => StagedFile::Absent,
        Seen::New => StagedFile::New,
        Seen::Old | Seen::Unknown => StagedFile::Present,
    }
}

/// Look at the store folder `dir` for `record`. Reads only.
pub fn observe(fs: &dyn RestoreFs, dir: &Path, record: &RecordRead) -> Result<Observed, Error> {
    let known = match record {
        // Below Committed, no store has been opened since the hashes were taken.
        RecordRead::Valid(r) if r.phase < Phase::Committed || r.phase == Phase::RollingBack => {
            Known {
                old: Some(r.old_files),
                new: r.staged_files,
            }
        }
        _ => Known {
            old: None,
            new: None,
        },
    };
    let in_dir_names = names(fs, dir)?.unwrap_or_default();
    let dir_files = files(fs, dir, &in_dir_names, &known)?;
    let folder = |which: RestoreFolder| -> Result<Option<StoreFiles<Seen>>, Error> {
        let path = folder_path(dir, which);
        match names(fs, &path)? {
            Some(n) => Ok(Some(files(fs, &path, &n, &known)?)),
            None => Ok(None),
        }
    };
    Ok(Observed {
        dir: StoreFiles {
            db: in_dir(dir_files.db),
            keys: in_dir(dir_files.keys),
        },
        old: folder(RestoreFolder::Old)?.map(|f| StoreFiles {
            db: in_old(f.db),
            keys: in_old(f.keys),
        }),
        staging: folder(RestoreFolder::Staging)?.map(|f| StoreFiles {
            db: in_staging(f.db),
            keys: in_staging(f.keys),
        }),
        log: known
            .old
            .and_then(|old| old.log)
            .map(|hash| log_file(fs, dir, hash))
            .transpose()?,
    })
}
