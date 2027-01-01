//! A file opened under its name, and the proof that the name still means that very file. Another program, such as
//! a folder synchroniser, can put another file or a link at a name between two looks at it, so what a backup is
//! gets decided from one open handle, and the name is compared with that handle afterwards.
//!
//! - **Windows:** a link itself is opened, not what it leads to, and the handle does not share "delete", so the
//!   name cannot be moved or replaced while the handle lives. No reparse point passes. One that is no link, such
//!   as a file that a cloud service keeps as a placeholder, says nothing about the content.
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
    use std::os::windows::fs::MetadataExt;
    let open = file.metadata()?;
    is_plain(open.is_file(), open.file_attributes())
}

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
        let answer = is_still_at(&open(&path).unwrap(), &path);
        assert_eq!(answer.unwrap_err().kind(), std::io::ErrorKind::Unsupported);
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
