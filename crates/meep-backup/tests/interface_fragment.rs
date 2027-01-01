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
        json!({ "settings": [] })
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

/// The most bytes of `data/interface.json` (data-model.md, "In the backup").
const PART_LIMIT: usize = 4 * 1024 * 1024;

/// CWE-400: a made-up part that is small in the file and huge once unpacked is refused by its size, before it is
/// parsed, so the preview never holds it. (Break: the reader does not ask the part for its limit.)
#[test]
fn a_part_over_its_limit_is_refused_and_one_at_the_limit_is_not() {
    let store = with_settings();
    settings::change(&store, Choice::Theme(Theme::Dark)).unwrap();
    let notes = SampleFragment::notes();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &InterfaceFragment];
    let archive = build_archive(&store.snapshot(), &fragments, README).unwrap();
    let padded_to = |size: usize| {
        let mut all = entries(&archive);
        for (name, content) in &mut all {
            if name == "data/interface.json" {
                content.resize(size, b' ');
            }
        }
        check_backup(&mut Cursor::new(rezip(all)), &fragments)
    };
    assert_eq!(padded_to(PART_LIMIT), Ok(Checked::Ready));
    assert_eq!(padded_to(PART_LIMIT + 1), Err(Error::BackupDamaged));
}

/// As for the limits of every backup (D159): what the reader would refuse is never made. (Break: the writer does
/// not ask the part for its limit, and the backup can never be restored.)
#[test]
fn a_backup_whose_part_would_be_over_its_limit_is_not_made() {
    let store = with_settings();
    save_settings(
        &store,
        json!({ "x": "x".repeat(PART_LIMIT) })
            .to_string()
            .as_bytes(),
    );
    let notes = SampleFragment::notes();
    assert_eq!(
        build_archive(&store.snapshot(), &[&notes, &InterfaceFragment], README),
        Err(Error::BackupTooLarge { records_fit: false })
    );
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

/// The store and the checks take the settings address in any case, and an export writes the case the store
/// holds, so the schema must not insist on one.
#[test]
fn the_schema_accepts_the_address_in_another_case() {
    let store = with_settings();
    settings::change(&store, Choice::Theme(Theme::Light)).unwrap();
    let mut data = InterfaceFragment.export(&store.snapshot()).unwrap();
    let address = data["settings"][0]["address"]
        .as_str()
        .unwrap()
        .to_uppercase();
    data["settings"][0]["address"] = json!(address);
    assert!(InterfaceFragment.validate(&data).is_empty());
    let validator = jsonschema::draft202012::new(&InterfaceFragment.schema()).unwrap();
    assert!(validator.is_valid(&data));
}
