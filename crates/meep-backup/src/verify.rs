//! Reading an owner backup back and checking it (spec 002 T091, T094, T097; FR-017, FR-039,
//! FR-043, FOUND-06 item 3). One check, `check_archive`, serves two callers that report its
//! faults differently:
//! - the writer (`verify_file`, `verify_bytes`) calls every fault `BackupFailed`, because a file
//!   it just wrote must be perfect;
//! - a restore (`restore_check`) calls a broken archive `BackupDamaged` and a newer one
//!   `BackupTooNew` (owner decision D91-B), and reports a fragment this Meep does not know as a
//!   problem by name (FR-019) instead of failing.

use crate::manifest::{Manifest, check_fragment_versions, read_archive_manifest};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::BackupFragment;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::path::Path;

/// The store's own data file is `data/store.json`; every other `data/<id>.json` is a fragment's.
const STORE_DATA: &str = "store";

/// What `check_archive` found wrong with an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The archive is damaged or incomplete: no readable manifest, a missing or unlisted entry, a
    /// size or SHA-256 that does not match, an empty read-me, or data a fragment cannot count.
    Damaged,
    /// The format, or one of the fragments, has a greater major version (FR-039).
    TooNew,
}

/// One fragment the manifest lists, in manifest order.
pub(crate) enum Entry {
    /// A fragment this Meep knows, with its data read and counted.
    Known { id: String, data: Value },
    /// A fragment this Meep does not know, named by its id (FR-019).
    Unknown(String),
}

/// A checked archive: its manifest and each fragment it lists, known or not, in manifest order.
pub(crate) struct Checked {
    pub(crate) manifest: Manifest,
    pub(crate) entries: Vec<Entry>,
}

/// Read the file at `path` from disk and verify it (`verify_bytes`).
pub fn verify_file(path: &Path, fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    let bytes = std::fs::read(path).map_err(|e| Error::BackupFailed {
        cause: Cause::Io(e.kind()),
    })?;
    verify_bytes(&bytes, fragments)
}

/// Check an archive the writer made, as the writer must see it: any fault, an unknown fragment
/// included, is `BackupFailed` (D91-B keeps `BackupDamaged` for a restore).
pub fn verify_bytes(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    let failed = || Error::BackupFailed { cause: Cause::None };
    let checked = check_archive(bytes, fragments).map_err(|_| failed())?;
    if checked
        .entries
        .iter()
        .any(|e| matches!(e, Entry::Unknown(_)))
    {
        return Err(failed());
    }
    Ok(checked.manifest)
}

/// The one archive check (T091, T097):
/// - it opens as a zip, and its manifest reads (`read_archive_manifest`), with no newer format;
/// - every entry the manifest lists is there, once, with the recorded size and SHA-256;
/// - no entry is unlisted, except `manifest.json` itself;
/// - `READ-ME-FIRST.txt` is there and not empty;
/// - each fragment is listed once in `features`, and every fragment data file (`data/<id>.json`, other than the
///   store's own `data/store.json`) belongs to a listed fragment, so no data is carried that nothing checks;
/// - no known fragment has a newer major version (`check_fragment_versions`);
/// - each known fragment's data reads as JSON and, counted the fragment's own way, holds the
///   manifest's record count.
///
/// A fragment the manifest lists that no given fragment knows is returned as `Entry::Unknown`, in
/// its manifest place, not as a fault, so a restore can name it (FR-019).
pub(crate) fn check_archive(
    bytes: &[u8],
    fragments: &[&dyn BackupFragment],
) -> Result<Checked, Fault> {
    let manifest = read_archive_manifest(bytes).map_err(|e| match e {
        Error::BackupTooNew => Fault::TooNew,
        _ => Fault::Damaged,
    })?;
    check_fragment_versions(&manifest, fragments).map_err(|e| match e {
        Error::BackupTooNew => Fault::TooNew,
        _ => Fault::Damaged,
    })?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Fault::Damaged)?;

    let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    if listed.len() != manifest.files.len() {
        return Err(Fault::Damaged);
    }
    for name in zip.file_names() {
        let name = name.map_err(|_| Fault::Damaged)?;
        if name != "manifest.json" && !listed.contains(name.as_ref()) {
            return Err(Fault::Damaged);
        }
    }
    for entry in &manifest.files {
        let content = read_entry(&mut zip, &entry.path, entry.size).ok_or(Fault::Damaged)?;
        if u64::try_from(content.len()).ok() != Some(entry.size) || hex(&content) != entry.sha256 {
            return Err(Fault::Damaged);
        }
        if entry.path == "READ-ME-FIRST.txt" && content.is_empty() {
            return Err(Fault::Damaged);
        }
    }
    if !listed.contains("READ-ME-FIRST.txt") {
        return Err(Fault::Damaged);
    }
    // Before any data is loaded: a repeated fragment would be read and kept again for each listing, and a data
    // file with no fragment listed would be carried but never checked (review of #139).
    let mut ids = BTreeSet::new();
    for feature in &manifest.features {
        if !ids.insert(feature.fragment_id.as_str()) {
            return Err(Fault::Damaged);
        }
    }
    for path in &listed {
        if let Some(id) = path
            .strip_prefix("data/")
            .and_then(|p| p.strip_suffix(".json"))
            && id != STORE_DATA
            && !ids.contains(id)
        {
            return Err(Fault::Damaged);
        }
    }
    let mut entries = Vec::new();
    for feature in &manifest.features {
        let Some(fragment) = fragments
            .iter()
            .find(|f| f.fragment_id() == feature.fragment_id)
        else {
            entries.push(Entry::Unknown(feature.fragment_id.clone()));
            continue;
        };
        let path = format!("data/{}.json", feature.fragment_id);
        let size = manifest
            .files
            .iter()
            .find(|f| f.path == path)
            .map(|f| f.size)
            .ok_or(Fault::Damaged)?;
        let content = read_entry(&mut zip, &path, size).ok_or(Fault::Damaged)?;
        let value: Value = serde_json::from_slice(&content).map_err(|_| Fault::Damaged)?;
        if fragment.record_count(&value) != Some(feature.record_count) {
            return Err(Fault::Damaged);
        }
        entries.push(Entry::Known {
            id: feature.fragment_id.clone(),
            data: value,
        });
    }
    Ok(Checked { manifest, entries })
}

/// An entry's content, read up to one byte past `size`, so a longer entry shows as a mismatch
/// instead of being read whole. `None` when it is missing or does not read (a bad CRC included).
fn read_entry(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, path: &str, size: u64) -> Option<Vec<u8>> {
    let entry = zip.by_name(path).ok()?;
    let mut content = Vec::new();
    entry
        .take(size.saturating_add(1))
        .read_to_end(&mut content)
        .ok()?;
    Some(content)
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
