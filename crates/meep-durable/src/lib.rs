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

#[cfg(unix)]
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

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
/// opened, and mode 0600 on Unix from its first byte, less whatever the umask takes away (the umask can only take rights
/// away, so under umask 0777 the file has no rights at all). Windows has no mode bits;
/// there the file takes the protection of its folder (FR-003). One owner for the store, its key slots and
/// the backup writer (review F7).
pub fn create_owner_only(path: &Path) -> io::Result<fs::File> {
    #[cfg(feature = "probe")]
    if probe::creations_fail(path) {
        return Err(io::ErrorKind::StorageFull.into());
    }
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
    /// The folder's own user may not read, write or enter it; the mode found is given, for example `0o500`.
    /// A new folder can come out like this: the process umask can take rights away from the 0700 asked for.
    /// Nothing repairs it: the folder stays as it is, empty, until its user puts it right, so every later call
    /// is refused the same way until then. The words that tell the user how are the caller's, not this crate's.
    OwnerShutOut(u32),
    /// The folder belongs to another user.
    OtherOwner,
    /// A folder above it, or a link on the way, could be changed by another user: it is owned by neither
    /// this user nor root, or group or others may write to it without the sticky bit, or (for the folder it
    /// lives in) at all; or a `..` in a link's target, or something that is not a folder, is on the way. Whoever
    /// may write there can swap the folder after it was checked.
    UnsafeAncestor,
    /// More than 40 links on the way to the folder it lives in (a loop, or a route nobody means).
    TooManyLinks,
    /// The path has a `..`; it is refused before anything is looked at or created.
    ParentDir,
    /// This system's permissions are not judged (Windows and macOS today): the name is a real folder, but
    /// nothing says only its owner can use it. This is not a good answer and must not be treated as one.
    NotJudged,
    /// The folder could not be created or read. This includes "permission denied" on the file created
    /// to learn the user ID: another user's 0700 folder, but also this user's own folder that is not
    /// writable (the mode shows it as `OwnerShutOut`; a read-only disk is seen only here), so it is not
    /// reported as `OtherOwner`.
    Io(io::Error),
}

/// The good answer of `private_folder`, and what it stands for: on Unix, the folder is a real folder (not a
/// link), its mode gives its user every right and group and others nothing, it belongs to this user, and every
/// folder above it, and every link on the way, is owned by this user or root and cannot be changed by others
/// (the folder it lives in by no one else at all). It says nothing about access control lists, mounts or what
/// the user's own programs do, and nothing about a later moment.
#[must_use = "this says only what was judged; read the doc of `private_folder`"]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeOwnerAncestorsJudged {
    _sealed: (),
}

/// Make the folder `path` or accept the one already there, and say what was judged, or refuse. It never
/// repairs: a wider mode, a link or another owner is reported and the folder is left as found.
/// (F1, FR-052, FOUND-11, N8.)
///
/// **What is judged (Unix other than macOS).** `..` in the path is refused. The route to the folder it lives
/// in is walked from the root one part at a time, and the system never follows a link for it: each folder a part
/// stands in is judged, each link is read as a link, its own owner judged, and its target walked the same way
/// (at most 40 links, then `TooManyLinks`; a `..` inside a link's target is refused, the smaller choice than
/// going up a judged folder). Each folder must be owned by this user or root and must not be writable by group
/// or others unless it has the sticky bit (the folder
/// it lives in must not be writable by them at all, so a shared temporary folder is refused as parent: others
/// could block the name). All of that is judged before a folder is created, so such a refusal leaves no new
/// folder (a short-lived file is made and removed in the parent to learn this user's ID). A new folder is asked
/// for with mode 0700, from which the umask can only take rights away; then it is read back with
/// `symlink_metadata`: a link, a non-folder, any group or other permission, a right its own user lacks, or
/// another owner is refused. The owner test needs no new crate: the user ID
/// of an existing folder on Linux is compared with the filesystem UID from
/// /proc/thread-self/status. This needs no probe or free space in the folder.
/// Other Unix platforms use the ID of a file Meep has just created in it.
///
/// **Not judged: `NotJudged`.** Where permissions are not judged (Windows, and macOS, where an inherited
/// access control list can grant access although the mode reads 0700) it returns `NotJudged` after the link,
/// folder and Unix checks, and fails closed until a platform judgement of its own exists. A caller must not
/// treat `NotJudged` as good: it needs that platform check before it relies on the folder. Nothing calls this
/// function yet.
///
/// **What remains between check and use.** The user's own programs and root can do anything. Any folder
/// judged here may be replaced by its owner or root between this call and the use; the checks narrow who can
/// do that, they do not freeze the path. A refusal for a race after creation leaves the folder just made.
/// So does a refusal as `OwnerShutOut` for a new folder, when the umask took rights from the 0700 asked for: the
/// empty folder stays until its user puts it right, and each later call is refused the same way.
pub fn private_folder(path: &Path) -> Result<ModeOwnerAncestorsJudged, PrivateFolderError> {
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(PrivateFolderError::ParentDir);
    }
    // A trailing slash is dropped: the system would follow a link through it.
    let clean: PathBuf = path.components().collect();
    let path = std::path::absolute(&clean).map_err(PrivateFolderError::Io)?;
    judge_permissions(&path)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn judge_permissions(path: &Path) -> Result<ModeOwnerAncestorsJudged, PrivateFolderError> {
    judge_unix(path)
}

/// An inherited access control list can grant access although the mode reads 0700, and mode bits do not
/// show it: judged by nothing yet.
#[cfg(target_os = "macos")]
fn judge_permissions(path: &Path) -> Result<ModeOwnerAncestorsJudged, PrivateFolderError> {
    let _mode_owner_and_ancestors = judge_unix(path)?;
    Err(PrivateFolderError::NotJudged)
}

#[cfg(not(unix))]
fn judge_permissions(path: &Path) -> Result<ModeOwnerAncestorsJudged, PrivateFolderError> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => create_private_folder(path)?,
        Err(e) => return Err(PrivateFolderError::Io(e)),
    }
    check_folder_kind(path)?;
    Err(PrivateFolderError::NotJudged)
}

#[cfg(unix)]
fn judge_unix(path: &Path) -> Result<ModeOwnerAncestorsJudged, PrivateFolderError> {
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // The parent is judged first, so a refusal leaves no new folder.
            #[cfg(target_os = "linux")]
            let user = new_folder_owner(filesystem_uid(), || probe_owner(parent(path)))?;
            #[cfg(not(target_os = "linux"))]
            let user = probe_owner(parent(path))?;
            check_ancestors(path, user)?;
            create_private_folder(path)?;
            return check_private_folder(path, || Ok(user));
        }
        Err(e) => return Err(PrivateFolderError::Io(e)),
    }
    #[cfg(target_os = "linux")]
    {
        check_private_folder(path, filesystem_uid)
    }
    #[cfg(not(target_os = "linux"))]
    check_private_folder(path, || probe_owner(path))
}

/// Linux exposes real, effective, saved and filesystem UIDs, in that order.
/// Use this thread's filesystem UID, even when a full volume cannot hold a
/// probe. Missing or unreadable procfs leaves ownership unverified.
#[cfg(target_os = "linux")]
fn filesystem_uid() -> Result<u32, PrivateFolderError> {
    let status = fs::read("/proc/thread-self/status").map_err(PrivateFolderError::Io)?;
    let overflow =
        fs::read_to_string("/proc/sys/kernel/overflowuid").map_err(PrivateFolderError::Io)?;
    unique_owner(parse_filesystem_uid(&status)?, &overflow)
}

// Unmapped owners can appear under one shared ID in a user namespace.
#[cfg(any(target_os = "linux", test))]
fn unique_owner(uid: u32, overflow: &str) -> Result<u32, PrivateFolderError> {
    match overflow.trim().parse::<u32>() {
        Ok(shared) if shared != uid => Ok(uid),
        _ => Err(PrivateFolderError::NotJudged),
    }
}

// The UID used at cleanup must agree with the one seen on this mount.
#[cfg(any(target_os = "linux", test))]
fn new_folder_owner(
    user: Result<u32, PrivateFolderError>,
    probe: impl FnOnce() -> Result<u32, PrivateFolderError>,
) -> Result<u32, PrivateFolderError> {
    let uid = user?;
    if probe()? != uid {
        return Err(PrivateFolderError::OtherOwner);
    }
    Ok(uid)
}

#[cfg(any(target_os = "linux", test))]
fn parse_filesystem_uid(status: &[u8]) -> Result<u32, PrivateFolderError> {
    status
        .split(|&byte| byte == b'\n')
        .find_map(|line| line.strip_prefix(b"Uid:"))
        .and_then(|fields| std::str::from_utf8(fields).ok())
        .and_then(|fields| fields.split_ascii_whitespace().nth(3))
        .and_then(|uid| uid.parse().ok())
        .ok_or(PrivateFolderError::NotJudged)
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

/// The name is a real folder, not a link and not something else; its metadata, read without following.
fn check_folder_kind(path: &Path) -> Result<fs::Metadata, PrivateFolderError> {
    let meta = fs::symlink_metadata(path).map_err(PrivateFolderError::Io)?;
    if meta.file_type().is_symlink() {
        return Err(PrivateFolderError::IsALink);
    }
    if !meta.is_dir() {
        return Err(PrivateFolderError::NotAFolder);
    }
    Ok(meta)
}

#[cfg(any(unix, test))]
fn check_owner_mode(mode: u32) -> Result<(), PrivateFolderError> {
    if mode & 0o077 != 0 {
        return Err(PrivateFolderError::TooWide(mode & 0o777));
    }
    if mode & 0o700 != 0o700 {
        return Err(PrivateFolderError::OwnerShutOut(mode & 0o777));
    }
    Ok(())
}

/// The Unix judgement. `user` gives this user's ID, asked for only once the mode is private: the same path
/// `private_folder` takes, with the ID passed in so a test can give a foreign one.
#[cfg(unix)]
fn check_private_folder(
    path: &Path,
    user: impl FnOnce() -> Result<u32, PrivateFolderError>,
) -> Result<ModeOwnerAncestorsJudged, PrivateFolderError> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let meta = check_folder_kind(path)?;
    let mode = meta.permissions().mode();
    check_owner_mode(mode)?;
    let user = user()?;
    if meta.uid() != user {
        return Err(PrivateFolderError::OtherOwner);
    }
    check_ancestors(path, user)?;
    Ok(ModeOwnerAncestorsJudged { _sealed: () })
}

/// Every folder above `path` up to the root.
#[cfg(unix)]
fn check_ancestors(path: &Path, user: u32) -> Result<(), PrivateFolderError> {
    match path.parent() {
        Some(parent) => judge_route(parent, user),
        None => Ok(()),
    }
}

/// One step of a route still to go. A link's target is split into these and put in front of the rest.
#[cfg(unix)]
enum Part {
    /// Start again at the root (an absolute link target).
    Root,
    /// A `..`: only a link's target can have one, and it is refused (going up one judged folder would need
    /// the folders already walked; refusing is the smaller choice).
    Parent,
    Name(OsString),
}

/// The most links followed on one route; one more is `TooManyLinks`.
#[cfg(unix)]
const MAX_LINKS: u32 = 40;

/// The parts of `path`, last first, so that `Vec::pop` gives the first.
#[cfg(unix)]
fn parts_of(path: &Path) -> Vec<Part> {
    let mut parts: Vec<Part> = path
        .components()
        .filter_map(|component| match component {
            Component::RootDir => Some(Part::Root),
            Component::ParentDir => Some(Part::Parent),
            Component::Normal(name) => Some(Part::Name(name.to_os_string())),
            Component::CurDir | Component::Prefix(_) => None,
        })
        .collect();
    parts.reverse();
    parts
}

/// Walk to `dir` one part at a time from the root, never letting the system follow a link. For each part,
/// the folder it stands in is judged, then the part is read with `symlink_metadata`: a folder is entered; a
/// link must belong to this user or root (anyone else could repoint it) and its target's parts go in front of
/// the rest (an absolute target starts again at the root); anything else is refused. At the end the folder
/// reached, the one the new name lives in, is judged strictly.
#[cfg(unix)]
fn judge_route(dir: &Path, user: u32) -> Result<(), PrivateFolderError> {
    use std::os::unix::fs::MetadataExt;
    let mut todo = parts_of(dir);
    let mut current = PathBuf::from("/");
    let mut links = 0u32;
    while let Some(part) = todo.pop() {
        match part {
            Part::Root => current = PathBuf::from("/"),
            Part::Parent => return Err(PrivateFolderError::UnsafeAncestor),
            Part::Name(name) => {
                judge_folder_at(&current, user, false)?;
                let next = current.join(name);
                let meta = fs::symlink_metadata(&next).map_err(PrivateFolderError::Io)?;
                if meta.file_type().is_symlink() {
                    links += 1;
                    if links > MAX_LINKS {
                        return Err(PrivateFolderError::TooManyLinks);
                    }
                    if !trusted_owner(meta.uid(), user) {
                        return Err(PrivateFolderError::UnsafeAncestor);
                    }
                    let target = fs::read_link(&next).map_err(PrivateFolderError::Io)?;
                    todo.extend(parts_of(&target));
                } else if meta.is_dir() {
                    current = next;
                } else {
                    return Err(PrivateFolderError::UnsafeAncestor);
                }
            }
        }
    }
    judge_folder_at(&current, user, true)
}

/// `judge_folder` for the folder at `path`, read without following.
#[cfg(unix)]
fn judge_folder_at(path: &Path, user: u32, is_the_parent: bool) -> Result<(), PrivateFolderError> {
    let meta = fs::symlink_metadata(path).map_err(PrivateFolderError::Io)?;
    judge_folder(&meta, user, is_the_parent)
}

/// Owned by this user or root.
#[cfg(unix)]
fn trusted_owner(owner: u32, user: u32) -> bool {
    owner == user || owner == 0
}

/// One folder on the way: a folder, owned by this user or root, and not writable by group or others, unless it
/// has the sticky bit and is not the folder the new name lives in.
#[cfg(unix)]
fn judge_folder(
    meta: &fs::Metadata,
    user: u32,
    is_the_parent: bool,
) -> Result<(), PrivateFolderError> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let mode = meta.permissions().mode();
    let others_may_write = mode & 0o022 != 0;
    let sticky = mode & 0o1000 != 0;
    let swappable = others_may_write && (is_the_parent || !sticky);
    if meta.is_dir() && trusted_owner(meta.uid(), user) && !swappable {
        Ok(())
    } else {
        Err(PrivateFolderError::UnsafeAncestor)
    }
}

/// The user ID of a file created in `folder` by this process, removed again before returning.
#[cfg(unix)]
fn probe_owner(folder: &Path) -> Result<u32, PrivateFolderError> {
    probe_owner_with(folder, next_probe_name)
}

/// A name no other call in this process uses: the process ID and a counter.
#[cfg(unix)]
fn next_probe_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!(
        ".meep-owner-probe-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// `probe_owner` with the names given: a name already taken (a leftover, or another process) is skipped
/// once, and the file found there is never touched.
#[cfg(unix)]
fn probe_owner_with(
    folder: &Path,
    mut next_name: impl FnMut() -> String,
) -> Result<u32, PrivateFolderError> {
    use std::os::unix::fs::MetadataExt;
    let mut retries = 0;
    let (probe, file) = loop {
        let probe = folder.join(next_name());
        match create_owner_only(&probe) {
            Ok(file) => break (probe, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && retries < 1 => retries += 1,
            Err(e) => return Err(PrivateFolderError::Io(e)),
        }
    };
    let uid = file.metadata().map(|m| m.uid());
    drop(file);
    remove_if_present(&probe).map_err(PrivateFolderError::Io)?;
    uid.map_err(PrivateFolderError::Io)
}

#[cfg(all(test, unix))]
mod tests {
    use super::{
        PrivateFolderError, check_ancestors, check_private_folder, probe_owner, probe_owner_with,
    };
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    // ERR-01: test code may unwrap; a helper is not itself a test, so clippy needs the allow.
    #[allow(clippy::unwrap_used)]
    fn private_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    /// F1, N8: the owner test on a real folder, through the function `private_folder` uses, with a
    /// foreign user ID passed in (the real second user is a manual case, quickstart 38).
    #[test]
    fn another_owner_is_refused() {
        let dir = private_dir();
        // Not the temporary folder itself: its parent is a shared one, refused as the folder's parent.
        let folder = dir.path().join("f");
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        let me = probe_owner(&folder).unwrap();
        assert!(check_private_folder(&folder, || Ok(me)).is_ok());
        let err = check_private_folder(&folder, || Ok(me.wrapping_add(1))).unwrap_err();
        assert!(matches!(err, PrivateFolderError::OtherOwner), "{err:?}");
    }

    /// A folder above, owned by someone else, is refused (skipped as root, which is trusted as an owner).
    #[test]
    fn an_ancestor_of_another_owner_is_refused() {
        let dir = private_dir();
        let me = probe_owner(dir.path()).unwrap();
        if me == 0 {
            return;
        }
        let folder = dir.path().join("f");
        let err = check_ancestors(&folder, me.wrapping_add(1)).unwrap_err();
        assert!(matches!(err, PrivateFolderError::UnsafeAncestor), "{err:?}");
        assert!(check_ancestors(&folder, me).is_ok());
    }

    /// A loop of links ends in its own error, not a hang. (Through `private_folder` the system itself
    /// reports the loop first, as an I/O error, so this goes to the route walk directly.)
    #[test]
    fn a_loop_of_links_ends_in_its_own_error() {
        let dir = private_dir();
        let me = probe_owner(dir.path()).unwrap();
        std::os::unix::fs::symlink(dir.path().join("b"), dir.path().join("a")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("a"), dir.path().join("b")).unwrap();
        let folder = dir.path().join("a").join("private");
        let err = check_ancestors(&folder, me).unwrap_err();
        assert!(matches!(err, PrivateFolderError::TooManyLinks), "{err:?}");
    }

    /// A leftover probe name is skipped once, left alone, and does not stop the check.
    #[test]
    fn a_leftover_probe_file_does_not_refuse() {
        let dir = private_dir();
        fs::write(dir.path().join("taken"), b"synthetic").unwrap();
        let mut names = ["taken", "free"].into_iter().map(String::from);
        probe_owner_with(dir.path(), || names.next().unwrap()).unwrap();
        assert!(dir.path().join("taken").exists());
        assert!(!dir.path().join("free").exists());
    }

    /// Two names taken in a row is an error, not a loop.
    #[test]
    fn two_taken_probe_names_are_an_error() {
        let dir = private_dir();
        fs::write(dir.path().join("taken"), b"synthetic").unwrap();
        let err = probe_owner_with(dir.path(), || "taken".to_string()).unwrap_err();
        assert!(matches!(err, PrivateFolderError::Io(_)), "{err:?}");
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
        static FULL: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
        static FAIL_SYNC: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
        static NO_LINKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Simulate ENOSPC in this directory on the calling test thread.
    pub fn fail_creations_in(dir: &Path) {
        FULL.with(|f| *f.borrow_mut() = Some(dir.to_owned()));
    }

    pub(crate) fn creations_fail(path: &Path) -> bool {
        FULL.with(|f| {
            f.borrow()
                .as_deref()
                .is_some_and(|dir| path.starts_with(dir))
        })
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

#[test]
fn an_existing_folder_cannot_gain_group_or_other_permissions() {
    assert!(check_owner_mode(0o700).is_ok());
    for mode in [0o740, 0o701, 0o777] {
        assert!(
            matches!(check_owner_mode(mode), Err(PrivateFolderError::TooWide(found)) if found == mode)
        );
    }
}

#[test]
fn filesystem_ownership_requires_the_fourth_uid() {
    assert_eq!(
        parse_filesystem_uid(b"Name:\tapp\nUid:\t1 2 3 4\n").unwrap(),
        4
    );
    for bad in [b"Uid:\t1 2 3".as_slice(), b"Uid: 1 2 3 x", b"Gid: 1 2 3 4"] {
        assert!(parse_filesystem_uid(bad).is_err());
    }
}

#[test]
fn no_creation_or_probe_without_a_known_filesystem_owner() {
    let missing = Err(PrivateFolderError::NotJudged);
    let user = new_folder_owner(missing, || panic!("no probe before owner is known"));
    assert!(matches!(user, Err(PrivateFolderError::NotJudged)));
    assert!(matches!(
        new_folder_owner(Ok(10), || Ok(11)),
        Err(PrivateFolderError::OtherOwner)
    ));
    assert_eq!(new_folder_owner(Ok(10), || Ok(10)).unwrap(), 10);
}

#[test]
fn the_shared_unmapped_uid_never_proves_ownership() {
    assert!(unique_owner(65534, "65534\n").is_err());
    assert!(unique_owner(55, "55").is_err());
    assert!(unique_owner(7, "").is_err());
    assert_eq!(unique_owner(7, "55").unwrap(), 7);
}
