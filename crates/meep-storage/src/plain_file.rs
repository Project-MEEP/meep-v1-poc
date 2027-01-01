//! A look before opening. Opening a named pipe that nobody writes to waits for ever, and would hold up a start
//! with it, so Meep opens only what a look has shown to be a plain file, as it does with the files of its logs
//! (`boot_log`, `diagnostic`). Those are never links. The store's own files may be, so a link is followed here,
//! and what it leads to is judged.
//!
//! Left open: something put at the name between the look and the opening is not seen.

use std::fs;
use std::io::{self, Read};
use std::path::Path;

/// Whether a plain file is at `path`: `NotFound` when nothing is, `InvalidData` for anything else.
pub(crate) fn require(path: &Path) -> io::Result<()> {
    if fs::metadata(path)?.is_file() {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

/// Open the plain file at `path` for reading.
pub(crate) fn open(path: &Path) -> io::Result<fs::File> {
    require(path)?;
    fs::File::open(path)
}

/// The content of the plain file at `path`.
pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    open(path)?.read_to_end(&mut content)?;
    Ok(content)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let (file, folder) = (dir.path().join("file"), dir.path().join("folder"));
        fs::write(&file, b"synthetic").unwrap();
        fs::create_dir(&folder).unwrap();
        assert_eq!(read(&file).unwrap(), b"synthetic");
        let refused = |path: &Path| read(path).unwrap_err().kind();
        assert_eq!(refused(&folder), io::ErrorKind::InvalidData);
        assert_eq!(refused(&dir.path().join("none")), io::ErrorKind::NotFound);
    }

    /// Break: a link refused. An owner may keep a file of the store elsewhere and link to it.
    #[cfg(unix)]
    #[test]
    fn a_link_to_a_plain_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = (dir.path().join("file"), dir.path().join("link"));
        fs::write(&file, b"synthetic").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(read(&link).unwrap(), b"synthetic");
    }
}
