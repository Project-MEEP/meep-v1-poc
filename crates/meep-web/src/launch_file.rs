//! The launch file on disk (spec 002 FR-052, FOUND-11; SHELL work order slice 6, F1, F9, T138 and
//! T139, file part). A file with a random name in the private launch folder, written from bytes the
//! caller hands in, and removed by the caller: after an exchange, or on expiry of a later token. At first-launch
//! timeout it stays until the store has closed. Startup sweeps old files (SEC-08, "The order at the end").
//!
//! What this file does not do: say what the file contains (`launch_page.rs`), make the token (slice 7),
//! start the browser (slice 2), or decide where the folder is. The folder is a parameter; it is
//! never built from the store folder (F1). `start.rs` calls this; the program does not yet.
//!
//! The file has no expiry of its own. The token's 60 seconds end in memory (slice 7); the file stays
//! until the caller removes it under the lock (SEC-08). Nothing here reads a clock;
//! `has_waiting_launch` compares the file's date with the time its caller gives.
//!
//! Order of a start (F9): the caller holds the store lock and lends it (`&StoreLock`), so no second
//! lock is taken here and the lock cannot be dropped while the file handle is still used: the borrow
//! ends when the handle is last used. The file itself can stay on disk after that, until the next
//! start deletes it. The start then judges the folder, deletes old launch files and
//! writes the new one with `create_new`. A start that does not get the lock has
//! nothing to lend and so never reaches this code: the first start's file stays.
//!
//! A start with another `XDG_DATA_HOME` holds another store lock, and could delete the first
//! start's live file in a shared launch folder. That is not supported.
//!
//! Nothing here prints a path or a name: the file's name is the one place where a token-sized
//! secret could show, so no `Debug` output or error text of this module shows it. The raw
//! `io::Error` in `OldFileProblem::source` may hold one: a caller must not print it.

use crate::launch_folders::{self, Guards};
use crate::random::{RandomError, SECRET_BYTES, Secret, Source, System};
use meep_durable::{
    PrivateFolderError, create_owner_only, remove_durably, remove_if_present, sync_dir,
};
use meep_storage::lock::StoreLock;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How old a launch file may be, by its date, to be the sign of a Meep that still waits for its
/// sign-in: the token's 60 seconds, and 10 for that Meep to close (SEC-08).
pub const SIGN_AGE_LIMIT: Duration = Duration::from_secs(70);

const NAME_PREFIX: &str = "meep-launch-";
const NAME_SUFFIX: &str = ".html";

/// The name a launch file gets for `secret`: a fixed prefix, the secret as lowercase hexadecimal,
/// a fixed suffix. The same shape is the only one the clean-up ever deletes.
pub(crate) fn launch_file_name(secret: &Secret) -> String {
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
    digits.len() == SECRET_BYTES * 2
        && digits
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `folder` holds the sign of a Meep that still waits for its sign-in (SEC-08, "How a second
/// start waits"): a regular file with a launch file's name whose date is 0 to 70 seconds before `now`.
/// A link, a folder, another name, an older date, a date in the future and a folder that cannot be
/// listed are no sign. The file is not opened. It is a sign only: the store's lock decides.
pub fn has_waiting_launch(folder: &Path, now: SystemTime) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry.file_name().to_str().is_some_and(is_launch_file_name)
            && is_young_file(&entry.path(), now)
    })
}

fn is_young_file(path: &Path, now: SystemTime) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    let age = metadata.modified().map(|date| now.duration_since(date));
    metadata.file_type().is_file() && matches!(age, Ok(Ok(age)) if age <= SIGN_AGE_LIMIT)
}

/// Where the clean-up of old launch files went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldFileStage {
    /// The folder, or one of its entries, could not be read.
    ReadFolder,
    /// An entry with a launch file's name could not be looked at.
    Inspect,
    /// An old launch file could not be removed, or its folder could not be flushed after it:
    /// the file may or may not be gone.
    Remove,
}

/// One failure while cleaning up. An old file holds a dead token, so the start goes on; the caller
/// decides what each failure means. `Debug` shows the stage and the kind of error only; `source` is
/// the raw error and may name a path, so it must not be printed.
pub struct OldFileProblem {
    pub stage: OldFileStage,
    pub source: io::Error,
}

/// What happened to a file that was made but not written whole.
pub enum Cleanup<'l> {
    /// No file was made.
    NothingMade,
    /// The file is gone and its folder is flushed.
    Removed,
    /// The file is gone, but its folder could not be flushed.
    RemovedNotFlushed(io::Error),
    /// The file could not be removed and is still there: try `remove` on the handle again.
    Remains {
        file: Box<LaunchFile<'l>>,
        error: io::Error,
    },
}

/// Why a launch file was not written. No variant shows a path or a name.
pub enum LaunchFileError<'l> {
    /// The operating system gave no random bytes for the name; nothing was touched.
    Random(RandomError),
    /// The private folder was refused. A folder that shuts its own user out (`OwnerShutOut`) stays as it
    /// is until its user puts it right; this crate does not repair it. Nothing in the folder was deleted.
    Folder(PrivateFolderError),
    /// This system's permissions are not judged (macOS): the folder is a real folder but nothing
    /// says only its user can use it. This is not a good answer, no launch file was written or deleted,
    /// and the caller must not go on as if it were one. What the user reads is the caller's to decide.
    /// (A new folder may have been made.)
    FolderNotJudged,
    /// A file or link with the new name is already there; it was left alone and no launch file was written.
    AlreadyExists { old_files: Vec<OldFileProblem> },
    /// The new file failed the permission check (0600 on Unix, private access list on Windows).
    /// Nothing was written into it. The caller can see whether cleanup succeeded.
    NotOwnerOnly {
        cleanup: Cleanup<'l>,
        old_files: Vec<OldFileProblem>,
    },
    /// The new file could not be made, written or made durable. `cleanup` says what became of it.
    Write {
        source: io::Error,
        cleanup: Cleanup<'l>,
        old_files: Vec<OldFileProblem>,
    },
}

impl LaunchFileError<'_> {
    /// The file that was made and could not be removed again, for the caller to remove later. Dropping
    /// the error alone would leave it, and its name, in the folder.
    pub(crate) fn leftover(self) -> Option<KeptLaunchFile> {
        match self {
            Self::Write {
                cleanup: Cleanup::Remains { file, .. },
                ..
            }
            | Self::NotOwnerOnly {
                cleanup: Cleanup::Remains { file, .. },
                ..
            } => Some(file.keep()),
            _ => None,
        }
    }
}

impl fmt::Debug for OldFileProblem {
    /// The stage and the kind of error only: an operating-system error can carry a file name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "OldFileProblem({:?}, {:?})",
            self.stage,
            self.source.kind()
        )
    }
}

/// A launch file that was written, kept from outliving the store lock it was written under. It is not
/// removed by dropping it, and neither a panic nor an abort removes it, and no time removes it: the
/// caller calls `remove` (see there), or the next start removes it as an old file. A failure to remove
/// is reported to the caller; nothing retries it.
pub struct LaunchFile<'l> {
    path: PathBuf,
    folder: PathBuf,
    #[cfg(windows)]
    guards: Guards,
    _lock: PhantomData<&'l StoreLock>,
}

/// A start that got as far as writing: the file, and every failure while cleaning up old files.
pub struct Written<'l> {
    pub file: LaunchFile<'l>,
    pub old_files: Vec<OldFileProblem>,
}

/// The disk operations the clean-up needs, so a test can make each one fail on its own, root or not.
pub(crate) trait Disk {
    fn names(&self, folder: &Path) -> io::Result<Vec<io::Result<OsString>>>;
    fn is_regular_file(&self, path: &Path) -> io::Result<bool>;
    fn remove(&self, folder: &Path, path: &Path) -> io::Result<()>;
}

struct Os;

impl Disk for Os {
    fn names(&self, folder: &Path) -> io::Result<Vec<io::Result<OsString>>> {
        Ok(fs::read_dir(folder)?
            .map(|entry| entry.map(|e| e.file_name()))
            .collect())
    }

    /// Read without following: a link is never a launch file, whatever it is called.
    fn is_regular_file(&self, path: &Path) -> io::Result<bool> {
        Ok(fs::symlink_metadata(path)?.file_type().is_file())
    }

    fn remove(&self, folder: &Path, path: &Path) -> io::Result<()> {
        remove_durably(folder, path)
    }
}

/// Judge `folder`, delete old launch files in it, then write `content` to a new file with a random name.
/// `lock` is the store lock the caller holds (F9); it is lent, never taken or kept here.
pub fn write_launch_file<'l>(
    lock: &'l StoreLock,
    folder: &Path,
    content: &[u8],
) -> Result<Written<'l>, LaunchFileError<'l>> {
    write_with(lock, folder, content, &mut System, &Os)
}

pub(crate) fn write_with<'l>(
    _lock: &'l StoreLock,
    folder: &Path,
    content: &[u8],
    source: &mut dyn Source,
    disk: &dyn Disk,
) -> Result<Written<'l>, LaunchFileError<'l>> {
    let secret = Secret::generate_from(source).map_err(LaunchFileError::Random)?;
    let _guards = judge(folder)?;
    let old_files = remove_old(disk, folder);
    write_named(
        _lock,
        folder,
        launch_file_name(&secret),
        content,
        _guards,
        old_files,
    )
}

// Only ordinary startup sweeps old files. A second launch has its own
// name and must never replace a file already there.
pub(super) fn write_answer<'l>(
    lock: &'l StoreLock,
    folder: &Path,
    name: String,
    content: &[u8],
) -> Result<Written<'l>, LaunchFileError<'l>> {
    write_named(lock, folder, name, content, judge(folder)?, Vec::new())
}

fn write_named<'l>(
    _lock: &'l StoreLock,
    folder: &Path,
    name: String,
    content: &[u8],
    _guards: Guards,
    old_files: Vec<OldFileProblem>,
) -> Result<Written<'l>, LaunchFileError<'l>> {
    let path = folder.join(name);
    let file = match create_owner_only(&path) {
        Ok(created) => created,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(LaunchFileError::AlreadyExists { old_files });
        }
        Err(source) => {
            return Err(LaunchFileError::Write {
                source,
                cleanup: Cleanup::NothingMade,
                old_files,
            });
        }
    };
    let handle = LaunchFile {
        path,
        folder: folder.to_path_buf(),
        #[cfg(windows)]
        guards: _guards,
        _lock: PhantomData,
    };
    // Check the actual file before writing any bytes of the page.
    match file_is_owner_only(&file) {
        Ok(true) => {}
        Ok(false) => {
            drop(file);
            return Err(LaunchFileError::NotOwnerOnly {
                cleanup: handle.clean_up(),
                old_files,
            });
        }
        Err(source) => {
            drop(file);
            return Err(LaunchFileError::Write {
                source,
                cleanup: handle.clean_up(),
                old_files,
            });
        }
    }
    match fill(file, content, folder) {
        Ok(()) => Ok(Written {
            file: handle,
            old_files,
        }),
        Err(source) => Err(LaunchFileError::Write {
            source,
            cleanup: handle.clean_up(),
            old_files,
        }),
    }
}

fn judge<'l>(folder: &Path) -> Result<Guards, LaunchFileError<'l>> {
    launch_folders::guard(folder).map_err(|e| match e {
        PrivateFolderError::NotJudged => LaunchFileError::FolderNotJudged,
        other => LaunchFileError::Folder(other),
    })
}

/// Whether the open file has the permission bits 0600, read from the file itself and not from the
/// path, before any content is written. A file whose permission bits differ from 0600 is refused: its
/// owner lacks the right to read or to write, or there is a right too many.
#[cfg(unix)]
pub(crate) fn file_is_owner_only(file: &fs::File) -> io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    Ok(mode_is_owner_only(file.metadata()?.permissions().mode()))
}

#[cfg(windows)]
pub(crate) fn file_is_owner_only(file: &fs::File) -> io::Result<bool> {
    meep_durable::judge_new_file(file)
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn file_is_owner_only(_file: &fs::File) -> io::Result<bool> {
    Ok(false)
}

#[cfg(unix)]
fn mode_is_owner_only(mode: u32) -> bool {
    mode & 0o777 == 0o600
}

fn fill(mut file: fs::File, content: &[u8], folder: &Path) -> io::Result<()> {
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    sync_dir(folder)
}

/// Delete the launch files an earlier start left. Only a regular file whose whole name has the launch
/// file's shape is touched: a link, a folder and any other name (a name that is not text included) are
/// left alone. Every failure is collected, none is skipped silently; only an entry that vanished
/// meanwhile (`NotFound` on its inspection or removal) is not one, and a folder that cannot be listed is.
pub(crate) fn remove_old(disk: &dyn Disk, folder: &Path) -> Vec<OldFileProblem> {
    let mut problems = Vec::new();
    let names = match disk.names(folder) {
        Ok(names) => names,
        Err(source) => {
            // The folder was judged a moment ago: a missing one is a problem, not a vanished entry.
            problems.push(OldFileProblem {
                stage: OldFileStage::ReadFolder,
                source,
            });
            return problems;
        }
    };
    for entry in names {
        let name = match entry {
            Ok(name) => name,
            Err(source) => {
                problems.push(OldFileProblem {
                    stage: OldFileStage::ReadFolder,
                    source,
                });
                continue;
            }
        };
        if !name.to_str().is_some_and(is_launch_file_name) {
            continue;
        }
        let path = folder.join(&name);
        match disk.is_regular_file(&path) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(e) => {
                note(&mut problems, OldFileStage::Inspect, e);
                continue;
            }
        }
        if let Err(e) = disk.remove(folder, &path) {
            note(&mut problems, OldFileStage::Remove, e);
        }
    }
    problems
}

/// Only an entry that vanished meanwhile (`NotFound`) is passed over.
fn note(problems: &mut Vec<OldFileProblem>, stage: OldFileStage, source: io::Error) {
    if source.kind() != io::ErrorKind::NotFound {
        problems.push(OldFileProblem { stage, source });
    }
}

impl<'l> LaunchFile<'l> {
    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The one way to remove the file; nothing removes it by time. The caller calls it at once after
    /// an exchange. Without an exchange it calls it after the store has closed, directly before the
    /// store lock is released (SEC-08, "The order at the end"). A file already gone is not an error.
    /// An error means the file may still be there, or only its folder could not be flushed: trying
    /// again is safe.
    pub fn remove(&self) -> io::Result<()> {
        remove_durably(&self.folder, &self.path)
    }

    /// The same file without the loan of the lock, for a caller that has to close the store, and so to
    /// move the lock, before it removes the file (SEC-08). Its `remove` asks for the lock instead.
    pub fn keep(self) -> KeptLaunchFile {
        KeptLaunchFile {
            path: self.path,
            folder: self.folder,
            #[cfg(windows)]
            _guards: self.guards,
        }
    }

    /// A failed write of `name` whose file could not be removed at once.
    #[cfg(all(test, not(target_os = "macos")))]
    #[allow(clippy::unwrap_used)]
    pub(crate) fn failed_and_left(folder: &Path, name: &str) -> LaunchFileError<'l> {
        LaunchFileError::Write {
            source: io::ErrorKind::StorageFull.into(),
            cleanup: Cleanup::Remains {
                file: Box::new(LaunchFile {
                    path: folder.join(name),
                    folder: folder.to_owned(),
                    #[cfg(windows)]
                    guards: crate::launch_folders::guard(folder).unwrap(),
                    _lock: PhantomData,
                }),
                error: io::ErrorKind::PermissionDenied.into(),
            },
            old_files: Vec::new(),
        }
    }

    /// After a failed write: tell "the file is still there" from "only the folder's flush failed".
    fn clean_up(self) -> Cleanup<'l> {
        match remove_if_present(&self.path) {
            Ok(()) => match sync_dir(&self.folder) {
                Ok(()) => Cleanup::Removed,
                Err(e) => Cleanup::RemovedNotFlushed(e),
            },
            Err(error) => Cleanup::Remains {
                file: Box::new(self),
                error,
            },
        }
    }
}

/// A launch file whose handle lives on while the store closes (`LaunchFile::keep`). It is removed only
/// by `remove`, and only under the store's lock.
pub struct KeptLaunchFile {
    #[cfg(windows)]
    _guards: Guards,
    path: PathBuf,
    folder: PathBuf,
}

impl KeptLaunchFile {
    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// As `LaunchFile::remove`. `_lock` is the lock the file was written under.
    pub fn remove(&self, _lock: &StoreLock) -> io::Result<()> {
        let Self { path, folder, .. } = self;
        remove_durably(folder, path)
    }
}

impl fmt::Debug for KeptLaunchFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeptLaunchFile(..)")
    }
}

impl fmt::Debug for LaunchFile<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LaunchFile(..)")
    }
}

impl fmt::Debug for Written<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Written")
            .field("old_file_problems", &self.old_files.len())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Cleanup<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cleanup::NothingMade => f.write_str("NothingMade"),
            Cleanup::Removed => f.write_str("Removed"),
            Cleanup::RemovedNotFlushed(e) => write!(f, "RemovedNotFlushed({:?})", e.kind()),
            Cleanup::Remains { error, .. } => write!(f, "Remains({:?})", error.kind()),
        }
    }
}

impl fmt::Debug for LaunchFileError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchFileError::Random(_) => f.write_str("Random"),
            LaunchFileError::Folder(e) => write!(f, "Folder({e:?})"),
            LaunchFileError::FolderNotJudged => f.write_str("FolderNotJudged"),
            LaunchFileError::AlreadyExists { old_files } => {
                write!(f, "AlreadyExists(old_file_problems: {})", old_files.len())
            }
            LaunchFileError::NotOwnerOnly { cleanup, old_files } => write!(
                f,
                "NotOwnerOnly({cleanup:?}, old_file_problems: {})",
                old_files.len()
            ),
            LaunchFileError::Write {
                source,
                cleanup,
                old_files,
            } => write!(
                f,
                "Write({:?}, {cleanup:?}, old_file_problems: {})",
                source.kind(),
                old_files.len()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Gives one byte value, over and over, so a test knows the name that will be made.
    #[cfg(all(unix, not(target_os = "macos")))]
    struct Constant(u8);

    #[cfg(all(unix, not(target_os = "macos")))]
    impl Source for Constant {
        fn fill(&mut self, dst: &mut [u8]) -> Result<(), RandomError> {
            dst.fill(self.0);
            Ok(())
        }
    }

    fn launch_name(byte: u8) -> String {
        let digits = format!("{byte:02x}").repeat(32);
        format!("{NAME_PREFIX}{digits}{NAME_SUFFIX}")
    }

    /// A disk that lists what it is given and fails each operation only where a test says so.
    #[derive(Default)]
    struct Fake {
        names: Vec<OsString>,
        list_fails: bool,
        inspect_fails_with: Option<io::ErrorKind>,
        remove_fails_with: Option<io::ErrorKind>,
        directory_like: bool,
        removed: RefCell<Vec<OsString>>,
    }

    impl Disk for Fake {
        fn names(&self, _folder: &Path) -> io::Result<Vec<io::Result<OsString>>> {
            if self.list_fails {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            Ok(self.names.iter().cloned().map(Ok).collect())
        }

        fn is_regular_file(&self, _path: &Path) -> io::Result<bool> {
            match self.inspect_fails_with {
                Some(kind) => Err(io::Error::from(kind)),
                None => Ok(!self.directory_like),
            }
        }

        fn remove(&self, _folder: &Path, path: &Path) -> io::Result<()> {
            if let Some(kind) = self.remove_fails_with {
                return Err(io::Error::from(kind));
            }
            self.removed
                .borrow_mut()
                .push(path.file_name().unwrap_or_default().to_owned());
            Ok(())
        }
    }

    fn fake_with_one_old_file() -> Fake {
        Fake {
            names: vec![OsString::from(launch_name(1))],
            ..Fake::default()
        }
    }

    /// FOUND-11: exactly 0600 and nothing else is owner-only.
    #[cfg(unix)]
    #[test]
    fn only_exactly_0600_is_owner_only() {
        for (mode, ok) in [
            (0o600, true),
            (0o100600, true),
            (0o400, false),
            (0o200, false),
            (0o000, false),
            (0o644, false),
            (0o640, false),
            (0o700, false),
        ] {
            assert_eq!(mode_is_owner_only(mode), ok, "{mode:o}");
        }
    }

    #[test]
    fn a_launch_name_is_a_fixed_shape_with_64_hex_digits() {
        let a = launch_file_name(&Secret::generate().unwrap());
        let b = launch_file_name(&Secret::generate().unwrap());
        assert!(is_launch_file_name(&a));
        assert_ne!(a, b, "two names differ");
        assert_eq!(a.len(), NAME_PREFIX.len() + 64 + NAME_SUFFIX.len());
    }

    #[test]
    fn only_the_whole_shape_counts_as_a_launch_name() {
        let good = launch_name(0xab);
        for bad in [
            String::new(),
            "meep-launch-.html".to_owned(),
            good.replace("meep-launch-", "meep-launch2-"),
            format!("{good}.bak"),
            format!("x{good}"),
            good.to_uppercase(),
            good.replace(".html", ".htm"),
            good[..good.len() - 6].to_owned() + ".html",
            format!("meep-launch-{}g.html", "0".repeat(63)),
        ] {
            assert!(!is_launch_file_name(&bad), "{bad}");
        }
        assert!(is_launch_file_name(&good));
    }

    #[test]
    fn a_failing_removal_is_reported_on_its_own() {
        let disk = Fake {
            remove_fails_with: Some(io::ErrorKind::PermissionDenied),
            ..fake_with_one_old_file()
        };
        let problems = remove_old(&disk, Path::new("f"));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].stage, OldFileStage::Remove);
        assert_eq!(problems[0].source.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn a_failing_inspection_is_reported_on_its_own_and_nothing_is_removed() {
        let disk = Fake {
            inspect_fails_with: Some(io::ErrorKind::PermissionDenied),
            ..fake_with_one_old_file()
        };
        let problems = remove_old(&disk, Path::new("f"));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].stage, OldFileStage::Inspect);
        assert!(disk.removed.borrow().is_empty());
    }

    #[test]
    fn an_unreadable_folder_is_reported() {
        let disk = Fake {
            list_fails: true,
            ..fake_with_one_old_file()
        };
        let problems = remove_old(&disk, Path::new("f"));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].stage, OldFileStage::ReadFolder);
    }

    #[test]
    fn a_file_that_vanished_meanwhile_is_not_a_problem() {
        for stage_fails in [
            Fake {
                inspect_fails_with: Some(io::ErrorKind::NotFound),
                ..fake_with_one_old_file()
            },
            Fake {
                remove_fails_with: Some(io::ErrorKind::NotFound),
                ..fake_with_one_old_file()
            },
        ] {
            assert!(remove_old(&stage_fails, Path::new("f")).is_empty());
        }
    }

    #[test]
    fn a_name_that_is_not_text_is_never_deleted_and_no_problem() {
        #[cfg(unix)]
        let odd = {
            use std::os::unix::ffi::OsStringExt;
            let mut bytes = launch_name(1).into_bytes();
            bytes[12] = 0xff;
            OsString::from_vec(bytes)
        };
        #[cfg(not(unix))]
        let odd = {
            use std::os::windows::ffi::OsStringExt;
            let mut wide: Vec<u16> = launch_name(1).encode_utf16().collect();
            wide[12] = 0xD800;
            OsString::from_wide(&wide)
        };
        let disk = Fake {
            names: vec![odd],
            ..Fake::default()
        };
        assert!(remove_old(&disk, Path::new("f")).is_empty());
        assert!(disk.removed.borrow().is_empty());
    }

    #[test]
    fn something_that_is_not_a_regular_file_is_left_alone() {
        let disk = Fake {
            directory_like: true,
            ..fake_with_one_old_file()
        };
        assert!(remove_old(&disk, Path::new("f")).is_empty());
        assert!(disk.removed.borrow().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_new_file_open_to_others_by_inheritance_is_refused() {
        use std::process::Command;

        // Same children-only fixture as meep-windows-access, confined to an empty test folder.
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("fixture");
        fs::create_dir(&folder).unwrap();
        let system_root = std::env::var_os("SystemRoot").unwrap();
        let output = Command::new(Path::new(&system_root).join("System32").join("icacls.exe"))
            .arg(&folder)
            .args(["/grant", "*S-1-1-0:(OI)(IO)R"])
            .output()
            .unwrap();
        assert!(output.status.success(), "icacls failed");
        let file = fs::File::create_new(folder.join("empty")).unwrap();
        assert!(!file_is_owner_only(&file).unwrap());
    }

    #[test]
    fn debug_shows_neither_a_path_nor_a_name() {
        #[cfg(windows)]
        let root = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let guard = || launch_folders::guard(&root.path().join("Meep").join("launch")).unwrap();
        let name = launch_name(7);
        let hex = &name[NAME_PREFIX.len()..name.len() - NAME_SUFFIX.len()];
        let inside = || io::Error::other(format!("/some/folder/{name}"));
        let file = LaunchFile {
            path: PathBuf::from("/some/folder").join(&name),
            folder: PathBuf::from("/some/folder"),
            #[cfg(windows)]
            guards: guard(),
            _lock: PhantomData,
        };
        let shown = format!("{file:?}");
        let kept = LaunchFile {
            path: file.path.clone(),
            folder: file.folder.clone(),
            #[cfg(windows)]
            guards: guard(),
            _lock: PhantomData,
        };
        let shown = format!("{shown} {:?}", kept.keep());
        let error = LaunchFileError::Write {
            source: inside(),
            cleanup: Cleanup::Remains {
                file: Box::new(file),
                error: inside(),
            },
            old_files: vec![OldFileProblem {
                stage: OldFileStage::Remove,
                source: inside(),
            }],
        };
        let problem = OldFileProblem {
            stage: OldFileStage::Inspect,
            source: inside(),
        };
        let all = format!(
            "{shown} {error:?} {problem:?} {:?}",
            Cleanup::RemovedNotFlushed(inside())
        );
        // The message names the part and does not print it, so a failing run leaks no name either.
        for (part, secret) in [
            ("the random part", hex),
            ("the folder", "some"),
            ("the folder", "folder"),
            ("the name's prefix", NAME_PREFIX),
        ] {
            assert!(!all.contains(secret), "{part} shows");
        }
    }

    // This test uses a Unix symlink and needs a system that judges the folder.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn an_existing_file_stops_the_launch() {
        use meep_storage::lock::{self, LockOutcome};
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let LockOutcome::Acquired(held) = lock::acquire(root.path()) else {
            panic!("the lock was not taken");
        };
        let folder = root.path().join("launch");
        let _judged = meep_durable::private_folder(&folder).unwrap();
        let victim = root.path().join("victim");
        fs::write(&victim, b"keep").unwrap();
        // The name `Constant(5)` will draw, taken by a link: the clean-up leaves links alone.
        let taken = folder.join(launch_name(5));
        symlink(&victim, &taken).unwrap();
        let err = write_with(&held, &folder, b"x", &mut Constant(5), &Os).unwrap_err();
        assert!(
            matches!(err, LaunchFileError::AlreadyExists { .. }),
            "{err:?}"
        );
        assert_eq!(fs::read(&victim).unwrap(), b"keep");
        assert!(
            fs::symlink_metadata(&taken)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    /// A file that cannot be removed (a folder stands in its place, which fails as root too) is
    /// handed back, so the caller can try again once the cause is gone.
    #[test]
    fn a_file_that_remains_after_a_failed_write_is_handed_back_for_a_retry() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Meep").join("launch");
        #[cfg(windows)]
        let guards = launch_folders::guard(&folder).unwrap();
        #[cfg(not(windows))]
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(launch_name(9));
        fs::create_dir(&path).unwrap();
        let file = LaunchFile {
            path: path.clone(),
            folder,
            #[cfg(windows)]
            guards,
            _lock: PhantomData,
        };
        let Cleanup::Remains { file, error } = file.clean_up() else {
            panic!("the file could not be removed, so it remains");
        };
        assert!(file.remove().is_err() && !error.to_string().is_empty());
        fs::remove_dir(&path).unwrap();
        file.remove().unwrap();
    }
}
