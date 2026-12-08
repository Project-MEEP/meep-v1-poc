//! Verifying a written backup by reading it back (spec 002 T084, T091; FR-043; WDP-7b 7b2b
//! Revision 1, item 2). Each case changes one thing in a good archive and keeps everything else
//! consistent, so only the check under test can refuse it. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::build_archive;
use meep_backup::manifest::Manifest;
use meep_backup::verify::verify_bytes;
use meep_core::errors::{Cause, Error};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const FAILED: Result<(), Error> = Err(Error::BackupFailed { cause: Cause::None });

fn good() -> Vec<u8> {
    let (store, _) = support::store(2);
    let (notes, tasks) = support::fragments();
    build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap()
}

fn check(archive: &[u8]) -> Result<(), Error> {
    let (notes, tasks) = support::fragments();
    verify_bytes(archive, &[&notes, &tasks]).map(|_| ())
}

fn manifest(entries: &[(String, Vec<u8>)]) -> Manifest {
    let (_, bytes) = entries.iter().find(|(n, _)| n == "manifest.json").unwrap();
    serde_json::from_slice(bytes).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A valid zip of `entries`, each with a correct CRC for its content.
fn zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(name.as_str(), options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// `entries` with `name`'s content replaced, and, when `reseal`, the manifest's size and SHA-256
/// for it updated to match, so only a later check can refuse it.
fn replace(entries: &mut [(String, Vec<u8>)], name: &str, content: Vec<u8>, reseal: bool) {
    if reseal {
        let mut m = manifest(entries);
        let entry = m.files.iter_mut().find(|f| f.path == name).unwrap();
        entry.size = content.len() as u64;
        entry.sha256 = hex(&content);
        let slot = entries
            .iter_mut()
            .find(|(n, _)| n == "manifest.json")
            .unwrap();
        slot.1 = serde_json::to_vec_pretty(&m).unwrap();
    }
    entries.iter_mut().find(|(n, _)| n == name).unwrap().1 = content;
}

#[test]
fn a_good_archive_verifies() {
    assert_eq!(check(&good()), Ok(()));
}

/// Revision 1, item 2 (break B6: skip the SHA-256 comparison): an entry whose content changed but
/// whose length, record count and zip CRC all agree. Only the manifest's SHA-256 can refuse it.
#[test]
fn changed_content_with_a_valid_crc_is_refused_by_the_checksum() {
    let mut entries = support::entries(&good());
    let path = "data/sample-notes.json";
    let original = entries.iter().find(|(n, _)| n == path).unwrap().1.clone();
    let text = String::from_utf8(original.clone()).unwrap();
    let changed = text
        .replacen("synthetic note 0", "synthetic note 9", 1)
        .into_bytes();
    assert_eq!(changed.len(), original.len());
    assert_ne!(changed, original);
    replace(&mut entries, path, changed, false);
    assert_eq!(check(&zip(&entries)), FAILED);
}

/// A flipped byte in the stored data fails the zip CRC when read.
#[test]
fn a_flipped_byte_is_refused() {
    let mut archive = good();
    let at = archive.len() / 2;
    archive[at] ^= 0x01;
    assert_eq!(check(&archive), FAILED);
}

#[test]
fn a_missing_entry_is_refused() {
    let mut entries = support::entries(&good());
    entries.retain(|(n, _)| n != "schema/store.schema.json");
    assert_eq!(check(&zip(&entries)), FAILED);
}

#[test]
fn an_unlisted_entry_is_refused() {
    let mut entries = support::entries(&good());
    entries.push(("extra.txt".to_string(), b"synthetic".to_vec()));
    assert_eq!(check(&zip(&entries)), FAILED);
}

/// The data is resealed in the manifest, so its checksum matches; only the fragment's own count
/// (one record fewer than the manifest says) refuses it.
#[test]
fn a_wrong_record_count_is_refused() {
    let mut entries = support::entries(&good());
    let path = "data/sample-notes.json";
    let mut data = support::json(&zip(&entries), path);
    data["records"].as_array_mut().unwrap().pop();
    replace(&mut entries, path, serde_json::to_vec(&data).unwrap(), true);
    assert_eq!(check(&zip(&entries)), FAILED);
}

/// The read-me is emptied and resealed, so only the "not empty" check refuses it.
#[test]
fn an_empty_readme_is_refused() {
    let mut entries = support::entries(&good());
    replace(&mut entries, "READ-ME-FIRST.txt", Vec::new(), true);
    assert_eq!(check(&zip(&entries)), FAILED);
}
