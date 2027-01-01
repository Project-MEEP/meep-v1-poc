//! The restore's file-system port (WDP-7c Revision 5 section 5, Ports and Adapters): every file
//! operation the restore record, the start-up routing and (from 7c2b2) prepare, commit and recovery
//! make goes through it. Two adapters implement it:
//! - `StdFs`, the product's, over `std::fs` and `meep-durable` (one owner for the durable rename
//!   and the folder flush, review F35);
//! - the in-memory persistence model (V10), in the tests, which records every operation and
//!   enumerates every state a power loss may leave, so the recovery is checked against all of them.
//!
//! The port names what the design's persistence rules are about: content written and flushed,
//! names made, removed and flushed. It has no overwrite: the restore never rewrites a file in place.

use crate::plain_file;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

pub use meep_durable::Moved;

/// The file operations of a restore. Every path is inside the store folder.
pub trait RestoreFs {
    /// The names in folder `dir`. `NotFound` when there is no such folder.
    fn list(&self, dir: &Path) -> io::Result<Vec<String>>;

    /// A file's content.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// A file's SHA-256, read in pieces (a store file can be large).
    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]>;

    /// A file's length in bytes. `NotFound` when there is no such file.
    fn len(&self, path: &Path) -> io::Result<u64>;

    /// Create a new file at `path` (never opening an existing one), write `bytes` and flush the
    /// file's content. Its name is durable only once its folder is flushed.
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Remove the file at `path`; a file already gone is not an error.
    fn remove_file(&self, path: &Path) -> io::Result<()>;

    /// Create the folder at `path`; it must not exist.
    fn create_dir(&self, path: &Path) -> io::Result<()>;

    /// Remove the folder `folder`, which is in folder `dir`, only when it is empty, then flush
    /// `dir`: `meep_durable::remove_empty_dir_durably` (known issue DUR-01). Never recursive, so a
    /// folder holding anything is refused and kept. A folder already gone is not an error.
    fn remove_empty_dir(&self, dir: &Path, folder: &Path) -> io::Result<()>;

    /// Flush folder `dir`, so the names made and removed in it survive a power loss as far as the
    /// platform allows (WDP-7c N1).
    fn flush_dir(&self, dir: &Path) -> io::Result<()>;

    /// Give the file at `from` the name `to`, never replacing a file called `to`, in
    /// `meep_durable::rename_no_replace`'s order: link, flush the target's folder, remove, flush the
    /// source's folder (X3). No fallback without hard links: a restore's folder must have them (X10).
    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<Moved>;
}

/// The product adapter: the operating system's file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct StdFs;

impl RestoreFs for StdFs {
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(dir)? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        plain_file::read(path)
    }

    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]> {
        let mut file = plain_file::open(path)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
        }
        Ok(hasher.finalize().into())
    }

    fn len(&self, path: &Path) -> io::Result<u64> {
        fs::metadata(path).map(|m| m.len())
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = meep_durable::create_owner_only(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        meep_durable::remove_if_present(path)
    }

    /// Owner-only on Unix (mode 0700), as the store folder (FR-003); Windows has no mode bits.
    fn create_dir(&self, path: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(path)
        }
        #[cfg(not(unix))]
        {
            fs::DirBuilder::new().create(path)
        }
    }

    fn remove_empty_dir(&self, dir: &Path, folder: &Path) -> io::Result<()> {
        meep_durable::remove_empty_dir_durably(dir, folder)
    }

    fn flush_dir(&self, dir: &Path) -> io::Result<()> {
        meep_durable::sync_dir(dir)
    }

    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<Moved> {
        meep_durable::rename_no_replace(from, to, meep_durable::NoLinks::Refuse)
    }
}
