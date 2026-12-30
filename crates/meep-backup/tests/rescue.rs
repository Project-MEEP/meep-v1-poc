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
use meep_backup::{
    HistoryKept, RescueOutcome, Rescued, build_archive, read_archive_manifest, verify::verify_file,
    write_rescue,
};
use meep_core::address::Address;
use meep_core::errors::{Cause, Error};
use meep_core::ids::RecordId;
use meep_core::messages::MessageId;
use meep_core::rescue::{Missing, UnreadRecord};
use meep_core::restore::RestoreImport;
use meep_core::testing::{FakeRestoreSink, FakeSnapshot};
use rescue_source::{Damaged, entry};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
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

fn unread_record(address: Option<&str>) -> UnreadRecord {
    UnreadRecord {
        record_id: RecordId::new(),
        address: address.map(|a| Address::parse(a).unwrap()),
    }
}

/// What a rescue that made no new file, or made one, says of itself.
fn rescued(outcome: RescueOutcome) -> Rescued {
    match outcome {
        RescueOutcome::Made(rescued) | RescueOutcome::AlreadyThere(rescued) => rescued,
    }
}

/// The archive `entries`, with the manifest's `files` made to match them.
fn rezip(mut entries: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let files: Vec<Value> = entries
        .iter()
        .filter(|(name, _)| name != "manifest.json")
        .map(|(name, content)| {
            let sha: String = Sha256::digest(content)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            json!({"path": name, "size": content.len(), "sha256": sha})
        })
        .collect();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in &mut entries {
        if name == "manifest.json" {
            let mut manifest: Value = serde_json::from_slice(content).unwrap();
            manifest["files"] = json!(files);
            *content = serde_json::to_vec(&manifest).unwrap();
        }
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// An ordinary backup of two synthetic notes.
fn ordinary() -> Vec<u8> {
    let (store, _) = support::store(2);
    let (notes, tasks) = support::fragments();
    build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap()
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
        [
            MessageId::BackupNotEncryptedWarning,
            MessageId::RescueBackupMade
        ]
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
    assert_eq!(history["too_large"], json!(false));
    assert_eq!(history["entries"], json!([entry(0), entry(2), entry(2)]));
    assert_eq!(history["earlier_archive"], json!([]));
    let marked: Vec<_> = entries
        .iter()
        .filter(|(_, bytes)| String::from_utf8_lossy(bytes).contains("synthetic-old-kind"))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(marked, [HISTORY], "the old log is only there");
}

/// Damage in the history alone is a valid case: nothing is listed. Even then no text claims that the backup is
/// complete, only that Meep knows of nothing. (Break: an empty list refused, or its section left out.)
#[test]
fn damage_in_the_history_alone_lists_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (_, bytes) = made(&Damaged::with_notes(2), dir.path());
    let rescue = support::json(&bytes, "manifest.json")["rescue"].clone();
    assert_eq!(rescue["left_out"], json!([]));
    assert_eq!(
        rescue["warning"],
        json!({"message_id": "restore-rescue-warning", "unreadable": "nothing that Meep knows of"})
    );
    assert!(readme(&bytes).contains("\n- Nothing that Meep knows of.\n"));
}

/// H1: where nothing could say whether records are missing, that is told everywhere, with no count, and
/// nothing reads as if none were. (Break: "not checked" taken for none.)
#[test]
fn records_that_could_not_be_checked_for_are_told() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(2);
    source.unread.missing = Missing::NotChecked;
    let outcome = rescued(write(&source, dir.path()).unwrap());
    assert_eq!(outcome.missing, Missing::NotChecked);
    let phrase = "any other missing records, which Meep could not check";
    assert_eq!(
        outcome.messages[1].args[2],
        ("unreadable", phrase.to_string())
    );
    let bytes = std::fs::read(dir.path().join(NAME)).unwrap();
    let rescue = support::json(&bytes, "manifest.json")["rescue"].clone();
    assert_eq!(
        rescue["left_out"],
        json!([{"reason": "missing-not-checked"}])
    );
    assert_eq!(rescue["warning"]["unreadable"], json!(phrase));
    let text = readme(&bytes);
    assert!(
        text.contains("\n- Perhaps more records: Meep could not check whether any are missing.\n"),
        "{text}"
    );
    assert!(!text.contains("Nothing that Meep knows of"));
}

/// FR-030, FR-038: each thing left out is in the manifest by reason and address, in the read-me, and in what
/// the caller gets, counts included. (Break: the outcome or the read-me silent about one of them.)
#[test]
fn everything_left_out_is_told_in_the_manifest_the_read_me_and_the_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    let lost = unread_record(Some(support::TASKS));
    let id = lost.record_id;
    source.unread.records = vec![lost];
    source.unread.missing = Missing::Counted(2);
    source.unread.damaged_part = true;
    source.old().read_to_end = false;
    source.warnings = vec![(source.ids()[0], "SAMPLE-CONTROL")];
    let outcome = rescued(write(&source, dir.path()).unwrap());
    let bytes = std::fs::read(dir.path().join(NAME)).unwrap();

    assert_eq!(outcome.record_count, 1);
    assert_eq!(outcome.unreadable, 1);
    assert_eq!(outcome.missing, Missing::Counted(2));
    assert!(outcome.damaged_part);
    assert_eq!(outcome.history, HistoryKept::Part);
    assert_eq!(outcome.record_warnings, 1);
    let phrase = "records that could not be read (1), records missing from the data file (2), any records \
                  in the damaged parts, which Meep could not find, part of the old history";
    let made = &outcome.messages[1];
    assert_eq!(made.id, MessageId::RescueBackupMade);
    let names: Vec<_> = made.args.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["count", "time", "unreadable"]);
    assert_eq!(made.args[0].1, "1");
    assert_eq!(made.args[2].1, phrase);

    let rescue = support::json(&bytes, "manifest.json")["rescue"].clone();
    assert_eq!(
        rescue["left_out"],
        json!([
            {"reason": "unreadable", "count": 1,
             "records": [{"record_id": id.to_string(), "address": support::TASKS}]},
            {"reason": "missing", "count": 2},
            {"reason": "damaged-part"},
            {"reason": "history-part"},
        ])
    );
    assert_eq!(
        rescue["warning"],
        json!({"message_id": "restore-rescue-warning", "unreadable": phrase})
    );
    let text = readme(&bytes);
    let listed = format!(
        "are not in it:\n\n- Records that could not be read: 1\n  - {}, record {id}\n\
         - Records missing from the data file: 2\n\
         - Perhaps more records: parts of the data file are damaged, and Meep\n  \
         cannot tell what was in them.\n\
         - Part of your old history: Meep could not read all of it.\n\nYour old history",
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
        json!({"count": 1, "records": [{"record_id": id.to_string(), "rule_id": "SAMPLE-CONTROL"}]})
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
        .map(|id| json!({"record_id": id.to_string(), "address": support::NOTES}))
        .collect();
    assert_eq!(
        manifest["rescue"]["left_out"],
        json!([{"reason": "unreadable", "count": 2, "records": expected}])
    );
    assert_eq!(manifest["rescue"]["record_count"], json!(1));
    assert_eq!(manifest["rescue"]["record_warnings"]["count"], json!(1));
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
    source.unread.missing = Missing::Counted(1);
    let (first, bytes) = made(&source, dir.path());
    for hours in [1, 30] {
        source.taken_later(hours);
        let RescueOutcome::AlreadyThere(there) = write(&source, dir.path()).unwrap() else {
            panic!("already there")
        };
        // The answer is about the file that is there, and as complete as for a new one (H2).
        assert_eq!(there.file_name, first);
        assert_eq!(there.as_of, support::taken_at());
        assert_eq!(
            (there.record_count, there.missing),
            (2, Missing::Counted(1))
        );
        let [told] = there.messages.as_slice() else {
            panic!("{:?}", there.messages)
        };
        assert_eq!(told.id, MessageId::RescueBackupAlreadyThere);
        assert_eq!(
            told.args,
            [
                ("file", first.clone()),
                (
                    "unreadable",
                    "records missing from the data file (1)".to_string()
                ),
            ]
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
    source.unread.damaged_part = true;
    made(&source, dir.path());
    source.taken_later(2);
    source.old().entries.pop();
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

/// Nothing with a finished name is ever deleted or replaced, and nothing at all goes when no backup is made: a
/// file of the new one's own name stops it.
#[test]
fn a_rescue_that_fails_deletes_and_replaces_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let kept = [
        "meep-backup-20260101T000000Z.zip.partial",
        "meep-rescue-backup-20260101T000000Z.zip.partial",
        NAME,
    ];
    for name in kept {
        std::fs::write(dir.path().join(name), b"synthetic").unwrap();
    }
    assert!(matches!(
        write(&Damaged::with_notes(1), dir.path()),
        Err(Error::BackupFailed { .. })
    ));
    assert_eq!(names(dir.path()), kept);
    assert_eq!(std::fs::read(dir.path().join(NAME)).unwrap(), b"synthetic");
}

const LEFTOVER: &str = "meep-rescue-backup-20260101T000000Z.zip.partial";

/// M1: once a good file is in place, or found there, what a stopped backup left cut short is removed, of
/// either kind and by exactly the name Meep gives it. A near name and a folder stay. (Breaks: the sweep left
/// out, run only after a new file, or matching more than its own names.)
#[test]
fn leftovers_that_were_cut_short_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(2);
    let near = "meep-rescue-backup-20260101T000000Z.zip.partial.txt";
    let folder = "meep-rescue-backup-20260102T000000Z.zip.partial";
    std::fs::write(dir.path().join(near), b"synthetic").unwrap();
    std::fs::create_dir(dir.path().join(folder)).unwrap();
    let whole = {
        let elsewhere = tempfile::tempdir().unwrap();
        made(&source, elsewhere.path()).1
    };
    let leave = || {
        std::fs::write(dir.path().join(LEFTOVER), &whole[..whole.len() / 2]).unwrap();
        let ordinary = "meep-backup-20260101T000000Z.zip.partial";
        std::fs::write(dir.path().join(ordinary), b"").unwrap();
    };
    let mut expected = vec![near, folder, NAME];
    expected.sort();
    leave();
    let outcome = rescued(write(&source, dir.path()).unwrap());
    assert_eq!(names(dir.path()), expected);
    assert!(outcome.diagnostics.is_empty());
    leave();
    source.taken_later(1);
    assert!(matches!(
        write(&source, dir.path()),
        Ok(RescueOutcome::AlreadyThere(_))
    ));
    assert_eq!(names(dir.path()), expected);
}

/// M1: a stop just after publishing leaves a second name of a whole backup. It goes, whether the next rescue
/// holds the same or something else, and the backup it names stays.
#[test]
fn a_second_name_of_a_published_backup_is_removed() {
    for changed in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut source = Damaged::with_notes(2);
        let (first, bytes) = made(&source, dir.path());
        std::fs::write(dir.path().join(format!("{first}.partial")), &bytes).unwrap();
        source.taken_later(1);
        source.unread.damaged_part = changed;
        let _ = write(&source, dir.path()).unwrap();
        let left = names(dir.path());
        assert_eq!(left.len(), 1 + usize::from(changed), "{left:?}");
        assert_eq!(std::fs::read(dir.path().join(&first)).unwrap(), bytes);
    }
}

/// A whole leftover that holds something else may be the best copy of a store that is worse now, so it stays
/// and is reported; one that holds the same as the new file goes. (Break: every leftover deleted.)
#[test]
fn a_whole_leftover_is_removed_only_when_the_same_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(3);
    let (_, more) = made(&source, tempfile::tempdir().unwrap().path());
    let ordinary_leftover = "meep-backup-20260101T000000Z.zip.partial";
    std::fs::write(dir.path().join(LEFTOVER), &more).unwrap();
    std::fs::write(dir.path().join(ordinary_leftover), ordinary()).unwrap();
    let lost = source.ids()[0];
    source.inner.set_unreadable(lost);
    let outcome = rescued(write(&source, dir.path()).unwrap());
    assert_eq!(names(dir.path()), [ordinary_leftover, LEFTOVER, NAME]);
    assert_eq!(
        outcome.diagnostics,
        [meep_backup::codes::BACKUP_STALE_PARTIAL_KEPT]
    );

    let dir = tempfile::tempdir().unwrap();
    let source = Damaged::with_notes(3);
    let (_, same) = made(&source, tempfile::tempdir().unwrap().path());
    std::fs::write(dir.path().join(LEFTOVER), &same).unwrap();
    // Another store's ids would make other content, so the same source writes both.
    made(&source, dir.path());
    assert_eq!(names(dir.path()), [NAME]);
}

/// Damage is no proof that a leftover was cut short: a whole one with only its manifest spoilt, or a double with
/// spoilt data, stays byte for byte and is reported. (Breaks: a manifest that does not read taken as proof; a
/// double believed by its manifest.)
#[test]
fn a_damaged_leftover_is_kept() {
    let mut source = Damaged::with_notes(2);
    let (_, double) = made(&source, tempfile::tempdir().unwrap().path());
    source.taken_later(1);
    for (name, whole, part) in [
        (
            "meep-backup-20260101T000000Z.zip.partial",
            ordinary(),
            "manifest.json",
        ),
        (LEFTOVER, double.clone(), "manifest.json"),
        (LEFTOVER, double, "data/sample-notes.json"),
    ] {
        let mut spoilt = whole;
        // Past the entry's name in its own header, so in its content.
        let at = find(&spoilt, part.as_bytes()) + part.len() + 10;
        spoilt[at] ^= 0xff;
        let reads = read_archive_manifest(&spoilt).is_ok();
        assert_eq!(reads, part != "manifest.json");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(name), &spoilt).unwrap();
        let outcome = rescued(write(&source, dir.path()).unwrap());
        assert_eq!(names(dir.path()).len(), 2, "{name}, {part}");
        assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), spoilt);
        assert_eq!(
            outcome.diagnostics,
            [meep_backup::codes::BACKUP_STALE_PARTIAL_KEPT],
            "{name}, {part}"
        );
    }
}

/// The backup is not encrypted, so on a platform with modes only its owner may read it.
#[cfg(unix)]
#[test]
fn only_the_owner_may_read_a_rescue_backup() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (name, _) = made(&Damaged::with_notes(1), dir.path());
    let mode = std::fs::metadata(dir.path().join(name)).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
}

/// The old history may be as large as data: past the 1 MiB other files have, a rescue still verifies.
/// (Break: `unverified-history/` with the limit of other files.)
#[test]
fn a_history_past_one_mebibyte_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.old().entries = (0..5000).map(entry).collect();
    let (name, bytes) = made(&source, dir.path());
    let manifest = read_archive_manifest(&bytes).unwrap();
    let history = manifest.files.iter().find(|f| f.path == HISTORY).unwrap();
    assert!(history.size > 1024 * 1024, "{}", history.size);
    let (notes, tasks) = support::fragments();
    assert!(verify_file(&dir.path().join(name), &[&notes, &tasks]).is_ok());
}

/// M2: a very long list never stops a rescue. The lists name as many as fit, the counts are the true totals,
/// and the read-me names the first 100 and counts the rest. (Breaks: a list with no end, which passes the
/// reader's limit; a total counted after the cut.)
#[test]
fn very_long_lists_are_cut_and_counted() {
    const MANY: usize = 150_000;
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    let id = source.ids()[0];
    source.unread.records = (0..MANY).map(|_| unread_record(None)).collect();
    source.unread.missing = Missing::Counted(420_000);
    source.warnings = vec![(id, "SAMPLE-CONTROL"); MANY];
    let outcome = rescued(write(&source, dir.path()).unwrap());
    assert_eq!(outcome.unreadable, 150_000);
    assert_eq!(outcome.record_warnings, 150_000);
    let bytes = std::fs::read(dir.path().join(NAME)).unwrap();
    let rescue = support::json(&bytes, "manifest.json")["rescue"].clone();
    for (list, records) in [
        ("unread", &rescue["left_out"][0]),
        ("warnings", &rescue["record_warnings"]),
    ] {
        assert_eq!(records["count"], json!(150_000), "{list}");
        let named = records["records"].as_array().unwrap().len();
        assert!((10_000..MANY).contains(&named), "{list}: {named}");
    }
    assert_eq!(
        rescue["left_out"][1],
        json!({"reason": "missing", "count": 420_000})
    );
    let text = readme(&bytes);
    assert!(text.contains("- Records that could not be read: 150000\n"));
    assert_eq!(text.matches("\n  - record ").count(), 100);
    assert!(text.contains("\n  - and 149900 more; manifest.json names as many as fit\n"));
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
    source.unread.records = vec![unread_record(Some(support::NOTES)), unread_record(None)];
    source.unread.missing = Missing::Counted(1);
    source.warnings = vec![(source.ids()[0], "SAMPLE-CONTROL")];
    let (_, bytes) = made(&source, dir.path());
    let schema = support::json(&bytes, "schema/manifest.schema.json");
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let mut manifest = support::json(&bytes, "manifest.json");
    assert!(validator.is_valid(&manifest));
    manifest.as_object_mut().unwrap().remove("rescue");
    assert!(!validator.is_valid(&manifest), "the section is required");
}

/// An ordinary backup's manifest schema does not speak of a rescue: it is what it was before rescue backups.
#[test]
fn an_ordinary_backups_schema_does_not_mention_a_rescue() {
    let schema = support::json(&ordinary(), "schema/manifest.schema.json");
    assert!(schema["properties"].get("rescue").is_none());
    assert!(schema["$defs"].get("Rescue").is_none());
}

/// FR-031: old history in an ordinary backup is named and refused as well, never passed over. (Break: it is
/// reported only for the rescue kind.)
#[test]
fn old_history_in_an_ordinary_backup_is_refused_by_name() {
    let mut entries = support::entries(&ordinary());
    entries.push((HISTORY.to_string(), b"{}".to_vec()));
    let (notes, tasks) = support::fragments();
    let checked = check_backup(&mut Cursor::new(rezip(entries)), &[&notes, &tasks]).unwrap();
    let Checked::Refused(report) = checked else {
        panic!("refused")
    };
    let found: Vec<_> = report
        .groups
        .iter()
        .flat_map(|(_, problems)| problems)
        .map(|p| (p.rule_id.as_str(), p.location.as_str()))
        .collect();
    assert_eq!(found, [(RESCUE_UNSUPPORTED, HISTORY)]);
}

/// FR-031: a rescue backup without its history file is damaged; with it, the same archive is not. (Break: the
/// check left out.)
#[test]
fn a_rescue_backup_without_its_history_file_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let (_, bytes) = made(&Damaged::with_notes(1), dir.path());
    let (notes, tasks) = support::fragments();
    let check = |entries| check_backup(&mut Cursor::new(rezip(entries)), &[&notes, &tasks]);
    let mut entries = support::entries(&bytes);
    assert!(matches!(check(entries.clone()), Ok(Checked::Refused(_))));
    entries.retain(|(name, _)| name != HISTORY);
    assert_eq!(check(entries), Err(Error::BackupDamaged));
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

/// M3: a history that does not fit is left out, and told, and the records are written all the same: over the
/// limit for one part, over the limit for the whole, and never read by the source because of its size. At the
/// limits it is kept. (Breaks: the rescue refused; the history left out in silence.)
#[cfg(feature = "failpoints")]
#[test]
fn a_history_too_large_never_stops_the_records() {
    use meep_backup::{SizeLimits, write_rescue_within};
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(1);
    source.old().entries = (0..50).map(entry).collect();
    let (_, bytes) = made(&source, dir.path());
    let entries = support::entries(&bytes);
    let size = |wanted: &str| {
        let (_, content) = entries.iter().find(|(n, _)| n == wanted).unwrap();
        content.len() as u64
    };
    assert!(size(HISTORY) > size("data/sample-notes.json"));
    let whole: u64 = entries.iter().map(|(_, c)| c.len() as u64).sum();
    let (notes, tasks) = support::fragments();
    let within = |source: &Damaged, data, total| {
        let dir = tempfile::tempdir().unwrap();
        let limits = SizeLimits { data, total };
        let fragments: [&dyn meep_core::fragment::BackupFragment; 2] = [&notes, &tasks];
        let outcome = write_rescue_within(source, &fragments, &source.clock, dir.path(), limits);
        let file = std::fs::read(dir.path().join(NAME)).ok();
        (outcome.map(rescued), file)
    };
    let (kept, _) = within(&source, size(HISTORY), whole);
    assert_eq!(kept.unwrap().history, HistoryKept::Whole);

    let mut never_read = Damaged::with_notes(1);
    never_read.history = meep_core::rescue::OldHistory::TooLarge;
    for (what, (outcome, file)) in [
        ("one part", within(&source, size(HISTORY) - 1, u64::MAX)),
        ("the whole", within(&source, u64::MAX, whole - 1)),
        ("the source", within(&never_read, u64::MAX, u64::MAX)),
    ] {
        let outcome = outcome.unwrap();
        assert_eq!(outcome.history, HistoryKept::TooLarge, "{what}");
        assert_eq!(outcome.record_count, 1, "{what}");
        let bytes = file.unwrap();
        let history = support::json(&bytes, HISTORY);
        assert_eq!(history["too_large"], json!(true), "{what}");
        assert_eq!(history["read_to_end"], json!(false), "{what}");
        assert_eq!(history["entries"], json!([]), "{what}");
        assert_eq!(
            support::json(&bytes, "manifest.json")["rescue"]["left_out"],
            json!([{"reason": "history-too-large"}]),
            "{what}"
        );
        let line = "\n- Your old history: it is too large for a backup, so the file named\n  below \
                    holds none of it.\n";
        assert!(readme(&bytes).contains(line), "{what}");
    }
}

/// Records over the limit themselves are refused before anything is written, as for an ordinary backup.
#[cfg(feature = "failpoints")]
#[test]
fn records_over_the_limit_write_nothing() {
    use meep_backup::{SizeLimits, write_rescue_within};
    let dir = tempfile::tempdir().unwrap();
    let source = Damaged::with_notes(20);
    let (notes, tasks) = support::fragments();
    let limits = SizeLimits {
        data: 1000,
        total: u64::MAX,
    };
    let fragments: [&dyn meep_core::fragment::BackupFragment; 2] = [&notes, &tasks];
    let result = write_rescue_within(&source, &fragments, &source.clock, dir.path(), limits);
    assert_eq!(result, Err(Error::BackupTooLarge));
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
