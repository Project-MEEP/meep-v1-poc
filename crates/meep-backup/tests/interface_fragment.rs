//! The backup part `interface` in a whole backup (spec 010 T019, T020; data-model.md "In the backup"):
//! made, checked, restored and equal again; a newer major refused; every record claimed. Synthetic
//! values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::restore_check::{Checked, check_backup};
use meep_backup::verify::verify_bytes;
use meep_backup::{build_archive, check_fragment_versions, read_archive_manifest, read_manifest};
use meep_core::errors::Error;
use meep_core::fragment::BackupFragment;
use meep_core::ports::RecordStore;
use meep_core::testing::{FakeRestoreSink, FakeStore, SampleFragment};
use meep_core::ui::fragment::{
    FRAGMENT_ID, InterfaceFragment, MAX_VALUES_DEPTH, register_addresses,
};
use meep_core::ui::settings::{self, Choice, Theme};
use serde_json::json;
use std::io::Cursor;
use support::{README, entries, json, rezip, store};

/// A store with three notes, and the settings address registered.
fn with_settings() -> FakeStore {
    let (store, _) = store(3);
    register_addresses(&store).unwrap();
    store
}

#[test]
fn a_settings_record_no_part_claims_makes_the_backup_fail_and_this_part_claims_it() {
    let store = with_settings();
    settings::change(&store, Choice::Theme(Theme::Dark)).unwrap();
    let notes = SampleFragment::notes();
    assert_eq!(
        build_archive(&store.snapshot(), &[&notes], README),
        Err(Error::BackupRecordsUnclaimed { count: 1 })
    );
    let archive = build_archive(&store.snapshot(), &[&notes, &InterfaceFragment], README).unwrap();
    let manifest = read_archive_manifest(&archive).unwrap();
    let feature = manifest
        .features
        .iter()
        .find(|f| f.fragment_id == FRAGMENT_ID)
        .unwrap();
    assert_eq!(feature.fragment_version, "1.0");
    assert_eq!(feature.record_count, 1);
}

#[test]
fn a_store_without_a_settings_record_makes_a_backup_as_before() {
    let store = with_settings();
    let notes = SampleFragment::notes();
    assert!(build_archive(&store.snapshot(), &[&notes], README).is_ok());
    let archive = build_archive(&store.snapshot(), &[&notes, &InterfaceFragment], README).unwrap();
    assert_eq!(
        json(&archive, "data/interface.json"),
        json!({ "settings": [], "notices": [] })
    );
    verify_bytes(&archive, &[&notes, &InterfaceFragment]).unwrap();
}

#[test]
fn made_checked_restored_and_equal_again() {
    let store = with_settings();
    let content = json!({ "theme": "dark", "from_newer": { "x": [1, 2] } }).to_string();
    store
        .save(
            settings::ADDRESS,
            content.clone().into_bytes(),
            meep_core::ports::Provenance::Entered,
            vec![],
        )
        .unwrap();
    let notes = SampleFragment::notes();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &InterfaceFragment];
    let archive = build_archive(&store.snapshot(), &fragments, README).unwrap();
    verify_bytes(&archive, &fragments).unwrap();
    let checked = check_backup(&mut Cursor::new(archive.clone()), &fragments).unwrap();
    assert_eq!(checked, Checked::Ready);

    // The data as the backup file holds it, through its JSON text, goes back to the same record.
    let data = json(&archive, "data/interface.json");
    let sink = FakeRestoreSink::new();
    InterfaceFragment.apply(&data, &sink).unwrap();
    let restored = sink.records();
    let original = store
        .list(Some(settings::ADDRESS))
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].id, original.id);
    assert_eq!(restored[0].created_at, original.created_at);
    assert_eq!(restored[0].updated_at, original.updated_at);
    assert_eq!(restored[0].content, content.as_bytes());
}

#[test]
fn the_schema_accepts_the_export_and_refuses_a_record_without_values() {
    let store = with_settings();
    settings::change(&store, Choice::Theme(Theme::Light)).unwrap();
    let data = InterfaceFragment.export(&store.snapshot()).unwrap();
    let validator = jsonschema::draft202012::new(&InterfaceFragment.schema()).unwrap();
    assert!(validator.is_valid(&data));
    let mut bad = data.clone();
    bad["settings"][0].as_object_mut().unwrap().remove("values");
    assert!(!validator.is_valid(&bad));
}

#[test]
fn the_schema_takes_exactly_one_of_values_and_text() {
    let store = with_settings();
    settings::change(&store, Choice::Theme(Theme::Light)).unwrap();
    let data = InterfaceFragment.export(&store.snapshot()).unwrap();
    let validator = jsonschema::draft202012::new(&InterfaceFragment.schema()).unwrap();
    let with = |values: Option<serde_json::Value>, text: Option<&str>| {
        let mut data = data.clone();
        let record = data["settings"][0].as_object_mut().unwrap();
        record.remove("values");
        if let Some(values) = values {
            record.insert("values".into(), values);
        }
        if let Some(text) = text {
            record.insert("text".into(), json!(text));
        }
        data
    };
    assert!(validator.is_valid(&with(Some(json!({})), None)));
    assert!(validator.is_valid(&with(None, Some("not json"))));
    assert!(!validator.is_valid(&with(Some(json!({})), Some("x"))));
    assert!(!validator.is_valid(&with(None, None)));
}

#[test]
fn a_newer_major_of_the_part_is_refused() {
    let store = with_settings();
    let notes = SampleFragment::notes();
    let archive = build_archive(&store.snapshot(), &[&notes, &InterfaceFragment], README).unwrap();
    let mut manifest = json(&archive, "manifest.json");
    for feature in manifest["features"].as_array_mut().unwrap() {
        if feature["fragment_id"] == FRAGMENT_ID {
            feature["fragment_version"] = json!("2.0");
        }
    }
    let read = read_manifest(manifest.to_string().as_bytes()).unwrap();
    assert_eq!(
        check_fragment_versions(&read, &[&InterfaceFragment]),
        Err(Error::BackupTooNew)
    );
    for feature in manifest["features"].as_array_mut().unwrap() {
        feature["fragment_version"] = json!("1.9");
    }
    let newer_minor = read_manifest(manifest.to_string().as_bytes()).unwrap();
    assert_eq!(
        check_fragment_versions(&newer_minor, &[&InterfaceFragment]),
        Ok(())
    );
}

#[test]
fn a_hostile_part_in_a_file_refuses_the_restore_with_codes_only() {
    let store = with_settings();
    settings::change(&store, Choice::Theme(Theme::Dark)).unwrap();
    let notes = SampleFragment::notes();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &InterfaceFragment];
    let archive = build_archive(&store.snapshot(), &fragments, README).unwrap();
    let mut all = entries(&archive);
    let mut data = json(&archive, "data/interface.json");
    data["settings"][0]["provenance"] = json!("SECRETMARK");
    for (name, content) in &mut all {
        if name == "data/interface.json" {
            *content = serde_json::to_vec_pretty(&data).unwrap();
        }
    }
    let bytes = rezip(all);
    let Ok(Checked::Refused(report)) = check_backup(&mut Cursor::new(bytes), &fragments) else {
        panic!("a hostile part must refuse the restore");
    };
    let text = report.message().args[0].1.clone();
    assert!(text.contains("interface: INTERFACE-05 at settings[0].provenance"));
    assert!(!text.contains("SECRETMARK"));
}

/// Make the archive of `store`, check it, and restore its interface data through the file's JSON text:
/// each record comes back with its id, times and content equal (SC-004).
fn comes_back_equal(store: &FakeStore) {
    let notes = SampleFragment::notes();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &InterfaceFragment];
    let archive = build_archive(&store.snapshot(), &fragments, README).unwrap();
    verify_bytes(&archive, &fragments).unwrap();
    let checked = check_backup(&mut Cursor::new(archive.clone()), &fragments).unwrap();
    assert_eq!(checked, Checked::Ready);
    let sink = FakeRestoreSink::new();
    InterfaceFragment
        .apply(&json(&archive, "data/interface.json"), &sink)
        .unwrap();
    let mut restored: Vec<_> = sink
        .records()
        .into_iter()
        .map(|r| (r.id, r.created_at, r.updated_at, r.content))
        .collect();
    restored.sort();
    let mut original: Vec<_> = store
        .list(Some(settings::ADDRESS))
        .into_iter()
        .map(|e| {
            let content = store.read(e.id).unwrap().content;
            (e.id, e.created_at, e.updated_at, content)
        })
        .collect();
    original.sort();
    assert!(!original.is_empty());
    assert_eq!(restored, original);
}

fn save_settings(store: &FakeStore, content: &[u8]) {
    store
        .save(
            settings::ADDRESS,
            content.to_vec(),
            meep_core::ports::Provenance::Entered,
            vec![],
        )
        .unwrap();
}

#[test]
fn two_settings_records_come_back_equal() {
    let store = with_settings();
    save_settings(&store, br#"{"theme":"dark"}"#);
    save_settings(&store, br#"{"language":"en"}"#);
    comes_back_equal(&store);
}

#[test]
fn a_very_long_value_comes_back_equal() {
    let store = with_settings();
    let long = "x".repeat(200_000);
    save_settings(
        &store,
        json!({ "theme": long, long.clone(): 1 })
            .to_string()
            .as_bytes(),
    );
    comes_back_equal(&store);
}

#[test]
fn control_and_direction_characters_come_back_equal() {
    let store = with_settings();
    let text = "a\u{0007}b\u{202e}c\u{2066}d\u{0000}e";
    save_settings(
        &store,
        json!({ "theme": text, text: [text] })
            .to_string()
            .as_bytes(),
    );
    comes_back_equal(&store);
}

#[test]
fn many_values_come_back_equal() {
    let store = with_settings();
    let many: Vec<_> = (0..20_000).map(|n| json!({ "n": n })).collect();
    save_settings(&store, json!({ "many": many }).to_string().as_bytes());
    comes_back_equal(&store);
}

#[test]
fn content_that_is_no_json_object_comes_back_equal_as_text() {
    for content in ["not json", "[1,2]", "{ \"theme\": \"dark\" }"] {
        let store = with_settings();
        save_settings(&store, content.as_bytes());
        comes_back_equal(&store);
    }
}

/// Objects nested down to the limit, and beyond it far enough that the finished file would pass serde's
/// parse limit, are made, checked and restored equal.
#[test]
fn deep_objects_come_back_equal_at_the_limit_and_beyond() {
    for levels in [MAX_VALUES_DEPTH, MAX_VALUES_DEPTH + 1, 126, 400] {
        let store = with_settings();
        let content = format!(
            "{}{{}}{}",
            "{\"a\":".repeat(levels - 1),
            "}".repeat(levels - 1)
        );
        save_settings(&store, content.as_bytes());
        comes_back_equal(&store);
    }
}

// ---- Notices (spec 010 T038) ----

use meep_core::detail::NoticeId;
use meep_core::ui::notices::{self, Notice, Tray};

fn raise(store: &FakeStore, clock: &meep_core::clock::FixedClock, id: NoticeId) {
    Tray::new().raise(store, clock, Notice::new(id, vec![]).unwrap());
}

/// Make the archive of `store`, check it, restore its interface data through the file's JSON text, and
/// compare every settings and notice record with the original.
fn all_come_back_equal(store: &FakeStore, expected: usize) {
    let notes = SampleFragment::notes();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &InterfaceFragment];
    let archive = build_archive(&store.snapshot(), &fragments, README).unwrap();
    verify_bytes(&archive, &fragments).unwrap();
    let checked = check_backup(&mut Cursor::new(archive.clone()), &fragments).unwrap();
    assert_eq!(checked, Checked::Ready);
    let sink = FakeRestoreSink::new();
    InterfaceFragment
        .apply(&json(&archive, "data/interface.json"), &sink)
        .unwrap();
    let mut restored: Vec<_> = sink
        .records()
        .into_iter()
        .map(|r| (r.id, r.created_at, r.updated_at, r.content))
        .collect();
    restored.sort();
    let mut original: Vec<_> = [settings::ADDRESS, notices::ADDRESS]
        .into_iter()
        .flat_map(|address| store.list(Some(address)))
        .map(|e| {
            let content = store.read(e.id).unwrap().content;
            (e.id, e.created_at, e.updated_at, content)
        })
        .collect();
    original.sort();
    assert_eq!(original.len(), expected);
    assert_eq!(restored, original);
}

#[test]
fn a_notices_only_store_makes_a_backup_the_part_claims_and_restores_equal() {
    let (store, clock) = store(3);
    register_addresses(&store).unwrap();
    raise(&store, &clock, NoticeId::SaveFailed);
    raise(&store, &clock, NoticeId::BackupFailed);
    let notes = SampleFragment::notes();
    assert_eq!(
        build_archive(&store.snapshot(), &[&notes], README),
        Err(Error::BackupRecordsUnclaimed { count: 2 })
    );
    all_come_back_equal(&store, 2);
    let archive = build_archive(&store.snapshot(), &[&notes, &InterfaceFragment], README).unwrap();
    let manifest = read_archive_manifest(&archive).unwrap();
    let feature = manifest
        .features
        .iter()
        .find(|f| f.fragment_id == FRAGMENT_ID)
        .unwrap();
    assert_eq!(feature.fragment_version, "1.0");
    assert_eq!(feature.record_count, 2);
}

#[test]
fn settings_and_notices_together_come_back_equal() {
    let (store, clock) = store(1);
    register_addresses(&store).unwrap();
    settings::change(&store, Choice::Theme(Theme::Dark)).unwrap();
    raise(&store, &clock, NoticeId::SaveFailed);
    all_come_back_equal(&store, 2);
}

#[test]
fn damaged_and_newer_notices_come_back_equal_beside_the_others() {
    let (store, clock) = store(1);
    register_addresses(&store).unwrap();
    raise(&store, &clock, NoticeId::SaveFailed);
    for content in [
        "not json",
        r#"{"notice":"from-the-future","args":{"n":[1,2]},"raised_at":"x","order":1}"#,
        "{ \"notice\": \"save-failed\" }",
    ] {
        store
            .save(
                notices::ADDRESS,
                content.as_bytes().to_vec(),
                meep_core::ports::Provenance::Entered,
                vec![],
            )
            .unwrap();
    }
    all_come_back_equal(&store, 4);
}

#[test]
fn the_schema_checks_both_lists() {
    let (store, clock) = store(1);
    register_addresses(&store).unwrap();
    raise(&store, &clock, NoticeId::SaveFailed);
    let data = InterfaceFragment.export(&store.snapshot()).unwrap();
    let validator = jsonschema::draft202012::new(&InterfaceFragment.schema()).unwrap();
    assert!(validator.is_valid(&data));
    let mut missing = data.clone();
    missing.as_object_mut().unwrap().remove("notices");
    assert!(!validator.is_valid(&missing));
    let mut wrong = data.clone();
    wrong["notices"][0]["address"] = json!(settings::ADDRESS);
    assert!(!validator.is_valid(&wrong));
}
