//! A stored time that reads as one but that UTC can't hold, such as the last second of the year 9999 an
//! hour behind UTC. Nothing of Meep's writes it, so it is damage like any other text that is no time, and
//! never a panic (FR-028, PL-64, ERR-01 item 1). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::errors::{Cause, Error};
use meep_core::ports::{Envelope, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const KEY: [u8; 32] = [0x5A; 32];

/// Both ends of the years that a stored time can have.
const IMPOSSIBLE: [&str; 2] = ["9999-12-31T23:59:59-01:00", "0000-01-01T00:00:00+01:00"];

/// A new store in `dir` with one record.
fn one_record(dir: &Path) -> (Records, Envelope) {
    let clock = Arc::new(support::clock());
    let key = DataKey::from_bytes(KEY);
    let store = Store::create(dir, &key.db_key().unwrap(), clock.as_ref()).unwrap();
    let wrap = key.record_wrap_subkey().unwrap();
    let records = Records::new(store, wrap, clock, Access::ReadWrite).unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    let saved = records
        .save(NOTES, b"synthetic".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    (records, saved)
}

#[test]
fn a_record_with_an_impossible_time_is_unreadable() {
    for time in IMPOSSIBLE {
        for change in [
            "UPDATE records SET created_at = ?1",
            "UPDATE records SET updated_at = ?1",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (records, saved) = one_record(dir.path());
            let changed = support::keyed(dir.path(), &KEY).execute(change, [time]);
            assert_eq!(changed, Ok(1));
            let unreadable = Error::Unreadable { id: saved.id };
            assert_eq!(records.read(saved.id), Err(unreadable), "{change}: {time}");
            assert!(records.list(None).is_empty(), "{change}: {time}");
        }
    }
}

#[test]
fn a_history_entry_with_an_impossible_time_is_left_out() {
    for time in IMPOSSIBLE {
        let dir = tempfile::tempdir().unwrap();
        let (records, _) = one_record(dir.path());
        assert_eq!(records.read_log(0..9).len(), 2);
        let conn = support::keyed(dir.path(), &KEY);
        conn.execute_batch("DROP TRIGGER change_log_no_update")
            .unwrap();
        let changed = conn.execute("UPDATE change_log SET ts = ?1 WHERE seq = 1", [time]);
        assert_eq!(changed, Ok(1));
        assert_eq!(records.read_log(0..9).len(), 1, "{time}");
        assert_eq!(records.left_out(), 1, "{time}");
    }
}

/// An update is later than the last one (D50-A), and after the last moment there is none.
#[test]
fn a_record_from_the_last_moment_cannot_be_updated() {
    let dir = tempfile::tempdir().unwrap();
    let (records, saved) = one_record(dir.path());
    let changed = support::keyed(dir.path(), &KEY).execute(
        "UPDATE records SET updated_at = '9999-12-31T23:59:59.999999999Z'",
        [],
    );
    assert_eq!(changed, Ok(1));
    let last = records.read(saved.id).unwrap().envelope.updated_at;
    assert_eq!(
        records.update(saved.id, last, b"later".to_vec(), vec![]),
        Err(Error::StoreFailed { cause: Cause::None })
    );
    assert_eq!(records.read(saved.id).unwrap().content, b"synthetic");
}
