//! Where a supplied archive is read from, and what one read of it proves (the streaming design, sections
//! 4.1 and 5; Executive Coordination's design review of 2026-12-08, conditions a and b; WDP-7c R6 as
//! restated).
//!
//! The archive is never held whole. The check reads it through `Watched`, which notes two things for the
//! `Watch` the check keeps:
//! - the first failure of the source itself (a removed drive), so the check can refuse with the named
//!   unreadable error (owner decision D170, batch 2 B3 a) and not call it damage;
//! - the SHA-256 of the whole file, taken in file order during that same read, so prepare (7c2b) can prove
//!   it reads the bytes the preview checked. Every byte the check uses is hashed as it is read; bytes the
//!   check skips (a local header's name, any gap) are hashed when the read passes them; the central
//!   directory, read when the archive is opened, is hashed at the end. A read of bytes already hashed means
//!   the archive is not in file order, and the read proves nothing.

use crate::layout;
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::io::{self, Cursor, Read, Seek, SeekFrom};

/// Where a supplied archive is read from (Executive Coordination's streaming review, 2026-12-08): a file,
/// which knows its length, or an in-memory test double.
pub trait ArchiveSource: Read + Seek {
    /// The source's length in bytes.
    fn byte_len(&self) -> io::Result<u64>;
}

impl ArchiveSource for std::fs::File {
    fn byte_len(&self) -> io::Result<u64> {
        self.metadata().map(|m| m.len())
    }
}

/// The in-memory test double.
impl ArchiveSource for Cursor<Vec<u8>> {
    fn byte_len(&self) -> io::Result<u64> {
        u64::try_from(self.get_ref().len()).map_err(io::Error::other)
    }
}

/// An archive the caller already holds: the writer's in-memory verification (`verify_bytes`) and the
/// manifest reader for tests (`read_archive_manifest`).
impl ArchiveSource for Cursor<&[u8]> {
    fn byte_len(&self) -> io::Result<u64> {
        u64::try_from(self.get_ref().len()).map_err(io::Error::other)
    }
}

/// The size of the piece a skipped region is hashed in; on the stack, so hashing allocates nothing.
const PIECE: usize = 8 * 1024;

/// What one read of a source saw. The check keeps it while the ZIP reader owns the `Watched` reader.
#[derive(Default)]
pub(crate) struct Watch {
    /// The kind of the first failure the source itself returned, other than `Interrupted`.
    failed: Cell<Option<io::ErrorKind>>,
    digest: RefCell<InOrder>,
}

/// The whole-file SHA-256, taken in file order once `on`: `covered` bytes from the start are hashed.
#[derive(Default)]
struct InOrder {
    on: bool,
    covered: u64,
    sha: Sha256,
    out_of_order: bool,
}

impl Watch {
    /// The first failure of the source itself, if any.
    pub(crate) fn failed(&self) -> Option<io::ErrorKind> {
        self.failed.get()
    }

    /// Start the whole-file digest: every read from here is hashed in file order, starting at byte 0.
    pub(crate) fn start_digest(&self) {
        self.digest.borrow_mut().on = true;
    }

    fn note<T>(&self, result: io::Result<T>) -> io::Result<T> {
        if let Err(e) = &result
            && e.kind() != io::ErrorKind::Interrupted
            && self.failed.get().is_none()
        {
            self.failed.set(Some(e.kind()));
        }
        result
    }

    fn digesting(&self) -> bool {
        self.digest.borrow().on
    }

    fn covered(&self) -> u64 {
        self.digest.borrow().covered
    }

    /// `bytes`, read at `at`: hashed when they continue the digest, a mark of disorder when they do not.
    fn saw(&self, at: u64, bytes: &[u8]) {
        let mut digest = self.digest.borrow_mut();
        if !digest.on || bytes.is_empty() {
            return;
        }
        if at == digest.covered {
            digest.sha.update(bytes);
            digest.covered += bytes.len() as u64;
        } else {
            digest.out_of_order = true;
        }
    }
}

/// What the end of one read of a whole file shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WholeFile {
    /// Its SHA-256, in `layout`'s hex form.
    Sha256(String),
    /// The read went back over bytes it had already hashed: the archive's directory lists its entries in
    /// another order than the file holds them, as another program may write it (owner decision D185).
    OutOfOrder,
    /// The file is longer or shorter than its length said.
    WrongLength,
}

/// A source, read through the watch: every failure is noted, and once the digest is on, every byte is
/// hashed in file order.
pub(crate) struct Watched<'a> {
    inner: &'a mut dyn ArchiveSource,
    /// Where the next read starts.
    at: u64,
    watch: &'a Watch,
}

impl<'a> Watched<'a> {
    pub(crate) fn new(inner: &'a mut dyn ArchiveSource, watch: &'a Watch) -> Watched<'a> {
        Watched {
            inner,
            at: 0,
            watch,
        }
    }

    /// Hash the bytes from the digest's end up to `end`, which the check skipped. Stops early at the end of
    /// the file. The source is left at `self.at`.
    fn cover_to(&mut self, end: u64) -> io::Result<()> {
        let from = self.watch.covered();
        if from >= end {
            return Ok(());
        }
        let result = self.inner.seek(SeekFrom::Start(from));
        self.watch.note(result)?;
        let mut piece = [0u8; PIECE];
        let mut covered = from;
        while covered < end {
            let want = usize::try_from(end - covered).map_or(PIECE, |n| n.min(PIECE));
            let n = self.read_retrying(&mut piece[..want])?;
            if n == 0 {
                break;
            }
            self.watch.saw(covered, &piece[..n]);
            covered += n as u64;
        }
        let result = self.inner.seek(SeekFrom::Start(self.at));
        self.watch.note(result).map(|_| ())
    }

    /// One read of the source, retried while it is interrupted, as `read_to_end` retries it: the reads that
    /// finish the digest have no caller of their own to retry them (Codex P2 on #155).
    fn read_retrying(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.inner.read(buf) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                result => return self.watch.note(result),
            }
        }
    }

    /// The SHA-256 of the whole file, `len` bytes, as `layout` writes it: the rest of the file is hashed
    /// first. Not taken when the read was out of file order, or the file is not exactly `len` bytes long.
    pub(crate) fn file_sha256(mut self, len: u64) -> io::Result<WholeFile> {
        self.cover_to(len)?;
        let result = self.inner.seek(SeekFrom::Start(len));
        self.watch.note(result)?;
        let mut past = [0u8; 1];
        let ends_at_len = self.read_retrying(&mut past)? == 0;
        let digest = self.watch.digest.take();
        let whole = if digest.out_of_order {
            WholeFile::OutOfOrder
        } else if ends_at_len && digest.covered == len {
            WholeFile::Sha256(layout::finish_hex(digest.sha))
        } else {
            WholeFile::WrongLength
        };
        Ok(whole)
    }
}

impl Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.watch.digesting() {
            self.cover_to(self.at)?;
        }
        let result = self.inner.read(buf);
        let n = self.watch.note(result)?;
        self.watch.saw(self.at, &buf[..n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Watched<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let result = self.inner.seek(pos);
        self.at = self.watch.note(result)?;
        Ok(self.at)
    }
}
