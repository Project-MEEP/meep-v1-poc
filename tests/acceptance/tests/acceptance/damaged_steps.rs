//! Steps of `damaged_store.feature` (spec 002 T108; Story 5 scenarios 8, 9, 10 and 14; quickstart 21 to
//! 23): a damaged store opened for viewing, a rescue backup made from it, its read-me and manifest, and
//! its restore into an empty store. The shared helpers are those of `backup_steps`.

use super::backup_steps::{
    BOTH, Outcome, SAMPLE_NOTES, Target, all, backup_folder, manifest, member_of, message_ids,
    preview_of, preview_report, read_me_of, restored, text_of, with_installed,
};
use super::{Computer, clock, files_but_the_lock, outside_meep};
use cucumber::{then, when};
use meep_backup::manifest::Kind;
use meep_backup::restore_check::Checked;
use meep_backup::{RescueOutcome, Rescued, read_archive_manifest, write_rescue};
use meep_core::clock::Clock;
use meep_core::detail::DetailValue;
use meep_core::fragment::Snapshot;
use meep_core::messages::MessageId;
use meep_core::ports::Provenance;
use meep_core::rescue::OLD_HISTORY_LIMIT;
use meep_storage::damaged::{Session, Unlock, View, view_fixture};
use meep_storage::startup::{self, FolderOutcome};

#[when("a note is damaged outside Meep")]
fn a_note_is_damaged(computer: &mut Computer) {
    let id = computer
        .backup
        .first_note
        .clone()
        .expect("the first note's id");
    outside_meep(computer, |mut outside| {
        outside.damage_record(&id).expect("the note is damaged");
    });
}

#[when("the owner opens the damaged store for viewing")]
fn open_damaged_store(computer: &mut Computer) {
    assert!(
        computer.records.is_none() && computer.running.is_none(),
        "Meep has stopped"
    );
    computer.backup.originals = files_but_the_lock(&computer.dir());
    let FolderOutcome::Locked(folder) = startup::try_lock(&computer.dir()).expect("lock") else {
        panic!("the store is held")
    };
    match view_fixture(folder, Unlock::Keychain(&computer.keys), |_| Vec::new()) {
        Ok(View::Damaged(session)) => computer.backup.session = Some(session),
        Ok(View::Healthy) => panic!("the store was healthy"),
        Ok(View::Unreadable(_)) => panic!("the store could not be read at all"),
        Err(refusal) => panic!("the store was refused: {refusal:?}"),
    }
}

fn session(computer: &Computer) -> &Session {
    computer
        .backup
        .session
        .as_ref()
        .expect("a damaged store open for viewing")
}

#[then("the owner is warned that Meep opened what it could and that changes cannot be made")]
fn warned_read_only(computer: &mut Computer) {
    let messages = session(computer).messages();
    assert!(!messages.is_empty(), "a warning is shown");
    let ids = message_ids(&messages);
    assert!(
        ids.contains(&MessageId::StoreDamagedReadonlyInterim)
            || ids.contains(&MessageId::StoreDamagedReadonly)
            || ids.contains(&MessageId::HistoryDoesNotVerify),
        "{ids:?}"
    );
}

#[then("every change is refused as read-only")]
fn every_change_refused(computer: &mut Computer) {
    let session = session(computer);
    let saved = session.save(
        SAMPLE_NOTES,
        b"synthetic".to_vec(),
        Provenance::Entered,
        Vec::new(),
    );
    assert_eq!(saved.err(), Some(meep_core::errors::Error::StoreReadOnly));
    let id = session
        .list(None)
        .expect("list")
        .first()
        .expect("a record reads")
        .id;
    assert_eq!(
        session.delete(id, Vec::new()),
        Err(meep_core::errors::Error::StoreReadOnly)
    );
}

#[when("the damaged store is closed")]
fn close_damaged_store(computer: &mut Computer) {
    let session = computer
        .backup
        .session
        .take()
        .expect("a damaged store open for viewing");
    (*session)
        .close()
        .expect("the working copy is removed and the original checked");
}

#[then("the store's files are byte for byte what they were before it was opened")]
fn originals_unchanged(computer: &mut Computer) {
    assert_eq!(
        files_but_the_lock(&computer.dir()),
        computer.backup.originals
    );
    let left: Vec<_> = std::fs::read_dir(computer.dir())
        .expect("store folder")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_dir())
        .collect();
    assert!(left.is_empty(), "no working copy remains: {left:?}");
}

#[when("the owner makes a rescue backup")]
fn make_rescue_backup(computer: &mut Computer) {
    let folder = backup_folder(computer).to_path_buf();
    let session = computer
        .backup
        .session
        .take()
        .expect("a damaged store open for viewing");
    let outcome = {
        let source = session
            .rescue_source(&clock())
            .expect("what can be rescued");
        with_installed(&BOTH, |fragments| {
            write_rescue(&source, fragments, &clock(), &folder)
        })
        .expect("the rescue backup")
    };
    let readable = session.list(None).expect("list").len();
    (*session)
        .close()
        .expect("the working copy is removed and the original checked");
    let RescueOutcome::Made(rescued) = outcome else {
        panic!("a new rescue backup was made")
    };
    let file = folder.join(&rescued.file_name);
    let bytes = std::fs::read(&file).expect("the rescue backup file");
    computer.backup.manifest = Some(read_archive_manifest(&bytes).expect("a manifest"));
    computer.backup.file = Some(file);
    computer.backup.rescued = Some((rescued, readable));
}

fn rescued(computer: &Computer) -> &(Rescued, usize) {
    computer.backup.rescued.as_ref().expect("a rescue backup")
}

#[then("the rescue backup is labeled as coming from a damaged store")]
fn rescue_is_labeled(computer: &mut Computer) {
    let manifest = manifest(computer);
    assert_eq!(manifest.kind, Kind::RescueBackup);
    let rescue = manifest.rescue.as_ref().expect("the rescue section");
    assert_eq!(
        rescue.warning.message_id,
        MessageId::RestoreRescueWarning.as_str()
    );
    let messages = &rescued(computer).0.messages;
    assert!(message_ids(messages).contains(&MessageId::RescueBackupMade));
}

#[then(expr = "the rescue backup holds all {int} records")]
fn rescue_holds_all(computer: &mut Computer, count: u64) {
    let manifest = manifest(computer);
    let held: u64 = manifest.features.iter().map(|f| f.record_count).sum();
    assert_eq!(held, count);
    let rescue = manifest.rescue.as_ref().expect("rescue");
    assert_eq!(rescue.record_count, count);
    assert_eq!(rescued(computer).0.record_count, count);
}

#[then(expr = "the rescue backup holds {int} records and lists the damaged note as unreadable")]
fn rescue_holds_the_readable(computer: &mut Computer, count: u64) {
    let manifest = manifest(computer);
    let held: u64 = manifest.features.iter().map(|f| f.record_count).sum();
    assert_eq!(held, count, "every record that reads is in it");
    assert_eq!(rescued(computer).0.record_count, count);
    assert_left_out_is_the_damaged_note(computer);
}

fn assert_left_out_is_the_damaged_note(computer: &Computer) {
    let damaged = computer.backup.first_note.as_deref().expect("the note");
    let rescue = manifest(computer)
        .rescue
        .as_ref()
        .expect("the rescue section");
    let [left_out] = rescue.left_out.as_slice() else {
        panic!("one reason for leaving out: {:?}", rescue.left_out)
    };
    assert_eq!(left_out.reason, "unreadable");
    assert_eq!(left_out.count, Some(1));
    let named: Vec<&str> = left_out
        .records
        .iter()
        .map(|r| r.record_id.as_str())
        .collect();
    assert_eq!(named, [damaged], "the record that did not read is named");
}

#[then("the damaged store lists the same records the rescue backup holds")]
fn listing_matches_the_backup(computer: &mut Computer) {
    let (made, readable) = rescued(computer);
    assert_eq!(u64::try_from(*readable).unwrap(), made.record_count);
    assert_eq!(
        *readable,
        computer.backup.saved - 1,
        "all but the damaged note"
    );
}

#[then("the rescue backup's own part lists the damaged note as unreadable")]
fn rescue_lists_left_out(computer: &mut Computer) {
    assert_left_out_is_the_damaged_note(computer);
}

#[then(
    "the read-me in the rescue backup repeats what could not be read and keeps the old history apart"
)]
fn rescue_readme_repeats(computer: &mut Computer) {
    let damaged = computer.backup.first_note.clone().expect("the note");
    let text = read_me_of(computer);
    assert!(text.contains("What could not be read"), "{text}");
    // The read-me's own lines (crates/meep-backup/src/rescue_text.rs): the count, then each record.
    assert!(
        text.contains("- Records that could not be read: 1"),
        "{text}"
    );
    assert!(
        text.contains(&format!("  - {SAMPLE_NOTES}, record {damaged}")),
        "{text}"
    );
    assert!(text.contains("unverified archive"), "{text}");
    let paths: Vec<&str> = manifest(computer)
        .files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert!(
        paths.contains(&"unverified-history/change-log.json"),
        "the old history is an unverified archive"
    );
    let history = member_of(
        &super::backup_steps::file_bytes(computer),
        "unverified-history/change-log.json",
    );
    assert!(!history.is_empty());
}

#[when("the rescue backup is restored into an empty store")]
fn rescue_restored_into_empty(computer: &mut Computer) {
    super::backup_steps::restored_into_empty(computer);
}

#[when("the owner previews the rescue backup in an empty store")]
fn preview_rescue_in_empty(computer: &mut Computer) {
    let file = computer.backup.file.clone().expect("a backup file");
    let target = computer.backup.target.get_or_insert_with(Target::new);
    let records = target.records.as_ref().expect("the empty store");
    computer.backup.preview = Some(preview_of(records, &file, &BOTH));
}

#[then(
    "the preview says it is a rescue backup from a damaged store and lists what could not be read"
)]
fn preview_repeats_warning(computer: &mut Computer) {
    let preview = preview_report(computer);
    assert_eq!(preview.checked, Checked::Ready);
    let report = preview
        .rescue
        .as_ref()
        .expect("a rescue backup is known as one");
    let message = report.message();
    assert_eq!(message.id, MessageId::RestoreRescueWarning);
    let unreadable = super::backup_steps::arg(&message, "unreadable");
    let listed = &manifest(computer)
        .rescue
        .as_ref()
        .expect("the rescue section")
        .warning
        .unreadable;
    assert!(!unreadable.is_empty());
    assert_eq!(unreadable, listed.as_str(), "the backup's own list");
    let text = text_of(&message);
    assert!(
        text.contains("rescue backup from a damaged store"),
        "{text}"
    );
    assert!(text.contains(unreadable), "{text}");
}

#[then("the restore repeats the same warning before and after the key is typed back")]
fn restore_repeats_warning(computer: &mut Computer) {
    let attempt = computer.backup.attempt.as_ref().expect("a restore");
    let Outcome::Restored {
        rescue_before,
        rescue_after,
        ..
    } = &attempt.result
    else {
        panic!("the restore was refused")
    };
    let before = rescue_before.as_ref().expect("the notice before the key");
    let after = rescue_after
        .as_ref()
        .expect("the notice of the finished restore");
    assert_eq!(before.warning.id, MessageId::RestoreRescueWarning);
    assert_eq!(Some(&before.warning), attempt.preview_warning.as_ref());
    assert_eq!(after, before, "the same notice after the key is typed back");
}

#[then("the restored store verifies and holds every record the rescue backup held")]
fn restored_store_verifies(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    assert!(
        records.verify().is_ok(),
        "the restored store's history verifies"
    );
    assert_eq!(
        u64::try_from(all(records).len()).unwrap(),
        rescued(computer).0.record_count
    );
}

#[then(
    "its history starts new with an entry \"restored_from_rescue_backup\" dated the day of the restore"
)]
fn history_starts_new(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    let log = records.read_log(0..u64::MAX);
    let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
    // The chain opens with the store's own first entry; the restore's entry is the first one after it.
    assert_eq!(kinds.first(), Some(&"store_created"), "{kinds:?}");
    assert_eq!(
        kinds.get(1),
        Some(&"restored_from_rescue_backup"),
        "{kinds:?}"
    );
    assert!(
        log[1]
            .details
            .contains(&DetailValue::Date(clock().now().date())),
        "{:?}",
        log[1].details
    );
    assert!(
        !kinds.contains(&"record_created"),
        "no entry of the old history is in the live one: {kinds:?}"
    );
}

#[then("the old history is kept apart as an unverified archive")]
fn old_history_is_archived(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    let snapshot = records.snapshot().expect("snapshot");
    let kept = snapshot
        .old_archive(OLD_HISTORY_LIMIT)
        .expect("the archive reads")
        .expect("the old history is kept");
    assert_eq!(kept.archive.imports.len(), 1);
    assert!(!kept.archive.entries.is_empty());
}
