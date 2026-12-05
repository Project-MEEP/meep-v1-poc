//! Purpose values (spec 002 T066; T068; FR-012, FR-025, NAMES-02, PLAN-15, D55-A): stable for the
//! same record, purpose and input, through an update and a reopen; different by purpose, record
//! and input; not holding the input; `RecordKeyDestroyed` once the key alone is destroyed, and
//! `NotFound` after a delete. On the plaintext test store the value is recomputed from the record
//! key as data-model.md states it. Synthetic values only; every key is drawn at random (PL-57).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{KeyCustody, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const PURPOSE: &str = "fingerprint";

fn over(store: Store, data_key: &DataKey) -> Records {
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        Arc::new(support::clock()),
        Access::ReadWrite,
    )
    .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
}

fn encrypted(dir: &Path) -> (Records, DataKey) {
    let data_key = DataKey::from_bytes(rand::random());
    let store = Store::create(dir, &data_key.db_key().unwrap(), &support::clock()).unwrap();
    (over(store, &data_key), data_key)
}

fn save(records: &Records) -> RecordId {
    records
        .save(NOTES, b"same".to_vec(), Provenance::Entered, vec![])
        .unwrap()
        .id
}

#[test]
fn a_purpose_value_is_stable_for_its_record_purpose_and_input() {
    let dir = tempfile::tempdir().unwrap();
    let (records, data_key) = encrypted(dir.path());
    let id = save(&records);
    let input: [u8; 32] = rand::random();
    let value = records.purpose_value(id, PURPOSE, &input).unwrap();
    assert_eq!(value.len(), 32);
    assert_eq!(records.purpose_value(id, PURPOSE, &input).unwrap(), value);
    // An update keeps the record key, so the value stays (FR-012).
    let envelope = records.read(id).unwrap().envelope;
    records
        .update(id, envelope.updated_at, b"changed".to_vec(), vec![])
        .unwrap();
    assert_eq!(records.purpose_value(id, PURPOSE, &input).unwrap(), value);
    drop(records);
    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
    let records = over(store, &data_key);
    assert_eq!(records.purpose_value(id, PURPOSE, &input).unwrap(), value);
}

#[test]
fn a_purpose_value_differs_by_purpose_record_and_input_and_hides_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _) = encrypted(dir.path());
    let (a, b) = (save(&records), save(&records));
    let input = b"tinput".to_vec();
    let value = records.purpose_value(a, PURPOSE, &input).unwrap();
    assert_ne!(value, records.purpose_value(b, PURPOSE, &input).unwrap());
    assert_ne!(value, records.purpose_value(a, "other", &input).unwrap());
    assert_ne!(value, records.purpose_value(a, PURPOSE, b"other").unwrap());
    // The purpose is the whole rest of the label: moving a byte between purpose and input changes
    // the value.
    assert_ne!(
        records.purpose_value(a, "fingerprin", b"ttinput").unwrap(),
        records.purpose_value(a, PURPOSE, &input).unwrap()
    );
    assert!(!support::contains(&value, b"input"));
}

#[test]
fn a_destroyed_key_or_a_deleted_record_gives_no_value() {
    let dir = tempfile::tempdir().unwrap();
    let (records, _) = encrypted(dir.path());
    let (a, b) = (save(&records), save(&records));
    records.purpose_value(a, PURPOSE, b"x").unwrap();
    records.destroy_record_key(a).unwrap();
    for purpose in [PURPOSE, "other"] {
        assert_eq!(
            records.purpose_value(a, purpose, b"x"),
            Err(Error::RecordKeyDestroyed)
        );
    }
    records.delete(b, vec![]).unwrap();
    assert_eq!(
        records.purpose_value(b, PURPOSE, b"x"),
        Err(Error::NotFound)
    );
    assert_eq!(
        records.purpose_value(RecordId::new(), PURPOSE, b"x"),
        Err(Error::NotFound)
    );
}

/// data-model.md key hierarchy: HKDF-SHA-256 of the record key, label `meep/purpose/<purpose>`,
/// then HMAC-SHA-256 of the input, recomputed by the test from the stored wrapped key.
#[cfg(feature = "plaintext-test-store")]
#[test]
fn a_purpose_value_is_hmac_under_the_purpose_subkey_of_the_record_key() {
    use hmac::{Hmac, KeyInit, Mac};
    use meep_storage::keys::Subkey;

    let dir = tempfile::tempdir().unwrap();
    let wrap: [u8; 32] = rand::random();
    let store = Store::create_plaintext(dir.path(), &support::clock()).unwrap();
    let records = Records::new(
        store,
        Subkey::from_bytes(wrap),
        Arc::new(support::clock()),
        Access::ReadWrite,
    )
    .unwrap();
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    let id = save(&records);
    let conn = rusqlite::Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
    let (wrapped, nonce): (Vec<u8>, Vec<u8>) = conn
        .query_row(
            "SELECT wrapped_key, wrap_nonce FROM record_keys WHERE record_id = ?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let record_key = support::unwrap_record_key(&wrap, id, &wrapped, &nonce);
    // Random, then overwritten: no constant ever reaches a key parameter (PL-57).
    let mut subkey: [u8; 32] = rand::random();
    hkdf::Hkdf::<sha2::Sha256>::new(None, &record_key)
        .expand(b"meep/purpose/fingerprint", &mut subkey)
        .unwrap();
    let mut mac = <Hmac<sha2::Sha256> as KeyInit>::new_from_slice(&subkey).unwrap();
    mac.update(b"input");
    let expected = mac.finalize().into_bytes().to_vec();
    assert_eq!(
        records.purpose_value(id, PURPOSE, b"input").unwrap(),
        expected
    );
}
