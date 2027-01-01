//! Writing an owner backup (spec 002 T084, T091; FR-023, FR-041 to FR-044, FOUND-06; owner
//! decisions D97-A, D98-A, D103-A, D144-A, D145-C, D146-A, D147; WDP-7b 7b2b Revision 1). The
//! failpoint cases are in `write_failpoints.rs`. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::codes;
use meep_backup::verify::verify_file;
use meep_backup::{BackupOutcome, write_backup};
use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::Snapshot;
use meep_core::messages::MessageId;
use meep_core::ports::{BackupLedger, ChangeLog, KeyCustody, Provenance, RecordStore};
use meep_core::testing::FakeStore;
use std::cell::Cell;
use std::path::Path;
use time::{OffsetDateTime, UtcOffset};

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn backup(store: &FakeStore, clock: &dyn Clock, dir: &Path) -> Result<BackupOutcome, Error> {
    let (notes, tasks) = support::fragments();
    let snapshot = store.snapshot();
    write_backup(&snapshot, &[&notes, &tasks], store, clock, dir)
}

fn ids(outcome: &BackupOutcome) -> Vec<MessageId> {
    outcome.messages.iter().map(|m| m.id).collect()
}

/// A ledger that delegates to the fake store, but can fail either step, and records whether the
/// final file existed when `record_backup` ran.
struct Ledger<'a> {
    store: &'a FakeStore,
    dir: &'a Path,
    fail_record: bool,
    fail_changed: bool,
    file_there_when_recorded: Cell<Option<bool>>,
}

impl<'a> Ledger<'a> {
    fn new(store: &'a FakeStore, dir: &'a Path) -> Self {
        Ledger {
            store,
            dir,
            fail_record: false,
            fail_changed: false,
            file_there_when_recorded: Cell::new(None),
        }
    }
}

impl BackupLedger for Ledger<'_> {
    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error> {
        let final_named = names(self.dir)
            .iter()
            .any(|n| n.starts_with("meep-backup-") && n.ends_with(".zip"));
        self.file_there_when_recorded.set(Some(final_named));
        if self.fail_record {
            return Err(Error::StoreFailed { cause: Cause::None });
        }
        self.store.record_backup(as_of, record_count)
    }

    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error> {
        if self.fail_changed {
            return Err(Error::StoreFailed { cause: Cause::None });
        }
        self.store.changed_after(snapshot_seq, own)
    }

    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
        self.store.last_successful_backup()
    }
}

/// T084, FR-043: the backup is written, verified and named; only the final name is left, and it
/// reads back and matches its manifest.
#[test]
fn a_backup_is_written_verified_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(2);
    support::save(&store, support::TASKS, "synthetic task");
    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
    assert_eq!(outcome.file_name, "meep-backup-20261122T080000Z.zip");
    assert_eq!(names(dir.path()), std::slice::from_ref(&outcome.file_name));
    assert_eq!(outcome.record_count, 3);
    assert_eq!(outcome.key_destroyed_skipped, 0);
    assert!(outcome.diagnostics.is_empty());
    let (notes, tasks) = support::fragments();
    let manifest = verify_file(&dir.path().join(&outcome.file_name), &[&notes, &tasks]).unwrap();
    assert_eq!(manifest.as_of, "2026-11-22T08:00:00Z");
}

/// FR-043, WDP-7c Revision 3 N1 (break: the folder flush after publishing skipped, as it was on
/// Windows): the final name is flushed into its folder.
#[test]
fn the_final_name_is_flushed_into_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    meep_durable::probe::take();
    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
    let flushes = meep_durable::probe::take_for(dir.path());
    assert!(
        flushes
            .iter()
            .any(|names| names.contains(&outcome.file_name)),
        "a flush of the folder holds the final name: {flushes:?}"
    );
}

/// Review of #140, N3 (break: the flush result ignored): when the folder cannot be flushed after the final
/// name is made, the backup still counts as made and says so: `E-BACKUP-FLUSH-UNCONFIRMED`, and the partial
/// name is kept rather than removed before the final name is durable.
#[test]
fn an_unconfirmed_flush_is_reported_and_the_backup_still_counts() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    meep_durable::probe::fail_next_sync(dir.path());
    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
    assert!(
        outcome
            .diagnostics
            .contains(&codes::BACKUP_FLUSH_UNCONFIRMED),
        "{:?}",
        outcome.diagnostics
    );
    assert!(dir.path().join(&outcome.file_name).exists());
}

/// FR-044, D97-A: the backup is recorded only after the file has its final name.
#[test]
fn the_backup_is_recorded_only_after_the_file_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let ledger = Ledger::new(&store, dir.path());
    write_backup(
        &store.snapshot(),
        &[&notes, &tasks],
        &ledger,
        clock.as_ref(),
        dir.path(),
    )
    .unwrap();
    assert_eq!(ledger.file_there_when_recorded.get(), Some(true));
    assert_eq!(
        store.last_successful_backup().unwrap(),
        Some(support::taken_at())
    );
}

/// FR-043, review item 3 (break: `rename` in place of `hard_link`): a file already holding the
/// final name is never replaced; the backup fails and leaves nothing of its own.
#[test]
fn an_existing_final_name_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let planted = dir.path().join("meep-backup-20261122T080000Z.zip");
    std::fs::write(&planted, b"an earlier synthetic file").unwrap();
    let result = backup(&store, clock.as_ref(), dir.path());
    assert!(matches!(result, Err(Error::BackupFailed { .. })));
    assert_eq!(
        std::fs::read(&planted).unwrap(),
        b"an earlier synthetic file"
    );
    assert_eq!(names(dir.path()), ["meep-backup-20261122T080000Z.zip"]);
    assert_eq!(store.last_successful_backup().unwrap(), None);
}

/// -05:00 from April to October and -06:00 otherwise.
fn two_seasons(t: OffsetDateTime) -> UtcOffset {
    let summer = (4..=10).contains(&u8::from(t.month()));
    UtcOffset::from_hms(if summer { -5 } else { -6 }, 0, 0).unwrap()
}

/// FR-023, FR-043, D144-A: the warning, then `backup-made` with the local time at `as_of`, the
/// offset in force then (summer here), and nothing else when no change came after.
#[test]
fn the_outcome_lists_the_warning_then_backup_made_with_the_local_time() {
    let dir = tempfile::tempdir().unwrap();
    let july = parse_rfc3339("2026-07-06T14:30:00Z").unwrap();
    let clock = std::sync::Arc::new(FixedClock::with_zone(july, two_seasons));
    let store = FakeStore::new(clock.clone());
    store
        .register_address(meep_core::address::Address::parse(support::NOTES).unwrap())
        .unwrap();
    support::save(&store, support::NOTES, "synthetic note");
    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
    assert_eq!(
        ids(&outcome),
        [MessageId::BackupNotEncryptedWarning, MessageId::BackupMade]
    );
    assert_eq!(
        outcome.messages[1].args,
        vec![("time", "6 July 2026, 09:30".to_string())]
    );
}

/// FR-042, SC-016: the changes-after pair appears exactly when a change came after `as_of`.
#[test]
fn backup_changes_after_appears_exactly_when_a_later_change_exists() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let snapshot = store.snapshot();
    support::save(&store, support::NOTES, "saved after the snapshot");
    let outcome = write_backup(
        &snapshot,
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir.path(),
    )
    .unwrap();
    assert_eq!(
        ids(&outcome),
        [
            MessageId::BackupNotEncryptedWarning,
            MessageId::BackupMade,
            MessageId::BackupChangesAfter,
            MessageId::BackupMakeAnother
        ]
    );
    assert_eq!(outcome.messages[2].args, outcome.messages[1].args);
}

/// F9: "after" is decided by sequence number, not by clock; a clock stepped back between the
/// snapshot and a save still shows the later change.
#[test]
fn a_clock_stepped_back_still_shows_the_later_change() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let snapshot = store.snapshot();
    clock.set(parse_rfc3339("2026-01-01T00:00:00Z").unwrap());
    support::save(&store, support::NOTES, "saved under an earlier clock");
    let outcome = write_backup(
        &snapshot,
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir.path(),
    )
    .unwrap();
    assert!(ids(&outcome).contains(&MessageId::BackupChangesAfter));
}

/// D98-A, F11: recording fails after the file is in place; the backup counts as made, with the
/// success messages, the older last-backup time, and the code.
#[test]
fn a_failed_record_still_counts_as_made() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let mut ledger = Ledger::new(&store, dir.path());
    ledger.fail_record = true;
    let outcome = write_backup(
        &store.snapshot(),
        &[&notes, &tasks],
        &ledger,
        clock.as_ref(),
        dir.path(),
    )
    .unwrap();
    assert_eq!(names(dir.path()), std::slice::from_ref(&outcome.file_name));
    assert_eq!(outcome.diagnostics, [codes::BACKUP_RECORD_FAILED]);
    assert_eq!(
        ids(&outcome)[..2],
        [MessageId::BackupNotEncryptedWarning, MessageId::BackupMade]
    );
    assert_eq!(store.last_successful_backup().unwrap(), None);
}

/// Review item 5 (break: step 7 treats an error as "no change"): when a later change cannot be
/// ruled out, the changes-after pair is shown and the code is reported.
#[test]
fn an_unknown_later_change_shows_the_pair() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let mut ledger = Ledger::new(&store, dir.path());
    ledger.fail_changed = true;
    let outcome = write_backup(
        &store.snapshot(),
        &[&notes, &tasks],
        &ledger,
        clock.as_ref(),
        dir.path(),
    )
    .unwrap();
    assert!(ids(&outcome).contains(&MessageId::BackupChangesAfter));
    assert_eq!(outcome.diagnostics, [codes::BACKUP_CHANGES_UNKNOWN]);
}

/// D145-C (break: the `left_out` check removed): a snapshot that left rows out is refused with
/// their count, and nothing is written.
#[test]
fn a_snapshot_that_left_records_out_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let mut snapshot = store.snapshot();
    let id = snapshot.list(None)[0].id;
    snapshot.leave_out(id);
    let result = write_backup(
        &snapshot,
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir.path(),
    );
    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 1 }));
    assert!(names(dir.path()).is_empty());
    assert_eq!(store.last_successful_backup().unwrap(), None);
}

/// D145-C, review N4 (break: the `Unreadable` mapping removed): a record that fails to read
/// while the backup is written refuses it too, and is counted.
#[test]
fn a_record_that_cannot_be_read_refuses_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    store
        .save(
            support::NOTES,
            vec![0xff, 0xfe],
            Provenance::Entered,
            vec![],
        )
        .unwrap();
    let result = backup(&store, clock.as_ref(), dir.path());
    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 1 }));
    assert!(names(dir.path()).is_empty());
}

/// D152 B (owner: "A silent skip hides data loss and that is NOT ok"): a record whose key alone was
/// destroyed is damage, so the backup is refused with it in the count (D145-C) and no file is made.
/// This replaces D147's skip on purpose.
#[test]
fn a_destroyed_key_is_damage_and_refuses_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(2);
    let gone = store.list(None)[0].id;
    store.destroy_record_key(gone).unwrap();
    assert_eq!(
        backup(&store, clock.as_ref(), dir.path()),
        Err(Error::BackupRecordsLeftOut { count: 1 })
    );
    assert!(names(dir.path()).is_empty());
}

/// D103-A, F12 (break: a prefix match, or the cleanup not run): exactly the partial names Meep
/// makes are removed, and nothing else.
#[test]
fn only_exact_stale_partials_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let keep = [
        "meep-backup-20250101T000000Z.zip.partial.x",
        "meep-backup-20250101T000000Z.zip",
        "notes.txt",
        "meep-backup-2025010T000000Z.zip.partial",
        "meep-backup-20250101T0000000Z.zip.partial",
        "old-meep-backup-20250101T000000Z.zip.partial",
        "MEEP-BACKUP-20250101T000000Z.ZIP.PARTIAL",
    ];
    for name in keep
        .iter()
        .chain(["meep-backup-20250101T000000Z.zip.partial"].iter())
    {
        std::fs::write(dir.path().join(name), b"synthetic").unwrap();
    }
    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
    let mut expected: Vec<String> = keep.iter().map(|s| s.to_string()).collect();
    expected.push(outcome.file_name.clone());
    expected.sort();
    assert_eq!(names(dir.path()), expected);
}

/// D103-A: a partial file that a finished backup's name leads to may be the only copy, so it is kept and
/// reported, whether the link leads there by itself or through another one. The others still go.
#[cfg(unix)]
#[test]
fn a_partial_file_that_a_finished_name_leads_to_is_kept() {
    use std::os::unix::fs::symlink;
    let linked = "meep-backup-20250101T000000Z.zip.partial";
    let stale = "meep-backup-20250102T000000Z.zip.partial";
    for (finished, leads_to) in [
        ("meep-backup-20250101T000000Z.zip", linked),
        ("meep-backup-20250101T000000Z.zip", "another-link"),
        ("meep-rescue-backup-20250101T000000Z-2.zip", linked),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (store, clock) = support::store(1);
        std::fs::write(dir.path().join(linked), b"synthetic, the only copy").unwrap();
        std::fs::write(dir.path().join(stale), b"synthetic").unwrap();
        symlink(dir.path().join(linked), dir.path().join("another-link")).unwrap();
        let named = dir.path().join(finished);
        symlink(leads_to, &named).unwrap();

        let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
        let kept = std::fs::read(&named).unwrap();
        assert_eq!(kept, b"synthetic, the only copy", "{finished} {leads_to}");
        assert!(!dir.path().join(stale).exists(), "{finished} {leads_to}");
        assert_eq!(outcome.diagnostics, [codes::BACKUP_STALE_PARTIAL_KEPT]);
    }
}

/// D103-A: a finished backup's name that leads nowhere holds no partial file back. When it cannot be told where
/// one leads, as in a circle of links, every partial file is kept.
#[cfg(unix)]
#[test]
fn a_finished_name_keeps_partial_files_only_where_it_may_lead_to_one() {
    let finished = "meep-backup-20250101T000000Z.zip";
    for (leads_to, kept) in [("nothing-there", false), (finished, true)] {
        let dir = tempfile::tempdir().unwrap();
        let (store, clock) = support::store(1);
        let partial = dir.path().join("meep-backup-20250102T000000Z.zip.partial");
        std::fs::write(&partial, b"synthetic").unwrap();
        std::os::unix::fs::symlink(leads_to, dir.path().join(finished)).unwrap();

        let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
        assert_eq!(partial.exists(), kept, "{leads_to}");
        let reported = outcome.diagnostics == [codes::BACKUP_STALE_PARTIAL_KEPT];
        assert_eq!(reported, kept, "{leads_to}");
    }
}

/// Review item 7: a folder that does not exist fails the backup before anything is written.
#[test]
fn a_missing_folder_fails_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let missing = dir.path().join("not-there");
    let result = backup(&store, clock.as_ref(), &missing);
    assert!(matches!(result, Err(Error::BackupFailed { .. })));
    assert!(!missing.exists());
}

/// Review item 7: a stale partial that cannot be removed (held open with no sharing, so Windows
/// refuses the delete) is kept, and the backup goes on and reports it (warn, never block).
#[cfg(windows)]
#[test]
fn a_stale_partial_that_cannot_be_removed_is_kept_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let stale = dir.path().join("meep-backup-20250101T000000Z.zip.partial");
    std::fs::write(&stale, b"synthetic").unwrap();
    // No sharing at all, so Windows refuses the delete while this handle is open.
    use std::os::windows::fs::OpenOptionsExt;
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&stale)
        .unwrap();
    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
    assert!(stale.exists());
    assert_eq!(outcome.diagnostics, [codes::BACKUP_STALE_PARTIAL_KEPT]);
}

/// Review item 6: every code the writer reports is in the registry.
#[test]
fn every_backup_code_is_registered() {
    let registry = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/002-foundation/contracts/diagnostic-codes.md"
    ))
    .unwrap();
    let refusals = [
        Error::BackupFailed { cause: Cause::None }.diagnostic_code(),
        Error::BackupRecordsLeftOut { count: 1 }.diagnostic_code(),
    ];
    for code in codes::ALL.iter().chain(refusals.iter()) {
        assert!(registry.contains(&format!("`{code}`")), "{code}");
    }
}

/// Review S2: a directory that carries a stale partial's name is not removed (regular files only).
#[test]
fn a_directory_named_like_a_partial_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let named = dir.path().join("meep-backup-20250101T000000Z.zip.partial");
    std::fs::create_dir(&named).unwrap();
    std::fs::write(named.join("inside.txt"), b"synthetic").unwrap();
    backup(&store, clock.as_ref(), dir.path()).unwrap();
    assert!(named.join("inside.txt").exists());
}

/// Review S2: a symbolic link that carries a stale partial's name is not removed, and nor is
/// what it points to.
#[cfg(unix)]
#[test]
fn a_symbolic_link_named_like_a_partial_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let target = dir.path().join("kept.txt");
    std::fs::write(&target, b"synthetic").unwrap();
    let link = dir.path().join("meep-backup-20250101T000000Z.zip.partial");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    backup(&store, clock.as_ref(), dir.path()).unwrap();
    assert!(std::fs::symlink_metadata(&link).is_ok());
    assert!(target.exists());
}

/// FOUND-02, review round 2: on POSIX the backup is readable and writable by its owner only
/// (0600), not by other local users, whatever the umask would allow.
#[cfg(unix)]
#[test]
fn the_backup_file_is_readable_by_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
    let mode = std::fs::metadata(dir.path().join(&outcome.file_name))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// Codex P2 on #134: a symbolic link already at this backup's exact `.partial` name is left alone
/// by the cleanup and refused by `create_new`; the failed backup must not then delete it, because
/// this call never created it.
#[cfg(unix)]
#[test]
fn a_link_at_this_backups_partial_name_is_not_deleted_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let target = dir.path().join("kept.txt");
    std::fs::write(&target, b"synthetic").unwrap();
    let link = dir.path().join("meep-backup-20261122T080000Z.zip.partial");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let result = backup(&store, clock.as_ref(), dir.path());
    assert!(matches!(result, Err(Error::BackupFailed { .. })));
    assert!(std::fs::symlink_metadata(&link).is_ok());
    assert_eq!(std::fs::read(&target).unwrap(), b"synthetic");
}

/// PL-81 N2: a dangling link at this backup's exact partial name is kept too, and the backup
/// fails with the name taken.
#[cfg(unix)]
#[test]
fn a_dangling_link_at_this_backups_partial_name_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let link = dir.path().join("meep-backup-20261122T080000Z.zip.partial");
    std::os::unix::fs::symlink(dir.path().join("nowhere"), &link).unwrap();
    let result = backup(&store, clock.as_ref(), dir.path());
    assert_eq!(
        result,
        Err(Error::BackupFailed {
            cause: Cause::Io(std::io::ErrorKind::AlreadyExists)
        })
    );
    assert!(std::fs::symlink_metadata(&link).is_ok());
}

/// Partition N2: mixed damage counts each record once. One left out (1), one listed but unreadable
/// (1), one whose key alone was destroyed (1, damage under D152 B): the refusal names 3.
#[test]
fn mixed_damage_is_counted_once_per_record() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(3);
    let (notes, tasks) = support::fragments();
    let ids: Vec<_> = store.list(None).iter().map(|e| e.id).collect();
    store.destroy_record_key(ids[2]).unwrap();
    let mut snapshot = store.snapshot();
    snapshot.leave_out(ids[0]);
    snapshot.set_unreadable(ids[1]);
    let result = write_backup(
        &snapshot,
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir.path(),
    );
    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 3 }));
    assert!(names(dir.path()).is_empty());
}

/// D152, no-silent-skip audit DL27 (break: the coverage check removed): a record whose address no
/// fragment owns is not left out of a backup silently; the backup is refused with it counted, and no
/// file is made.
#[test]
fn a_record_no_fragment_claims_refuses_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    store
        .register_address(
            meep_core::address::Address::parse("Alpha.Meep.Sample.Other.Item").unwrap(),
        )
        .unwrap();
    support::save(&store, "Alpha.Meep.Sample.Other.Item", "synthetic other");
    assert_eq!(
        backup(&store, clock.as_ref(), dir.path()),
        Err(Error::BackupRecordsUnclaimed { count: 1 })
    );
    assert!(names(dir.path()).is_empty());
}

/// The same fragment under a second id: every record it exports is claimed twice.
struct Twice(meep_core::testing::SampleFragment);

impl meep_core::fragment::BackupFragment for Twice {
    fn fragment_id(&self) -> &str {
        "sample-twice"
    }
    fn fragment_version(&self) -> meep_core::fragment::FormatVersion {
        self.0.fragment_version()
    }
    fn addresses(&self) -> Vec<meep_core::address::Address> {
        self.0.addresses()
    }
    fn record_count(&self, data: &serde_json::Value) -> Option<u64> {
        self.0.record_count(data)
    }
    fn record_ids(&self, data: &serde_json::Value) -> Option<Vec<meep_core::ids::RecordId>> {
        self.0.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<serde_json::Value, Error> {
        self.0.export(snapshot)
    }
    fn schema(&self) -> serde_json::Value {
        self.0.schema()
    }
    fn readme_section(&self) -> String {
        self.0.readme_section()
    }
    fn validate(&self, data: &serde_json::Value) -> Vec<meep_core::fragment::Problem> {
        self.0.validate(data)
    }
    fn unknown_members(&self, data: &serde_json::Value) -> Vec<meep_core::fragment::Problem> {
        self.0.unknown_members(data)
    }
    fn apply(
        &self,
        data: &serde_json::Value,
        sink: &dyn meep_core::fragment::RestoreSink,
    ) -> Result<(), Error> {
        self.0.apply(data, sink)
    }
}

/// DL27: a record two fragments both claim is refused too, so the counts can never balance by luck.
#[test]
fn a_record_claimed_twice_refuses_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let twice = Twice(meep_core::testing::SampleFragment::notes());
    let snapshot = store.snapshot();
    assert_eq!(
        write_backup(
            &snapshot,
            &[&notes, &tasks, &twice],
            &store,
            clock.as_ref(),
            dir.path()
        ),
        Err(Error::BackupRecordsUnclaimed { count: 1 })
    );
    assert!(names(dir.path()).is_empty());
}

/// DL27, Codex P1 on #143 (break: the check compares totals only): a record left out and another
/// claimed twice cannot cancel. Each listed record must be claimed exactly once, by its id, so the
/// backup is refused with both counted.
#[test]
fn a_record_left_out_and_another_claimed_twice_do_not_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let (store, clock) = support::store(1);
    store
        .register_address(
            meep_core::address::Address::parse("Alpha.Meep.Sample.Other.Item").unwrap(),
        )
        .unwrap();
    support::save(&store, "Alpha.Meep.Sample.Other.Item", "synthetic other");
    let (notes, tasks) = support::fragments();
    let twice = Twice(meep_core::testing::SampleFragment::notes());
    let snapshot = store.snapshot();
    assert_eq!(
        write_backup(
            &snapshot,
            &[&notes, &tasks, &twice],
            &store,
            clock.as_ref(),
            dir.path()
        ),
        Err(Error::BackupRecordsUnclaimed { count: 2 })
    );
    assert!(names(dir.path()).is_empty());
}
