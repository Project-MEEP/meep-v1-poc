//! The backup part `interface` (spec 010 T019, T020; data-model.md "In the backup", FR-038). Needs the
//! `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::change_log::ChainHash;
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, LogHead, Problem, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::ports::{ChangeLog, Envelope, Provenance, Record, RecordStore};
use meep_core::rescue::KeptArchive;
use meep_core::testing::{FakeRestoreSink, FakeSnapshot, FakeStore};
use meep_core::ui::fragment::{InterfaceFragment, MAX_VALUES_DEPTH, register_addresses};
use meep_core::ui::settings::{self, ADDRESS, Choice, Theme};
use serde_json::{Value, json};
use std::sync::Arc;
use time::OffsetDateTime;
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

fn without_values() -> Value {
    let mut record = good();
    record.as_object_mut().unwrap().remove("values");
    json!({ "settings": [record] })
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

/// T154: a restore refuses a record at an address no part names, so this part names what it registers.
#[test]
fn the_part_names_the_addresses_it_registers() {
    let named = InterfaceFragment.addresses();
    assert_eq!(named, [Address::parse(ADDRESS).unwrap()]);
    for address in named {
        assert!(store().register_address(address).is_err());
    }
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
fn content_that_is_not_a_json_object_travels_as_text_byte_for_byte() {
    let fragment = InterfaceFragment;
    let contents = [
        ("not json", Theme::Device),
        ("not json\n", Theme::Device),
        (" \t{\"a\":1}\n", Theme::Device),
        ("[1,2]", Theme::Device),
        ("\"x\"", Theme::Device),
        // Settings that are only written differently still count.
        ("{ \"theme\": \"dark\" }", Theme::Dark),
        ("", Theme::Device),
        ("{\"a\":1} tail", Theme::Device),
    ];
    for (content, theme) in contents {
        let source = store();
        save(&source, content);
        let data = fragment.export(&source.snapshot()).unwrap();
        assert_eq!(data["settings"][0]["text"], content);
        assert!(data["settings"][0].get("values").is_none());
        assert!(fragment.validate(&data).is_empty());
        assert!(fragment.unknown_members(&data).is_empty());
        let sink = FakeRestoreSink::new();
        fragment.apply(&data, &sink).unwrap();
        assert_eq!(sink.records()[0].content, content.as_bytes());
        // The settings page shows the defaults for what it cannot read.
        let shown = settings::load(&source).unwrap();
        assert_eq!(shown.theme(), theme, "{content:?}");
    }
}

/// `{"a":{"a":...{}...}}` with `levels` objects.
fn nested(levels: usize) -> String {
    format!(
        "{}{{}}{}",
        "{\"a\":".repeat(levels - 1),
        "}".repeat(levels - 1)
    )
}

#[test]
fn an_object_is_carried_as_values_down_to_the_limit_and_as_text_beyond() {
    for (levels, member, other) in [
        (MAX_VALUES_DEPTH, "values", "text"),
        (MAX_VALUES_DEPTH + 1, "text", "values"),
        (400, "text", "values"),
    ] {
        let source = store();
        let content = nested(levels);
        save(&source, &content);
        let data = InterfaceFragment.export(&source.snapshot()).unwrap();
        assert!(data["settings"][0].get(member).is_some(), "{levels}");
        assert!(data["settings"][0].get(other).is_none(), "{levels}");
        assert!(InterfaceFragment.validate(&data).is_empty());
        let sink = FakeRestoreSink::new();
        InterfaceFragment.apply(&data, &sink).unwrap();
        assert_eq!(sink.records()[0].content, content.as_bytes());
    }
}

#[test]
fn content_that_is_not_utf8_refuses_the_export() {
    let source = store();
    source
        .save(ADDRESS, vec![0xff, 0xfe, b'{'], Provenance::Entered, vec![])
        .unwrap();
    let result = InterfaceFragment.export(&source.snapshot());
    assert!(matches!(result, Err(Error::Unreadable { .. })));
}

/// A snapshot that names one destroyed key, over the fake's.
struct Destroyed {
    inner: FakeSnapshot,
    ids: Vec<RecordId>,
}

impl Snapshot for Destroyed {
    fn as_of(&self) -> OffsetDateTime {
        self.inner.as_of()
    }
    fn list(&self, prefix: Option<&str>) -> Vec<Envelope> {
        self.inner.list(prefix)
    }
    fn read(&self, id: RecordId) -> Result<Record, Error> {
        self.inner.read(id)
    }
    fn account_id(&self) -> AccountId {
        self.inner.account_id()
    }
    fn log_head(&self) -> Option<LogHead> {
        self.inner.log_head()
    }
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        self.inner.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.inner.left_out()
    }
    fn key_destroyed(&self) -> &[RecordId] {
        &self.ids
    }
    fn opened_read_only_for_damage(&self) -> bool {
        self.inner.opened_read_only_for_damage()
    }
    fn old_archive(&self, limit: u64) -> Result<Option<KeptArchive>, Error> {
        self.inner.old_archive(limit)
    }
    fn note(&self, entry: meep_core::log::Entry) {
        self.inner.note(entry);
    }
}

/// D147: a record whose key alone was destroyed is skipped, and the others are exported.
#[test]
fn a_record_whose_key_was_destroyed_is_skipped() {
    let source = store();
    save(&source, r#"{"theme":"dark"}"#);
    save(&source, r#"{"theme":"light"}"#);
    let all = source.list(None);
    let gone = all[0].id;
    let snapshot = Destroyed {
        inner: source.snapshot(),
        ids: vec![gone],
    };
    let data = InterfaceFragment.export(&snapshot).unwrap();
    let ids = InterfaceFragment.record_ids(&data).unwrap();
    assert_eq!(ids, vec![all[1].id]);
}

#[test]
fn records_at_other_addresses_are_not_claimed() {
    let source = store();
    source
        .register_address(Address::parse("Alpha.Meep.Personal.Interface.Other").unwrap())
        .unwrap();
    source
        .save(
            "Alpha.Meep.Personal.Interface.Other",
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
        (two, vec!["INTERFACE-08"]),
        (with("text", json!(SECRET)), vec!["INTERFACE-07"]),
        (with("text", json!(5)), vec!["INTERFACE-07"]),
        (without_values(), vec!["INTERFACE-07"]),
        // What a store can hold is no problem, and never shows in one.
        (with("values", json!({ "theme": long })), vec![]),
        (with("values", Value::Object(long_name)), vec![]),
        (with("values", json!({ "theme": "da\u{0007}rk" })), vec![]),
        (with("values", json!({ "theme": "da\u{202e}rk" })), vec![]),
        (with("values", json!({ "x\u{2066}": 1 })), vec![]),
        (with("values", json!({ "many": many })), vec![]),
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
    assert_eq!(rules(&warnings), ["INTERFACE-09"]);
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

/// The same id in lower and upper case is the same record: a repeat (INTERFACE-08), not two records.
#[test]
fn an_id_repeated_in_another_case_is_a_repeat() {
    let record = good();
    let id = record["id"].as_str().unwrap().to_string();
    let mut other = record.clone();
    other["id"] = json!(id.to_uppercase());
    let data = json!({ "settings": [record, other] });
    assert_eq!(rules(&InterfaceFragment.validate(&data)), ["INTERFACE-08"]);
}

/// A hostile backup of very many bad records holds a fixed number of problems, not one for each.
#[test]
fn a_very_bad_backup_keeps_a_fixed_number_of_problems() {
    let bad: Vec<Value> = (0..5000).map(|_| json!({ "id": 1 })).collect();
    let problems = InterfaceFragment.validate(&json!({ "settings": bad }));
    assert!(
        !problems.is_empty() && problems.len() <= 100,
        "{}",
        problems.len()
    );
}

/// Very many unknown members give one warning that lists 20 and counts every other exactly.
#[test]
fn unknown_members_are_listed_to_a_limit_and_the_rest_counted() {
    let records: Vec<Value> = (0..3000)
        .map(|_| {
            let mut record = good();
            record["extra"] = json!(1);
            record
        })
        .collect();
    let warnings = InterfaceFragment.unknown_members(&json!({ "settings": records }));
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0].location.ends_with(" and 2980 more"),
        "{}",
        warnings[0].location
    );
    assert_eq!(warnings[0].location.matches("settings[").count(), 20);
    // The ones listed are the first in sorted order.
    assert!(
        warnings[0]
            .location
            .starts_with("settings[0].extra, settings[1000].extra")
    );
}
