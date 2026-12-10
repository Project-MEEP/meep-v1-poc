//! The restore port (owner decision D154 a; WDP-7c Revision 1 B1, DL20): a fragment's `apply` hands
//! each record to a `RestoreSink` with its id, address, provenance, times and content as the backup
//! holds them, never regenerated, and a record that does not read is damage, never skipped (D152).
//! The sample fragment's own rules name each field that would not restore. Needs the `testing`
//! feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Problem, RestoreSink, RestoredRecord};
use meep_core::ids::RecordId;
use meep_core::ports::{ChangeLog, Provenance, RecordStore};
use meep_core::testing::{FakeRestoreSink, FakeStore, SampleFragment};
use serde_json::{Value, json};
use std::sync::Arc;
use time::macros::datetime;

const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";

/// One sample record as an export writes it, with every field readable.
fn good(id: &str) -> Value {
    json!({
        "id": id,
        "address": NOTES,
        "provenance": "entered",
        "created_at": "2026-12-08T09:00:00Z",
        "updated_at": "2026-12-08T09:30:00Z",
        "text": "synthetic note",
    })
}

/// A sample record built from `good` with `field` replaced by `value`.
fn with(id: &str, field: &str, value: Value) -> Value {
    let mut record = good(id);
    record[field] = value;
    record
}

/// A fresh record id, as text.
fn new_id() -> String {
    RecordId::new().to_string()
}

fn problem(rule_id: &str, location: &str) -> Problem {
    Problem {
        rule_id: rule_id.to_string(),
        location: location.to_string(),
    }
}

/// DL20, D154 a (breaks: provenance, `updated_at` or the id regenerated on apply): records made by
/// using the fake store (one entered, one imported, one updated after a clock step, so its times
/// differ) are exported and applied, and each restored record equals its envelope and content.
#[test]
fn sample_apply_keeps_ids_times_and_provenance() {
    let clock = Arc::new(FixedClock::new(datetime!(2026-12-08 09:00 UTC)));
    let store = FakeStore::new(clock.clone());
    store
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    store
        .save(NOTES, b"entered note".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    store
        .save(
            NOTES,
            b"imported note".to_vec(),
            Provenance::Imported,
            vec![],
        )
        .unwrap();
    let changed = store
        .save(NOTES, b"first text".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    clock.set(datetime!(2026-12-08 10:15 UTC));
    let changed = store
        .update(
            changed.id,
            changed.updated_at,
            b"second text".to_vec(),
            vec![],
        )
        .unwrap();
    assert_ne!(changed.created_at, changed.updated_at);

    let fragment = SampleFragment::notes();
    let data = fragment.export(&store.snapshot()).unwrap();
    let sink = FakeRestoreSink::new();
    fragment.apply(&data, &sink).unwrap();

    let mut restored = sink.records();
    restored.sort_by_key(|r| r.id);
    let mut expected: Vec<RestoredRecord> = store
        .list(None)
        .into_iter()
        .map(|e| RestoredRecord {
            content: store.read(e.id).unwrap().content,
            id: e.id,
            address: e.address,
            provenance: e.provenance,
            created_at: e.created_at,
            updated_at: e.updated_at,
        })
        .collect();
    expected.sort_by_key(|r| r.id);
    assert_eq!(restored.len(), 3);
    assert_eq!(restored, expected);
}

/// D152, no silent skip (break: a record that does not read is skipped): a record missing
/// `created_at` makes `apply` fail with `BackupDamaged`. The bad record is first, so the fake sink,
/// which keeps what it was given, holds nothing from this call; the foundation's sink is one
/// transaction (7c2b), so nothing partial is ever kept there.
#[test]
fn a_sample_record_that_does_not_read_is_damage_on_apply() {
    let mut bad = good(&new_id());
    bad.as_object_mut().unwrap().remove("created_at");
    let data = json!({ "records": [bad, good(&new_id())] });
    let sink = FakeRestoreSink::new();
    assert_eq!(
        SampleFragment::notes().apply(&data, &sink),
        Err(Error::BackupDamaged)
    );
    assert!(sink.records().is_empty());
}

/// Q7 (break: the duplicate check removed): a record id given twice to a sink is `BackupDamaged`,
/// and the sink still holds the first record only.
#[test]
fn the_fake_sink_refuses_a_record_id_twice() {
    let record = RestoredRecord {
        id: RecordId::new(),
        address: Address::parse(NOTES).unwrap(),
        provenance: Provenance::Entered,
        created_at: datetime!(2026-12-08 09:00 UTC),
        updated_at: datetime!(2026-12-08 09:00 UTC),
        content: b"synthetic note".to_vec(),
    };
    let sink = FakeRestoreSink::new();
    assert_eq!(sink.restore(record.clone()), Ok(()));
    assert_eq!(sink.restore(record.clone()), Err(Error::BackupDamaged));
    assert_eq!(sink.records(), vec![record]);
}

/// Q7 (breaks: each of SAMPLE-03 to SAMPLE-06 not reported): each field that would not restore is
/// named at its own location, a time once per field, and a good record has no problem.
#[test]
fn sample_validate_names_each_bad_field() {
    let fragment = SampleFragment::notes();
    let repeated = new_id();
    let data = json!({ "records": [
        good(&new_id()),
        with(&new_id(), "id", json!("not-a-record-id")),
        with(&new_id(), "provenance", json!("copied")),
        with(&new_id(), "created_at", json!("8 December 2026")),
        with(&new_id(), "updated_at", json!(20_261_208)),
        good(&repeated),
        good(&repeated),
    ]});
    assert_eq!(
        fragment.validate(&data),
        vec![
            problem("SAMPLE-03", "records[1].id"),
            problem("SAMPLE-04", "records[2].provenance"),
            problem("SAMPLE-05", "records[3].created_at"),
            problem("SAMPLE-05", "records[4].updated_at"),
            problem("SAMPLE-06", "records[6].id"),
        ]
    );
    assert_eq!(
        fragment.validate(&json!({ "records": [good(&new_id())] })),
        Vec::new()
    );
}

/// SAMPLE-07, XDL11's second half (EXE review of R7; break V14: the warning dropped): members this
/// version does not read, beside `records` or in a record, are one named warning that lists them all,
/// sorted, by name only, never their values. It is a warning, never a refusal: `validate` stays clean.
/// An exported fragment has none.
#[test]
fn sample_validate_warns_on_unknown_members() {
    let fragment = SampleFragment::notes();
    let mut first = good(&new_id());
    first["mood"] = json!("synthetic value");
    let mut second = good(&new_id());
    second["colour"] = json!(7);
    second["added_by"] = json!(null);
    let data = json!({ "records": [first, good(&new_id()), second], "labels": [] });
    assert_eq!(
        fragment.unknown_members(&data),
        vec![problem(
            "SAMPLE-07",
            "labels, records[0].mood, records[2].added_by, records[2].colour"
        )]
    );
    assert_eq!(fragment.validate(&data), Vec::new());
    assert!(
        !format!("{:?}", fragment.unknown_members(&data)).contains("synthetic value"),
        "a member's value is never named"
    );

    let clock = Arc::new(FixedClock::new(datetime!(2026-12-08 09:00 UTC)));
    let store = FakeStore::new(clock);
    store
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    store
        .save(NOTES, b"note".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let exported = fragment.export(&store.snapshot()).unwrap();
    assert_eq!(fragment.unknown_members(&exported), Vec::new());
}

/// R7 Q1 (the fake of the staged store's sink): `FakeStore` keeps each restored record with its own
/// id, address, provenance, times and content, under its own account, appends no log entry (D154 a),
/// and refuses an id it already holds (`BackupDamaged`).
#[test]
fn the_fake_store_restores_records_as_given() {
    let clock = Arc::new(FixedClock::new(datetime!(2026-12-08 09:00 UTC)));
    let account = meep_core::ids::AccountId::new();
    let store = FakeStore::with_account(clock, account);
    let record = RestoredRecord {
        id: RecordId::new(),
        address: Address::parse(NOTES).unwrap(),
        provenance: Provenance::Imported,
        created_at: datetime!(2026-11-01 08:00:00.123456789 UTC),
        updated_at: datetime!(2026-11-02 08:00 UTC),
        content: b"synthetic restored note".to_vec(),
    };
    let log_before = store.log_text();
    store.restore(record.clone()).unwrap();
    assert_eq!(store.restore(record.clone()), Err(Error::BackupDamaged));
    let read = store.read(record.id).unwrap();
    assert_eq!(read.envelope.id, record.id);
    assert_eq!(read.envelope.account_id, account);
    assert_eq!(read.envelope.address, record.address);
    assert_eq!(read.envelope.provenance, record.provenance);
    assert_eq!(read.envelope.created_at, record.created_at);
    assert_eq!(read.envelope.updated_at, record.updated_at);
    assert_eq!(read.content, record.content);
    assert_eq!(
        store.log_text(),
        log_before,
        "no log entry per restored record"
    );
}
