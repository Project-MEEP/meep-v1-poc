//! Making name changes in a folder durable, the same way everywhere Meep needs it (spec 002
//! FOUND-06, FR-043; WDP-7c Revision 3, N1 and N8). One owner for one decision: the backup writer,
//! the first run and the key-slot rewrap use these, and so will restore.
//!
//! What each platform promises:
//! - **Unix:** a folder is opened and `fsync`ed, which POSIX documents as making its entries
//!   durable.
//! - **Windows:** a folder is opened with `GENERIC_READ | GENERIC_WRITE` and
//!   `FILE_FLAG_BACKUP_SEMANTICS` (`CreateFileW` documents that flag as needed to open a folder) and
//!   flushed with `FlushFileBuffers` (`sync_all`). Microsoft does not document that this persists
//!   name changes, nor that NTFS recovers them in the order they were made. It is the strongest
//!   step available without unsafe code, so callers never rely on ordering alone: a recovery checks
//!   what is on disk (WDP-7c Revision 3).
#![forbid(unsafe_code)]

use std::fs;
use std::io;
use std::path::Path;

/// The test-only marker the release check looks for (FOUND-07): present only with `probe`.
#[cfg(feature = "probe")]
#[used]
static PROBE_MARKER: &str = "MEEP_TEST_FEATURE_DURABLE_PROBE";

/// The test-only features of meep-durable compiled in, as `crate/feature`, for the start-up guard in
/// meep-storage (FOUND-07 item 3, D13c; review F33). Empty in a product build.
pub fn compiled_test_features() -> Vec<&'static str> {
    if cfg!(feature = "probe") {
        vec!["meep-durable/probe"]
    } else {
        Vec::new()
    }
}

/// Flush `dir`, so the names created, renamed or removed in it survive a power loss as far as the
/// platform allows. An error is returned, never swallowed: a folder that cannot be opened or
/// flushed is not durable.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(feature = "probe")]
    if probe::sync_should_fail(dir) {
        return Err(io::Error::other("probe: injected folder-flush failure"));
    }
    open_dir(dir)?.sync_all()?;
    #[cfg(feature = "probe")]
    probe::record(dir);
    Ok(())
}

#[cfg(unix)]
fn open_dir(dir: &Path) -> io::Result<fs::File> {
    fs::File::open(dir)
}

#[cfg(windows)]
fn open_dir(dir: &Path) -> io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // winnt.h; `FlushFileBuffers` needs a handle with write access.
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    // winbase.h; without it, a folder cannot be opened at all.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    fs::OpenOptions::new()
        .access_mode(GENERIC_READ | GENERIC_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)
}

#[cfg(not(any(unix, windows)))]
fn open_dir(_dir: &Path) -> io::Result<fs::File> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Remove `path`, which must be in `dir`, if it is there, then flush `dir`. A file already gone
/// is not an error; a folder that cannot be flushed is.
pub fn remove_durably(dir: &Path, path: &Path) -> io::Result<()> {
    remove_if_present(path)?;
    sync_dir(dir)
}

/// Remove the folder `folder`, which must be in `dir`, only if it is empty, then flush `dir`
/// (known issue DUR-01; restore's leftover-folder action, WDP-7c 7c2b1 item 5). The removal is never
/// recursive: `std::fs::remove_dir` refuses a folder holding anything, a file or an empty folder,
/// at any depth, and that refusal is returned, so nothing in it is ever deleted. A folder already
/// gone is not an error; a parent that cannot be flushed is.
pub fn remove_empty_dir_durably(dir: &Path, folder: &Path) -> io::Result<()> {
    match fs::remove_dir(folder) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    sync_dir(dir)
}

/// What `rename_no_replace` does where the file system has no hard links (FAT32 and exFAT, for example a
/// USB stick), where the no-replace link cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoLinks {
    /// Fail, changing nothing. A restore uses this: its store folder must support links (WDP-7c, X10).
    Refuse,
    /// Check the name is free, then rename. The window left is another program creating that exact name in
    /// between. The backup writer uses this, so a backup can go to a USB stick (owner decision D158).
    CheckThenRename,
}

/// What `rename_no_replace` did, once the new name exists. Errors are returned only while the new name does
/// not exist yet; from then on the facts are reported, and the caller decides what they mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    /// A hard link was made, so the file had a name at every point; `false` means the `CheckThenRename` path.
    pub linked: bool,
    /// The old name could not be removed, so the file has both names, with equal content.
    pub source_kept: bool,
    /// Every folder flush succeeded. `false` means the names are in place but may not survive a power loss.
    pub flushed: bool,
}

/// Give the file at `from` the name `to`, never replacing a file already called `to`
/// (`std::fs::rename` replaces it, on every platform), and durably. In order:
/// 1. link `to` to the same file, which fails if `to` exists;
/// 2. flush `to`'s folder, so the new name is on disk;
/// 3. remove `from`;
/// 4. flush `from`'s folder.
///
/// The file has a durable name at every point (WDP-7c Revision 4, X3): without step 2, a power loss that kept
/// the removal and lost the link would leave the file under neither name. So if step 2 fails, the old name is
/// kept: the result says `source_kept` and not `flushed`, and steps 3 and 4 are not done (review of #140, S1). A stop between steps 1 and 3 leaves
/// both names on one file, with equal content, which the caller resolves from what is on disk. One owner for
/// this operation: the backup writer publishes with it, and restore moves files with it (review F35).
pub fn rename_no_replace(from: &Path, to: &Path, no_links: NoLinks) -> io::Result<Moved> {
    rename_no_replace_with(from, to, no_links, || {})
}

/// `rename_no_replace`, calling `linked` once the new name is flushed and before the old name is removed: the
/// moment the file has both names. A caller puts its own crash-test point there (the writer's
/// `backup.published`), so a kill can be tested in that window without this crate knowing about failpoints.
/// Not called on the `CheckThenRename` path, which has no such moment.
pub fn rename_no_replace_with(
    from: &Path,
    to: &Path,
    no_links: NoLinks,
    linked: impl FnOnce(),
) -> io::Result<Moved> {
    match hard_link(from, to) {
        Ok(()) => {}
        Err(e) if no_links == NoLinks::CheckThenRename && links_unsupported(&e) => {
            if fs::symlink_metadata(to).is_ok() {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
            }
            fs::rename(from, to)?;
            let flushed = sync_dir(parent(to)).is_ok() && sync_dir(parent(from)).is_ok();
            return Ok(Moved {
                linked: false,
                source_kept: false,
                flushed,
            });
        }
        Err(e) => return Err(e),
    }
    let target_flushed = sync_dir(parent(to)).is_ok();
    linked();
    if !target_flushed {
        // The new name may not be durable yet, so the old one must stay (review of #140, S1).
        return Ok(Moved {
            linked: true,
            source_kept: true,
            flushed: false,
        });
    }
    let source_kept = fs::remove_file(from).is_err() && fs::symlink_metadata(from).is_ok();
    let source_flushed = source_kept || sync_dir(parent(from)).is_ok();
    Ok(Moved {
        linked: true,
        source_kept,
        flushed: target_flushed && source_flushed,
    })
}

/// `std::fs::hard_link`, which the `probe` feature can make report "unsupported" once, to test the
/// `CheckThenRename` path on a file system that has links.
fn hard_link(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(feature = "probe")]
    if probe::take_no_links() {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    fs::hard_link(from, to)
}

/// Whether a failed `hard_link` means this file system has no hard links, and nothing else:
/// `ErrorKind::Unsupported`, or the operating system's own "not supported" code. Linux returns EPERM for a
/// link on FAT (link(2)); a real permission problem then fails again at the rename, so the fallback never
/// hides it.
pub fn links_unsupported(e: &io::Error) -> bool {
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

/// Create a new file at `path` that only its owner can read: `create_new`, so an existing name is never
/// opened, and mode 0600 on Unix from its first byte, whatever the umask allows. Windows has no mode bits;
/// there the file takes the protection of its folder (FR-003). One owner for the store, its key slots and
/// the backup writer (review F7).
pub fn create_owner_only(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Remove the file at `path`; a file already gone is not an error (review F7).
pub fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Why `private_folder` refused a folder. Nothing is repaired: the folder is left as it was found.
#[derive(Debug)]
pub enum PrivateFolderError {
    /// The name is a link (symbolic link or junction); a link is never followed.
    IsALink,
    /// The name is something other than a folder.
    NotAFolder,
    /// A group or other permission is set; the mode found is given, for example `0o755`.
    TooWide(u32),
    /// The folder belongs to another user.
    OtherOwner,
    /// The folder could not be created or read.
    Io(io::Error),
}

/// Make the folder `path` (its parent must exist) or accept the one already there, only if it is a real
/// folder that only its owner can use, and otherwise refuse. It never repairs: a wider mode, a link or
/// another owner is reported and nothing is changed (F1, FR-052, FOUND-11, N8).
///
/// A new folder is created with mode 0700 on Unix, whatever the umask allows. Then it is read back with
/// `symlink_metadata`, so a link is seen as a link: a link, a non-folder, any group or other permission,
/// or another owner is refused. The owner test needs no new crate: the user ID of the folder is compared
/// with that of a file Meep has just created in it (removed again at once). Windows has no mode bits or
/// user IDs here; the folder keeps the per-user protection it inherits, which the acceptance run checks.
pub fn private_folder(path: &Path) -> Result<(), PrivateFolderError> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => create_private_folder(path)?,
        Err(e) => return Err(PrivateFolderError::Io(e)),
    }
    check_private_folder(path)
}

fn create_private_folder(path: &Path) -> Result<(), PrivateFolderError> {
    #[allow(unused_mut)]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => Ok(()),
        // Created by someone else a moment ago: it is checked like any existing folder.
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(PrivateFolderError::Io(e)),
    }
}

fn check_private_folder(path: &Path) -> Result<(), PrivateFolderError> {
    let meta = fs::symlink_metadata(path).map_err(PrivateFolderError::Io)?;
    if meta.file_type().is_symlink() {
        return Err(PrivateFolderError::IsALink);
    }
    if !meta.is_dir() {
        return Err(PrivateFolderError::NotAFolder);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let mode = meta.permissions().mode();
        if !mode_is_private(mode) {
            return Err(PrivateFolderError::TooWide(mode & 0o777));
        }
        if !same_owner(meta.uid(), probe_owner(path)?) {
            return Err(PrivateFolderError::OtherOwner);
        }
    }
    Ok(())
}

/// No group or other permission bit is set.
#[cfg(unix)]
fn mode_is_private(mode: u32) -> bool {
    mode & 0o077 == 0
}

/// Whether the folder's user ID is the one of a file just created in it.
#[cfg(unix)]
fn same_owner(folder_uid: u32, new_file_uid: u32) -> bool {
    folder_uid == new_file_uid
}

/// The user ID of a file created in `folder` by this process, removed again before returning.
#[cfg(unix)]
fn probe_owner(folder: &Path) -> Result<u32, PrivateFolderError> {
    use std::os::unix::fs::MetadataExt;
    let probe = folder.join(format!(".meep-owner-probe-{}", std::process::id()));
    let file = create_owner_only(&probe).map_err(PrivateFolderError::Io)?;
    let uid = file.metadata().map(|m| m.uid());
    drop(file);
    remove_if_present(&probe).map_err(PrivateFolderError::Io)?;
    uid.map_err(PrivateFolderError::Io)
}

#[cfg(all(test, unix))]
mod tests {
    use super::same_owner;

    /// F1, N8: the owner test, with the two user IDs passed in (the real one is in the acceptance run).
    #[test]
    fn another_owner_is_refused() {
        assert!(!same_owner(1000, 1001));
        assert!(same_owner(1000, 1000));
    }
}

/// The folder a path's name lives in; a bare name lives in the current folder.
fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// Test-only: a record of every folder flush made on this thread, with the names the folder held
/// at that moment, so a test can show a flush happened and what it made durable (WDP-7c
/// Revision 3, N1). Behind the `probe` feature, which only dev-dependencies turn on, so a release
/// build never has it (FOUND-07).
#[cfg(feature = "probe")]
pub mod probe {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    /// One flush: the folder, and its names, sorted.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Flush {
        pub dir: PathBuf,
        pub names: Vec<String>,
    }

    thread_local! {
        static FLUSHES: RefCell<Vec<Flush>> = const { RefCell::new(Vec::new()) };
        static FAIL_SYNC: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
        static NO_LINKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Make the next flush of `dir` on this thread fail, once.
    pub fn fail_next_sync(dir: &Path) {
        FAIL_SYNC.with(|f| f.borrow_mut().push(dir.to_path_buf()));
    }

    /// Make the next hard link on this thread report "unsupported", once, as FAT or exFAT does.
    pub fn no_links_next() {
        NO_LINKS.with(|n| n.set(true));
    }

    pub(crate) fn sync_should_fail(dir: &Path) -> bool {
        FAIL_SYNC.with(|f| {
            let mut f = f.borrow_mut();
            match f.iter().position(|d| d == dir) {
                Some(i) => {
                    f.remove(i);
                    true
                }
                None => false,
            }
        })
    }

    pub(crate) fn take_no_links() -> bool {
        NO_LINKS.with(|n| n.replace(false))
    }

    pub(crate) fn record(dir: &Path) {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        FLUSHES.with(|f| {
            f.borrow_mut().push(Flush {
                dir: dir.to_path_buf(),
                names,
            });
        });
    }

    /// Every flush recorded on this thread since the last call, oldest first.
    pub fn take() -> Vec<Flush> {
        FLUSHES.with(|f| std::mem::take(&mut *f.borrow_mut()))
    }

    /// The names held at each flush of `dir` since the last call, oldest first.
    pub fn take_for(dir: &Path) -> Vec<Vec<String>> {
        take()
            .into_iter()
            .filter(|f| f.dir == dir)
            .map(|f| f.names)
            .collect()
    }
}
