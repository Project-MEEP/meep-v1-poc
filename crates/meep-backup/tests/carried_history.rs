//! The old, unverified history a store keeps from a rescue restore, in its later owner backups (spec 002 T105;
//! FR-031, FR-039): carried along whole or the backup is refused, checked like everything else, and read back
//! exactly. Every changed archive has its sizes and SHA-256 made to match again. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::restore_check::{Checked, RESCUE_UNSUPPORTED, check_backup};
use meep_backup::{Import, build_archive, old_archive_of};
use meep_core::errors::Error;
use meep_core::rescue::{OldArchive, OldEntry, OldImport};
use meep_core::testing::FakeSnapshot;
use rescue_source::{entry, import};
use serde_json::{Value, json};
use std::io::Cursor;

const HISTORY: &str = "unverified-history/change-log.json";

/// A name, and a change to the history file.
type Case<'a> = (&'a str, &'a dyn Fn(&mut Value));

/// An entry of the archive.
fn archived(seq: i64) -> OldEntry {
    OldEntry {
        source_as_of: Some(json!("2026-11-01T08:00:00Z")),
        imported_at: Some(json!("2026-11-02T08:00:00Z")),
        ..entry(seq)
    }
}

/// Two imports, the second of which lost entries since.
fn archive() -> OldArchive {
    OldArchive {
        imports: vec![import(2, 2), import(5, 1)],
        entries: vec![archived(4), archived(4), archived(0)],
    }
}

/// A sound store that keeps `archive()`.
fn keeping() -> FakeSnapshot {
    let mut snapshot = support::store(2).0.snapshot();
    snapshot.set_old_archive(archive());
    snapshot
}

fn backup(snapshot: &FakeSnapshot) -> Vec<u8> {
    let (notes, tasks) = support::fragments();
    build_archive(snapshot, &[&notes, &tasks], support::README).unwrap()
}

fn check(bytes: &[u8]) -> Result<Checked, Error> {
    let (notes, tasks) = support::fragments();
    check_backup(&mut Cursor::new(bytes.to_vec()), &[&notes, &tasks])
}

/// `bytes` with its history changed by `change`, as a file of format `version`.
fn changed(bytes: &[u8], version: &str, change: &dyn Fn(&mut Value)) -> Vec<u8> {
    let mut entries = support::entries(bytes);
    for (path, content) in &mut entries {
        let mut value: Value = serde_json::from_slice(content).unwrap_or_default();
        match path.as_str() {
            "manifest.json" | "data/store.json" => value["format_version"] = json!(version),
            HISTORY => change(&mut value),
            _ => continue,
        }
        *content = serde_json::to_vec(&value).unwrap();
    }
    support::rezip(entries)
}

/// FR-031: the archive is the last entry, as it is in the store, and never passes for the store's own history;
/// a restore still refuses it by name. (Breaks: left out; its entries given as the store's own; its imports or
/// the entries lost since not told.)
#[test]
fn an_owner_backup_carries_the_old_history_along() {
    let bytes = backup(&keeping());
    let entries = support::entries(&bytes);
    assert_eq!(entries.last().unwrap().0, HISTORY);
    let OldArchive { imports, entries } = archive();
    assert_eq!(
        support::json(&bytes, HISTORY),
        json!({
            "verified": false, "too_large": false, "read_to_end": true,
            "imports": imports, "entries": [], "earlier_archive": entries
        })
    );
    let schema = support::json(&bytes, "schema/manifest.schema.json");
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    assert!(validator.is_valid(&support::json(&bytes, "manifest.json")));
    let Checked::Refused(report) = check(&bytes).unwrap() else {
        panic!("refused")
    };
    let problems = report.groups.iter().flat_map(|(_, problems)| problems);
    let found: Vec<_> = problems
        .map(|p| (p.rule_id.as_str(), p.location.as_str()))
        .collect();
    assert_eq!(found, [(RESCUE_UNSUPPORTED, HISTORY)]);
}

/// A store that keeps no old history has the backup it always had.
#[test]
fn a_store_without_old_history_has_no_such_file() {
    let bytes = backup(&support::store(2).0.snapshot());
    let entries = support::entries(&bytes);
    assert!(!entries.iter().any(|(name, _)| name.contains("history")));
    assert_eq!(check(&bytes).unwrap(), Checked::Ready);
}

/// One break per case: an owner backup's history is only what the store keeps, all of it, with its imports.
#[test]
fn an_owner_backup_with_another_history_is_damaged() {
    let bytes = backup(&keeping());
    let cases: [Case<'_>; 9] = [
        ("entries of its own", &|h| h["entries"] = json!([entry(0)])),
        ("verified", &|h| h["verified"] = json!(true)),
        ("not all of it", &|h| h["read_to_end"] = json!(false)),
        ("too large", &|h| {
            *h = json!({"verified": false, "too_large": true, "read_to_end": false,
                "imports": [import(2, 0)], "entries": [], "earlier_archive": []});
        }),
        ("no imports", &|h| {
            h.as_object_mut().unwrap().remove("imports");
        }),
        ("nothing in it", &|h| {
            h["imports"] = json!([]);
            h["earlier_archive"] = json!([]);
        }),
        ("counts that disagree", &|h| {
            h["earlier_archive"].as_array_mut().unwrap().pop();
        }),
        ("a member Meep does not know", &|h| {
            h["synthetic"] = json!(1)
        }),
        ("a number no store can hold", &|h| {
            h["earlier_archive"][0]["seq"] = json!(9_223_372_036_854_775_808_u64);
        }),
    ];
    assert!(check(&changed(&bytes, "1.0", &|_| {})).is_ok());
    for (case, change) in cases {
        let changed = changed(&bytes, "1.0", change);
        assert_eq!(check(&changed), Err(Error::BackupDamaged), "{case}");
    }
}

/// FR-039: what a newer Meep added to the old history has no place in this one's store, so such a backup is too
/// new, as a rescue backup is.
#[test]
fn an_owner_backup_whose_history_a_newer_meep_extended_is_too_new() {
    let bytes = backup(&keeping());
    let additions: [&dyn Fn(&mut Value); 3] = [
        &|h| h["synthetic"] = json!([]),
        &|h| h["imports"][1]["synthetic"] = json!([]),
        &|h| h["earlier_archive"][2]["synthetic"] = json!([]),
    ];
    for change in additions {
        let newer = check(&changed(&bytes, "1.1", change));
        assert_eq!(newer, Err(Error::BackupTooNew));
    }
}

/// FR-039: another history file is one that a newer Meep added, whether or not the store's own is beside it; a
/// restore would lose it. In a backup of this version it is damage. (Break: looked for only in a rescue backup, or
/// only beside the known file.)
#[test]
fn another_history_file_in_an_owner_backup_is_never_passed_over() {
    let with_another = |snapshot: &FakeSnapshot, version| {
        let mut entries = support::entries(&changed(&backup(snapshot), version, &|_| {}));
        let another = "unverified-history/synthetic.json".to_string();
        entries.push((another, b"{}".to_vec()));
        check(&support::rezip(entries))
    };
    for snapshot in [keeping(), support::store(2).0.snapshot()] {
        let newer = with_another(&snapshot, "1.1");
        assert_eq!(newer, Err(Error::BackupTooNew));
        let of_this_version = with_another(&snapshot, "1.0");
        assert_eq!(of_this_version, Err(Error::BackupDamaged));
    }
}

/// Owner, 2026-12-31: a history that makes the backup too large stops it, and it is never left out in silence. At
/// the limit it is written, and its file verifies.
#[cfg(feature = "failpoints")]
#[test]
fn a_history_too_large_for_an_owner_backup_refuses_it() {
    use meep_backup::{SizeLimits, write_backup_within};
    let (store, clock) = support::store(2);
    let mut snapshot = store.snapshot();
    let entries: Vec<OldEntry> = (0..50).map(archived).collect();
    snapshot.set_old_archive(OldArchive {
        imports: vec![import(50, 50)],
        entries,
    });
    let bytes = backup(&snapshot);
    let part = support::entries(&bytes).last().unwrap().1.len() as u64;
    let write = |data| {
        let dir = tempfile::tempdir().unwrap();
        let limits = SizeLimits {
            data,
            total: u64::MAX,
        };
        let (notes, tasks) = support::fragments();
        let made = write_backup_within(
            &snapshot,
            &[&notes, &tasks],
            &store,
            clock.as_ref(),
            dir.path(),
            limits,
        );
        (
            made.map(|_| ()),
            std::fs::read_dir(dir.path()).unwrap().count(),
        )
    };
    assert_eq!(write(part), (Ok(()), 1));
    assert_eq!(write(part - 1), (Err(Error::BackupTooLarge), 0));
}

fn import_now() -> Import {
    let at = |text| meep_core::clock::parse_rfc3339(text).unwrap();
    Import {
        source_as_of: at("2026-12-01T08:00:00Z"),
        imported_at: at("2026-12-02T09:30:00.5Z"),
    }
}

/// The history of a rescue backup with `entries` of the store's own.
fn rescue_history(read_to_end: bool, too_large: bool, entries: &Value) -> Value {
    let OldArchive {
        imports,
        entries: earlier,
    } = archive();
    json!({"verified": false, "too_large": too_large, "read_to_end": read_to_end, "imports": imports,
        "entries": entries, "earlier_archive": earlier})
}

fn archive_of(file: &Value, import: Option<Import>) -> Result<OldArchive, Error> {
    old_archive_of(&serde_json::to_vec(file).unwrap(), import)
}

/// FR-031: a restore keeps the earlier imports as they are and adds one, with what the rescue said of the damaged
/// store's own entries, also when it could hold none. (Breaks: no import for a history that was too large; the
/// flags of one import given to another; the entries before the earlier ones, or without their moments.)
#[test]
fn a_rescue_backups_own_entries_become_one_more_import() {
    let own = json!([entry(3), entry(3)]);
    for (read_to_end, too_large, own) in [
        (true, false, &own),
        (false, false, &own),
        (false, true, &json!([])),
    ] {
        let count = own.as_array().unwrap().len() as u64;
        let file = rescue_history(read_to_end, too_large, own);
        let kept = archive_of(&file, Some(import_now())).unwrap();
        let mut expected = archive();
        expected.imports.push(OldImport {
            source_as_of: Some("2026-12-01T08:00:00Z".to_string()),
            imported_at: Some("2026-12-02T09:30:00.5Z".to_string()),
            read_to_end: Some(read_to_end),
            too_large: Some(too_large),
            entry_count: Some(count),
            held: count,
        });
        expected.entries.extend((0..count).map(|_| OldEntry {
            source_as_of: Some(json!("2026-12-01T08:00:00Z")),
            imported_at: Some(json!("2026-12-02T09:30:00.5Z")),
            ..entry(3)
        }));
        assert_eq!(kept.imports, expected.imports);
        assert!(kept == expected);
    }
}

/// An owner backup adds no import, and entries of its own would be lost, so they are refused.
#[test]
fn an_owner_backups_archive_is_kept_as_it_is() {
    let file = rescue_history(true, false, &json!([]));
    assert!(archive_of(&file, None) == Ok(archive()));
    let own = rescue_history(true, false, &json!([entry(1)]));
    assert!(archive_of(&own, None) == Err(Error::BackupDamaged));
}

/// A file that does not say what was imported when has one import of which nothing is known. (Break: told as
/// whole.)
#[test]
fn an_archive_without_imports_is_one_of_which_nothing_is_known() {
    let mut file = rescue_history(true, false, &json!([]));
    file.as_object_mut().unwrap().remove("imports");
    let kept = archive_of(&file, None).unwrap();
    assert_eq!(kept.imports, [OldImport::unknown(3)]);
    file["earlier_archive"] = json!([]);
    let kept = archive_of(&file, None).unwrap();
    assert_eq!(kept.imports, []);
}

/// FR-031: a real number is read back to its last bit; a fast parser gives another number for this one. (Break: the
/// parser's default, which needs `float_roundtrip` off in every crate, `serde_json_canonicalizer` too.)
#[test]
fn a_real_number_is_read_back_exactly() {
    const HARD: f64 = 0.215_481_169_224_732_26;
    let mut odd = entry(1);
    odd.seq = json!(HARD);
    odd.ts = json!(-0.0);
    let file = rescue_history(true, false, &json!([odd]));
    let kept = archive_of(&file, Some(import_now())).unwrap();
    let last = kept.entries.last().unwrap();
    let bits = |value: &Value| value.as_f64().unwrap().to_bits();
    assert_eq!(bits(&last.seq), HARD.to_bits());
    assert_eq!(bits(&last.ts), (-0.0f64).to_bits());
}
