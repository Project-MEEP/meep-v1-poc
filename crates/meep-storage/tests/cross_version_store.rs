//! A store written by the previous SQLCipher opens with this build (dependency bump of rusqlite
//! 0.43.0 to 0.44.0, SQLCipher 4.20 to 4.21; FR-003, PLAN-14). The fixtures in
//! `tests/fixtures/sqlcipher-4.20/` were written by the build before the bump through the
//! project's own API (see the README there). Synthetic values and a synthetic key only.
//!
//! `cargo test --test cross_version_store` reads the fixtures; the generator is ignored and is run
//! only by the README's command, on the older build.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock};
use meep_core::detail::{DetailKey, DetailValue, PartRole};
use meep_core::errors::Error;
use meep_core::ports::{Event, EventKind, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::{DbKey, Store};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use time::Duration;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const NAMES: &str = "Alpha.Meep.Personal.Identity.Names";
/// The made-up content, as (address, content) pairs; the second note was updated once.
const EXPECTED: [(&str, &[u8]); 3] = [
    (NOTES, b"Synthetic note one, revised once."),
    (NOTES, b"Synthetic note two."),
    (NAMES, b"Synthetic name entry."),
];
const ADDED_AFTER: (&str, &[u8]) = (NOTES, b"Synthetic note three, added by the new build.");
/// A store folder holds these files; the second only in the pending-log fixture.
const FILES: [&str; 2] = [support::STORE_FILE, support::WAL_FILE];
/// Entries in the written change log: genesis, three `record_created`, one `record_updated`,
/// one `name_added`.
const ENTRIES_WRITTEN: u64 = 6;

fn data_key() -> DataKey {
    DataKey::from_bytes(core::array::from_fn(|i| 0xA0 + u8::try_from(i).unwrap()))
}

fn db_key() -> DbKey {
    data_key().db_key().unwrap()
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sqlcipher-4.20")
}

fn clock() -> Arc<FixedClock> {
    Arc::new(support::clock())
}

fn records_over(store: Store, clock: &Arc<FixedClock>) -> Records {
    let records = Records::new(
        store,
        data_key().record_wrap_subkey().unwrap(),
        clock.clone(),
        Access::ReadWrite,
    )
    .unwrap();
    for address in [NOTES, NAMES] {
        records
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    records
        .register_kind(EventKind::new("name_added"), &[DetailKey::ChangedParts])
        .unwrap();
    records
}

/// Everything the store holds, as sorted (address, content) pairs.
fn contents(records: &Records) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<(String, Vec<u8>)> = records
        .list(None)
        .into_iter()
        .map(|e| {
            let content = records.read(e.id).unwrap().content;
            (e.address.as_str().to_string(), content)
        })
        .collect();
    all.sort();
    all
}

fn expected(extra: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<(String, Vec<u8>)> = EXPECTED
        .iter()
        .chain(extra)
        .map(|(a, c)| ((*a).to_string(), c.to_vec()))
        .collect();
    all.sort();
    all
}

/// Copy a fixture folder to a temporary one, so the fixture itself is never opened.
fn copy_of(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in FILES {
        let from = fixtures().join(name).join(file);
        if from.exists() {
            std::fs::copy(&from, dir.path().join(file)).unwrap();
        }
    }
    dir
}

/// The SHA-256 of each fixture file of a folder, so a test can show it left them as they were.
fn fixture_sums(name: &str) -> Vec<(String, Vec<u8>)> {
    use sha2::{Digest, Sha256};
    FILES
        .iter()
        .filter_map(|file| {
            let bytes = std::fs::read(fixtures().join(name).join(file)).ok()?;
            Some(((*file).to_string(), Sha256::digest(bytes).to_vec()))
        })
        .collect()
}

/// Open the copy, read every value, write one more, close, open again and read both.
fn reads_writes_and_reads_again(name: &str, log_entries_before: u64) {
    let sums_before = fixture_sums(name);
    let dir = copy_of(name);
    let clock = clock();
    let records = records_over(Store::open(dir.path(), &db_key()).unwrap(), &clock);
    assert_eq!(contents(&records), expected(&[]));
    assert_eq!(records.verify().unwrap(), log_entries_before);
    let kinds: Vec<String> = records
        .read_log(0..log_entries_before)
        .iter()
        .map(|e| e.kind.as_str().to_string())
        .collect();
    assert_eq!(kinds.first().map(String::as_str), Some("store_created"));
    assert!(kinds.iter().any(|k| k == "name_added"), "kinds: {kinds:?}");

    clock.set(clock.now() + Duration::minutes(1));
    records
        .save(
            ADDED_AFTER.0,
            ADDED_AFTER.1.to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap();
    drop(records);

    let records = records_over(Store::open(dir.path(), &db_key()).unwrap(), &clock);
    assert_eq!(contents(&records), expected(&[ADDED_AFTER]));
    assert_eq!(records.verify().unwrap(), log_entries_before + 1);
    assert_eq!(fixture_sums(name), sums_before, "the fixture was changed");
}

#[test]
fn a_closed_store_of_the_previous_sqlcipher_opens_and_takes_a_write() {
    reads_writes_and_reads_again("closed", ENTRIES_WRITTEN);
}

#[test]
fn a_store_of_the_previous_sqlcipher_with_a_pending_log_opens_and_takes_a_write() {
    assert!(
        fixtures()
            .join("pending-log")
            .join(support::WAL_FILE)
            .is_file()
    );
    reads_writes_and_reads_again("pending-log", ENTRIES_WRITTEN);
}

#[test]
fn a_wrong_key_is_still_refused_for_a_store_of_the_previous_sqlcipher() {
    for name in ["closed", "pending-log"] {
        let dir = copy_of(name);
        let wrong = DbKey::from_bytes([0x5a; 32]);
        assert_eq!(
            Store::open(dir.path(), &wrong).err(),
            Some(Error::StoreKeyRejected)
        );
    }
}

/// Writes the fixtures with the build this file runs on. Run it on the OLD build only (README).
#[test]
#[ignore = "writes the fixtures; run on the older build, see tests/fixtures/sqlcipher-4.20/README.md"]
fn write_the_fixtures() {
    let clock = clock();
    for name in ["closed", "pending-log"] {
        let target = fixtures().join(name);
        let _ = std::fs::remove_dir_all(&target);
        std::fs::create_dir_all(&target).unwrap();
        let work = tempfile::tempdir().unwrap();
        let store = Store::create(work.path(), &db_key(), clock.as_ref()).unwrap();
        let records = records_over(store, &clock);
        let first = records
            .save(
                NOTES,
                b"Synthetic note one.".to_vec(),
                Provenance::Entered,
                vec![],
            )
            .unwrap();
        records
            .save(NOTES, EXPECTED[1].1.to_vec(), Provenance::Entered, vec![])
            .unwrap();
        records
            .save(
                NAMES,
                EXPECTED[2].1.to_vec(),
                Provenance::Entered,
                vec![Event {
                    kind: EventKind::new("name_added"),
                    details: vec![DetailValue::ChangedParts(vec![(PartRole::Family, 1)])],
                }],
            )
            .unwrap();
        clock.set(clock.now() + Duration::minutes(5));
        records
            .update(first.id, first.updated_at, EXPECTED[0].1.to_vec(), vec![])
            .unwrap();
        if name == "pending-log" {
            // Copy while the store is open: its write-ahead log still holds what was not folded in.
            for file in FILES {
                std::fs::copy(work.path().join(file), target.join(file)).unwrap();
            }
            drop(records);
        } else {
            drop(records);
            std::fs::copy(
                work.path().join(support::STORE_FILE),
                target.join(support::STORE_FILE),
            )
            .unwrap();
            assert!(
                !work.path().join(support::WAL_FILE).exists()
                    || std::fs::metadata(work.path().join(support::WAL_FILE))
                        .unwrap()
                        .len()
                        == 0
            );
        }
    }
}
