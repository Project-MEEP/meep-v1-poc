//! Shared setup for the backup tests: a fake store with the two synthetic fragments' addresses
//! registered (owner decision D87-A), and a reader for the archive's entries. Synthetic values only.

#![allow(dead_code)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::ports::{ChangeLog, Provenance, RecordStore};
use meep_core::testing::{FakeStore, SampleFragment};
use std::io::{Cursor, Read};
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
