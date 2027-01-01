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
use meep_core::ui::fragment::{FRAGMENT_ID, InterfaceFragment, register_addresses};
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
    data["settings"][0]["values"] = json!({ "theme": "SECRETMARK\u{202e}" });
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
    assert!(text.contains("interface: INTERFACE-11 at settings[0].values"));
    assert!(!text.contains("SECRETMARK"));
}
