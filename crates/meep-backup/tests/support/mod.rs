//! Shared setup for the backup tests: a fake store with the two synthetic fragments' addresses
//! registered (owner decision D87-A), and a reader for the archive's entries. Synthetic values only.

#![allow(dead_code)]

use meep_core::address::Address;
use meep_core::change_log::Registry;
use meep_core::clock::FixedClock;
use meep_core::ports::{ChangeLog, Provenance, RecordStore};
use meep_core::testing::{FakeStore, SampleFragment};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use time::OffsetDateTime;

pub const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
pub const TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
pub const README: &str = "Synthetic read-me for the backup tests.\n";

/// 2026-11-22 08:00:00 UTC, when the fixtures' snapshots are taken.
pub fn taken_at() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_795_334_400).expect("time")
}

/// A fake store at `taken_at()` with both sample addresses registered and `notes` synthetic notes.
pub fn store(notes: usize) -> (FakeStore, Arc<FixedClock>) {
    let clock = Arc::new(FixedClock::new(taken_at()));
    let store = FakeStore::new(clock.clone());
    for address in [NOTES, TASKS] {
        store
            .register_address(Address::parse(address).expect("address"))
            .expect("register");
    }
    for i in 0..notes {
        save(&store, NOTES, &format!("synthetic note {i}"));
    }
    (store, clock)
}

/// The registry of a store that knows the two sample addresses, as `store` registers them: what a restore of
/// these tests' backups is checked against (FOUND-13, T154).
pub fn registry() -> Registry {
    let mut registry = Registry::new();
    for address in [NOTES, TASKS] {
        registry
            .register_address(&Address::parse(address).expect("address"))
            .expect("register");
    }
    registry
}

pub fn save(store: &FakeStore, address: &str, text: &str) {
    store
        .save(
            address,
            text.as_bytes().to_vec(),
            Provenance::Entered,
            vec![],
        )
        .expect("save");
}

pub fn fragments() -> (SampleFragment, SampleFragment) {
    (SampleFragment::notes(), SampleFragment::tasks())
}

/// Every entry of the archive, in archive order: its name and its content.
pub fn entries(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).expect("zip");
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).expect("entry");
            let name = entry.name().expect("name").to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("read");
            (name, bytes)
        })
        .collect()
}

/// One entry's content, parsed as JSON.
pub fn json(archive: &[u8], name: &str) -> serde_json::Value {
    let (_, bytes) = entries(archive)
        .into_iter()
        .find(|(n, _)| n == name)
        .expect(name);
    serde_json::from_slice(&bytes).expect("json")
}

/// The history file `value` as Meep writes it, its imports first; a `Value` has its members in alphabetical order.
pub fn history_json(value: &serde_json::Value) -> Vec<u8> {
    let mut rest = value.clone();
    let imports = rest.as_object_mut().and_then(|h| h.remove("imports"));
    let rest = rest.to_string();
    match (imports, rest.strip_prefix('{')) {
        (Some(imports), Some(rest)) => format!("{{\"imports\":{imports},{rest}").into_bytes(),
        _ => rest.into_bytes(),
    }
}

/// The archive of `entries` as they are, in their order.
pub fn zipped(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .expect("start");
        zip.write_all(content).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}

/// The archive of `entries`, with the manifest's `files` made to match them, so no size or SHA-256 gives a
/// change away.
pub fn rezip(mut entries: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let files: Vec<serde_json::Value> = entries
        .iter()
        .filter(|(name, _)| name != "manifest.json")
        .map(|(name, content)| {
            let sha: String = Sha256::digest(content)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            json!({"path": name, "size": content.len(), "sha256": sha})
        })
        .collect();
    for (name, content) in &mut entries {
        if name == "manifest.json" {
            let mut manifest: serde_json::Value = serde_json::from_slice(content).expect("json");
            manifest["files"] = json!(files);
            *content = serde_json::to_vec(&manifest).expect("json");
        }
    }
    zipped(&entries)
}
