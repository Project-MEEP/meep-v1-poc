//! The old, unverified history a store keeps from a rescue restore, in its later owner backups (spec 002 T105;
//! FR-031, FR-039): carried along whole or the backup is refused, checked like everything else, and read back
//! exactly. Every changed archive has its sizes and SHA-256 made to match again. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::restore_check::{Checked, check_backup};
use meep_backup::restore_import::StreamingImport;
use meep_backup::{build_archive, write_rescue};
use meep_core::clock::parse_rfc3339;
use meep_core::errors::Error;
use meep_core::rescue::{KeptArchive, OldArchive, OldEntries, OldEntry, OldHistory, OldImport};
use meep_core::restore::{OldHistorySink, RestoreImport};
use meep_core::testing::{FakeOldHistory, FakeRestoreSink, FakeSnapshot};
use rescue_source::{Damaged, entry, import};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::Cursor;
use time::OffsetDateTime;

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

fn whole(archive: OldArchive) -> KeptArchive {
    KeptArchive {
        archive,
        read_to_end: true,
    }
}

/// A sound store that keeps `archive()`.
fn keeping() -> FakeSnapshot {
    let mut snapshot = support::store(2).0.snapshot();
    snapshot.set_old_archive(whole(archive()));
    snapshot
}

fn backup(snapshot: &FakeSnapshot) -> Vec<u8> {
    let (notes, tasks) = support::fragments();
    build_archive(snapshot, &[&notes, &tasks], support::README).unwrap()
}

fn check(bytes: &[u8]) -> Result<Checked, Error> {
    let (notes, tasks) = support::fragments();
    check_backup(
        &mut Cursor::new(bytes.to_vec()),
        &[&notes, &tasks],
        &support::registry(),
    )
}

/// `bytes` with its history changed by `change`, as a file of format `version`.
fn changed(bytes: &[u8], version: &str, change: &dyn Fn(&mut Value)) -> Vec<u8> {
    let mut entries = support::entries(bytes);
    for (path, content) in &mut entries {
        let mut value: Value = serde_json::from_slice(content).unwrap_or_default();
        match path.as_str() {
            "manifest.json" | "data/store.json" => value["format_version"] = json!(version),
            HISTORY => {
                change(&mut value);
                *content = support::history_json(&value);
                continue;
            }
            _ => continue,
        }
        *content = serde_json::to_vec(&value).unwrap();
    }
    support::rezip(entries)
}

/// FR-031: the archive is the last entry, as it is in the store, and never passes for the store's own history.
/// (Breaks: left out; its entries given as the store's own; its imports or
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
    assert_eq!(check(&bytes).unwrap(), Checked::Ready);
}

/// A store that keeps no old history has the backup it always had.
#[test]
fn a_store_without_old_history_has_no_such_file() {
    let bytes = backup(&support::store(2).0.snapshot());
    let entries = support::entries(&bytes);
    assert!(!entries.iter().any(|(name, _)| name.contains("history")));
    assert_eq!(check(&bytes).unwrap(), Checked::Ready);
}

/// One break per case: an owner backup's history is only what the store keeps, with its imports. One that
/// says an import is lost is sound (owner, 2026-12-31).
#[test]
fn an_owner_backup_with_another_history_is_damaged() {
    let bytes = backup(&keeping());
    let cases: [Case<'_>; 8] = [
        ("entries of its own", &|h| h["entries"] = json!([entry(0)])),
        ("verified", &|h| h["verified"] = json!(true)),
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
    let part = |h: &mut Value| h["read_to_end"] = json!(false);
    assert!(check(&changed(&bytes, "1.0", &part)).is_ok());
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

#[cfg(feature = "failpoints")]
mod too_large {
    use super::*;
    use meep_backup::{SizeLimits, write_backup_within};
    use meep_core::messages::MessageId;

    const HUGE: u64 = u64::MAX;

    /// A backup under these limits: its result, and the file in the folder after it.
    fn write(
        snapshot: &FakeSnapshot,
        data: u64,
        total: u64,
    ) -> (Result<(), Error>, Option<Vec<u8>>) {
        let (store, clock) = support::store(0);
        let dir = tempfile::tempdir().unwrap();
        let (notes, tasks) = support::fragments();
        let limits = SizeLimits { data, total };
        let made = write_backup_within(
            snapshot,
            &[&notes, &tasks],
            &store,
            clock.as_ref(),
            dir.path(),
            limits,
        );
        let file = std::fs::read_dir(dir.path()).unwrap().next();
        let bytes = file.map(|file| std::fs::read(file.unwrap().path()).unwrap());
        (made.map(|_| ()), bytes)
    }

    /// The largest data part and the whole of the backup of `snapshot`, uncompressed.
    fn sizes(snapshot: &FakeSnapshot) -> (u64, u64) {
        let (_, bytes) = write(snapshot, HUGE, HUGE);
        let entries = support::entries(&bytes.unwrap());
        let parts = entries
            .iter()
            .filter(|(path, _)| path.starts_with("data/") || path == HISTORY);
        let part = parts.map(|(_, bytes)| bytes.len()).max().unwrap();
        let whole: usize = entries.iter().map(|(_, bytes)| bytes.len()).sum();
        (part as u64, whole as u64)
    }

    /// Owner, 2026-12-31: a history that makes the backup too large stops it, is never left out in silence, and the
    /// text says that it is the history, but only when the records alone would fit, to the byte. (Breaks: always
    /// the one text or the other; the records judged with the line the manifest has for the history; only one of
    /// the two limits looked at.)
    #[test]
    fn the_text_says_whether_the_old_history_is_what_does_not_fit() {
        let with_history = |entries| {
            let mut snapshot = support::store(2).0.snapshot();
            let entries: Vec<OldEntry> = (0..entries).map(archived).collect();
            let count = entries.len() as u64;
            snapshot.set_old_archive(whole(OldArchive {
                imports: vec![import(count, count)],
                entries,
            }));
            snapshot
        };
        let plain = support::store(2).0.snapshot();
        let (records_part, records_whole) = sizes(&plain);
        let snapshot = with_history(50);
        let (part, all) = sizes(&snapshot);
        assert!(part > records_part);
        let refused = |records_fit| (Err(Error::BackupTooLarge { records_fit }), None);
        assert_eq!(write(&snapshot, part, all).0, Ok(()));
        for (data, total, records_fit) in [
            (part - 1, HUGE, true),
            (records_part, HUGE, true),
            (records_part - 1, HUGE, false),
            (HUGE, all - 1, true),
            (HUGE, records_whole, true),
            (HUGE, records_whole - 1, false),
        ] {
            let found = write(&snapshot, data, total);
            assert_eq!(found, refused(records_fit), "{data}, {total}");
        }
        // Without old history the approved text stays.
        assert_eq!(write(&plain, records_part - 1, HUGE), refused(false));
    }

    /// One code, two texts. (Break: the approved text for both.)
    #[test]
    fn each_refusal_has_its_own_text_and_the_same_code() {
        for (records_fit, id) in [
            (true, MessageId::BackupTooLargeOldHistory),
            (false, MessageId::BackupTooLarge),
        ] {
            let message = Error::BackupTooLarge { records_fit }.message().unwrap();
            assert_eq!(message.id, id);
            assert_eq!(message.args, [("code", "E-BACKUP-TOO-LARGE".to_string())]);
        }
    }
}

/// What a restore of `bytes` at `IMPORTED_AT` keeps of its old history.
const IMPORTED_AT: &str = "2026-12-02T09:30:00.5Z";

fn kept_of(bytes: &[u8]) -> Result<OldArchive, Error> {
    let (notes, tasks) = support::fragments();
    let place = FakeOldHistory::at(parse_rfc3339(IMPORTED_AT).unwrap());
    let mut source = Cursor::new(bytes.to_vec());
    StreamingImport::new(&mut source, &[&notes, &tasks]).import(&FakeRestoreSink::new(), &place)?;
    Ok(place.kept())
}

/// The rescue backup of a damaged store with `history`, and the moment it was read.
fn rescue_of(history: OldHistory) -> (Vec<u8>, String) {
    let mut source = Damaged::with_notes(1);
    source.history = history;
    let dir = tempfile::tempdir().unwrap();
    let (notes, tasks) = support::fragments();
    let _ = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
    let file = std::fs::read_dir(dir.path()).unwrap().next().unwrap();
    let bytes = std::fs::read(file.unwrap().path()).unwrap();
    let as_of = support::json(&bytes, "manifest.json")["as_of"].clone();
    (bytes, as_of.as_str().unwrap().to_string())
}

fn read(read_to_end: bool, entries: Vec<OldEntry>) -> OldHistory {
    OldHistory::Read(OldEntries {
        read_to_end,
        entries,
        earlier: archive(),
    })
}

/// FR-031: a restore keeps the earlier imports as they are and adds one, with what the rescue said of the damaged
/// store's own entries, also when it could hold none. (Breaks: no import for a history that was too large; the
/// flags of one import given to another; the entries before the earlier ones, or without their moments.)
#[test]
fn a_rescue_backups_own_entries_become_one_more_import() {
    let too_large = OldHistory::TooLarge {
        imports: vec![import(2, 0), import(0, 0)],
    };
    let emptied = OldArchive {
        imports: vec![import(2, 0), import(0, 0)],
        entries: Vec::new(),
    };
    for (history, earlier, whole, count) in [
        (read(true, vec![entry(3), entry(3)]), archive(), true, 2),
        (read(false, vec![entry(3), entry(3)]), archive(), false, 2),
        (read(true, Vec::new()), archive(), true, 0),
        (too_large.clone(), emptied, false, 0),
    ] {
        let was_too_large = history == too_large;
        let (bytes, as_of) = rescue_of(history);
        let mut expected = earlier;
        expected.imports.push(OldImport {
            source_as_of: Some(as_of.clone()),
            imported_at: Some(IMPORTED_AT.to_string()),
            read_to_end: Some(whole),
            too_large: Some(was_too_large),
            entry_count: Some(count),
            held: count,
        });
        expected.entries.extend((0..count).map(|_| OldEntry {
            source_as_of: Some(json!(as_of)),
            imported_at: Some(json!(IMPORTED_AT)),
            ..entry(3)
        }));
        let kept = kept_of(&bytes).unwrap();
        assert_eq!(kept.imports, expected.imports);
        assert!(kept == expected);
    }
}

/// The old history is handed on before its own size and SHA-256 are known, so a file that changed is refused only
/// after that, and the caller then keeps nothing (contracts/backup-archive-format.md). (Break: the SHA-256 of the
/// history left unchecked, because its rows are already written.)
#[test]
fn a_history_that_is_not_the_listed_one_is_refused_after_it_was_handed_on() {
    let (bytes, _) = rescue_of(read(true, vec![entry(3)]));
    let mut entries = support::entries(&bytes);
    let (_, content) = entries.last_mut().unwrap();
    // One digit, so that only the SHA-256 tells.
    let history = std::str::from_utf8(content).unwrap();
    assert_eq!(history.matches("\"seq\": 3").count(), 1);
    *content = history.replace("\"seq\": 3", "\"seq\": 4").into_bytes();
    let (notes, tasks) = support::fragments();
    let given = Given::default();
    let mut source = Cursor::new(support::zipped(&entries));
    let result = StreamingImport::new(&mut source, &[&notes, &tasks])
        .import(&FakeRestoreSink::new(), &given);
    assert_eq!(result.err(), Some(Error::BackupDamaged));
    assert!(!given.0.borrow().is_empty());
}

/// An import between two others that brought nothing takes none of their entries. (Break: the entries dealt out one
/// import too early.)
#[test]
fn an_import_without_entries_takes_none() {
    let earlier = OldArchive {
        imports: vec![import(0, 0), import(2, 2), import(3, 0), import(1, 1)],
        entries: vec![archived(1), archived(2), archived(3)],
    };
    let mut snapshot = support::store(2).0.snapshot();
    snapshot.set_old_archive(whole(earlier));
    let (notes, tasks) = support::fragments();
    let given = Given::default();
    StreamingImport::new(&mut Cursor::new(backup(&snapshot)), &[&notes, &tasks])
        .import(&FakeRestoreSink::new(), &given)
        .unwrap();
    assert_eq!(*given.0.borrow(), [2, 2, 4]);
}

/// The import each entry is given to.
#[derive(Default)]
struct Given(RefCell<Vec<u64>>);

impl OldHistorySink for Given {
    fn imported_at(&self) -> OffsetDateTime {
        support::taken_at()
    }
    fn import(&self, _: &OldImport) -> Result<(), Error> {
        Ok(())
    }
    fn entry(&self, import: u64, _: OldEntry) -> Result<(), Error> {
        self.0.borrow_mut().push(import);
        Ok(())
    }
}

/// An owner backup adds no import.
#[test]
fn an_owner_backups_archive_is_kept_as_it_is() {
    assert!(kept_of(&backup(&keeping())) == Ok(archive()));
}

/// The imports say whose each entry is, so they come first. (Break: a file read whole to find them.)
#[test]
fn a_history_whose_imports_come_after_an_entry_is_damaged() {
    let mut entries = support::entries(&backup(&keeping()));
    let (_, content) = entries.last_mut().unwrap();
    let history: Value = serde_json::from_slice(content).unwrap();
    // A `Value` puts "earlier_archive" and "entries" before "imports".
    *content = serde_json::to_vec(&history).unwrap();
    assert_eq!(check(&support::rezip(entries)), Err(Error::BackupDamaged));
}

/// FR-031: a real number is read back to its last bit; a fast parser gives another number for this one. (Break: the
/// parser's default, which needs `float_roundtrip` off in every crate, `serde_json_canonicalizer` too.)
#[test]
fn a_real_number_is_read_back_exactly() {
    const HARD: f64 = 0.215_481_169_224_732_26;
    let mut odd = entry(1);
    odd.seq = json!(HARD);
    odd.ts = json!(-0.0);
    let kept = kept_of(&rescue_of(read(true, vec![odd])).0).unwrap();
    let last = kept.entries.last().unwrap();
    let bits = |value: &Value| value.as_f64().unwrap().to_bits();
    assert_eq!(bits(&last.seq), HARD.to_bits());
    assert_eq!(bits(&last.ts), (-0.0f64).to_bits());
}
