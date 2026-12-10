//! A restore killed at each of its phase points (spec 002 T095; directive 7c2b section 0 and the 7c2b3
//! rows of section 5: kill rows to Staged (7c2b2), then every record write and F-step of commit, plus
//! inside rollback and roll forward (7c2b3); WDP-7c Revision 5 section 5: the kill rows tie the model
//! check to the real file system). A child process prepares a restore of a backup into a store made by using
//! the product, with the keychain kept in a file both processes share, and is terminated at a failpoint.
//! The next start in this process must roll the restore back: the live store opens with its records, no
//! record or restore folder is left, and the keychain holds the live store's entry only. Synthetic values
//! only.
#![allow(clippy::panic)]

use super::support::child_exit;
use meep_backup::build_archive;
use meep_core::address::Address;
use meep_core::clock::SystemClock;
use meep_core::fragment::BackupFragment;
use meep_core::ids::StoreId;
use meep_core::ports::{Provenance, Record, RecordStore};
use meep_core::testing::SampleFragment;
use meep_storage::keychain::FileKeyStore;
use meep_storage::restore::fs::StdFs;
use meep_storage::restore::record::{Phase, RecordRead, read_highest};
use meep_storage::slots;
use meep_storage::startup::{self, Recovery, Started};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
const TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";

struct Row {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    archive: PathBuf,
    keychain: PathBuf,
    live: Vec<Record>,
    /// The records the backup holds: what a finished restore opens with.
    in_backup: Vec<Record>,
    /// The live store's two files' SHA-256 before the restore: what a safety copy must hold.
    old_files: [Vec<u8>; 2],
    old: StoreId,
}

fn sha(path: &Path) -> Vec<u8> {
    use sha2::Digest;
    sha2::Sha256::digest(std::fs::read(path).unwrap()).to_vec()
}

fn records_of(open: startup::OpenStore) -> meep_storage::records::Records {
    let records = open.into_records(Arc::new(SystemClock)).unwrap();
    for address in [NOTES, TASKS] {
        records
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    records
}

fn all(records: &meep_storage::records::Records) -> Vec<Record> {
    let mut out: Vec<Record> = records
        .list(None)
        .iter()
        .map(|e| records.read(e.id).unwrap())
        .collect();
    out.sort_by_key(|r| r.envelope.id);
    out
}

/// A store made by using the product, a backup of it in a file, and one note saved after the backup.
fn row() -> Row {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("store");
    let keychain = tmp.path().join("keychain.json");
    let archive = tmp.path().join("backup.zip");
    let keys = FileKeyStore::at(&keychain);
    let open = match startup::start(&dir, &keys, Recovery::NotGiven, &SystemClock).unwrap() {
        Started::Created { open, .. } => open,
        _ => panic!("a first run creates the store"),
    };
    let records = records_of(open);
    for (address, text) in [
        (NOTES, "synthetic note one"),
        (NOTES, "synthetic note two"),
        (TASKS, "synthetic task"),
    ] {
        records
            .save(
                address,
                text.as_bytes().to_vec(),
                Provenance::Entered,
                Vec::new(),
            )
            .unwrap();
    }
    let in_backup = all(&records);
    let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = build_archive(
        &records.snapshot().unwrap(),
        &fragments,
        "Synthetic read-me.\n",
    )
    .unwrap();
    std::fs::write(&archive, bytes).unwrap();
    records
        .save(
            NOTES,
            b"synthetic later note".to_vec(),
            Provenance::Entered,
            Vec::new(),
        )
        .unwrap();
    let live = all(&records);
    drop(records);
    let old = slots::read(&dir).unwrap().store_id;
    let old_files = [sha(&dir.join("store.db")), sha(&dir.join("store.keys"))];
    Row {
        _tmp: tmp,
        dir,
        archive,
        keychain,
        live,
        in_backup,
        old_files,
        old,
    }
}

/// Run the child's `restore` with the failpoints in `spec`; its exit code.
fn child(row: &Row, spec: &str) -> i32 {
    child_op(row, "restore", spec)
}

/// Run the child's `op` (`restore`, `restore-commit` or `restore-start`) with the failpoints in `spec`.
fn child_op(row: &Row, op: &str, spec: &str) -> i32 {
    std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
        .arg(op)
        .arg(&row.dir)
        .arg("0")
        .arg(&row.archive)
        .arg(&row.keychain)
        .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
        .status()
        .unwrap()
        .code()
        .unwrap()
}

/// The names of the restore in the store folder.
fn restore_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("store.restore.") || n.starts_with("restore."))
        .collect();
    names.sort();
    names
}

/// The killed row's disk before the next start: its record's phase, and whether staging is there.
fn left(row: &Row) -> (Option<Phase>, bool) {
    let phase = match read_highest(&StdFs, &row.dir).unwrap() {
        RecordRead::Valid(r) => Some(r.phase),
        RecordRead::None => None,
        other => panic!("{other:?}"),
    };
    (phase, row.dir.join("restore.staging").exists())
}

/// The next start rolls back: the live store opens with its records, nothing of the restore is left,
/// and the keychain holds the live store's entry only.
fn next_start_rolls_back(row: &Row) {
    let keys = FileKeyStore::at(&row.keychain);
    match startup::start(&row.dir, &keys, Recovery::NotGiven, &SystemClock) {
        Ok(Started::Opened(open)) => assert_eq!(all(&records_of(open)), row.live),
        Ok(_) => panic!("the live store opens with its own key"),
        Err(refusal) => panic!("start refused: {refusal:?}"),
    }
    assert!(
        restore_names(&row.dir).is_empty(),
        "{:?}",
        restore_names(&row.dir)
    );
    assert_eq!(keys.store_ids().unwrap(), vec![row.old]);
}

/// Kill row: after the Prepared record, before staging.
#[test]
fn a_kill_after_the_prepared_record_rolls_back_at_the_next_start() {
    let row = row();
    let code = child(&row, "restore.record.prepared=terminate");
    assert_eq!(code, child_exit::TERMINATED);
    assert_eq!(left(&row), (Some(Phase::Prepared), false));
    next_start_rolls_back(&row);
}

/// Kill row: after the new store's keychain entry is set (N5: the record names it, so it is deleted).
#[test]
fn a_kill_after_the_keychain_entry_rolls_back_at_the_next_start() {
    let row = row();
    let code = child(&row, "restore.keychain.set=terminate");
    assert_eq!(code, child_exit::TERMINATED);
    assert_eq!(left(&row), (Some(Phase::Prepared), true));
    assert_eq!(
        FileKeyStore::at(&row.keychain).store_ids().unwrap().len(),
        2
    );
    next_start_rolls_back(&row);
}

/// T095 row `restore.staged.compared` (R7, XDL11, S2.6; break R7-P3: the start's rollback of a
/// Prepared record skipped): a kill just after the comparison, before Staged, rolls back at the next
/// start (phase Prepared), and the old store opens.
#[test]
fn a_kill_after_the_comparison_rolls_back_at_the_next_start() {
    let row = row();
    let code = child(&row, "restore.staged.compared=terminate");
    assert_eq!(code, child_exit::TERMINATED);
    assert_eq!(left(&row), (Some(Phase::Prepared), true));
    next_start_rolls_back(&row);
}

/// Kill row: after the staged store is closed, before Staged.
#[test]
fn a_kill_after_the_staged_store_closed_rolls_back_at_the_next_start() {
    let row = row();
    let code = child(&row, "restore.staged.closed=terminate");
    assert_eq!(code, child_exit::TERMINATED);
    assert_eq!(left(&row), (Some(Phase::Prepared), true));
    next_start_rolls_back(&row);
}

/// Kill row: after the Staged record.
#[test]
fn a_kill_after_the_staged_record_rolls_back_at_the_next_start() {
    let row = row();
    let code = child(&row, "restore.record.staged=terminate");
    assert_eq!(code, child_exit::TERMINATED);
    assert_eq!(left(&row), (Some(Phase::Staged), true));
    next_start_rolls_back(&row);
}

/// With no failpoint, the child reaches Staged and drops its `Prepared`, which rolls back (N14).
#[test]
fn a_prepared_restore_dropped_by_the_child_leaves_nothing() {
    let row = row();
    assert_eq!(child(&row, ""), child_exit::OK);
    assert_eq!(left(&row), (None, false));
    next_start_rolls_back(&row);
}

/// The next start rolls the restore forward: the new store opens with the backup's records, nothing of
/// the restore is left but the safety copy, which holds the earlier store's files, byte for byte, and
/// the keychain holds the new store's entry and the safety copy's (D161).
fn next_start_rolls_forward(row: &Row) {
    let keys = FileKeyStore::at(&row.keychain);
    let new = match startup::start(&row.dir, &keys, Recovery::NotGiven, &SystemClock) {
        Ok(Started::Opened(open)) => {
            assert_eq!(all(&records_of(open)), row.in_backup);
            slots::read(&row.dir).unwrap().store_id
        }
        Ok(_) => panic!("the new store opens with its own key"),
        Err(refusal) => panic!("start refused: {refusal:?}"),
    };
    assert!(
        restore_names(&row.dir).is_empty(),
        "{:?}",
        restore_names(&row.dir)
    );
    let copies: Vec<_> = std::fs::read_dir(row.dir.join("safety"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(
        [
            sha(&copies[0].join("store.db")),
            sha(&copies[0].join("store.keys"))
        ],
        row.old_files
    );
    let mut ids = keys.store_ids().unwrap();
    ids.sort();
    let mut both = vec![row.old, new];
    both.sort();
    assert_eq!(ids, both);
}

/// The phase a killed commit left, before the next start.
fn phase(row: &Row) -> Option<Phase> {
    left(row).0
}

/// One kill row of commit: the child commits and is killed at `spec`; the record it left is in `at`;
/// the next start rolls back (`forward` false) or forward.
fn commit_row(spec: &str, at: Option<Phase>, forward: bool) {
    let row = row();
    assert_eq!(
        child_op(&row, "restore-commit", spec),
        child_exit::TERMINATED,
        "{spec}"
    );
    assert_eq!(phase(&row), at, "{spec}");
    if forward {
        next_start_rolls_forward(&row);
    } else {
        next_start_rolls_back(&row);
    }
}

/// Kill row: after the Swapping record, before anything moves.
#[test]
fn a_kill_after_the_swapping_record_rolls_back() {
    commit_row(
        "restore.record.swapping=terminate",
        Some(Phase::Swapping),
        false,
    );
}

/// Kill row: after `restore.old/` is made (C0).
#[test]
fn a_kill_after_restore_old_is_made_rolls_back() {
    commit_row(
        "restore.old.created=terminate",
        Some(Phase::Swapping),
        false,
    );
}

/// Kill rows: after each old file is set aside (C1).
#[test]
fn a_kill_after_each_old_file_moves_rolls_back() {
    for n in 1..=2 {
        commit_row(
            &["restore.old.moved=terminate@", &n.to_string()].concat(),
            Some(Phase::Swapping),
            false,
        );
    }
}

/// Kill rows: after each new file moves into place (C2).
#[test]
fn a_kill_after_each_new_file_moves_rolls_back() {
    for n in 1..=2 {
        commit_row(
            &["restore.new.moved=terminate@", &n.to_string()].concat(),
            Some(Phase::Swapping),
            false,
        );
    }
}

/// Kill row: after the safety copy verified, before Committed (M13).
#[test]
fn a_kill_after_the_safety_copy_verified_rolls_back() {
    commit_row(
        "restore.safety.verified=terminate",
        Some(Phase::Swapping),
        false,
    );
}

/// Kill row: after the Committed record, the commit point.
#[test]
fn a_kill_after_the_committed_record_rolls_forward() {
    commit_row(
        "restore.record.committed=terminate",
        Some(Phase::Committed),
        true,
    );
}

/// Kill row: after the safety copy's folder is made (F-s1).
#[test]
fn a_kill_after_the_safety_folder_is_made_rolls_forward() {
    commit_row(
        "restore.safety.created=terminate",
        Some(Phase::Committed),
        true,
    );
}

/// Kill rows: after each old file moves into the safety copy (F-s2).
#[test]
fn a_kill_after_each_safety_move_rolls_forward() {
    for n in 1..=2 {
        commit_row(
            &["restore.safety.moved=terminate@", &n.to_string()].concat(),
            Some(Phase::Committed),
            true,
        );
    }
}

/// Kill row: after the Done record.
#[test]
fn a_kill_after_the_done_record_finishes_at_the_next_start() {
    commit_row("restore.record.done=terminate", Some(Phase::Done), true);
}

/// Kill row: after the record is removed, before the store opens.
#[test]
fn a_kill_after_the_record_is_removed_opens_the_new_store() {
    commit_row("restore.record.removed=terminate", None, true);
}

/// Kill row inside a rollback: the commit killed after both old files are set aside, then the start
/// that rolls back killed after its first move back; the start after that finishes the rollback.
#[test]
fn a_kill_inside_the_rollback_is_finished_by_the_next_start() {
    let row = row();
    assert_eq!(
        child_op(&row, "restore-commit", "restore.old.moved=terminate@2"),
        child_exit::TERMINATED
    );
    assert_eq!(
        child_op(&row, "restore-start", "restore.back.moved=terminate@1"),
        child_exit::TERMINATED
    );
    assert_eq!(phase(&row), Some(Phase::RollingBack));
    next_start_rolls_back(&row);
}

/// Kill row inside a roll forward: the commit killed at Committed, then the start that rolls forward
/// killed after its first move into the safety copy; the start after that finishes.
#[test]
fn a_kill_inside_the_roll_forward_is_finished_by_the_next_start() {
    let row = row();
    assert_eq!(
        child_op(&row, "restore-commit", "restore.record.committed=terminate"),
        child_exit::TERMINATED
    );
    assert_eq!(
        child_op(&row, "restore-start", "restore.safety.moved=terminate@1"),
        child_exit::TERMINATED
    );
    assert_eq!(phase(&row), Some(Phase::Committed));
    next_start_rolls_forward(&row);
}

/// With no failpoint, the child's restore finishes: the next start opens the new store.
#[test]
fn a_restore_the_child_commits_opens_the_new_store() {
    let row = row();
    assert_eq!(child_op(&row, "restore-commit", ""), child_exit::OK);
    assert_eq!(phase(&row), None);
    next_start_rolls_forward(&row);
}
