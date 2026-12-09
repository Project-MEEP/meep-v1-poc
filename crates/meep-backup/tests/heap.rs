//! The streaming check's peak heap (the streaming design S6, S7 and S10; accepted risk AR-01, revision 2),
//! measured with dhat's counting allocator in its own test binary (owner decision D184; no unsafe is
//! written here, VZ-01). Each test holds `SERIAL` for its whole run, set-up included, so no other test's
//! allocations reach its count. Synthetic values only.
//!
//! The data is built to be hard to compress (hex text), so the file itself is several MiB and a check that
//! held it whole would show. dhat counts only what is allocated while its profiler runs, so set-up made
//! before the profiler starts (the store, the archive, the file) is not in the peak.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::build_archive;
use meep_backup::restore_check::{Checked, restore_preview};
use meep_backup::verify::verify_file;
use meep_core::fragment::BackupFragment;
use meep_core::testing::FakeStore;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

static SERIAL: Mutex<()> = Mutex::new(());

const MIB: usize = 1024 * 1024;

/// What the streaming check may hold beyond one fragment's parsed data in these tests: the design's fixed terms,
/// the central directory and the streaming buffers (4.2 b and c, under 3 MiB), plus this archive's manifest, a
/// few KiB. The design's 16 MiB for the manifest (4.2 a) is D159's limit, not this manifest's size, and a
/// 20 MiB allowance would hide a second 8 MiB fragment kept by mistake.
const FIXED: usize = 4 * MIB;

/// Records of about 8 KiB of hex text each: 1,000 make a fragment of about 8 MiB. Few, large records keep the
/// allocations, and so dhat's backtraces, few.
const RECORDS: usize = 1000;

fn hex_text(seed: usize) -> String {
    let mut text = String::new();
    let mut block = Sha256::digest(seed.to_le_bytes()).to_vec();
    while text.len() < 8000 {
        block = Sha256::digest(&block).to_vec();
        text.extend(block.iter().map(|b| format!("{b:02x}")));
    }
    text
}

/// A store with `notes` and `tasks` records of hex text, made through the fake store's own save.
fn store_of(notes: usize, tasks: usize) -> FakeStore {
    let (store, _) = support::store(0);
    for i in 0..notes {
        support::save(&store, support::NOTES, &hex_text(i));
    }
    for i in 0..tasks {
        support::save(&store, support::TASKS, &hex_text(RECORDS + i));
    }
    store
}

/// The backup of `store`, written to a file in `dir`, and the raw notes data it holds.
fn backup_file(store: &FakeStore, dir: &Path) -> (PathBuf, Vec<u8>) {
    let (notes, tasks) = support::fragments();
    let bytes = build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap();
    let path = dir.join("synthetic-backup.zip");
    std::fs::write(&path, &bytes).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
    let mut data = Vec::new();
    zip.by_name("data/sample-notes.json")
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    (path, data)
}

/// The peak heap while `f` runs, in bytes.
fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let profiler = dhat::Profiler::builder().testing().build();
    let out = f();
    let peak = dhat::HeapStats::get().max_bytes;
    drop(profiler);
    (out, peak)
}

/// One fragment's data parsed alone: the one term the preview may hold (4.2 d).
fn parsed_alone(data: &[u8]) -> usize {
    peak_of(|| serde_json::from_slice::<serde_json::Value>(data).unwrap()).1
}

fn preview(path: &Path, fragments: &[&dyn BackupFragment]) -> Checked {
    let (empty, _) = support::store(0);
    let mut file = std::fs::File::open(path).unwrap();
    restore_preview(&empty.snapshot(), &mut file, fragments)
        .unwrap()
        .checked
}

/// S6 (break: each fragment's parsed data kept, not dropped after it is checked): the preview of two fragments of
/// about 8 MiB each holds one fragment's parsed data at a time, so its peak is one parsed fragment plus the
/// fixed terms, and within the design's bound, 20 MiB plus one parsed fragment.
#[test]
fn the_peak_is_bounded_by_one_fragment() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = backup_file(&store_of(RECORDS, RECORDS), dir.path());
    assert!(data.len() > 7 * MIB, "a fragment of about 8 MiB");
    let one = parsed_alone(&data);
    let (notes, tasks) = support::fragments();
    let (checked, peak) = peak_of(|| preview(&path, &[&notes, &tasks]));
    eprintln!("S6: peak {peak}, one parsed fragment {one}");
    assert_eq!(checked, Checked::Ready);
    assert!(peak < 20 * MIB + one, "the design's bound: {peak}");
    assert!(peak < one + FIXED, "peak {peak}, one parsed fragment {one}");
}

/// S7, FR-019 (break: an unknown fragment's data kept as raw bytes): data this Meep does not know is drained
/// through the hashing reader and kept nowhere. With both fragments unknown, nothing is parsed, so the peak is
/// the fixed terms alone, though the file holds about 16 MiB of data; each fragment is still named.
#[test]
fn an_unknown_fragment_is_drained_not_kept() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = backup_file(&store_of(RECORDS, RECORDS), dir.path());
    let (checked, peak) = peak_of(|| preview(&path, &[]));
    eprintln!("S7: peak {peak}");
    let Checked::Refused(report) = checked else {
        panic!("unknown fragments refuse the restore");
    };
    let named: Vec<&str> = report.groups.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(named, ["sample-notes", "sample-tasks"]);
    assert!(peak < FIXED, "peak {peak}");
}

/// S10 (break: `verify_file` reads the file whole): the writer verifies its backup from the file as a stream, so
/// its peak is the one fragment's parsed data plus 2 MiB, though the file is several MiB. The design named a
/// 64 MiB backup under 20 MiB; one fragment of a 64 MiB backup parses to far more than 20 MiB by itself, and
/// under dhat each allocation records a backtrace, so this uses a backup of about 8 MiB of data that does not
/// compress, which shows a file read whole just as well.
#[test]
fn the_writer_verifies_from_the_file_without_reading_it_whole() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = backup_file(&store_of(RECORDS, 0), dir.path());
    let file_len = std::fs::metadata(&path).unwrap().len() as usize;
    assert!(file_len > 3 * MIB, "the file is several MiB: {file_len}");
    let one = parsed_alone(&data);
    let (notes, tasks) = support::fragments();
    let (manifest, peak) = peak_of(|| verify_file(&path, &[&notes, &tasks]).unwrap());
    eprintln!("S10: peak {peak}, one parsed fragment {one}, file {file_len}");
    assert_eq!(manifest.features.len(), 2);
    assert!(
        peak < one + 2 * MIB,
        "peak {peak}, one parsed fragment {one}, file {file_len}"
    );
}
