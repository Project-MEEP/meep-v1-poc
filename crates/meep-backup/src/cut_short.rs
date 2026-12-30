//! Whether a file is provably the beginning of a ZIP that was never finished (D103-A, as a rescue backup's sweep
//! applies it). Only proof counts, because a file judged cut short is deleted: a file that is merely damaged, its
//! manifest included, may still hold the only copy of its records, so in doubt the answer is no.
//!
//! The proof: Meep writes a ZIP from its first byte to its last, so a stopped write leaves a run of whole
//! records and then the end of the file. The walk follows each record's own lengths to the next one.

use crate::entry::{DIRECTORY_SIGNATURE, END_RECORD, END_SIGNATURE};
use std::io::{self, Read, Seek, SeekFrom};

/// One kind of ZIP record: how it begins, the length of its fixed part, and where in it the lengths of what
/// follows are, as offset and width in bytes.
struct Shape {
    signature: [u8; 4],
    fixed: usize,
    lengths: &'static [(usize, usize)],
}

/// The kinds in the order a file holds them (PKWARE APPNOTE.TXT 6.3.10, sections 4.3.7, 4.3.12, 4.3.16).
const SHAPES: [Shape; 3] = [
    // An entry: its data's compressed size, its name's length, its extra field's length.
    Shape {
        signature: *b"PK\x03\x04",
        fixed: 30,
        lengths: &[(18, 4), (26, 2), (28, 2)],
    },
    // A central directory header: the lengths of its name, extra field and comment.
    Shape {
        signature: DIRECTORY_SIGNATURE,
        fixed: 46,
        lengths: &[(28, 2), (30, 2), (32, 2)],
    },
    Shape {
        signature: END_SIGNATURE,
        fixed: END_RECORD,
        lengths: &[],
    },
];

/// The longest fixed part of `SHAPES`.
const LONGEST: u64 = 46;

/// Whether `source`, `len` bytes long, ends before its ZIP does.
pub(crate) fn is_cut_short(source: &mut (impl Read + Seek), len: u64) -> io::Result<bool> {
    let mut at = 0;
    while at < len {
        let head = read_up_to(source, at, LONGEST)?;
        let begins = &head[..head.len().min(4)];
        // The last kind that fits: fewer than four bytes can be the beginning of several.
        let Some(kind) = SHAPES.iter().rposition(|s| s.signature.starts_with(begins)) else {
            return Ok(false);
        };
        let shape = &SHAPES[kind];
        let next = if head.len() < shape.fixed {
            None
        } else if shape.signature == END_SIGNATURE {
            return Ok(false);
        } else {
            let follows: u64 = shape.lengths.iter().map(|l| number(&head, *l)).sum();
            Some(at + shape.fixed as u64 + follows).filter(|next| *next <= len)
        };
        match next {
            Some(next) => at = next,
            // The file ends inside this record. A later kind of record at its end would show that the length
            // is what is wrong, not the end of the file.
            None => return Ok(!ends_with_any(source, len, &SHAPES[kind + 1..])?),
        }
    }
    Ok(true)
}

/// A little-endian number of `width` bytes at `offset`.
fn number(head: &[u8], (offset, width): (usize, usize)) -> u64 {
    head[offset..offset + width]
        .iter()
        .rev()
        .fold(0, |n, byte| (n << 8) | u64::from(*byte))
}

/// Whether the last part of the file, where a directory and an end record would be, holds one of `shapes`.
fn ends_with_any(source: &mut (impl Read + Seek), len: u64, shapes: &[Shape]) -> io::Result<bool> {
    let window = len.min(END_RECORD as u64 + u64::from(u16::MAX));
    let tail = read_up_to(source, len - window, window)?;
    Ok(tail
        .windows(4)
        .any(|four| shapes.iter().any(|s| s.signature == four)))
}

/// As much as there is from `at`, at most `most` bytes.
fn read_up_to(source: &mut (impl Read + Seek), at: u64, most: u64) -> io::Result<Vec<u8>> {
    source.seek(SeekFrom::Start(at))?;
    let mut bytes = Vec::new();
    source.by_ref().take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::is_cut_short;
    use std::io::{Cursor, Write};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    /// A small ZIP as `archive.rs` writes one. Synthetic content only.
    fn archive() -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["first.txt", "manifest.json", "data/last.json"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(name.repeat(9).as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn judged(bytes: &[u8]) -> bool {
        is_cut_short(&mut Cursor::new(bytes), bytes.len() as u64).unwrap()
    }

    /// Wherever writing stopped, what is left is known as cut short; the whole file is not.
    #[test]
    fn every_beginning_of_an_archive_is_cut_short() {
        let whole = archive();
        for end in 0..whole.len() {
            assert!(judged(&whole[..end]), "the first {end} bytes");
        }
        assert!(!judged(&whole));
    }

    /// Damage is not proof, wherever it is. (Breaks: a file that does not open, or whose length does not fit,
    /// taken for one that was cut short.)
    #[test]
    fn a_whole_archive_with_any_one_byte_spoilt_is_not_cut_short() {
        let whole = archive();
        for at in 0..whole.len() {
            let mut spoilt = whole.clone();
            spoilt[at] ^= 0xff;
            assert!(!judged(&spoilt), "byte {at}");
        }
    }

    #[test]
    fn a_file_that_is_no_archive_is_not_cut_short() {
        for bytes in [&b"synthetic"[..], b"PX", &[0; 64]] {
            assert!(!judged(bytes), "{bytes:?}");
        }
    }
}
