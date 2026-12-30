//! A file opened under its name, and the proof that the name still means that very file. Another program, such as
//! a folder synchroniser, can put another file or a link at a name between two looks at it, so what a backup is
//! gets decided from one open handle, and the name is compared with that handle afterwards.
//!
//! - **Windows:** a link itself is opened, not what it leads to, and the handle does not share "delete", so the
//!   name cannot be moved or replaced while the handle lives. A reparse point of any kind is refused: also a
//!   file that a cloud service keeps as a placeholder.
//! - **Unix:** the name must be a regular file with the handle's device and file number.

use std::fs::{File, OpenOptions};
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

/// Whether `file`, from `open(path)`, is a regular file, no link, and still what `path` names. Ask it after the
/// last read: the answer covers everything read before.
#[cfg(windows)]
pub(crate) fn is_still_at(file: &File, _path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    // winnt.h
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    file.metadata()
        .is_ok_and(|m| m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

#[cfg(unix)]
pub(crate) fn is_still_at(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(open), Ok(named)) = (file.metadata(), std::fs::symlink_metadata(path)) else {
        return false;
    };
    named.is_file() && (open.dev(), open.ino()) == (named.dev(), named.ino())
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn is_still_at(_file: &File, _path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{is_still_at, open};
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
        assert!(is_still_at(&file, &path));
        let taken = fs::rename(&other, &path).is_ok();
        assert_eq!(taken, cfg!(unix));
        assert_eq!(is_still_at(&file, &path), !taken);
    }
}
