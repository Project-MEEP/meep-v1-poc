//! A restore's prepare killed at each of its phase points, up to Staged (spec 002 T095; directive 7c2b
//! section 0, 7c2b2: kill rows to Staged; WDP-7c Revision 5 section 5: the kill rows tie the model check
//! to the real file system). A child process prepares a restore of a backup into a store made by using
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
    old: StoreId,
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
    Row {
        _tmp: tmp,
        dir,
        archive,
        keychain,
        live,
        old,
    }
}

/// Run the child's `restore` with the failpoints in `spec`; its exit code.
fn child(row: &Row, spec: &str) -> i32 {
    std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
        .arg("restore")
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
