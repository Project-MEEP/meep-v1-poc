//! The backup part `interface` (spec 010 T019, T020; data-model.md "In the backup", FR-038). Needs the
//! `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Problem};
use meep_core::ports::{ChangeLog, Provenance, RecordStore};
use meep_core::testing::{FakeRestoreSink, FakeStore};
use meep_core::ui::fragment::{InterfaceFragment, register_addresses};
use meep_core::ui::settings::{self, ADDRESS, Choice, Theme};
use serde_json::{Value, json};
use std::sync::Arc;
use time::macros::datetime;

const SECRET: &str = "SECRETMARK";

fn store() -> FakeStore {
    let store = FakeStore::new(Arc::new(FixedClock::new(datetime!(2027-01-01 08:00 UTC))));
    register_addresses(&store).unwrap();
    store
}

fn save(store: &FakeStore, content: &str) {
    store
        .save(ADDRESS, content.into(), Provenance::Entered, vec![])
        .unwrap();
}

fn rules(problems: &[Problem]) -> Vec<&str> {
    problems.iter().map(|p| p.rule_id.as_str()).collect()
}

/// One record as an export writes it.
fn good() -> Value {
    json!({
        "id": meep_core::ids::RecordId::new().to_string(),
        "address": ADDRESS,
        "provenance": "entered",
        "created_at": "2027-01-01T08:00:00Z",
        "updated_at": "2027-01-01T08:00:00Z",
        "values": { "theme": "dark" },
    })
}

fn with(field: &str, value: Value) -> Value {
    let mut record = good();
    record[field] = value;
    json!({ "settings": [record] })
}

#[test]
fn registering_makes_the_address_storable_and_a_second_call_is_refused() {
    let store = store();
    save(&store, "{}");
    assert!(register_addresses(&store).is_err());
}

#[test]
fn made_checked_restored_and_equal_again() {
    let source = store();
    settings::change(&source, Choice::Theme(Theme::Dark)).unwrap();
    let fragment = InterfaceFragment;
    let data = fragment.export(&source.snapshot()).unwrap();
    assert_eq!(fragment.record_count(&data), Some(1));
    assert_eq!(fragment.record_ids(&data).unwrap().len(), 1);
    assert!(fragment.validate(&data).is_empty());
    assert!(fragment.unknown_members(&data).is_empty());

    let sink = FakeRestoreSink::new();
    fragment.apply(&data, &sink).unwrap();
    let restored = sink.records();
    let before = source.list(None).remove(0);
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].id, before.id);
    assert_eq!(restored[0].created_at, before.created_at);
    assert_eq!(restored[0].updated_at, before.updated_at);
    assert_eq!(restored[0].provenance, before.provenance);
    assert_eq!(restored[0].address, before.address);
    assert_eq!(restored[0].content, source.read(before.id).unwrap().content);
}

#[test]
fn values_a_newer_meep_wrote_travel_unchanged() {
    let source = store();
    let content = json!({
        "theme": "neon", "language": "tlh",
        "later": { "a": [1, 2.5, { "b": null }], "c": true },
    })
    .to_string();
    save(&source, &content);
    let fragment = InterfaceFragment;
    let data = fragment.export(&source.snapshot()).unwrap();
    assert!(fragment.validate(&data).is_empty());
    let sink = FakeRestoreSink::new();
    fragment.apply(&data, &sink).unwrap();
    assert_eq!(sink.records()[0].content, content.as_bytes());
}

#[test]
fn a_store_without_a_settings_record_has_an_empty_part() {
    let source = store();
    let fragment = InterfaceFragment;
    let data = fragment.export(&source.snapshot()).unwrap();
    assert_eq!(data, json!({ "settings": [] }));
    assert_eq!(fragment.record_count(&data), Some(0));
    assert!(fragment.validate(&data).is_empty());
    let sink = FakeRestoreSink::new();
    fragment.apply(&data, &sink).unwrap();
    assert!(sink.records().is_empty());
}

#[test]
fn a_record_that_is_no_json_object_refuses_the_export() {
    let source = store();
    save(&source, "not json");
    let result = InterfaceFragment.export(&source.snapshot());
    assert!(matches!(result, Err(Error::Unreadable { .. })));
}

#[test]
fn records_at_other_addresses_are_not_claimed() {
    let source = store();
    source
        .register_address(Address::parse("Alpha.Meep.Personal.Interface.Notices").unwrap())
        .unwrap();
    source
        .save(
            "Alpha.Meep.Personal.Interface.Notices",
            b"{}".to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap();
    let data = InterfaceFragment.export(&source.snapshot()).unwrap();
    assert_eq!(InterfaceFragment.record_count(&data), Some(0));
}

#[test]
fn a_hostile_part_gives_problems_with_codes_and_never_the_value() {
    let long = "x".repeat(10_000);
    let many: Vec<Value> = (0..2000).map(|n| json!(n)).collect();
    let mut long_name = serde_json::Map::new();
    long_name.insert(long.clone(), json!(1));
    let two = {
        let a = good();
        let mut b = good();
        b["id"] = a["id"].clone();
        json!({ "settings": [a, b] })
    };
    let cases: Vec<(Value, Vec<&str>)> = vec![
        (json!(7), vec!["INTERFACE-01"]),
        (json!(null), vec!["INTERFACE-01"]),
        (json!({ "settings": SECRET }), vec!["INTERFACE-01"]),
        (json!({ "settings": [SECRET] }), vec!["INTERFACE-02"]),
        (with("id", json!(5)), vec!["INTERFACE-03"]),
        (with("id", json!(long)), vec!["INTERFACE-03"]),
        (
            with("address", json!("Alpha.Meep.Sample.Notes.Item")),
            vec!["INTERFACE-04"],
        ),
        (with("provenance", json!(SECRET)), vec!["INTERFACE-05"]),
        (with("created_at", json!(SECRET)), vec!["INTERFACE-06"]),
        (with("updated_at", json!(long)), vec!["INTERFACE-06"]),
        (with("values", json!([SECRET])), vec!["INTERFACE-07"]),
        (two, vec!["INTERFACE-08", "INTERFACE-09"]),
        (
            with("values", json!({ "theme": long })),
            vec!["INTERFACE-10"],
        ),
        (
            with("values", Value::Object(long_name)),
            vec!["INTERFACE-10"],
        ),
        (
            with("values", json!({ "theme": "da\u{0007}rk" })),
            vec!["INTERFACE-11"],
        ),
        (
            with("values", json!({ "theme": "da\u{202e}rk" })),
            vec!["INTERFACE-11"],
        ),
        (
            with("values", json!({ "x\u{2066}": 1 })),
            vec!["INTERFACE-11"],
        ),
        (
            with("values", json!({ "many": many })),
            vec!["INTERFACE-12"],
        ),
    ];
    let fragment = InterfaceFragment;
    for (data, expected) in cases {
        let problems = fragment.validate(&data);
        assert_eq!(
            rules(&problems),
            expected,
            "{}",
            data.to_string().chars().take(80).collect::<String>()
        );
        for p in &problems {
            assert!(
                p.location.len() < 64 && !p.location.contains(SECRET),
                "{p:?}"
            );
        }
        // Never a panic, whatever the shape.
        let _ = fragment.record_count(&data);
        let _ = fragment.record_ids(&data);
        let _ = fragment.unknown_members(&data);
        if !problems.is_empty() && expected.contains(&"INTERFACE-01") {
            assert_eq!(
                fragment.apply(&data, &FakeRestoreSink::new()),
                Err(Error::BackupDamaged)
            );
        }
    }
}

#[test]
fn unknown_members_are_named_without_their_values_or_hostile_names() {
    let mut data = with("extra", json!(SECRET));
    data["later\u{202e}"] = json!(1);
    data["top"] = json!(SECRET);
    let warnings = InterfaceFragment.unknown_members(&data);
    assert_eq!(rules(&warnings), ["INTERFACE-13"]);
    assert_eq!(warnings[0].location, "?, settings[0].extra, top");
    assert!(!warnings[0].location.contains(SECRET));
    // An unknown value inside `values` is no unknown member.
    let values = with("values", json!({ "newer": 1 }));
    assert!(InterfaceFragment.unknown_members(&values).is_empty());
}

#[test]
fn a_record_that_does_not_read_is_damage_on_apply() {
    let mut data = with("created_at", json!("no"));
    data["settings"][0]["id"] = json!("also no");
    let sink = FakeRestoreSink::new();
    assert_eq!(
        InterfaceFragment.apply(&data, &sink),
        Err(Error::BackupDamaged)
    );
    assert!(sink.records().is_empty());
}
