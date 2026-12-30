//! The rescue backup's file (spec 002 T101, T142; FR-028, FR-030, FR-031, FR-038, CHK024; FOUND-03), over a
//! fake damaged store: what it holds, what it says of itself, when none is made, and what a refusal leaves.
//! The real damaged store is in meep-storage's `tests/rescue_backup.rs`. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/jargon.rs"]
mod jargon;
#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::manifest::Kind;
use meep_backup::restore_check::{Checked, RESCUE_UNSUPPORTED, check_backup, restore_preview};
use meep_backup::restore_import::StreamingImport;
use meep_backup::{RescueOutcome, read_archive_manifest, verify::verify_file, write_rescue};
use meep_core::errors::{Cause, Error};
use meep_core::ids::RecordId;
use meep_core::messages::MessageId;
use meep_core::rescue::{Unread, UnreadReason};
use meep_core::restore::RestoreImport;
use meep_core::testing::{FakeRestoreSink, FakeSnapshot};
use rescue_source::{Damaged, entry};
use serde_json::{Value, json};
use std::io::Cursor;
use std::path::Path;

const HISTORY: &str = "unverified-history/change-log.json";
const NAME: &str = "meep-rescue-backup-20261122T080000Z.zip";

fn write(source: &Damaged, dir: &Path) -> Result<RescueOutcome, Error> {
    let (notes, tasks) = support::fragments();
    write_rescue(source, &[&tasks, &notes], &source.clock, dir)
}

/// The file a rescue made, by name, and its bytes.
fn made(source: &Damaged, dir: &Path) -> (String, Vec<u8>) {
    match write(source, dir).unwrap() {
        RescueOutcome::Made(outcome) => {
            let bytes = std::fs::read(dir.join(&outcome.file_name)).unwrap();
            (outcome.file_name, bytes)
        }
        there => panic!("expected a new file: {there:?}"),
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn unread(reason: UnreadReason) -> Unread {
    Unread {
        record_id: None,
        address: None,
        reason,
    }
}

fn readme(archive: &[u8]) -> String {
    let (name, bytes) = support::entries(archive).remove(0);
    assert_eq!(name, "READ-ME-FIRST.txt");
    String::from_utf8(bytes).unwrap()
}

/// FR-030, FOUND-03: labelled as a rescue backup, with every readable record, no claimed head, the count, and
/// the old history as the last entry and nowhere else. (Breaks: the kind left "owner-backup"; a head.)
#[test]
fn it_is_labelled_and_holds_every_readable_record_and_the_old_history() {
    let dir = tempfile::tempdir().unwrap();
    let source = Damaged::with_notes(3);
    let RescueOutcome::Made(outcome) = write(&source, dir.path()).unwrap() else {
        panic!("made")
    };
    assert_eq!(outcome.file_name, NAME);
    assert_eq!(names(dir.path()), [NAME]);
    assert_eq!(outcome.record_count, 3);
    assert!(outcome.diagnostics.is_empty());
    let told: Vec<_> = outcome.messages.iter().map(|m| m.id).collect();
    assert_eq!(
        told,
        [MessageId::BackupNotEncryptedWarning, MessageId::BackupMade]
    );

    let bytes = std::fs::read(dir.path().join(NAME)).unwrap();
    let manifest = read_archive_manifest(&bytes).unwrap();
    assert_eq!(manifest.kind, Kind::RescueBackup);
    assert_eq!(manifest.change_log_head, None);
    assert_eq!(manifest.rescue.unwrap().record_count, 3);
    let data = support::json(&bytes, "data/sample-notes.json");
    assert_eq!(data["records"].as_array().unwrap().len(), 3);

    let entries = support::entries(&bytes);
    assert_eq!(entries.last().unwrap().0, HISTORY);
    let history = support::json(&bytes, HISTORY);
    assert_eq!(history["verified"], json!(false));
    assert_eq!(history["read_to_end"], json!(true));
    assert_eq!(history["entries"], json!([entry(0), entry(2), entry(2)]));
    assert_eq!(history["earlier_archive"], json!([]));
    let marked: Vec<_> = entries
        .iter()
        .filter(|(_, bytes)| String::from_utf8_lossy(bytes).contains("synthetic-old-kind"))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(marked, [HISTORY], "the old log is only there");
}

/// Damage in the history alone is a valid case: nothing is listed, and the texts say that every record was
/// read. (Break: an empty list refused, or its section left out.)
#[test]
fn damage_in_the_history_alone_lists_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (_, bytes) = made(&Damaged::with_notes(2), dir.path());
    let rescue = support::json(&bytes, "manifest.json")["rescue"].clone();
    assert_eq!(rescue["unread"], json!([]));
    assert_eq!(
        rescue["warning"],
        json!({"message_id": "restore-rescue-warning", "unreadable": "none (Meep could read every record it found)"})
    );
    assert!(readme(&bytes).contains("\n- No records: Meep could read every record it found.\n"));
}

/// FR-030, FR-038: each thing left out is in the manifest by kind and address, and in the read-me.
#[test]
fn everything_left_out_is_listed_in_the_manifest_and_the_read_me() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    let id = RecordId::new();
    source.unread = vec![
        unread(UnreadReason::DamagedPart),
        unread(UnreadReason::Missing),
        unread(UnreadReason::Missing),
        Unread {
            record_id: Some(id),
            address: Some(meep_core::address::Address::parse(support::TASKS).unwrap()),
            reason: UnreadReason::Unreadable,
        },
    ];
    let (_, bytes) = made(&source, dir.path());
    let rescue = support::json(&bytes, "manifest.json")["rescue"].clone();
    assert_eq!(
        rescue["unread"],
        json!([
            {"record_id": id.to_string(), "address": support::TASKS, "reason": "unreadable"},
            {"reason": "missing"},
            {"reason": "missing"},
            {"reason": "damaged-part"},
        ])
    );
    assert_eq!(
        rescue["warning"],
        json!({"message_id": "restore-rescue-warning", "unreadable": "records that could not be read (1), records missing from the data file (2), any records Meep could not find in the damaged parts"})
    );
    let text = readme(&bytes);
    let listed = format!(
        "are not in it:\n\n- Records that could not be read: 1\n  - {}, record {id}\n\
         - Records missing from the data file: 2\n\
         - Parts of the data file are damaged, so there may be other records that\n  \
         Meep could not find.\n\nYour old history",
        support::TASKS
    );
    assert!(text.contains(&listed), "{text}");
    assert!(text.ends_with("When you restore this backup, Meep starts a new history.\n"));
    assert!(!text.contains("{{") && !text.contains("}}"));
    // The list is Meep's own words too, so it keeps the fixed text's rules (D100-A).
    assert_eq!(jargon::found_in(&text), [""; 0]);
    assert!(text.is_ascii() && !text.contains('\r'));
}

/// FR-053: a record that only breaks a rule is in the backup as stored, with the rule's id beside its own.
#[test]
fn a_record_with_a_warning_is_kept_with_its_rule_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(2);
    let id = source.ids()[1];
    source.warnings = vec![(id, "SAMPLE-CONTROL")];
    let (_, bytes) = made(&source, dir.path());
    let manifest = support::json(&bytes, "manifest.json");
    assert_eq!(
        manifest["rescue"]["record_warnings"],
        json!([{"record_id": id.to_string(), "rule_id": "SAMPLE-CONTROL"}])
    );
    assert_eq!(manifest["rescue"]["record_count"], json!(2));
}

/// FR-030: a listed record that a feature cannot read after all is left out and listed with its address and
/// the rest is saved; its warning goes with it. (Break: the whole rescue fails, or the record is left out
/// in silence.)
#[test]
fn a_record_that_fails_late_is_listed_and_the_rest_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(3);
    let ids = source.ids();
    source.inner.set_unreadable(ids[0]);
    source.inner.set_unreadable(ids[2]);
    source.warnings = vec![(ids[0], "SAMPLE-CONTROL"), (ids[1], "SAMPLE-CONTROL")];
    let (_, bytes) = made(&source, dir.path());
    let manifest = support::json(&bytes, "manifest.json");
    let mut left_out = [ids[0], ids[2]];
    left_out.sort();
    let expected: Vec<Value> = left_out
        .iter()
        .map(|id| json!({"record_id": id.to_string(), "address": support::NOTES, "reason": "unreadable"}))
        .collect();
    assert_eq!(manifest["rescue"]["unread"], json!(expected));
    assert_eq!(manifest["rescue"]["record_count"], json!(1));
    assert_eq!(
        manifest["rescue"]["record_warnings"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let data = support::json(&bytes, "data/sample-notes.json");
    assert_eq!(data["records"][0]["id"], json!(ids[1].to_string()));
}

/// A failure of the machine is not damage: the rescue ends and never comes out smaller. (Break: any read
/// error taken as an unreadable record.)
#[test]
fn a_failure_of_the_machine_never_shrinks_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(3);
    let cause = Cause::Io(std::io::ErrorKind::StorageFull);
    source.read_fails = Some(Error::WorkCopyFailed { cause });
    assert_eq!(
        write(&source, dir.path()),
        Err(Error::BackupFailed { cause })
    );
    assert!(names(dir.path()).is_empty());
}

/// T142, CHK024: the same content is not written twice, whenever it is asked again. (Break: the moment, or
/// the read-me that prints it, counted as content.)
#[test]
fn the_same_content_is_not_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(2);
    source.unread = vec![unread(UnreadReason::Missing)];
    let (first, bytes) = made(&source, dir.path());
    for hours in [1, 30] {
        source.taken_later(hours);
        assert_eq!(
            write(&source, dir.path()),
            Ok(RescueOutcome::AlreadyThere {
                file_name: first.clone()
            })
        );
    }
    assert_eq!(names(dir.path()), [NAME]);
    assert_eq!(std::fs::read(dir.path().join(NAME)).unwrap(), bytes);
}

/// Several rescue backups are allowed (CHK026): any difference in what is held or listed makes a new one.
/// (Break: only the records compared.)
#[test]
fn other_content_is_written_beside_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(2);
    made(&source, dir.path());
    source.taken_later(1);
    source.unread = vec![unread(UnreadReason::DamagedPart)];
    made(&source, dir.path());
    source.taken_later(2);
    source.history.entries.pop();
    made(&source, dir.path());
    source.taken_later(3);
    source.warnings = vec![(source.ids()[0], "SAMPLE-CONTROL")];
    made(&source, dir.path());
    assert_eq!(names(dir.path()).len(), 4);
}

/// Only a whole file counts as "already there": one whose data no longer matches its manifest does not stop
/// a good one from being made, and is left as it is. (Break: the manifest alone compared.)
#[test]
fn a_damaged_earlier_file_does_not_stop_a_good_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(2);
    let (first, bytes) = made(&source, dir.path());
    let mut spoiled = bytes.clone();
    // The name in the data entry's own header sits just before its content.
    let at = find(&spoiled, b"data/sample-notes.json") + 40;
    spoiled[at] ^= 0xff;
    assert!(read_archive_manifest(&spoiled).is_ok());
    std::fs::write(dir.path().join(&first), &spoiled).unwrap();
    std::fs::write(
        dir.path().join("meep-rescue-backup-20200101T000000Z.zip"),
        b"not a zip",
    )
    .unwrap();
    source.taken_later(1);
    let (second, _) = made(&source, dir.path());
    assert_ne!(first, second);
    assert_eq!(std::fs::read(dir.path().join(first)).unwrap(), spoiled);
    assert_eq!(names(dir.path()).len(), 3);
}

fn find(bytes: &[u8], wanted: &[u8]) -> usize {
    bytes
        .windows(wanted.len())
        .position(|w| w == wanted)
        .unwrap()
}

/// A rescue deletes nothing it did not make and replaces nothing: a file of its own name stops it, and stale
/// partial files of either kind stay.
#[test]
fn nothing_in_the_folder_is_deleted_or_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let mut kept = [
        NAME.to_string(),
        "meep-backup-20260101T000000Z.zip.partial".to_string(),
        "meep-rescue-backup-20260101T000000Z.zip.partial".to_string(),
    ];
    for name in &kept {
        std::fs::write(dir.path().join(name), b"synthetic").unwrap();
    }
    let mut source = Damaged::with_notes(1);
    assert!(matches!(
        write(&source, dir.path()),
        Err(Error::BackupFailed { .. })
    ));
    kept.sort();
    assert_eq!(names(dir.path()), kept);
    source.taken_later(1);
    made(&source, dir.path());
    for name in &kept {
        assert_eq!(
            std::fs::read(dir.path().join(name)).unwrap(),
            b"synthetic",
            "{name}"
        );
    }
}

/// The old history may be as large as data: past the 1 MiB other files have, a rescue still verifies.
/// (Break: `unverified-history/` with the limit of other files.)
#[test]
fn a_history_past_one_mebibyte_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.history.entries = (0..5000).map(entry).collect();
    let (name, bytes) = made(&source, dir.path());
    let manifest = read_archive_manifest(&bytes).unwrap();
    let history = manifest.files.iter().find(|f| f.path == HISTORY).unwrap();
    assert!(history.size > 1024 * 1024, "{}", history.size);
    let (notes, tasks) = support::fragments();
    assert!(verify_file(&dir.path().join(name), &[&notes, &tasks]).is_ok());
}

/// A long list of unread records: the read-me names the first 100 and counts the rest, the manifest names
/// them all. (Break: the read-me names them all and passes the reader's limit, so no rescue is possible.)
#[test]
fn a_long_list_is_whole_in_the_manifest_and_short_in_the_read_me() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.unread = (0..25_000)
        .map(|_| Unread {
            record_id: Some(RecordId::new()),
            address: None,
            reason: UnreadReason::Unreadable,
        })
        .collect();
    let (_, bytes) = made(&source, dir.path());
    let listed = support::json(&bytes, "manifest.json")["rescue"]["unread"].clone();
    assert_eq!(listed.as_array().unwrap().len(), 25_000);
    let text = readme(&bytes);
    assert!(text.contains("- Records that could not be read: 25000\n"));
    assert_eq!(text.matches("\n  - record ").count(), 100);
    assert!(text.contains("\n  - and 24900 more, listed in manifest.json\n"));
}

/// Nothing of a record's content is in what is said about the backup, whether it is made or refused.
#[test]
fn no_content_is_in_the_outcome_an_error_or_what_the_backup_says_of_itself() {
    const MARK: &str = "zebra-quartz-content";
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = support::store(0);
    support::save(&store, support::NOTES, MARK);
    support::save(&store, support::NOTES, MARK);
    let mut source = Damaged::of(store);
    let unreadable = source.ids()[0];
    source.inner.set_unreadable(unreadable);
    let outcome = write(&source, dir.path()).unwrap();
    assert!(!format!("{outcome:?}").contains(MARK));
    let bytes = std::fs::read(dir.path().join(NAME)).unwrap();
    for (name, content) in support::entries(&bytes) {
        let holds = String::from_utf8_lossy(&content).contains(MARK);
        assert_eq!(holds, name == "data/sample-notes.json", "{name}");
    }
    source.taken_later(1);
    source.read_fails = Some(Error::WorkCopyFailed { cause: Cause::None });
    let error = write(&source, dir.path()).unwrap_err();
    assert!(!format!("{error:?} {error} {:?}", error.message()).contains(MARK));
}

/// Until the import exists, today's restore refuses a rescue backup and says why, before anything is
/// confirmed; and the import itself takes nothing from one. (Breaks: the kind not looked at; the history
/// read as any other file, so its loss would be silent.)
#[test]
fn todays_restore_refuses_a_rescue_backup_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let (_, bytes) = made(&Damaged::with_notes(2), dir.path());
    let (notes, tasks) = support::fragments();
    let source = || Cursor::new(bytes.clone());
    let Checked::Refused(report) = check_backup(&mut source(), &[&notes, &tasks]).unwrap() else {
        panic!("refused")
    };
    let [(group, problems)] = report.groups.as_slice() else {
        panic!("{report:?}")
    };
    assert_eq!(group, "manifest");
    let found: Vec<_> = problems
        .iter()
        .map(|p| (p.rule_id.as_str(), p.location.as_str()))
        .collect();
    assert_eq!(
        found,
        [(RESCUE_UNSUPPORTED, "kind"), (RESCUE_UNSUPPORTED, HISTORY)]
    );
    let (live, _) = support::store(0);
    let snapshot = live.snapshot();
    let preview = restore_preview(&snapshot, &mut source(), &[&notes, &tasks]).unwrap();
    assert!(preview.pin.is_none(), "no pin, so prepare cannot run");

    let sink = FakeRestoreSink::new();
    let mut archive = source();
    let imported = StreamingImport::new(&mut archive, &[&notes, &tasks]).import(&sink);
    assert_eq!(imported.err(), Some(Error::BackupDamaged));
}

/// Its manifest reads against the schema it carries.
#[test]
fn the_manifest_follows_its_schema() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.unread = vec![unread(UnreadReason::Missing)];
    let (_, bytes) = made(&source, dir.path());
    let schema = support::json(&bytes, "schema/manifest.schema.json");
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    assert!(validator.is_valid(&support::json(&bytes, "manifest.json")));
}

/// Only a store opened read-only because of damage gives a rescue backup.
#[test]
fn a_sound_store_gives_no_rescue_backup() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.damaged = false;
    assert_eq!(write(&source, dir.path()), Err(Error::BackupBuildRefused));
    assert!(names(dir.path()).is_empty());
}

/// The size is checked before anything is written; exactly at the limit is written. The history counts as a
/// data part. (Break: only `data/` counted, so the reader would refuse what was written.)
#[cfg(feature = "failpoints")]
#[test]
fn a_rescue_over_the_limit_writes_nothing() {
    use meep_backup::{SizeLimits, write_rescue_within};
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.history.entries = (0..50).map(entry).collect();
    let (name, bytes) = made(&source, dir.path());
    std::fs::remove_file(dir.path().join(name)).unwrap();
    let entries = support::entries(&bytes);
    let size = |wanted: &str| {
        let (_, content) = entries.iter().find(|(n, _)| n == wanted).unwrap();
        content.len() as u64
    };
    assert!(size(HISTORY) > size("data/sample-notes.json"));
    let whole: u64 = entries.iter().map(|(_, c)| c.len() as u64).sum();
    let (notes, tasks) = support::fragments();
    let within = |data, total| {
        let limits = SizeLimits { data, total };
        write_rescue_within(
            &source,
            &[&notes, &tasks],
            &source.clock,
            dir.path(),
            limits,
        )
    };
    assert_eq!(
        within(size(HISTORY) - 1, u64::MAX),
        Err(Error::BackupTooLarge)
    );
    assert_eq!(within(u64::MAX, whole - 1), Err(Error::BackupTooLarge));
    assert!(names(dir.path()).is_empty());
    assert!(matches!(
        within(size(HISTORY), whole),
        Ok(RescueOutcome::Made(_))
    ));
}

/// A list too long for the reader's manifest limit is refused before anything is written, not after.
#[test]
fn a_manifest_over_the_readers_limit_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.unread = vec![unread(UnreadReason::Missing); 420_000];
    assert_eq!(write(&source, dir.path()), Err(Error::BackupTooLarge));
    assert!(names(dir.path()).is_empty());
}

/// The fake snapshot itself is no damaged store; `Damaged` is what adds that.
#[test]
fn the_fake_is_sound_by_itself() {
    use meep_core::fragment::Snapshot;
    let (store, _) = support::store(1);
    let inner: FakeSnapshot = store.snapshot();
    assert!(!inner.opened_read_only_for_damage());
    assert!(Damaged::with_notes(1).opened_read_only_for_damage());
}
