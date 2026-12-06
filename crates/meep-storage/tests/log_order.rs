//! Appends from more than one thread (spec 002 T074; FR-013, spec edge cases): one consistent
//! `seq` order and a chain that verifies.
//!
//! The shape tested is the one Meep has. One running program holds the store (FR-024, the lock),
//! and inside it one record store owns the only writing connection behind a mutex, so appends from
//! several threads are serialized there and each takes the next `seq` inside its own transaction.
//! The other connection that can touch the store while Meep runs is a reader, such as a backup
//! (FR-041); it must always see a log that verifies. Synthetic values only; every key is drawn at
//! random (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::log_store;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
/// Saves per thread.
const SAVES: u64 = 20;

/// A new encrypted store in `dir` and its record store, with the fixture address registered, and
/// the random data key's bytes so a test can open a second connection.
fn records_in(dir: &Path) -> (Arc<Records>, [u8; 32]) {
    let clock = Arc::new(support::clock());
    let key_bytes: [u8; 32] = rand::random();
    let data_key = DataKey::from_bytes(key_bytes);
    let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock,
        Access::ReadWrite,
    )
    .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    (Arc::new(records), key_bytes)
}

fn save_many(records: &Arc<Records>, tag: &'static [u8]) -> thread::JoinHandle<()> {
    let records = Arc::clone(records);
    thread::spawn(move || {
        for _ in 0..SAVES {
            records
                .save(NOTES, tag.to_vec(), Provenance::Entered, vec![])
                .unwrap();
        }
    })
}

// FR-013: two threads saving through one record store give one gap-free `seq` order and a chain
// that verifies, with one `record_created` entry per save after the genesis entry.
#[test]
fn two_threads_saving_at_once_give_one_chain() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _key) = records_in(dir.path());
    let first = save_many(&records, b"synthetic one");
    let second = save_many(&records, b"synthetic two");
    first.join().unwrap();
    second.join().unwrap();

    let total = 1 + 2 * SAVES;
    assert_eq!(records.verify(), Ok(total));
    let log = records.read_log(0..u64::MAX);
    let seqs: Vec<u64> = log.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, (0..total).collect::<Vec<u64>>());
    assert_eq!(
        log.iter()
            .filter(|e| e.kind.as_str() == "record_created")
            .count(),
        usize::try_from(2 * SAVES).unwrap()
    );
}

// FR-013, FR-041: a reader on its own connection, checking the chain while a thread saves, always
// finds a log that verifies, and never fewer entries than before.
#[test]
fn a_reader_checking_while_a_thread_saves_always_finds_a_whole_chain() {
    let dir = tempfile::tempdir().unwrap();
    let (records, key) = records_in(dir.path());
    let reader = support::keyed(dir.path(), &key);
    // The writer stops halfway until the reader has checked twice, so at least two checks fall
    // inside the run of saves whatever the scheduler does, and the rest of the saves follow them.
    let checks = Arc::new(AtomicU64::new(0));
    let writer = {
        let records = Arc::clone(&records);
        let checks = Arc::clone(&checks);
        thread::spawn(move || {
            for i in 0..SAVES {
                if i == SAVES / 2 {
                    while checks.load(Ordering::SeqCst) < 2 {
                        thread::yield_now();
                    }
                }
                records
                    .save(
                        NOTES,
                        b"synthetic content".to_vec(),
                        Provenance::Entered,
                        vec![],
                    )
                    .unwrap();
            }
        })
    };
    let mut last = 0;
    while !writer.is_finished() {
        let count = log_store::verify(&reader).unwrap();
        assert!(count >= last, "the log went from {last} to {count} entries");
        last = count;
        checks.fetch_add(1, Ordering::SeqCst);
    }
    writer.join().unwrap();
    let checks = checks.load(Ordering::SeqCst);
    assert!(
        checks >= 2,
        "the reader checked only {checks} times while the writer ran"
    );
    assert_eq!(log_store::verify(&reader), Ok(1 + SAVES));
}
