//! The product's file system with one fault in it, for the paths a working drive never takes (owner decision
//! D197): a file that cannot be read to hash it, one whose hash does not match, a move that fails, and a
//! move a power loss may undo. A fault fires once, or, made with `waiting`, every time from `begin` on, as a
//! drive that has started to fail does; everything else is the product's `StdFs`.
#![allow(dead_code)]

use meep_storage::restore::fs::{Moved, RestoreFs, StdFs};
use std::cell::Cell;
use std::io;
use std::path::Path;

/// The one fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Listing the folder fails.
    ListFails,
    /// Hashing the file fails.
    HashFails,
    /// Hashing the file gives another file's hash.
    HashDiffers,
    /// Moving the file away fails with this kind; nothing is changed.
    MoveFails(io::ErrorKind),
    /// Moving the file away is reported as made but not flushed, and the new name does not last: what a
    /// power loss leaves of a move whose folder flush failed.
    MoveNotDurable,
    /// The file gets its new name, the folder of that name does not flush, and the old name stays: what
    /// `meep_durable::rename_no_replace` leaves then. While it lasts, the new name's folder never flushes.
    MoveNotFlushed,
    /// Removing the file fails; nothing is changed.
    RemoveFails,
    /// The file moves as it should, and another program then makes a write-ahead log where it was.
    LogAppears,
    /// The file moves as it should, and one of its bytes changes on the way.
    ByteChanges,
}

pub struct FaultyFs {
    /// The file, by the end of its path, for example `restore.old/store.db-wal`.
    path: &'static str,
    fault: Fault,
    fired: Cell<bool>,
    /// The fault happens every time, not once.
    lasting: bool,
    begun: Cell<bool>,
}

impl FaultyFs {
    pub fn new(path: &'static str, fault: Fault) -> FaultyFs {
        FaultyFs {
            path,
            fault,
            fired: Cell::new(false),
            lasting: false,
            begun: Cell::new(true),
        }
    }

    /// `new`, but the fault starts at `begin` and then lasts.
    pub fn waiting(path: &'static str, fault: Fault) -> FaultyFs {
        FaultyFs {
            lasting: true,
            begun: Cell::new(false),
            ..FaultyFs::new(path, fault)
        }
    }

    pub fn begin(&self) {
        self.begun.set(true);
    }

    fn name(&self) -> &std::ffi::OsStr {
        Path::new(self.path).file_name().unwrap_or_default()
    }

    /// Whether the fault happened.
    pub fn fired(&self) -> bool {
        self.fired.get()
    }

    /// The fault, when `path` is the file it is for and it has begun and is not over.
    fn fault_at(&self, path: &Path, wanted: fn(Fault) -> bool) -> Option<Fault> {
        let over = self.fired.get() && !self.lasting;
        if over || !self.begun.get() || !wanted(self.fault) || !path.ends_with(self.path) {
            return None;
        }
        self.fired.set(true);
        Some(self.fault)
    }
}

impl RestoreFs for FaultyFs {
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        if self.fault_at(dir, |f| f == Fault::ListFails).is_some() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        StdFs.list(dir)
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]> {
        match self.fault_at(path, |f| matches!(f, Fault::HashFails | Fault::HashDiffers)) {
            Some(Fault::HashFails) => Err(io::Error::other("synthetic: the drive cannot read it")),
            Some(_) => Ok([0xEE; 32]),
            None => StdFs.sha256(path),
        }
    }
    fn len(&self, path: &Path) -> io::Result<u64> {
        StdFs.len(path)
    }
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        StdFs.write_new(path, bytes)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        if self
            .fault_at(path, |f| matches!(f, Fault::RemoveFails))
            .is_some()
        {
            return Err(io::Error::other("synthetic: the file cannot be removed"));
        }
        StdFs.remove_file(path)
    }
    fn create_dir(&self, path: &Path) -> io::Result<()> {
        StdFs.create_dir(path)
    }
    fn remove_empty_dir(&self, dir: &Path, folder: &Path) -> io::Result<()> {
        StdFs.remove_empty_dir(dir, folder)
    }
    fn flush_dir(&self, dir: &Path) -> io::Result<()> {
        let from = Path::new(self.path).parent().unwrap_or(Path::new(""));
        let failing = self.fault == Fault::MoveNotFlushed && self.lasting && self.fired.get();
        if failing && !dir.ends_with(from) && dir.join(self.name()).exists() {
            return Err(io::Error::other("synthetic: the folder does not flush"));
        }
        StdFs.flush_dir(dir)
    }
    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<Moved> {
        match self.fault_at(from, |f| {
            matches!(
                f,
                Fault::MoveFails(_)
                    | Fault::MoveNotDurable
                    | Fault::MoveNotFlushed
                    | Fault::LogAppears
                    | Fault::ByteChanges
            )
        }) {
            Some(Fault::MoveFails(kind)) => Err(io::Error::from(kind)),
            Some(Fault::LogAppears) => {
                let moved = StdFs.rename_no_replace(from, to)?;
                std::fs::write(from.with_file_name("store.db-wal"), b"synthetic log")?;
                Ok(moved)
            }
            Some(Fault::ByteChanges) => {
                let moved = StdFs.rename_no_replace(from, to)?;
                super::damage_kit::flip_byte(to);
                Ok(moved)
            }
            Some(fault) => {
                if fault == Fault::MoveNotFlushed {
                    std::fs::hard_link(from, to)?;
                }
                Ok(Moved {
                    linked: true,
                    source_kept: true,
                    flushed: false,
                })
            }
            None => StdFs.rename_no_replace(from, to),
        }
    }
}
