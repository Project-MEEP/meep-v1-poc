//! Reading a supplied backup archive as a stream (the streaming design, sections 4.1 and 5; owner
//! decisions D159, D168 and D170 B3 a; Executive Coordination's design review of 2026-12-08,
//! condition b; WDP-7c R6 as restated; R8 retired). The archive is read from its source once, in file
//! order, each entry through a reader that hashes and counts it; nothing is held whole. Synthetic
//! values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::build_archive;
use meep_backup::restore_check::{ArchiveSource, Checked, check_backup, restore_preview};
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_core::testing::FakeStore;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use zip::write::SimpleFileOptions;

/// D168: the most entries a supplied archive may have.
const D168_ENTRIES: usize = 4096;

/// The fixed part of a ZIP end-of-central-directory record (PKWARE APPNOTE 4.3.16).
const END_RECORD: usize = 22;

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A backup of `store`, made by the product's own builder with both sample fragments.
fn backup_of(store: &FakeStore) -> Vec<u8> {
    let (notes, tasks) = support::fragments();
    build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap()
}

fn sample() -> Vec<u8> {
    let (store, _) = support::store(2);
    support::save(&store, support::TASKS, "synthetic task");
    backup_of(&store)
}

/// A backup whose notes data is large and hard to compress, so its manifest and its first fragment lie
/// far before the end of the file, where opening the archive reads (the end record and the central
/// directory). Each note is a hex string, made directly in the test.
fn large() -> Vec<u8> {
    let (store, _) = support::store(0);
    for i in 0..2000u32 {
        support::save(&store, support::NOTES, &hex(&i.to_le_bytes()));
    }
    backup_of(&store)
}

fn check(bytes: &[u8]) -> Result<Checked, Error> {
    let (notes, tasks) = support::fragments();
    check_backup(
        &mut Cursor::new(bytes.to_vec()),
        &[&notes, &tasks],
        &support::registry(),
    )
}

/// A valid zip of `entries`, in order, each deflated with a correct CRC.
fn zip_of(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// `bytes` with the content of `path` replaced, and, when `reseal`, the manifest's size and SHA-256
/// for it updated to match.
fn replace(bytes: &[u8], path: &str, content: &[u8], reseal: bool) -> Vec<u8> {
    let mut entries = support::entries(bytes);
    if reseal {
        let slot = entries
            .iter_mut()
            .find(|(n, _)| n == "manifest.json")
            .unwrap();
        let mut manifest: Value = serde_json::from_slice(&slot.1).unwrap();
        for file in manifest["files"].as_array_mut().unwrap() {
            if file["path"] == path {
                file["size"] = Value::from(content.len() as u64);
                file["sha256"] = Value::from(hex(content));
            }
        }
        slot.1 = serde_json::to_vec(&manifest).unwrap();
    }
    entries.iter_mut().find(|(n, _)| n == path).unwrap().1 = content.to_vec();
    zip_of(&entries)
}

/// Where the data of `path` starts in the file, and where it ends.
fn data_range(bytes: &[u8], path: &str) -> (u64, u64) {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let entry = zip.by_name(path).unwrap();
    let start = entry.data_start().unwrap();
    (start, start + entry.compressed_size())
}

/// Where the central directory starts, read from the end record.
fn directory_start(bytes: &[u8]) -> usize {
    let end = &bytes[bytes.len() - END_RECORD..];
    u32::from_le_bytes(end[16..20].try_into().unwrap()) as usize
}

/// A test double for a backup file: an in-memory archive that records every read (where it started,
/// how many bytes it gave), and can fail one read or interrupt one, as a removed drive or a signal
/// would, or end early from one read on, as a file cut short while it is read. Created directly in the
/// test.
struct Scripted {
    inner: Cursor<Vec<u8>>,
    reads: Vec<(u64, usize)>,
    fail_at: Option<usize>,
    interrupt_at: Vec<usize>,
    cut_from: Option<usize>,
    failed_at: Option<u64>,
}

impl Scripted {
    fn new(bytes: &[u8]) -> Scripted {
        Scripted {
            inner: Cursor::new(bytes.to_vec()),
            reads: Vec::new(),
            fail_at: None,
            interrupt_at: Vec::new(),
            cut_from: None,
            failed_at: None,
        }
    }

    fn bytes_read(&self) -> usize {
        self.reads.iter().map(|(_, n)| n).sum()
    }
}

impl Read for Scripted {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let index = self.reads.len();
        let at = self.inner.position();
        if self.fail_at == Some(index) {
            self.failed_at = Some(at);
            self.reads.push((at, 0));
            return Err(std::io::Error::other("synthetic: the drive was removed"));
        }
        if self.interrupt_at.contains(&index) {
            self.reads.push((at, 0));
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        if self.cut_from.is_some_and(|cut| index >= cut) {
            self.reads.push((at, 0));
            return Ok(0);
        }
        let n = self.inner.read(buf)?;
        self.reads.push((at, n));
        Ok(n)
    }
}

impl Seek for Scripted {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl ArchiveSource for Scripted {
    fn byte_len(&self) -> std::io::Result<u64> {
        Ok(self.inner.get_ref().len() as u64)
    }
}

/// A test double whose length cannot be read, as a file whose drive went away before its size was
/// taken. Created directly in the test.
struct NoLength(Cursor<Vec<u8>>);

impl Read for NoLength {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Seek for NoLength {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

impl ArchiveSource for NoLength {
    fn byte_len(&self) -> std::io::Result<u64> {
        Err(std::io::Error::other("synthetic: no length"))
    }
}

/// Preview restoring `source` into a fresh store, with both sample fragments.
fn preview_of(
    source: &mut dyn ArchiveSource,
) -> Result<meep_backup::restore_check::Preview, Error> {
    let (store, _) = support::store(0);
    let (notes, tasks) = support::fragments();
    restore_preview(
        &store.snapshot(),
        source,
        &[&notes, &tasks],
        &support::registry(),
    )
}

/// The index of the first read, in a clean preview of `bytes`, that `pick` chooses.
fn clean_read(bytes: &[u8], pick: impl Fn(&[(u64, usize)]) -> usize) -> usize {
    let mut clean = Scripted::new(bytes);
    preview_of(&mut clean).unwrap();
    pick(&clean.reads)
}

/// Preview `bytes` with the read at `index` failing; the offset the failed read started at.
fn preview_failing_at(bytes: &[u8], index: usize) -> (Result<(), Error>, u64) {
    let mut source = Scripted::new(bytes);
    source.fail_at = Some(index);
    let result = preview_of(&mut source).map(|_| ());
    (result, source.failed_at.expect("the scripted read failed"))
}

/// D168 (break: the entry count not checked from the end record before opening): an archive with more
/// than 4,096 entries is refused having read only its 22-byte end record, so the ZIP reader never
/// reads or allocates its central directory. One with exactly 4,096 is opened.
#[test]
fn more_entries_than_the_limit_are_refused_before_the_directory_is_read() {
    let names = |n: usize| -> Vec<(String, Vec<u8>)> {
        (0..n).map(|i| (format!("e{i:05}"), Vec::new())).collect()
    };
    let mut over = Scripted::new(&zip_of(&names(D168_ENTRIES + 1)));
    assert_eq!(preview_of(&mut over).map(|_| ()), Err(Error::BackupDamaged));
    assert_eq!(over.bytes_read(), END_RECORD, "only the end record is read");

    let mut at = Scripted::new(&zip_of(&names(D168_ENTRIES)));
    assert_eq!(preview_of(&mut at).map(|_| ()), Err(Error::BackupDamaged));
    assert!(
        at.bytes_read() > END_RECORD + 4,
        "at the limit the archive is opened (and refused later, having no manifest)"
    );
}

/// D168 (break: the central directory's first header not checked): an end record that does not point at a
/// central directory is refused before the ZIP reader searches the file for another, having read only the
/// end record and the four bytes where the directory should start.
#[test]
fn an_end_record_that_points_at_no_directory_is_refused_before_searching() {
    let mut bytes = sample();
    let start = directory_start(&bytes);
    bytes[start] ^= 0x01;
    let mut source = Scripted::new(&bytes);
    assert_eq!(
        preview_of(&mut source).map(|_| ()),
        Err(Error::BackupDamaged)
    );
    assert_eq!(source.bytes_read(), END_RECORD + 4);
}

/// Streaming design step 5 (break: the count compared with the declared size dropped): an entry whose ZIP
/// headers and manifest both declare one byte more than it holds, with its CRC and SHA-256 those of what it
/// holds, is refused: the reader counts what it read.
#[test]
fn an_entry_shorter_than_its_declared_size_is_refused() {
    let bytes = sample();
    let readme = support::entries(&bytes)
        .into_iter()
        .find(|(n, _)| n == "READ-ME-FIRST.txt")
        .unwrap()
        .1;
    let resealed = replace(&bytes, "READ-ME-FIRST.txt", &readme, true);
    // The manifest and both ZIP headers now say one byte more.
    let declared = readme.len() as u64 + 1;
    let mut entries = support::entries(&resealed);
    let slot = entries
        .iter_mut()
        .find(|(n, _)| n == "manifest.json")
        .unwrap();
    let mut manifest: Value = serde_json::from_slice(&slot.1).unwrap();
    for file in manifest["files"].as_array_mut().unwrap() {
        if file["path"] == "READ-ME-FIRST.txt" {
            file["size"] = Value::from(declared);
        }
    }
    slot.1 = serde_json::to_vec(&manifest).unwrap();
    let mut patched = zip_of(&entries);
    let (local, central) = {
        let mut zip = zip::ZipArchive::new(Cursor::new(&patched[..])).unwrap();
        let entry = zip.by_name("READ-ME-FIRST.txt").unwrap();
        (
            entry.header_start() as usize,
            entry.central_header_start() as usize,
        )
    };
    // The uncompressed size: offset 22 of a local header, 24 of a central one (APPNOTE 4.3.7, 4.3.12).
    let size = (declared as u32).to_le_bytes();
    patched[local + 22..local + 26].copy_from_slice(&size);
    patched[central + 24..central + 28].copy_from_slice(&size);
    assert_eq!(check(&patched), Err(Error::BackupDamaged));
}

/// FR-019 (break: an unknown fragment's data skipped, not drained): the data of a fragment this Meep does
/// not know is read through the same hashing reader and kept nowhere, so a changed byte in it is still
/// damage, not a fragment reported by name.
#[test]
fn an_unknown_fragments_data_is_drained_and_its_digest_checked() {
    let bytes = sample();
    let path = "data/sample-tasks.json";
    let original = support::entries(&bytes)
        .into_iter()
        .find(|(n, _)| n == path)
        .unwrap()
        .1;
    let text = String::from_utf8(original).unwrap();
    let changed = text.replacen("synthetic task", "synthetic tusk", 1);
    let tampered = replace(&bytes, path, changed.as_bytes(), false);
    let (notes, _) = support::fragments();
    assert_eq!(
        check_backup(&mut Cursor::new(tampered), &[&notes], &support::registry()),
        Err(Error::BackupDamaged)
    );
    // The same archive, untouched, names the unknown fragment instead.
    assert!(matches!(
        check_backup(&mut Cursor::new(bytes), &[&notes], &support::registry()),
        Ok(Checked::Refused(_))
    ));
}

/// Streaming design step 5, `from_reader`'s end of input (break: the parse stops at the end of the JSON
/// value): valid JSON followed by other bytes, within the entry's resealed size and SHA-256, is refused.
#[test]
fn trailing_bytes_after_the_json_are_refused() {
    let bytes = sample();
    let path = "data/sample-notes.json";
    let mut content = support::entries(&bytes)
        .into_iter()
        .find(|(n, _)| n == path)
        .unwrap()
        .1;
    content.extend_from_slice(b"x");
    assert_eq!(
        check(&replace(&bytes, path, &content, true)),
        Err(Error::BackupDamaged)
    );
}

/// The streaming design, section 5, R6 as restated (breaks: the digest taken over the entries only; the
/// local headers' names skipped): the preview records the SHA-256 of the whole file, taken in the same
/// read as the check, for prepare (7c2b) to prove it reads the same bytes. From a file and from memory.
#[test]
fn the_preview_records_the_whole_file_digest() {
    let bytes = sample();
    let preview = preview_of(&mut Cursor::new(bytes.clone())).unwrap();
    assert_eq!(preview.file_sha256, hex(&bytes));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthetic-backup.zip");
    std::fs::write(&path, &bytes).unwrap();
    let mut file = std::fs::File::open(&path).unwrap();
    assert_eq!(preview_of(&mut file).unwrap().file_sha256, hex(&bytes));
}

/// Owner decision D185: a backup another program saved again, not in the shape Meep writes, is refused with
/// the named unreadable outcome, whose text tells the owner to restore the original file Meep wrote.
fn refused_as_not_the_original(result: Result<Checked, Error>) {
    assert_eq!(result, Err(Error::BackupUnreadable));
    let message = Error::BackupUnreadable.message().unwrap();
    assert_eq!(message.id, MessageId::RestoreBackupUnreadable);
}

/// D185 (breaks: a comment after the end record read as damage; the end record's shape not checked): a Meep
/// backup zipped again by another program, which adds an archive comment, every entry and SHA-256 as Meep
/// wrote them, is refused as not the original, with the named outcome.
#[test]
fn a_backup_zipped_again_with_a_comment_is_refused_as_not_the_original() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.set_comment("synthetic comment from another program")
        .unwrap();
    for (name, content) in support::entries(&sample()) {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&content).unwrap();
    }
    let rezipped = zip.finish().unwrap().into_inner();
    refused_as_not_the_original(check(&rezipped));
}

/// `sample()`'s entries zipped again, with `extra` entries (name, content) added before them.
fn zipped_again_with(extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut entries: Vec<(String, Vec<u8>)> = extra
        .iter()
        .map(|(name, content)| (name.to_string(), content.to_vec()))
        .collect();
    entries.extend(support::entries(&sample()));
    zip_of(&entries)
}

/// D185 (breaks: a folder entry read as damage; a folder entry with content taken as a folder; folder entries
/// accepted): a Meep backup zipped again by a program that adds folder entries (a name ending in "/", empty),
/// which Meep never writes, is refused as not the original, with the named outcome. Any other unlisted entry,
/// a "folder" with content among them, stays damage.
#[test]
fn a_backup_zipped_again_with_folder_entries_is_refused_as_not_the_original() {
    refused_as_not_the_original(check(&zipped_again_with(&[
        ("data/", b""),
        ("schema/", b""),
    ])));
    assert_eq!(
        check(&zipped_again_with(&[
            ("data/", b""),
            ("extra.txt", b"synthetic")
        ])),
        Err(Error::BackupDamaged)
    );
    assert_eq!(
        check(&zipped_again_with(&[("data/", b"synthetic")])),
        Err(Error::BackupDamaged)
    );
}

/// R6 as restated and D185 (breaks: a read out of file order accepted; reordering read as damage): the check
/// reads the archive once, in file order, so a central directory that lists its entries in another order,
/// which would have the check read bytes it has already hashed, is refused as not the original, with the
/// named outcome.
#[test]
fn entries_listed_out_of_file_order_are_refused() {
    let bytes = sample();
    let start = directory_start(&bytes);
    let end_at = bytes.len() - END_RECORD;
    let mut records = Vec::new();
    let mut at = start;
    while at < end_at {
        let field = |o: usize| u16::from_le_bytes([bytes[at + o], bytes[at + o + 1]]) as usize;
        let len = 46 + field(28) + field(30) + field(32);
        records.push(bytes[at..at + len].to_vec());
        at += len;
    }
    let last = records.len() - 1;
    records.swap(last - 1, last);
    let mut swapped = bytes[..start].to_vec();
    swapped.extend(records.concat());
    swapped.extend_from_slice(&bytes[end_at..]);
    assert_eq!(swapped.len(), bytes.len());
    refused_as_not_the_original(check(&swapped));
}

/// Streaming design, the end of the read (break: the file's end not checked): a source holding more bytes
/// than its length says is damaged, never checked as its first part.
#[test]
fn a_source_longer_than_its_length_is_damaged() {
    struct Longer(Cursor<Vec<u8>>);
    impl Read for Longer {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl Seek for Longer {
        fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
            self.0.seek(pos)
        }
    }
    impl ArchiveSource for Longer {
        fn byte_len(&self) -> std::io::Result<u64> {
            Ok(self.0.get_ref().len() as u64 - 1)
        }
    }
    let mut bytes = sample();
    bytes.push(b'x');
    assert_eq!(
        preview_of(&mut Longer(Cursor::new(bytes))).map(|_| ()),
        Err(Error::BackupDamaged)
    );
}

/// The streaming design, the end of the read (break: the digest's length not compared with the file's): a
/// file that ends early while it is read, after its last entry, where only the whole-file digest still
/// reads, is damaged, never taken as whole.
#[test]
fn a_file_cut_short_after_its_last_entry_is_damaged() {
    let bytes = sample();
    let start = directory_start(&bytes) as u64;
    let index = clean_read(&bytes, |reads| {
        reads.iter().rposition(|(at, _)| *at == start).unwrap()
    });
    let mut source = Scripted::new(&bytes);
    source.cut_from = Some(index);
    assert_eq!(
        preview_of(&mut source).map(|_| ()),
        Err(Error::BackupDamaged)
    );
}

/// D170 B3 a, condition b (break: a source failure read as damage): a read that fails inside the manifest
/// refuses with the named unreadable error.
#[test]
fn a_read_error_inside_the_manifest_is_unreadable() {
    let bytes = large();
    let (start, end) = data_range(&bytes, "manifest.json");
    assert!(
        end + 65_600 < directory_start(&bytes) as u64,
        "opening reads nowhere near it"
    );
    let index = clean_read(&bytes, |reads| {
        reads
            .iter()
            .position(|(at, n)| *at < end && at + *n as u64 > start)
            .unwrap()
    });
    let (result, failed_at) = preview_failing_at(&bytes, index);
    assert!((start..end).contains(&failed_at));
    assert_eq!(result, Err(Error::BackupUnreadable));
}

/// D170 B3 a, condition b (break: a source failure inside an entry read as damage): a read that fails inside
/// a fragment's data refuses with the named unreadable error.
#[test]
fn a_read_error_inside_a_fragment_is_unreadable() {
    let bytes = large();
    let (start, end) = data_range(&bytes, "data/sample-notes.json");
    assert!(
        start + 65_600 < directory_start(&bytes) as u64,
        "opening reads nowhere near it"
    );
    let index = clean_read(&bytes, |reads| {
        reads
            .iter()
            .position(|(at, n)| *at < end && at + *n as u64 > start)
            .unwrap()
    });
    let (result, failed_at) = preview_failing_at(&bytes, index);
    assert!((start..end).contains(&failed_at));
    assert_eq!(result, Err(Error::BackupUnreadable));
}

/// D170 B3 a, condition b (break: the end of the read not watched): a read that fails after the last entry,
/// while the whole-file digest is completed and before it is compared, refuses with the named unreadable
/// error.
#[test]
fn a_read_error_after_the_last_entry_is_unreadable() {
    let bytes = sample();
    let start = directory_start(&bytes) as u64;
    let index = clean_read(&bytes, |reads| {
        reads.iter().rposition(|(at, _)| *at == start).unwrap()
    });
    let (result, failed_at) = preview_failing_at(&bytes, index);
    assert!(failed_at >= start);
    assert_eq!(result, Err(Error::BackupUnreadable));
}

/// Condition b (break: a length that cannot be read taken as damage): a source whose length cannot be read is
/// unreadable.
#[test]
fn a_source_whose_length_cannot_be_read_is_unreadable() {
    assert_eq!(
        preview_of(&mut NoLength(Cursor::new(sample()))).map(|_| ()),
        Err(Error::BackupUnreadable)
    );
}

/// `std::io::ErrorKind::Interrupted` (break: an interrupted read taken as a failure): a read interrupted by a
/// signal is retried, as `std::io` retries it, and is not a refusal.
#[test]
fn an_interrupted_read_is_retried_not_refused() {
    let bytes = sample();
    // A read the check makes itself, inside a fragment's data, not one that finishes the digest.
    let (start, end) = data_range(&bytes, "data/sample-notes.json");
    let index = clean_read(&bytes, |reads| {
        reads
            .iter()
            .rposition(|(at, n)| *at < end && at + *n as u64 > start)
            .unwrap()
    });
    let mut source = Scripted::new(&bytes);
    source.interrupt_at = vec![index];
    let preview = preview_of(&mut source).unwrap();
    assert_eq!(preview.checked, Checked::Ready);
}

/// `std::io::ErrorKind::Interrupted` at the end of the read (Codex P2 on #155; break: the finishing reads not
/// retried): a read interrupted by a signal while the whole-file digest covers the central directory, and again
/// at the final end-of-file probe, is retried as `read_to_end` retries it, so the preview is whole and records
/// the same whole-file SHA-256.
#[test]
fn an_interrupted_read_while_the_digest_finishes_is_retried() {
    let bytes = sample();
    let start = directory_start(&bytes) as u64;
    let mut clean = Scripted::new(&bytes);
    preview_of(&mut clean).unwrap();
    let directory = clean
        .reads
        .iter()
        .rposition(|(at, _)| *at == start)
        .unwrap();
    let probe = clean.reads.len() - 1;
    assert_eq!(
        clean.reads[probe].0,
        bytes.len() as u64,
        "the last read is the end-of-file probe"
    );
    let mut source = Scripted::new(&bytes);
    // Each interruption is recorded as a read of its own, so the probe comes one read later.
    source.interrupt_at = vec![directory, probe + 1];
    let preview = preview_of(&mut source).unwrap();
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.file_sha256, hex(&bytes));
    assert_eq!(source.reads[directory].0, start);
    assert_eq!(source.reads[probe + 1].0, bytes.len() as u64);
}

/// R8 retired with streaming (owner decisions D164, D166; the streaming design, S12): the guard constant
/// and its test are gone, in the same change that made the check stream.
#[test]
fn the_r8_guard_is_retired() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"));
    let check = std::fs::read_to_string(format!("{root}/src/restore_check.rs")).unwrap();
    assert!(
        !check.contains("pub const STREAMING"),
        "the R8 constant remains"
    );
    assert!(
        !std::path::Path::new(&format!("{root}/tests/r8_guard.rs")).exists(),
        "the R8 guard test remains"
    );
}
