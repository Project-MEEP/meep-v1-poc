//! Verifying a written owner backup by reading it back (spec 002 T091; FR-043, FOUND-06 item 3).
//! The writer calls `verify_file` on the closed `.partial` file, opened again from disk, before
//! the file gets its final name. Every failure is `BackupFailed`, never `BackupDamaged`: that one
//! is for a restore (owner decision D91-B).

use crate::manifest::{Manifest, read_archive_manifest};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::BackupFragment;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::path::Path;

/// Read the file at `path` from disk and verify it (`verify_bytes`).
pub fn verify_file(path: &Path, fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    let bytes = std::fs::read(path).map_err(|e| Error::BackupFailed {
        cause: Cause::Io(e.kind()),
    })?;
    verify_bytes(&bytes, fragments)
}

/// Check an archive as the writer made it:
/// - it opens as a zip, and its manifest reads (`read_archive_manifest`);
/// - every entry the manifest lists is there, with the recorded size and SHA-256;
/// - no entry is unlisted, except `manifest.json` itself;
/// - each fragment's data, counted the fragment's own way, holds the manifest's record count;
/// - `READ-ME-FIRST.txt` is there and not empty.
pub fn verify_bytes(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    let failed = || Error::BackupFailed { cause: Cause::None };
    let manifest = read_archive_manifest(bytes).map_err(|_| failed())?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| failed())?;

    let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    if listed.len() != manifest.files.len() {
        return Err(failed());
    }
    for name in zip.file_names() {
        let name = name.map_err(|_| failed())?;
        if name != "manifest.json" && !listed.contains(name.as_ref()) {
            return Err(failed());
        }
    }
    for entry in &manifest.files {
        let content = read_entry(&mut zip, &entry.path, entry.size).ok_or_else(failed)?;
        if u64::try_from(content.len()).ok() != Some(entry.size) || hex(&content) != entry.sha256 {
            return Err(failed());
        }
        if entry.path == "READ-ME-FIRST.txt" && content.is_empty() {
            return Err(failed());
        }
    }
    if !listed.contains("READ-ME-FIRST.txt") {
        return Err(failed());
    }
    for feature in &manifest.features {
        let fragment = fragments
            .iter()
            .find(|f| f.fragment_id() == feature.fragment_id)
            .ok_or_else(failed)?;
        let path = format!("data/{}.json", feature.fragment_id);
        let size = manifest
            .files
            .iter()
            .find(|f| f.path == path)
            .map(|f| f.size)
            .ok_or_else(failed)?;
        let content = read_entry(&mut zip, &path, size).ok_or_else(failed)?;
        let data: serde_json::Value = serde_json::from_slice(&content).map_err(|_| failed())?;
        if fragment.record_count(&data) != Some(feature.record_count) {
            return Err(failed());
        }
    }
    Ok(manifest)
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
