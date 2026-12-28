//! The launch file on disk (spec 002 FR-052, FOUND-11; SHELL work order slice 6, F1, F9, T138 and
//! T139, file part). A file with a random name in the private launch folder, written from bytes the
//! caller hands in, and gone after use, after expiry and at the next start.
//!
//! What this file does not do: say what the file contains (slice 8), make the token (slice 7),
//! start the browser (slice 2), or decide where the folder is. The folder is a parameter; it is
//! never built from the store folder (F1), which is given only so that its lock can be taken.
//! Nothing calls this yet.
//!
//! Order of a start (F9): take the store lock, judge the folder, delete old launch files, then write
//! the new one. A start that does not get the lock changes nothing, so the first start's file stays.
//! Nothing is overwritten: the new file is made with `create_new`.

use crate::random::Secret;
use meep_core::errors::Cause;
use meep_durable::{
    ModeOwnerAncestorsJudged, PrivateFolderError, create_owner_only, private_folder,
    remove_durably, sync_dir,
};
use meep_storage::lock::{self, LockOutcome, StoreLock};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a launch file lives (FR-052: 60 seconds after launch).
pub const LAUNCH_LIFETIME: Duration = Duration::from_secs(60);

const NAME_PREFIX: &str = "meep-launch-";
const NAME_SUFFIX: &str = ".html";

/// The name a launch file gets for `secret`: a fixed prefix, the secret as lowercase hexadecimal,
/// a fixed suffix. The same shape is the only one `remove_old` ever deletes.
pub fn launch_file_name(secret: &Secret) -> String {
    let mut name = String::from(NAME_PREFIX);
    for byte in secret.as_bytes() {
        name.push(hex_digit(byte >> 4));
        name.push(hex_digit(byte & 0x0f));
    }
    name.push_str(NAME_SUFFIX);
    name
}

fn hex_digit(nibble: u8) -> char {
    char::from(b"0123456789abcdef"[usize::from(nibble & 0x0f)])
}

/// Whether the WHOLE `name` has the shape of a launch file's own name.
pub fn is_launch_file_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(NAME_PREFIX) else {
        return false;
    };
    let Some(digits) = rest.strip_suffix(NAME_SUFFIX) else {
        return false;
    };
    digits.len() == crate::random::SECRET_BYTES * 2
        && digits
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Why a launch file was not written.
#[derive(Debug)]
pub enum LaunchFileError {
    /// Another running Meep holds the store. Nothing was changed, so its launch file is still there.
    StoreHeld,
    /// Meep cannot tell whether another Meep holds the store, so it refuses as if one does.
    StoreCannotTell(Cause),
    /// The private folder was refused. A folder that shuts its own user out (`OwnerShutOut`) stays as it
    /// is until its user puts it right; this crate does not repair it.
    Folder(PrivateFolderError),
    /// This system's permissions are not judged (Windows, macOS): the folder is a real folder but nothing
    /// says only its user can use it. This is not a good answer, nothing was written, and the caller must not
    /// go on as if it were one. What the user reads is the caller's to decide.
    FolderNotJudged,
    /// An old launch file could not be removed; nothing new was written.
    RemoveOld { name: String, source: io::Error },
    /// A file with this name is already there; it was left alone and nothing was written.
    AlreadyExists,
    /// The new file could not be written, flushed or made durable. A partly written file was removed if it
    /// could be; `left_behind` says whether it is still there.
    Write {
        source: io::Error,
        left_behind: bool,
    },
}

/// What `LaunchFile::expire` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expiry {
    /// The time is not up; the file is still there.
    NotYet,
    /// The time was up and the file is gone.
    Removed,
}

/// A launch file that was written. It is not removed by dropping it: use, expiry and the next start
/// remove it, and each of those reports a failure to the caller.
#[derive(Debug)]
pub struct LaunchFile {
    path: PathBuf,
    folder: PathBuf,
    written_at: Instant,
}

/// A start that got as far as writing: the lock, which the caller keeps for the life of the process,
/// and the file.
#[derive(Debug)]
pub struct Launched {
    pub lock: StoreLock,
    pub file: LaunchFile,
}

/// Take the store lock in `store_dir`, judge `folder`, delete old launch files in it, then write
/// `content` to a new file named from `name`. `now` is the monotonic moment the file counts as
/// written, for `expire`.
pub fn write_launch_file(
    store_dir: &Path,
    folder: &Path,
    name: &Secret,
    content: &[u8],
    now: Instant,
) -> Result<Launched, LaunchFileError> {
    let lock = match lock::acquire(store_dir) {
        LockOutcome::Acquired(lock) => lock,
        LockOutcome::Held => return Err(LaunchFileError::StoreHeld),
        LockOutcome::CannotTell(cause) => return Err(LaunchFileError::StoreCannotTell(cause)),
    };
    let _judged = judge(folder)?;
    remove_old(folder)?;
    let path = folder.join(launch_file_name(name));
    write_new(folder, &path, content)?;
    Ok(Launched {
        lock,
        file: LaunchFile {
            path,
            folder: folder.to_path_buf(),
            written_at: now,
        },
    })
}

fn judge(folder: &Path) -> Result<ModeOwnerAncestorsJudged, LaunchFileError> {
    private_folder(folder).map_err(|e| match e {
        PrivateFolderError::NotJudged => LaunchFileError::FolderNotJudged,
        other => LaunchFileError::Folder(other),
    })
}

/// Delete the launch files an earlier start left. Only a regular file whose whole name has the launch
/// file's shape is touched: a link, a folder and any other name are left alone.
fn remove_old(folder: &Path) -> Result<(), LaunchFileError> {
    let entries = fs::read_dir(folder).map_err(|source| LaunchFileError::RemoveOld {
        name: String::new(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| LaunchFileError::RemoveOld {
            name: String::new(),
            source,
        })?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str().filter(|n| is_launch_file_name(n)) else {
            continue;
        };
        let path = entry.path();
        // Read without following: a link is never a launch file, whatever it is called.
        let is_regular = fs::symlink_metadata(&path)
            .map(|m| m.file_type().is_file())
            .unwrap_or(false);
        if !is_regular {
            continue;
        }
        remove_durably(folder, &path).map_err(|source| LaunchFileError::RemoveOld {
            name: name.to_owned(),
            source,
        })?;
    }
    Ok(())
}

fn write_new(folder: &Path, path: &Path, content: &[u8]) -> Result<(), LaunchFileError> {
    let mut file = match create_owner_only(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(LaunchFileError::AlreadyExists);
        }
        Err(source) => {
            return Err(LaunchFileError::Write {
                source,
                left_behind: false,
            });
        }
    };
    let written = file
        .write_all(content)
        .and_then(|()| file.sync_all())
        .and_then(|()| sync_dir(folder));
    match written {
        Ok(()) => Ok(()),
        Err(source) => {
            drop(file);
            let left_behind = remove_durably(folder, path).is_err();
            Err(LaunchFileError::Write {
                source,
                left_behind,
            })
        }
    }
}

impl LaunchFile {
    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Remove the file after use. A file already gone is not an error; a failure to remove or to flush
    /// the folder is returned.
    pub fn remove(&self) -> io::Result<()> {
        remove_durably(&self.folder, &self.path)
    }

    /// Remove the file if `LAUNCH_LIFETIME` has passed at `now`, which the caller reads from its own
    /// monotonic clock (or hands in, in a test). A failure to remove is returned.
    pub fn expire(&self, now: Instant) -> io::Result<Expiry> {
        if now.saturating_duration_since(self.written_at) < LAUNCH_LIFETIME {
            return Ok(Expiry::NotYet);
        }
        self.remove()?;
        Ok(Expiry::Removed)
    }
}
