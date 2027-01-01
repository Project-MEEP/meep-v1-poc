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

#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::restore_check::{Checked, restore_preview};
use meep_backup::restore_import::StreamingImport;
use meep_backup::verify::verify_file;
use meep_backup::{build_archive, write_rescue};
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::fragment::BackupFragment;
use meep_core::rescue::{OldEntry, OldImport};
use meep_core::restore::{OldHistorySink, RestoreImport};
use meep_core::testing::{FakeOldHistory, FakeRestoreSink, FakeStore};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use time::OffsetDateTime;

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
    restore_preview(
        &empty.snapshot(),
        &mut file,
        fragments,
        &support::registry(),
    )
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

/// The store data, `data/store.json`, as `content`, its size and SHA-256 resealed in the manifest, written to
/// a new file in `dir`.
fn with_store_data(path: &Path, content: &[u8], dir: &Path) -> PathBuf {
    let mut entries = support::entries(&std::fs::read(path).unwrap());
    let manifest = entries
        .iter_mut()
        .find(|(n, _)| n == "manifest.json")
        .unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&manifest.1).unwrap();
    for file in value["files"].as_array_mut().unwrap() {
        if file["path"] == "data/store.json" {
            file["size"] = serde_json::Value::from(content.len() as u64);
            file["sha256"] = serde_json::Value::from(
                Sha256::digest(content)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>(),
            );
        }
    }
    manifest.1 = serde_json::to_vec(&value).unwrap();
    entries
        .iter_mut()
        .find(|(n, _)| n == "data/store.json")
        .unwrap()
        .1 = content.to_vec();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in &entries {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, content).unwrap();
    }
    let rezipped = dir.join("synthetic-backup-store.zip");
    std::fs::write(&rezipped, zip.finish().unwrap().into_inner()).unwrap();
    rezipped
}

/// S6 for the store data (Codex P2 on #155; break: the parsed store data kept until every entry is read): a
/// store data file with a large member this Meep does not know (allowed, with a warning, up to the data limit)
/// is checked as soon as its size and SHA-256 pass, and only the typed result and its warning are kept, so its
/// parsed JSON is never live beside the next fragment's.
#[test]
fn the_store_data_is_dropped_before_the_next_fragment() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = backup_file(&store_of(RECORDS, 0), dir.path());
    let mut store_data: serde_json::Value = {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut raw = Vec::new();
        zip.by_name("data/store.json")
            .unwrap()
            .read_to_end(&mut raw)
            .unwrap();
        serde_json::from_slice(&raw).unwrap()
    };
    store_data["synthetic_newer_member"] = serde_json::Value::from(
        (0..RECORDS)
            .map(|i| hex_text(2 * RECORDS + i))
            .collect::<Vec<_>>(),
    );
    let content = serde_json::to_vec(&store_data).unwrap();
    assert!(content.len() > 7 * MIB, "a store data file of about 8 MiB");
    let path = with_store_data(&path, &content, dir.path());
    let one = parsed_alone(&data).max(parsed_alone(&content));
    let (notes, tasks) = support::fragments();
    let (empty, _) = support::store(0);
    let (preview, peak) = peak_of(|| {
        let mut file = std::fs::File::open(&path).unwrap();
        restore_preview(
            &empty.snapshot(),
            &mut file,
            &[&notes, &tasks],
            &support::registry(),
        )
        .unwrap()
    });
    eprintln!("store data: peak {peak}, the larger parsed alone {one}");
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(
        preview.warnings.len(),
        1,
        "the unknown member is a named warning"
    );
    assert!(
        peak < one + FIXED,
        "peak {peak}, the larger parsed alone {one}"
    );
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

/// T105 (breaks: the old history parsed whole; its entries collected before the restore writes them): a rescue backup's history may be as large as a data file, and its
/// check and its import keep nothing of it, so a history of about 8 MiB adds nothing to the fixed terms.
#[test]
fn an_old_history_is_checked_without_being_held() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let mut source = rescue_source::Damaged::with_notes(1);
    source.old().entries = (0..RECORDS)
        .map(|i| meep_core::rescue::OldEntry {
            details: serde_json::Value::from(hex_text(i)),
            ..rescue_source::entry(0)
        })
        .collect();
    let (notes, tasks) = support::fragments();
    let _ = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
    let file = std::fs::read_dir(dir.path()).unwrap().next().unwrap();
    let path = file.unwrap().path();
    assert!(std::fs::metadata(&path).unwrap().len() as usize > 3 * MIB);
    let (empty, _) = support::store(0);
    let (preview, peak) = peak_of(|| {
        let mut file = std::fs::File::open(&path).unwrap();
        restore_preview(
            &empty.snapshot(),
            &mut file,
            &[&notes, &tasks],
            &support::registry(),
        )
        .unwrap()
    });
    eprintln!("old history: peak {peak}");
    assert_eq!(preview.rescue.unwrap().history.entries, RECORDS as u64);
    assert!(peak < FIXED, "peak {peak}");

    let place = Passed::default();
    let (imported, peak) = peak_of(|| {
        let mut file = std::fs::File::open(&path).unwrap();
        let sink = FakeRestoreSink::new();
        StreamingImport::new(&mut file, &[&notes, &tasks]).import(&sink, &place)
    });
    eprintln!("old history imported: peak {peak}");
    assert!(imported.is_ok());
    assert_eq!((place.imports.get(), place.entries.get()), (1, RECORDS));
    assert!(peak < FIXED, "peak {peak}");
}

/// A place for old history that only counts what it is given.
#[derive(Default)]
struct Passed {
    imports: Cell<usize>,
    entries: Cell<usize>,
}

impl OldHistorySink for Passed {
    fn imported_at(&self) -> OffsetDateTime {
        support::taken_at()
    }
    fn import(&self, _: &OldImport) -> Result<(), Error> {
        self.imports.set(self.imports.get() + 1);
        Ok(())
    }
    fn entry(&self, _: u64, _: OldEntry) -> Result<(), Error> {
        self.entries.set(self.entries.get() + 1);
        Ok(())
    }
}

/// T105 (break: an import read whole before its unknown members are dropped): what a file says beside an import's
/// own members is passed over one value at a time, so about 8 MiB of it add nothing to the fixed terms.
#[test]
fn an_unknown_member_of_an_import_is_not_held() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut source = rescue_source::Damaged::with_notes(1);
    source.old().earlier.imports = vec![rescue_source::import(0, 0)];
    let dir = tempfile::tempdir().unwrap();
    let (notes, tasks) = support::fragments();
    let _ = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
    let file = std::fs::read_dir(dir.path()).unwrap().next().unwrap();
    let path = file.unwrap().path();
    let mut entries = support::entries(&std::fs::read(&path).unwrap());
    let history = &mut entries.last_mut().unwrap().1;
    let mut value: serde_json::Value = serde_json::from_slice(history).unwrap();
    value["imports"][0]["synthetic"] = (0..RECORDS).map(hex_text).collect();
    *history = support::history_json(&value);
    assert!(history.len() > 7 * MIB);
    std::fs::write(&path, support::rezip(entries)).unwrap();
    let (empty, _) = support::store(0);
    let (checked, peak) = peak_of(|| {
        let mut file = std::fs::File::open(&path).unwrap();
        restore_preview(
            &empty.snapshot(),
            &mut file,
            &[&notes, &tasks],
            &support::registry(),
        )
        .map(|_| ())
    });
    eprintln!("an import's unknown member: peak {peak}");
    assert_eq!(checked, Err(meep_core::errors::Error::BackupDamaged));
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

/// What one record's print may cost in the comparison's two new views (stored and re-exported): MEM-02
/// puts a print at about 100 bytes; 256 leaves room for the map's own overhead and the address text.
const PRINT: usize = 256;

/// R7 Q5, MEM-02, AR-01 (break: the comparison keeps each fragment's re-exported data, not dropping it
/// after it is compared): a restore's import and comparison, with the fake store as the staged store.
/// The import reads one fragment at a time and keeps one print per record (view A); the comparison adds
/// two more print sets (views C and B) and one fragment's re-exported data at a time. So beyond what the
/// import left live (the staged records, the staged snapshot and view A), the peak may grow by one parsed
/// fragment, two prints per record and the fixed terms: it may not grow with a second fragment.
#[test]
fn the_restore_comparison_holds_one_fragment_beyond_the_import() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for records in [RECORDS / 2, RECORDS] {
        restore_comparison_stays_within_bound(records);
    }
}

/// One backup of `records` notes and `records` tasks: the import and the comparison, and the bound above.
/// The caller holds `SERIAL`.
fn restore_comparison_stays_within_bound(records: usize) {
    let dir = tempfile::tempdir().unwrap();
    let source = store_of(records, records);
    let account = source.account_id();
    let (path, data) = backup_file(&source, dir.path());
    let one = parsed_alone(&data);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let clock = Arc::new(FixedClock::new(support::taken_at()));
    let staged = FakeStore::with_account(clock, account);
    let mut file = std::fs::File::open(&path).unwrap();
    let profiler = dhat::Profiler::builder().testing().build();
    let mut import = StreamingImport::new(&mut file, &fragments);
    let imported = import
        .import(&staged, &FakeOldHistory::at(support::taken_at()))
        .unwrap();
    let snapshot = staged.snapshot();
    let live = dhat::HeapStats::get().curr_bytes;
    import.compare(&snapshot).unwrap();
    let peak = dhat::HeapStats::get().max_bytes;
    drop(profiler);
    drop(imported);
    let prints = 2 * 2 * records * PRINT;
    eprintln!(
        "R7 Q5, {records} records per fragment: peak {peak}, live after the import {live}, one parsed fragment {one}"
    );
    assert!(
        peak < live + one + prints + FIXED,
        "{records} records: peak {peak}, live after the import {live}, one parsed fragment {one}"
    );
}
