//! The owner backup archive (spec 002 T082, T157; FR-016, FR-036, FR-041, FOUND-02, FOUND-05,
//! FOUND-10, PLAN-21): one zip holding the read-me, the manifest, the data and a schema for each
//! data file, all read from one snapshot. Synthetic fragments only (owner decision D87-A).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::build_archive;
use meep_core::change_log::{ChainHash, ChainedEntry};
use meep_core::clock::to_rfc3339;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion, Problem, RestoreSink, Snapshot};
use meep_core::ports::ChangeLog;
use meep_core::testing::{FakeStore, SampleFragment};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use support::{NOTES, README, entries, fragments, json, save, store, taken_at};

fn archive(store: &FakeStore) -> Vec<u8> {
    let (notes, tasks) = fragments();
    // Given out of order on purpose: the archive sorts fragments by ID.
    build_archive(&store.snapshot(), &[&tasks, &notes], README).unwrap()
}

fn names(archive: &[u8]) -> Vec<String> {
    entries(archive).into_iter().map(|(n, _)| n).collect()
}

#[test]
fn the_archive_is_one_zip_with_the_readme_manifest_data_and_schemas() {
    let (store, _) = store(3);
    let archive = archive(&store);
    assert_eq!(
        names(&archive),
        [
            "READ-ME-FIRST.txt",
            "manifest.json",
            "data/store.json",
            "data/sample-notes.json",
            "data/sample-tasks.json",
            "schema/manifest.schema.json",
            "schema/store.schema.json",
            "schema/sample-notes.schema.json",
            "schema/sample-tasks.schema.json",
        ]
    );
    assert_eq!(entries(&archive)[0].1, README.as_bytes());
}

#[test]
fn every_data_file_validates_against_its_schema() {
    let (store, _) = store(3);
    let archive = archive(&store);
    let pairs = [
        ("manifest.json", "schema/manifest.schema.json"),
        ("data/store.json", "schema/store.schema.json"),
        ("data/sample-notes.json", "schema/sample-notes.schema.json"),
        ("data/sample-tasks.json", "schema/sample-tasks.schema.json"),
    ];
    for (data, schema) in pairs {
        let schema = json(&archive, schema);
        assert_eq!(
            schema["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "{data}"
        );
        let validator = jsonschema::draft202012::new(&schema).unwrap();
        assert!(validator.is_valid(&json(&archive, data)), "{data}");
    }
}

#[test]
fn the_manifest_lists_every_other_entry_with_its_size_and_sha256() {
    let (store, _) = store(3);
    let archive = archive(&store);
    let listed: Vec<Value> = json(&archive, "manifest.json")["files"]
        .as_array()
        .unwrap()
        .clone();
    let recomputed: Vec<Value> = entries(&archive)
        .into_iter()
        .filter(|(name, _)| name != "manifest.json")
        .map(|(name, bytes)| {
            let sha256: String = Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            json!({ "path": name, "size": bytes.len(), "sha256": sha256 })
        })
        .collect();
    assert_eq!(listed, recomputed);
}

#[test]
fn the_manifest_carries_the_format_version_as_of_kind_and_account_id() {
    let (store, _) = store(3);
    let manifest = json(&archive(&store), "manifest.json");
    assert_eq!(manifest["format_version"], "1.0");
    assert_eq!(manifest["as_of"], to_rfc3339(taken_at()).unwrap());
    assert_eq!(manifest["kind"], "owner-backup");
    assert_eq!(manifest["account_id"], store.account_id().to_string());
    let data = json(&archive(&store), "data/store.json");
    assert_eq!(data["account_id"], store.account_id().to_string());
    assert_eq!(data["format_version"], "1.0");
}

#[test]
fn each_fragment_is_listed_with_its_version_and_record_count() {
    let (store, _) = store(3);
    let notes = SampleFragment::notes();
    let tasks = SampleFragment::tasks().with_version(FormatVersion::new(1, 2));
    let archive = build_archive(&store.snapshot(), &[&notes, &tasks], README).unwrap();
    assert_eq!(
        json(&archive, "manifest.json")["features"],
        json!([
            { "fragment_id": "sample-notes", "fragment_version": "1.0", "record_count": 3 },
            { "fragment_id": "sample-tasks", "fragment_version": "1.2", "record_count": 0 },
        ])
    );
}

/// T157, FOUND-10: the head is the last entry's seq and full hash, as the chain computes it.
#[test]
fn the_manifest_records_the_change_log_head() {
    let (store, _) = store(3);
    let mut prev = ChainHash::GENESIS;
    let mut last = 0;
    for entry in store.read_log(0..u64::MAX) {
        last = entry.seq;
        prev = ChainedEntry::seal(entry, prev).unwrap().hash();
    }
    let head = &json(&archive(&store), "manifest.json")["change_log_head"];
    assert_eq!(head["seq"], last);
    assert_eq!(head["hash"], prev.to_hex());
    assert_eq!(prev.to_hex().len(), 64);
}

/// FR-041, FOUND-06: a change saved after the snapshot is not in the archive.
#[test]
fn the_export_reads_one_snapshot() {
    let (store, clock) = store(3);
    let snapshot = store.snapshot();
    let head_before = snapshot.log_head().unwrap();
    clock.set(taken_at() + time::Duration::minutes(5));
    save(&store, NOTES, "synthetic note saved later");
    let (notes, tasks) = fragments();
    let archive = build_archive(&snapshot, &[&notes, &tasks], README).unwrap();
    let manifest = json(&archive, "manifest.json");
    assert_eq!(manifest["as_of"], to_rfc3339(taken_at()).unwrap());
    assert_eq!(manifest["features"][0]["record_count"], 3);
    assert_eq!(manifest["change_log_head"]["seq"], head_before.seq);
    let data = json(&archive, "data/sample-notes.json").to_string();
    assert!(!data.contains("saved later"));
}

/// FOUND-02: the backup is not encrypted; every entry is deflated and the archive has no comment.
#[test]
fn no_entry_is_encrypted() {
    let (store, _) = store(3);
    let archive = archive(&store);
    let mut zip = zip::ZipArchive::new(Cursor::new(archive.as_slice())).unwrap();
    assert!(zip.comment().is_empty());
    for i in 0..zip.len() {
        let entry = zip.by_index(i).unwrap();
        assert!(!entry.encrypted());
        assert_eq!(entry.compression(), zip::CompressionMethod::Deflated);
    }
}

/// A fragment with any ID, for the ID rules. It exports no records.
struct Named(&'static str);

impl BackupFragment for Named {
    fn fragment_id(&self) -> &str {
        self.0
    }
    fn fragment_version(&self) -> FormatVersion {
        FormatVersion::new(1, 0)
    }
    fn addresses(&self) -> Vec<meep_core::address::Address> {
        Vec::new()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        data["records"].as_array().map(|r| r.len() as u64)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<meep_core::ids::RecordId>> {
        data["records"].as_array().map(|_| Vec::new())
    }
    fn export(&self, _: &dyn Snapshot) -> Result<Value, Error> {
        Ok(json!({ "records": [] }))
    }
    fn schema(&self) -> Value {
        json!({ "$schema": "https://json-schema.org/draft/2020-12/schema" })
    }
    fn readme_section(&self) -> String {
        String::new()
    }
    fn validate(&self, _: &Value) -> Vec<Problem> {
        Vec::new()
    }
    fn unknown_members(&self, _: &Value) -> Vec<Problem> {
        Vec::new()
    }
    fn apply(&self, _: &Value, _: &dyn RestoreSink) -> Result<(), Error> {
        Ok(())
    }
}

#[test]
fn a_duplicate_or_malformed_fragment_id_is_refused() {
    let (store, _) = store(1);
    let snapshot = store.snapshot();
    let notes = SampleFragment::notes();
    assert_eq!(
        build_archive(&snapshot, &[&notes, &SampleFragment::notes()], README),
        Err(Error::BackupBuildRefused)
    );
    for id in ["", "Bad", "1st", "a_b", "a.b", "store", "manifest"] {
        assert_eq!(
            build_archive(&snapshot, &[&Named(id)], README),
            Err(Error::BackupBuildRefused),
            "{id:?}"
        );
    }
    // A valid id is accepted. `Named` exports no records, so the notes fragment claims the store's one
    // note; alone, `Named` would leave it unclaimed, which is refused (D152, DL27).
    assert!(build_archive(&snapshot, &[&notes, &Named("ok-2")], README).is_ok());
}

/// A stand-in snapshot with no log head (WDP-7c N2): the fake, like the real store, always has its
/// genesis entry, so a headless snapshot is created directly in the test.
struct NoHead<'a>(&'a dyn Snapshot);

impl Snapshot for NoHead<'_> {
    fn as_of(&self) -> time::OffsetDateTime {
        self.0.as_of()
    }
    fn list(&self, address_prefix: Option<&str>) -> Vec<meep_core::ports::Envelope> {
        self.0.list(address_prefix)
    }
    fn read(&self, id: meep_core::ids::RecordId) -> Result<meep_core::ports::Record, Error> {
        self.0.read(id)
    }
    fn account_id(&self) -> meep_core::ids::AccountId {
        self.0.account_id()
    }
    fn log_head(&self) -> Option<meep_core::fragment::LogHead> {
        None
    }
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        self.0.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.0.left_out()
    }
    fn opened_read_only_for_damage(&self) -> bool {
        self.0.opened_read_only_for_damage()
    }
    fn key_destroyed(&self) -> &[meep_core::ids::RecordId] {
        self.0.key_destroyed()
    }
    fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
        self.0.old_archive(limit)
    }
    fn note(&self, entry: meep_core::log::Entry) {
        self.0.note(entry);
    }
}

/// A real store always has its first log entry; a snapshot with no head cannot be backed up.
#[test]
fn a_snapshot_with_no_change_log_is_refused() {
    let (store, _) = store(0);
    let (notes, tasks) = fragments();
    let snapshot = store.snapshot();
    assert_eq!(
        build_archive(&NoHead(&snapshot), &[&notes, &tasks], README),
        Err(Error::BackupBuildRefused)
    );
}
