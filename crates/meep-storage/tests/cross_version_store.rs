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
/// The made-up content, as (address, content) pairs; the first note was updated once.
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
/// The SHA-256 of each fixture file as SQLCipher 4.20.0 wrote it (README). A changed or rewritten
/// fixture fails each test that uses that fixture (`copy_of` checks the folder it copies), so the
/// proof stays a proof of the older writer. A test of the other folder does not notice.
const PINNED: [(&str, &str, &str); 3] = [
    (
        "closed",
        support::STORE_FILE,
        "fff45cd2364e75d0ec68a3aaf19702831c1502cd8acbe57b6be60e26f04e5bc7",
    ),
    (
        "pending-log",
        support::STORE_FILE,
        "87de29282d601bc877cab8352aeb6b51d7ddce27e69f23edbdfbbc1399ff0ac4",
    ),
    (
        "pending-log",
        support::WAL_FILE,
        "88b560ad1ff9a1f20f688284985a790a11aa0bfadc29e8be3f8c6b8fefc1274e",
    ),
];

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
    check_pinned(name);
    let dir = tempfile::tempdir().unwrap();
    for file in FILES {
        let from = fixtures().join(name).join(file);
        if from.exists() {
            std::fs::copy(&from, dir.path().join(file)).unwrap();
        }
    }
    dir
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

/// Fail, saying so, if a fixture is not the file SQLCipher 4.20.0 wrote.
fn check_pinned(name: &str) {
    for (folder, file, want) in PINNED.iter().filter(|(folder, _, _)| *folder == name) {
        let path = fixtures().join(folder).join(file);
        let bytes = std::fs::read(&path).unwrap_or_default();
        let got = sha256_hex(&bytes);
        assert_eq!(
            got, *want,
            "fixture {folder}/{file} is not the file SQLCipher 4.20.0 wrote at f97b8f25 \
             (sha256 {got}, pinned {want}); restore it from git, or write it again as the README says \
             and pin the new sums"
        );
    }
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

/// The pending log is part of the proof. Without its `-wal`, the store file of this fixture opens
/// (the engine finds a consistent earlier state) but holds no record and a change log of one entry,
/// the genesis. So the passes above, with all three records and six entries, mean the new build
/// replayed a write-ahead log that the old build wrote. Observed on SQLCipher 4.21.0.
#[test]
fn the_pending_log_fixture_needs_its_log_for_the_last_state() {
    check_pinned("pending-log");
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        fixtures().join("pending-log").join(support::STORE_FILE),
        dir.path().join(support::STORE_FILE),
    )
    .unwrap();
    let store = Store::open(dir.path(), &db_key())
        .expect("the store file alone opens, as an earlier consistent state");
    let records = records_over(store, &clock());
    assert_eq!(
        contents(&records),
        Vec::<(String, Vec<u8>)>::new(),
        "the store file alone already holds records, so the fixture does not need its log"
    );
    assert_eq!(
        records.verify().unwrap(),
        1,
        "only the genesis entry is expected"
    );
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

/// The engine this build runs on, as `PRAGMA cipher_version` reports it.
fn engine_version() -> String {
    meep_storage::store::set_up_once().expect("set up the engine");
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "5a".repeat(32)))
        .unwrap();
    conn.query_row("PRAGMA cipher_version;", [], |row| row.get(0))
        .unwrap()
}

/// Writes the fixtures with the build this file runs on. It refuses, before it touches anything,
/// unless the engine is SQLCipher 4.20.x. It writes to a temporary folder first, so a failure while
/// generating leaves the tracked files as they were; a failure midway through the final copies
/// can leave them mixed (restore with `git checkout` on the fixtures folder).
#[test]
#[ignore = "writes the fixtures; run on the older build, see tests/fixtures/sqlcipher-4.20/README.md"]
fn write_the_fixtures() {
    let version = engine_version();
    assert!(
        version.starts_with("4.20."),
        "refusing to write the fixtures: this engine is SQLCipher {version}, not 4.20.x. They must \
         come from the older writer: make a worktree of commit f97b8f25 (rusqlite 0.43.0), copy \
         this file into its crates/meep-storage/tests/ and run the command in \
         tests/fixtures/sqlcipher-4.20/README.md there. Nothing was changed."
    );
    let clock = clock();
    let staging = tempfile::tempdir().unwrap();
    for name in ["closed", "pending-log"] {
        let target = staging.path().join(name);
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
        }
    }
    // Replace only now that both are written; copying over a file keeps the folders tracked. This
    // step is not atomic: an error here can leave some files new and some old.
    for name in ["closed", "pending-log"] {
        let target = fixtures().join(name);
        std::fs::create_dir_all(&target).unwrap();
        for file in FILES {
            let from = staging.path().join(name).join(file);
            if from.exists() {
                std::fs::copy(&from, target.join(file)).unwrap();
                let sum = sha256_hex(&std::fs::read(&from).unwrap());
                println!("PIN {name}/{file} {sum}");
            }
        }
    }
}
