//! Reading a backup archive's entries: the one place that does (owner decisions D159 and D168; CWE-400, CWE-409,
//! CWE-770; Codex security review of #139; the streaming design). Every size an archive declares, in its
//! manifest or in the ZIP's own headers, is a claim made by a file someone supplied, so nothing is allocated on
//! it:
//! - before the ZIP reader opens the file, the end record's entry count is within D168's limit, and the end
//!   record is the shape Meep writes, so the ZIP reader allocates its central directory on that count and no
//!   other (`open`);
//! - before anything is read, each declared size must be within the limit for its kind of entry, and the sizes
//!   together within the archive's total;
//! - the ZIP's own uncompressed size for an entry must equal the manifest's;
//! - every entry is read once, through `EntryReader`, which stops one byte past the declared size and hashes
//!   and counts what it reads, so an entry is checked without being held.
//!
//! The writer checks its own archive the same way, so it never makes a backup a restore would refuse.

use crate::layout;
use crate::source::Watched;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, SeekFrom};

/// The size limits for an archive, in bytes, and its entry count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    /// `READ-ME-FIRST.txt`.
    pub(crate) readme: u64,
    /// Each `schema/*.json`, and any other listed entry that is not data.
    pub(crate) schema: u64,
    /// `manifest.json`, which is not listed in itself.
    pub(crate) manifest: u64,
    /// Each `data/*.json`, and a rescue backup's `unverified-history/` file.
    pub(crate) data: u64,
    /// Every entry together, the manifest included.
    pub(crate) total: u64,
    /// What the file may hold beyond its entries: ZIP headers and the central directory. The file's length
    /// is at most `total` plus this (D168).
    pub(crate) envelope: u64,
    /// The most entries the archive may have (D168).
    pub(crate) entries: u64,
}

const MIB: u64 = 1024 * 1024;

impl Limits {
    /// Owner decision D159 (a), with the two limits owner decision D168 adds to it for reading while streaming.
    pub(crate) const D159: Limits = Limits {
        readme: MIB,
        schema: MIB,
        manifest: 16 * MIB,
        data: 1024 * MIB,
        total: 2048 * MIB,
        envelope: 64 * MIB,
        entries: 4096,
    };

    /// The limit for the entry at `path`. A name outside the known kinds gets the smallest limit.
    pub(crate) fn for_path(&self, path: &str) -> u64 {
        match path {
            layout::README => self.readme,
            layout::MANIFEST => self.manifest,
            p if layout::has_data_limit(p) => self.data,
            _ => self.schema,
        }
    }
}

pub(crate) type Zip<'a> = zip::ZipArchive<Watched<'a>>;

/// The fixed part of the ZIP end-of-central-directory record (PKWARE APPNOTE.TXT 6.3.10, section 4.3.16).
const END_RECORD: usize = 22;
const END_SIGNATURE: [u8; 4] = *b"PK\x05\x06";
/// The first four bytes of every central directory header (APPNOTE 4.3.12).
const DIRECTORY_SIGNATURE: [u8; 4] = *b"PK\x01\x02";

/// Why `open` refused a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// Not a whole ZIP, or one over D168's entry limit: damaged or incomplete (D91-B).
    Damaged,
    /// A whole ZIP, but not in the shape Meep writes: another program saved it again, for example with a
    /// comment, or as a split or a ZIP64 archive. Refused as not the original (owner decision D185).
    Foreign,
}

/// Open `source`, `len` bytes long, as a ZIP, once its end record shows the central directory within D168's
/// limit and in the shape Meep writes; otherwise say why not.
///
/// D168 requires the count checked before the central directory is allocated. zip 9.10.1 sizes it from the end
/// record it chooses (`zip_archive.rs` lines 347 to 364, `IndexMap::with_capacity`), and has no option to bound
/// it (`read/config.rs` lines 6 to 9: only `archive_offset`). It chooses the last end record in the file whose
/// comment fits, falls back to an earlier one when that record's disks or counts disagree or no central
/// directory is found where it points (`format/find_central_directory.rs` lines 245 to 320), and does not fall
/// back once the directory it points at ends where the record starts (`central_directory_abuts_end`,
/// `format/blocks.rs` lines 664 to 681; `zip_archive.rs` lines 269 to 313). So Meep reads the last 22 bytes
/// itself and requires the shape Meep's writer makes, which pins the ZIP reader to that record: no comment, one
/// disk, the count within the limit, the directory ending where the record starts and beginning with a
/// directory header. A ZIP64 record cannot arise: its markers need sizes or offsets of 4 GiB, past D168's
/// length limit.
pub(crate) fn open<'a>(
    mut source: Watched<'a>,
    len: u64,
    limits: &Limits,
) -> Result<Zip<'a>, Refusal> {
    let end_at = len.checked_sub(END_RECORD as u64).ok_or(Refusal::Damaged)?;
    let mut record = [0u8; END_RECORD];
    read_at(&mut source, end_at, &mut record).ok_or(Refusal::Damaged)?;
    if record[..4] != END_SIGNATURE {
        return Err(commented_end(&mut source, len));
    }
    let (start, count) = central_directory_at(&record, end_at, limits)?;
    if count > 0 {
        let mut signature = [0u8; 4];
        read_at(&mut source, start, &mut signature).ok_or(Refusal::Damaged)?;
        if signature != DIRECTORY_SIGNATURE {
            return Err(Refusal::Damaged);
        }
    }
    let zip = zip::ZipArchive::new(source).map_err(|_| Refusal::Damaged)?;
    // The ZIP reader keeps one entry for each name (zip 9.10.1, `zip_archive.rs` line 378), so a name that is
    // there twice makes it hold fewer than the end record says.
    if zip.len() != usize::from(count) {
        return Err(Refusal::Damaged);
    }
    Ok(zip)
}

/// Fill `buf` from `at`; `None` when the file ends first or the read fails.
fn read_at(source: &mut Watched<'_>, at: u64, buf: &mut [u8]) -> Option<()> {
    source.seek(SeekFrom::Start(at)).ok()?;
    source.read_exact(buf).ok()
}

/// A file whose last 22 bytes are not an end record: another program's ZIP when an end record followed by a
/// comment runs exactly to the end of the file (APPNOTE 4.3.16; the comment is at most 65,535 bytes, so at most
/// that window is read), and damage otherwise.
fn commented_end(source: &mut Watched<'_>, len: u64) -> Refusal {
    let window = len.min(END_RECORD as u64 + u64::from(u16::MAX));
    let mut tail = vec![0u8; usize::try_from(window).unwrap_or(0)];
    if read_at(source, len - window, &mut tail).is_none() {
        return Refusal::Damaged;
    }
    let commented = (0..tail.len().saturating_sub(END_RECORD - 1)).any(|at| {
        let comment = usize::from(u16::from_le_bytes([tail[at + 20], tail[at + 21]]));
        tail[at..at + 4] == END_SIGNATURE && comment > 0 && at + END_RECORD + comment == tail.len()
    });
    if commented {
        Refusal::Foreign
    } else {
        Refusal::Damaged
    }
}

/// Where the central directory starts and how many entries it holds, from the end `record` read at `end_at`,
/// when the record is the shape `open` requires: damage when it is no end record or claims more than D168's
/// entries, another program's ZIP when it is a whole record of another shape.
pub(crate) fn central_directory_at(
    record: &[u8; END_RECORD],
    end_at: u64,
    limits: &Limits,
) -> Result<(u64, u16), Refusal> {
    let u16_at = |at: usize| u16::from_le_bytes([record[at], record[at + 1]]);
    let u32_at = |at: usize| {
        u32::from_le_bytes([record[at], record[at + 1], record[at + 2], record[at + 3]])
    };
    let (disk, directory_disk, on_disk, count) = (u16_at(4), u16_at(6), u16_at(8), u16_at(10));
    let (size, start, comment) = (u64::from(u32_at(12)), u64::from(u32_at(16)), u16_at(20));
    let whole = record[..4] == END_SIGNATURE && on_disk == count;
    if !whole || u64::from(count) > limits.entries {
        return Err(Refusal::Damaged);
    }
    let meeps =
        disk == 0 && directory_disk == 0 && comment == 0 && start.checked_add(size) == Some(end_at);
    if !meeps {
        return Err(Refusal::Foreign);
    }
    Ok((start, count))
}

/// The manifest's bytes: within its limit, with the ZIP's own size for it equal to what is read. `None` when
/// it is missing, over its limit, or does not read (a bad CRC included).
pub(crate) fn read_manifest(zip: &mut Zip<'_>, limits: &Limits) -> Option<Vec<u8>> {
    let entry = zip.by_name(layout::MANIFEST).ok()?;
    let declared = entry.size();
    if declared > limits.manifest {
        return None;
    }
    read_at_most(entry, declared)
}

/// The entry at `index`, listed at `path` and `declared` long in the manifest, ready to read through an
/// `EntryReader`. `None` when that size is over the entry's limit, or the ZIP's own size for it disagrees. The
/// caller checks the total before reading anything (`within_total`).
pub(crate) fn open_listed<'z>(
    zip: &'z mut Zip<'_>,
    index: usize,
    path: &str,
    declared: u64,
    limits: &Limits,
) -> Option<EntryReader<impl Read + 'z>> {
    if declared > limits.for_path(path) {
        return None;
    }
    let entry = zip.by_index(index).ok()?;
    if entry.size() != declared {
        return None;
    }
    Some(EntryReader::new(entry, declared))
}

/// Whether `sizes` together fit the archive's total. An overflow does not fit.
pub(crate) fn within_total(sizes: impl IntoIterator<Item = u64>, limits: &Limits) -> bool {
    sizes
        .into_iter()
        .try_fold(0u64, u64::checked_add)
        .is_some_and(|sum| sum <= limits.total)
}

/// Read `entry`, stopping one byte past `size`, and keep it only if it is exactly `size` bytes.
fn read_at_most(entry: impl Read, size: u64) -> Option<Vec<u8>> {
    let mut content = Vec::new();
    entry
        .take(size.saturating_add(1))
        .read_to_end(&mut content)
        .ok()?;
    (u64::try_from(content.len()).ok() == Some(size)).then_some(content)
}

/// One entry, read once (the streaming design, step 5): what is read is hashed and counted as it passes,
/// and the read stops one byte past the size the entry declares, so an entry longer than its claim is
/// refused, never read whole. The caller parses from it or drains it; `drain` then gives what was read.
pub(crate) struct EntryReader<R> {
    inner: io::Take<R>,
    sha: Sha256,
    count: u64,
}

/// What an entry held: how many bytes, and their SHA-256 in `layout`'s hex form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Drained {
    pub(crate) size: u64,
    pub(crate) sha256: String,
}

impl<R: Read> EntryReader<R> {
    pub(crate) fn new(inner: R, declared: u64) -> EntryReader<R> {
        EntryReader {
            inner: inner.take(declared.saturating_add(1)),
            sha: Sha256::new(),
            count: 0,
        }
    }

    /// Read the rest of the entry into nothing, keeping none of it, and give what the whole entry held.
    pub(crate) fn drain(mut self) -> io::Result<Drained> {
        io::copy(&mut self, &mut io::sink())?;
        Ok(Drained {
            size: self.count,
            sha256: layout::finish_hex(self.sha),
        })
    }

    /// Drain the entry and whether it held exactly `size` bytes with SHA-256 `sha256`, as the manifest
    /// records. A read that fails is `false`; the check's watch tells a failed source from a damaged archive.
    pub(crate) fn matches(self, size: u64, sha256: &str) -> bool {
        self.drain()
            .is_ok_and(|read| read.size == size && read.sha256 == sha256)
    }
}

impl<R: Read> Read for EntryReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.sha.update(&buf[..n]);
        self.count += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! The entry reader on its own, over plain bytes, apart from the ZIP reader (whose own size limit stops
    //! an entry longer than its ZIP header first: zip 9.10.1 `types.rs` line 129, `crc32.rs` lines 43 to 51).
    use super::EntryReader;
    use crate::layout::sha256_hex;
    use std::io::{Cursor, Read};

    /// The streaming design S4 (break: the reader not stopped one byte past the declared size): an entry
    /// longer than it declares is refused, and no more than one byte past its claim is read.
    #[test]
    fn an_entry_longer_than_declared_is_refused_without_reading_past_one_byte() {
        let bytes = vec![b'x'; 1000];
        let mut inner = Cursor::new(bytes.clone());
        let read = EntryReader::new(&mut inner, 10).drain().unwrap();
        assert_eq!(read.size, 11);
        assert_eq!(inner.position(), 11, "one byte past the claim, no more");
        let exact = EntryReader::new(Cursor::new(&bytes[..10]), 10);
        assert!(exact.matches(10, &sha256_hex(&bytes[..10])));
        let longer = EntryReader::new(Cursor::new(&bytes[..]), 10);
        assert!(!longer.matches(10, &sha256_hex(&bytes[..10])));
    }

    /// The reader hashes what passes through it to whoever reads from it, then the rest when drained.
    #[test]
    fn what_is_read_and_what_is_drained_are_hashed_together() {
        let bytes = b"synthetic entry content".to_vec();
        let mut reader = EntryReader::new(Cursor::new(bytes.clone()), bytes.len() as u64);
        let mut first = [0u8; 5];
        reader.read_exact(&mut first).unwrap();
        let read = reader.drain().unwrap();
        assert_eq!(read.size, bytes.len() as u64);
        assert_eq!(read.sha256, sha256_hex(&bytes));
    }
}
