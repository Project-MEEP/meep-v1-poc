//! A file opened under its name, and the proof that the name still means that very file. Another program, such as
//! a folder synchroniser, can put another file or a link at a name between two looks at it, so what a backup is
//! gets decided from one open handle, and the name is compared with that handle afterwards.
//!
//! - **Windows:** a link itself is opened, not what it leads to, and the handle does not share "delete", so the
//!   name cannot be moved or replaced while the handle lives. A link never passes. Another reparse point, such as
//!   a file that a folder synchroniser marked or keeps as a placeholder, says nothing about the content: it passes
//!   only `is_still_at_marked`, whose caller proves every byte.
//! - **Unix:** the name must be a regular file with the handle's device and file number.
//!
//! "No" and "it cannot be told" are different answers: after the first there is no backup under that name, after
//! the second there may be.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

/// Open the file at `path` for reading. What it is, `is_still_at` says.
pub(crate) fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // winnt.h: FILE_SHARE_READ and FILE_SHARE_WRITE, without FILE_SHARE_DELETE.
        const SHARED: u32 = 0x1 | 0x2;
        // winbase.h
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options
            .share_mode(SHARED)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(path)
}

/// Whether `file`, from `open(path)`, is a regular file, no link, and still what `path` names; an error when that
/// cannot be told. Ask it after the last read: the answer covers everything read before.
#[cfg(windows)]
pub(crate) fn is_still_at(file: &File, _path: &Path) -> io::Result<bool> {
    let open = file.metadata()?;
    is_plain(open.is_file(), attributes(&open))
}

/// `is_still_at` for a file that was read to its end: a reparse point that is no link passes too, if all its content
/// is on this drive and `proved` says that every byte read is right. Only such a file is asked for that proof.
#[cfg(windows)]
pub(crate) fn is_still_at_marked(
    file: &File,
    _path: &Path,
    proved: impl FnOnce() -> bool,
) -> io::Result<bool> {
    let open = file.metadata()?;
    is_plain_or_marked(open.is_file(), attributes(&open), proved)
}

/// Only Windows has such marks.
#[cfg(not(windows))]
pub(crate) fn is_still_at_marked(
    file: &File,
    path: &Path,
    _proved: impl FnOnce() -> bool,
) -> io::Result<bool> {
    is_still_at(file, path)
}

/// Whether all the content of `file` is on this drive, as far as its attributes tell; `false` also when they
/// cannot be read. Ask it before the first read: reading a placeholder can fetch its content.
#[cfg(windows)]
pub(crate) fn is_all_here(file: &File) -> bool {
    use std::io::Seek;
    let mut asked = file;
    debug_assert!(
        matches!(asked.stream_position(), Ok(0)),
        "asked after a read"
    );
    file.metadata()
        .is_ok_and(|open| holds_all(attributes(&open)))
}

/// Only Windows tells.
#[cfg(not(windows))]
pub(crate) fn is_all_here(_file: &File) -> bool {
    true
}

#[cfg(all(windows, not(test)))]
fn attributes(open: &fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    open.file_attributes()
}

#[cfg(all(windows, test))]
use marks::attributes;

/// A link is not a file for the standard library, so a file with the attribute is a reparse point of another kind.
#[cfg(windows)]
fn is_plain(is_file: bool, attributes: u32) -> io::Result<bool> {
    // winnt.h
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    if is_file && attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(is_file)
}

#[cfg(windows)]
fn is_plain_or_marked(
    is_file: bool,
    attributes: u32,
    proved: impl FnOnce() -> bool,
) -> io::Result<bool> {
    match is_plain(is_file, attributes) {
        Err(_) if holds_all(attributes) && proved() => Ok(true),
        answer => answer,
    }
}

/// Whether no attribute says that content is elsewhere. FILE_ATTRIBUTE_RECALL_ON_OPEN is not asked for: only the
/// listing of a folder gives it, and its value has another meaning for an open file.
#[cfg(windows)]
fn holds_all(attributes: u32) -> bool {
    // winnt.h
    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    attributes & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) == 0
}

#[cfg(unix)]
pub(crate) fn is_still_at(file: &File, path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let open = file.metadata()?;
    match fs::symlink_metadata(path) {
        Ok(named) => Ok(named.is_file() && (open.dev(), open.ino()) == (named.dev(), named.ino())),
        Err(e) if is_gone(&e, path) => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn is_still_at(_file: &File, _path: &Path) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Which file a name leads to, so that two names of one file can be told.
#[cfg(unix)]
pub(crate) type FileId = (u64, u64);
#[cfg(not(unix))]
pub(crate) type FileId = std::path::PathBuf;

/// The file that `path` leads to, links followed: its device and file number.
#[cfg(unix)]
pub(crate) fn id_of(path: &Path) -> io::Result<FileId> {
    use std::os::unix::fs::MetadataExt;
    let found = fs::metadata(path)?;
    Ok((found.dev(), found.ino()))
}

/// The file that `path` leads to, links followed: the one path the system gives it.
#[cfg(not(unix))]
pub(crate) fn id_of(path: &Path) -> io::Result<FileId> {
    fs::canonicalize(path)
}

/// Whether `path` is known to name no regular file: something else has the name, or nothing has it. `false` also
/// when that cannot be told.
pub(crate) fn names_no_file(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(named) => !named.is_file(),
        Err(e) => is_gone(&e, path),
    }
}

/// Whether `e`, from a look at `path`, means that nothing has the name. "Not found" is also the answer when the
/// folder itself is away, for example on a drive that was removed, and the file may then still be in it.
fn is_gone(e: &io::Error, path: &Path) -> bool {
    e.kind() == io::ErrorKind::NotFound
        && path
            .parent()
            .is_some_and(|folder| fs::metadata(folder).is_ok_and(|m| m.is_dir()))
}

/// What a folder synchroniser does to a file's attributes, for this crate's own tests: none of them can make a file
/// that has content and is a reparse point but no link.
#[cfg(all(windows, test))]
pub(crate) mod marks {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::fs::Metadata;
    use std::os::windows::fs::MetadataExt;

    // winnt.h
    pub(crate) const REPARSE_POINT: u32 = 0x400;
    pub(crate) const OFFLINE: u32 = 0x1000;
    pub(crate) const PINNED: u32 = 0x0008_0000;
    pub(crate) const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

    thread_local! {
        static NEXT: RefCell<VecDeque<u32>> = const { RefCell::new(VecDeque::new()) };
    }

    /// Add `marks` to what this thread's next looks at an open file find, one to each look.
    pub(crate) fn at_next_looks(marks: &[u32]) {
        NEXT.set(marks.iter().copied().collect());
    }

    /// How many marks no look has found yet; they are dropped.
    pub(crate) fn not_found() -> usize {
        NEXT.take().len()
    }

    pub(super) fn attributes(open: &Metadata) -> u32 {
        let mark = NEXT.with_borrow_mut(VecDeque::pop_front);
        open.file_attributes() | mark.unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{id_of, is_still_at, names_no_file, open};
    use std::fs;

    /// Breaks: "delete" shared on Windows; the name not compared with the handle on Unix. Either the name cannot
    /// be taken while the file is open, or it is seen that it was.
    #[test]
    fn a_name_taken_while_the_file_is_open_is_refused_or_seen() {
        let dir = tempfile::tempdir().unwrap();
        let (path, other) = (dir.path().join("backup.zip"), dir.path().join("other"));
        fs::write(&path, b"synthetic").unwrap();
        fs::write(&other, b"synthetic").unwrap();
        let file = open(&path).unwrap();
        assert!(is_still_at(&file, &path).unwrap());
        let taken = fs::rename(&other, &path).is_ok();
        assert_eq!(taken, cfg!(unix));
        assert_eq!(is_still_at(&file, &path).unwrap(), !taken);
    }

    /// Breaks: a name that nothing has taken for "cannot be told"; the error of a folder that is away taken for
    /// "nothing has the name". Windows allows neither while the file is open.
    #[cfg(unix)]
    #[test]
    fn a_name_that_is_gone_is_a_no_and_a_folder_that_is_away_is_no_answer() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let path = folder.join("backup.zip");
        fs::write(&path, b"synthetic").unwrap();
        let file = open(&path).unwrap();
        fs::rename(&folder, dir.path().join("moved")).unwrap();
        assert!(is_still_at(&file, &path).is_err());
        fs::rename(dir.path().join("moved"), &folder).unwrap();
        fs::remove_file(&path).unwrap();
        assert!(!is_still_at(&file, &path).unwrap());
    }

    /// Breaks: a placeholder of a cloud service taken for a plain file, or for a link.
    #[cfg(windows)]
    #[test]
    fn a_reparse_point_that_is_no_link_is_no_answer() {
        const ARCHIVE: u32 = 0x20;
        const REPARSE_POINT: u32 = 0x400;
        assert!(super::is_plain(true, ARCHIVE).unwrap());
        assert!(super::is_plain(true, ARCHIVE | REPARSE_POINT).is_err());
        assert!(!super::is_plain(false, REPARSE_POINT).unwrap());
    }

    /// Break: the attributes of the open file not looked at. A Unix socket is a reparse point of its own kind, no link
    /// and no folder, that every account may make.
    #[cfg(windows)]
    #[test]
    fn an_open_reparse_point_that_is_no_link_is_no_answer() {
        use socket2::{Domain, SockAddr, Socket, Type};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("socket");
        let socket = Socket::new(Domain::UNIX, Type::STREAM, None).unwrap();
        socket.bind(&SockAddr::unix(&path).unwrap()).unwrap();
        drop(socket);
        let file = open(&path).unwrap();
        let answer = is_still_at(&file, &path);
        assert_eq!(answer.unwrap_err().kind(), std::io::ErrorKind::Unsupported);
        // Breaks: Windows's own mark refused although the caller has proved the content, or taken for a placeholder's.
        assert!(super::is_all_here(&file));
        assert!(super::is_still_at_marked(&file, &path, || true).unwrap());
        assert!(super::is_still_at_marked(&file, &path, || false).is_err());
    }

    /// Breaks: a link passed because its content was right; a placeholder whose content is elsewhere passed; a mark
    /// beside the reparse point that says nothing about the content refused.
    #[cfg(windows)]
    #[test]
    fn a_mark_passes_only_on_a_file_that_is_all_here() {
        use super::is_plain_or_marked;
        use super::marks::{OFFLINE, PINNED, RECALL_ON_DATA_ACCESS, REPARSE_POINT};
        const ARCHIVE: u32 = 0x20;
        for passes in [
            ARCHIVE,
            ARCHIVE | REPARSE_POINT,
            ARCHIVE | REPARSE_POINT | PINNED,
        ] {
            assert!(
                is_plain_or_marked(true, passes, || true).unwrap(),
                "{passes:#x}"
            );
        }
        for elsewhere in [OFFLINE, RECALL_ON_DATA_ACCESS] {
            let answer = is_plain_or_marked(true, REPARSE_POINT | elsewhere, || true);
            assert!(answer.is_err(), "{elsewhere:#x}");
        }
        // A link or a junction: no file for the standard library.
        assert!(!is_plain_or_marked(false, REPARSE_POINT, || true).unwrap());
    }

    /// Breaks: the costly proof made for a file without a mark; a marked file passed without it.
    #[cfg(windows)]
    #[test]
    fn only_a_marked_file_is_asked_for_the_proof() {
        use super::is_plain_or_marked;
        use super::marks::{OFFLINE, REPARSE_POINT};
        const ARCHIVE: u32 = 0x20;
        let asked = |is_file, attributes, proof: bool| {
            let mut asked = false;
            let answer = is_plain_or_marked(is_file, attributes, || {
                asked = true;
                proof
            });
            (answer.ok(), asked)
        };
        assert_eq!(asked(true, ARCHIVE, false), (Some(true), false));
        assert_eq!(asked(false, REPARSE_POINT, true), (Some(false), false));
        assert_eq!(asked(true, REPARSE_POINT | OFFLINE, true), (None, false));
        assert_eq!(asked(true, REPARSE_POINT, true), (Some(true), true));
        assert_eq!(asked(true, REPARSE_POINT, false), (None, true));
    }

    /// Break: the costly proof made for a file without a mark, on any system.
    #[test]
    fn a_file_without_a_mark_passes_without_the_proof() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.zip");
        fs::write(&path, b"synthetic").unwrap();
        let file = open(&path).unwrap();
        let still = super::is_still_at_marked(&file, &path, || panic!("the proof was made"));
        assert!(still.unwrap());
    }

    /// Break: a link to a file, opened for what it leads to or passed for its mark.
    #[test]
    fn a_link_never_passes() {
        let dir = tempfile::tempdir().unwrap();
        let (path, aside) = (dir.path().join("backup.zip"), dir.path().join("aside"));
        fs::write(&aside, b"synthetic").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&aside, &path).unwrap();
        // Needs developer mode or an administrator, as the build machines have.
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&aside, &path).unwrap();
        let file = open(&path).unwrap();
        assert!(!is_still_at(&file, &path).unwrap());
        assert!(!super::is_still_at_marked(&file, &path, || true).unwrap());
    }

    /// Breaks: the path as written compared, and not the file; a name that nothing has taken for an answer.
    #[test]
    fn two_paths_to_one_file_lead_to_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let (file, other) = (dir.path().join("backup.zip"), dir.path().join("other"));
        fs::write(&file, b"synthetic").unwrap();
        fs::write(&other, b"synthetic").unwrap();
        fs::create_dir(dir.path().join("folder")).unwrap();
        let detour = dir.path().join("folder").join("..").join("backup.zip");
        assert_eq!(id_of(&detour).unwrap(), id_of(&file).unwrap());
        assert_ne!(id_of(&other).unwrap(), id_of(&file).unwrap());
        let nothing = id_of(&dir.path().join("nothing"));
        assert_eq!(nothing.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    /// Breaks: a folder at the name taken for a file; "not found" believed when the folder itself is away.
    #[test]
    fn only_something_else_or_nothing_at_the_name_is_known_to_be_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let (file, folder) = (dir.path().join("backup.zip"), dir.path().join("folder"));
        fs::write(&file, b"synthetic").unwrap();
        fs::create_dir(&folder).unwrap();
        assert!(!names_no_file(&file));
        assert!(names_no_file(&folder));
        assert!(names_no_file(&dir.path().join("nothing")));
        assert!(!names_no_file(&dir.path().join("away").join("backup.zip")));
    }
}
