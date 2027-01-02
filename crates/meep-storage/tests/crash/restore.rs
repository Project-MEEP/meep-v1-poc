//! A restore killed at each of its phase points (spec 002 T095; directive 7c2b section 0 and the 7c2b3
//! rows of section 5: kill rows to Staged (7c2b2), then every record write and F-step of commit, plus
//! inside rollback and roll forward (7c2b3); WDP-7c Revision 5 section 5: the kill rows tie the model
//! check to the real file system). A child process prepares a restore of a backup into a store made by using
//! the product, with the keychain kept in a file both processes share, and is terminated at a failpoint.
//! The next start in this process must roll the restore back: the live store opens with its records, no
//! record or restore folder is left, and the keychain holds the live store's entry only. The rows over a
//! damaged live store with a pending log (owner decision D197) hold the same for its files, the log
//! included. The live store's Diagnostic log has one entry: it stays with its store, or goes into the safety
//! copy (the owner, 2026-12-30), at every kill. Synthetic values only.
#![allow(clippy::panic)]

use super::damage_kit;
use super::support::{self, child_exit};
use meep_backup::{build_archive, read_archive_manifest, write_rescue};
use meep_core::address::Address;
use meep_core::clock::SystemClock;
use meep_core::errors::Error;
use meep_core::fragment::BackupFragment;
use meep_core::ids::StoreId;
use meep_core::log::{self, DiagnosticCode};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Provenance, Record, RecordStore};
use meep_core::testing::SampleFragment;
use meep_storage::damaged::{Unlock, View, view_fixture};
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, SizeCap};
use meep_storage::keychain::{ComputerId, FileKeyStore, KeyStore, KeychainKey, StoreIds};
use meep_storage::records::Records;
use meep_storage::restore::fs::StdFs;
use meep_storage::restore::record::{Phase, RecordRead, read_highest};
use meep_storage::slots;
use meep_storage::startup::{self, FolderOutcome, Started};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
const TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
/// The live store's one log entry.
const LOGGED: &str = "W-BACKUP-FLUSH-UNCONFIRMED";

pub(super) struct Row {
    _tmp: tempfile::TempDir,
    pub(super) dir: PathBuf,
    archive: PathBuf,
    pub(super) keychain: PathBuf,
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

fn codes(log: &DiagnosticLog) -> Vec<&'static str> {
    let entries = log.read().unwrap().entries;
    entries.iter().map(|l| l.entry.event().code()).collect()
}

/// The codes in the log of the safety copy in `copy`, read with the earlier store's own key.
fn logged_in_copy(copy: &Path, keys: &dyn KeyStore) -> Vec<&'static str> {
    assert!(
        copy.join(DIAGNOSTIC_FILE).exists(),
        "the log is in the copy"
    );
    let data_key = slots::unwrap_with_keychain(copy, keys).unwrap().unwrap();
    let key = data_key.diagnostic_key().unwrap();
    let log = DiagnosticLog::open(copy, key, SizeCap::default(), Arc::new(SystemClock));
    codes(&log)
}

/// A store made by using the product, a backup of it in a file, one note saved after the backup, and one
/// log entry.
fn row() -> Row {
    row_with(|records, _, _| {
        let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
        let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
        let snapshot = records.snapshot().unwrap();
        build_archive(&snapshot, &fragments, "Synthetic read-me.\n").unwrap()
    })
}

/// `row`, whose backup is a rescue backup: of a copy of the store with a page that no longer reads, but every
/// record.
fn rescue_row() -> Row {
    row_with(|records, dir, keys| {
        let held = all(records);
        let tmp = tempfile::tempdir().unwrap();
        let (copy, out) = (tmp.path().join("copy"), tmp.path().join("out"));
        std::fs::create_dir(&copy).unwrap();
        std::fs::create_dir(&out).unwrap();
        for (name, bytes) in damage_kit::store_bytes(dir) {
            std::fs::write(copy.join(name), bytes).unwrap();
        }
        let clock: Arc<dyn meep_core::clock::Clock> = Arc::new(SystemClock);
        damage_kit::damage_page(&copy, keys, &clock, |records| {
            records.list(None).len() == held.len()
                && held.iter().all(|r| records.read(r.envelope.id).is_ok())
        });
        let FolderOutcome::Locked(folder) = support::alone(|| startup::try_lock(&copy)).unwrap()
        else {
            panic!("lock")
        };
        let View::Damaged(open) =
            view_fixture(folder, Unlock::Keychain(keys), |_| Vec::new()).unwrap()
        else {
            panic!("a damaged store")
        };
        let source = open.rescue_source(&SystemClock).unwrap();
        let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
        let _ = write_rescue(&source, &[&notes, &tasks], &SystemClock, &out).unwrap();
        drop(source);
        open.close().unwrap();
        let file = std::fs::read_dir(&out).unwrap().next().unwrap();
        std::fs::read(file.unwrap().path()).unwrap()
    })
}

/// `row`, whose backup is what `backup` makes of the records, the store's folder and its keychain.
fn row_with(backup: impl FnOnce(&Records, &Path, &FileKeyStore) -> Vec<u8>) -> Row {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("store");
    let keychain = tmp.path().join("keychain.json");
    let archive = tmp.path().join("backup.zip");
    let keys = FileKeyStore::at(&keychain);
    let open = match support::start(&dir, &keys, &SystemClock).unwrap() {
        Started::Created { mut setup } => {
            let printed = setup.show_once().expect("first display").printed();
            setup.confirm_first_run(&printed).expect("confirmed")
        }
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
    std::fs::write(&archive, backup(&records, &dir, &keys)).unwrap();
    records
        .save(
            NOTES,
            b"synthetic later note".to_vec(),
            Provenance::Entered,
            Vec::new(),
        )
        .unwrap();
    let live = all(&records);
    let logged = DiagnosticCode::find(LOGGED).unwrap();
    log::write_code(|entry| records.diagnostics().append(entry), logged);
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
pub(super) fn child_op(row: &Row, op: &str, spec: &str) -> i32 {
    support::exit_code(
        std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
            .arg(op)
            .arg(&row.dir)
            .arg("0")
            .arg(&row.archive)
            .arg(&row.keychain)
            .env(meep_core::failpoint::FAILPOINTS_ENV, spec),
    )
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

/// The next start rolls back: the live store opens with its records and its log, nothing of the restore is
/// left, and the keychain holds the live store's entry only.
fn next_start_rolls_back(row: &Row) {
    let keys = FileKeyStore::at(&row.keychain);
    match support::start(&row.dir, &keys, &SystemClock) {
        Ok(Started::Opened(open)) => {
            let records = records_of(open);
            assert_eq!(all(&records), row.live);
            assert_eq!(codes(records.diagnostics()), [LOGGED]);
        }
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

/// Kill rows of a rescue backup's restore (T105, FR-031): before its old history, after it while both tables still
/// take rows, and once the transaction is kept. Each rolls back at the next start, and the same restore then goes
/// through. (Breaks: the old history kept before the file's SHA-256 is known; tables or keys left behind, so that
/// the next restore is refused.)
#[test]
fn a_kill_around_the_old_history_rolls_back_and_the_restore_works_again() {
    for point in ["records_filled", "history_filled", "filled"] {
        let row = rescue_row();
        let spec = ["restore.staged.", point, "=terminate"].concat();
        assert_eq!(child(&row, &spec), child_exit::TERMINATED, "{point}");
        assert_eq!(left(&row), (Some(Phase::Prepared), true), "{point}");
        next_start_rolls_back(&row);
        assert_eq!(child_op(&row, "restore-commit", ""), child_exit::OK);
        next_start_rolls_forward(&row);
    }
}

/// A restore over a store that keeps old history itself (store version 2), killed before and after its commit
/// point: each start opens one whole store, with its records and its old history. (Break: the start's recovery
/// refusing a live store of version 2.)
#[test]
fn a_kill_over_a_store_with_old_history_leaves_one_whole_store() {
    let row = rescue_row();
    assert_eq!(child_op(&row, "restore-commit", ""), child_exit::OK);
    let replaced = slots::read(&row.dir).unwrap().store_id;
    // A safety copy is named for its second.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    for (spec, at, forward) in [
        ("restore.new.moved=terminate@1", Phase::Swapping, false),
        ("restore.record.committed=terminate", Phase::Committed, true),
    ] {
        let code = child_op(&row, "restore-commit", spec);
        assert_eq!(code, child_exit::TERMINATED, "{spec}");
        assert_eq!(phase(&row), Some(at), "{spec}");
        let keys = FileKeyStore::at(&row.keychain);
        let Ok(Started::Opened(open)) = support::start(&row.dir, &keys, &SystemClock) else {
            panic!("{spec}: the store opens with its own key")
        };
        let records = records_of(open);
        assert_eq!(all(&records), row.in_backup, "{spec}");
        let snapshot = records.snapshot().unwrap();
        let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
        let bytes = build_archive(&snapshot, &[&notes, &tasks], "Synthetic read-me.\n").unwrap();
        let files = read_archive_manifest(&bytes).unwrap().files;
        let kept = |path: &str| path == "unverified-history/change-log.json";
        assert!(files.iter().any(|f| kept(&f.path)), "{spec}");
        let now = slots::read(&row.dir).unwrap().store_id;
        assert_eq!(now != replaced, forward, "{spec}");
        assert!(restore_names(&row.dir).is_empty(), "{spec}");
    }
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
/// the restore is left but the safety copy, which holds the earlier store's files, byte for byte, and its
/// log, so the new store's log claims no gap; and the keychain holds the new store's entry and the safety
/// copy's (D161).
fn next_start_rolls_forward(row: &Row) {
    let keys = FileKeyStore::at(&row.keychain);
    let new = match support::start(&row.dir, &keys, &SystemClock) {
        Ok(Started::Opened(open)) => {
            let records = records_of(open);
            assert_eq!(all(&records), row.in_backup);
            assert!(codes(records.diagnostics()).is_empty(), "no gap claimed");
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
    assert_eq!(logged_in_copy(&copies[0], &keys), [LOGGED]);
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

/// Kill rows: after the Diagnostic log moves into the safety copy, in the commit and in the start that
/// finishes it.
#[test]
fn a_kill_after_the_logs_move_rolls_forward() {
    let moved = "restore.log.moved=terminate";
    commit_row(moved, Some(Phase::Committed), true);
    let row = row();
    let committed = "restore.record.committed=terminate";
    let code = child_op(&row, "restore-commit", committed);
    assert_eq!(code, child_exit::TERMINATED);
    assert!(row.dir.join(DIAGNOSTIC_FILE).exists(), "not moved yet");
    let code = child_op(&row, "restore-start", moved);
    assert_eq!(code, child_exit::TERMINATED);
    assert!(!row.dir.join(DIAGNOSTIC_FILE).exists());
    assert_eq!(phase(&row), Some(Phase::Committed));
    next_start_rolls_forward(&row);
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

/// Kill row: after the Done record (break CM1: the Done record never written).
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

/// `row`, its live store then left with a pending write-ahead log and a page that does not read, and its
/// files as that leaves them.
pub(super) fn damaged_row() -> (Row, BTreeMap<String, Vec<u8>>) {
    let row = row();
    let keys = FileKeyStore::at(&row.keychain);
    let clock: Arc<dyn meep_core::clock::Clock> = Arc::new(SystemClock);
    damage_kit::leave_log(&row.dir, &keys, &clock, |records| {
        records
            .register_address(Address::parse(NOTES).unwrap())
            .unwrap();
        let text = b"synthetic note still in the log".to_vec();
        records
            .save(NOTES, text, Provenance::Entered, Vec::new())
            .unwrap();
    });
    damage_kit::damage_page(&row.dir, &keys, &clock, |_| true);
    let files = damage_kit::store_bytes(&row.dir);
    assert_eq!(files.len(), 3, "the store, its slots and its log");
    (row, files)
}

/// What a start in this process tells the owner.
fn told(row: &Row, keys: &dyn KeyStore) -> Vec<OwnerMessage> {
    match support::start(&row.dir, keys, &SystemClock) {
        Ok(Started::Opened(open)) => open.warnings(),
        Ok(_) => panic!("the store opens with its own key"),
        Err(refusal) => panic!("start refused: {refusal:?}"),
    }
}

/// The next start rolls a restore over damaged data back: the live store's files are byte-identical, the log
/// included, nothing of the restore is left but the list of ids, and the owner is told both things.
fn next_start_rolls_the_damaged_store_back(row: &Row, files: &BTreeMap<String, Vec<u8>>) {
    let keys = FileKeyStore::at(&row.keychain);
    let ids: Vec<MessageId> = told(row, &keys).iter().map(|m| m.id).collect();
    assert_eq!(
        ids,
        [
            MessageId::RestoreUndoneAtStart,
            MessageId::StoreDamagedReadonlyInterim
        ]
    );
    assert_eq!(&damage_kit::store_bytes(&row.dir), files);
    assert!(row.dir.join(DIAGNOSTIC_FILE).exists(), "the log stays");
    assert!(
        restore_names(&row.dir).is_empty(),
        "{:?}",
        restore_names(&row.dir)
    );
    assert_eq!(keys.store_ids().unwrap(), vec![row.old]);
}

/// The next start rolls a restore over damaged data forward: the new store is live with no old log beside
/// it, and the safety copy holds the earlier files byte for byte, the log included, with the mark.
fn next_start_keeps_the_damaged_store(row: &Row, files: &BTreeMap<String, Vec<u8>>) {
    let keys = FileKeyStore::at(&row.keychain);
    let told = told(row, &keys);
    let copy = std::fs::read_dir(row.dir.join("safety"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .next()
        .expect("a safety copy");
    let name = copy.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        told,
        vec![OwnerMessage {
            id: MessageId::RestoreFinishedAtStartUnverified,
            args: vec![("folder", ["safety/", &name].concat())],
        }]
    );
    assert_eq!(&damage_kit::store_bytes(&copy), files);
    assert_eq!(std::fs::read(copy.join("did-not-verify")).unwrap(), b"");
    assert!(!row.dir.join(damage_kit::LOG).exists());
    // Damage in the data is none in the log.
    assert!(copy.join(DIAGNOSTIC_FILE).exists());
    assert!(!row.dir.join(DIAGNOSTIC_FILE).exists());
    assert!(restore_names(&row.dir).is_empty());
    // The new store opens sound, with the backup's records.
    match support::start(&row.dir, &keys, &SystemClock) {
        Ok(Started::Opened(open)) => assert_eq!(all(&records_of(open)), row.in_backup),
        Ok(_) => panic!("the new store opens with its own key"),
        Err(refusal) => panic!("start refused: {refusal:?}"),
    }
}

/// D197 item 8, kill rows: a restore over a damaged store with a pending log, killed after each of its three
/// files is set aside (the log last), and after each new file is in place, rolls back byte-identical.
#[test]
fn a_kill_while_a_damaged_store_is_set_aside_rolls_back_byte_identical() {
    for spec in [
        "restore.old.moved=terminate@1",
        "restore.old.moved=terminate@2",
        "restore.old.moved=terminate@3",
        "restore.new.moved=terminate@1",
        "restore.safety.verified=terminate",
    ] {
        let (row, files) = damaged_row();
        let code = child_op(&row, "restore-commit", spec);
        assert_eq!(code, child_exit::TERMINATED, "{spec}");
        assert_eq!(phase(&row), Some(Phase::Swapping), "{spec}");
        next_start_rolls_the_damaged_store_back(&row, &files);
    }
}

/// D197 items 7 and 8, kill rows: killed at Committed, after the log (the third file) moves into the safety
/// copy, and after the mark is made, the next start finishes: the log and the mark are in the copy.
#[test]
fn a_kill_around_the_logs_move_or_the_mark_rolls_forward() {
    for spec in [
        "restore.record.committed=terminate",
        "restore.safety.moved=terminate@2",
        "restore.safety.moved=terminate@3",
        "restore.safety.marked=terminate",
    ] {
        let (row, files) = damaged_row();
        let code = child_op(&row, "restore-commit", spec);
        assert_eq!(code, child_exit::TERMINATED, "{spec}");
        assert_eq!(phase(&row), Some(Phase::Committed), "{spec}");
        next_start_keeps_the_damaged_store(&row, &files);
    }
}

/// D197 item 8, kill rows inside recovery: a start killed while it moves the files back, the log last, is
/// finished by the next start, byte-identical; and one killed after it marks the copy is finished too.
#[test]
fn a_kill_inside_a_damaged_stores_recovery_is_finished_by_the_next_start() {
    for spec in [
        "restore.back.moved=terminate@2",
        "restore.back.moved=terminate@3",
    ] {
        let (row, files) = damaged_row();
        let code = child_op(&row, "restore-commit", "restore.old.moved=terminate@3");
        assert_eq!(code, child_exit::TERMINATED, "{spec}");
        let code = child_op(&row, "restore-start", spec);
        assert_eq!(code, child_exit::TERMINATED, "{spec}");
        assert_eq!(phase(&row), Some(Phase::RollingBack), "{spec}");
        next_start_rolls_the_damaged_store_back(&row, &files);
    }
    let (row, files) = damaged_row();
    let committed = "restore.record.committed=terminate";
    let code = child_op(&row, "restore-commit", committed);
    assert_eq!(code, child_exit::TERMINATED);
    let code = child_op(&row, "restore-start", "restore.safety.marked=terminate");
    assert_eq!(code, child_exit::TERMINATED);
    next_start_keeps_the_damaged_store(&row, &files);
}

/// D198, kill row: killed once the two store ids are listed, the new entry does not exist yet; killed once
/// it does, the list already names it. Both roll back, and the list stays.
#[test]
fn a_kill_around_the_new_entry_finds_its_id_listed() {
    for (spec, entries) in [
        ("restore.restored_keys.listed=terminate", 1),
        ("restore.keychain.set=terminate", 2),
    ] {
        let row = row();
        assert_eq!(child(&row, spec), child_exit::TERMINATED, "{spec}");
        let ids = FileKeyStore::at(&row.keychain).store_ids().unwrap();
        assert_eq!(ids.len(), entries, "{spec}");
        for id in &ids {
            let name = row.dir.join("restored-keys").join(id.to_string());
            assert!(name.exists(), "{spec}: {id}");
        }
        next_start_rolls_back(&row);
        let listed = std::fs::read_dir(row.dir.join("restored-keys")).unwrap();
        assert_eq!(listed.count(), 2, "{spec}");
    }
}

/// The shared keychain, refusing every delete while told to, as one that is locked does (D27-A).
struct RefusesDelete<'a> {
    inner: &'a FileKeyStore,
    refuse: Cell<bool>,
}

impl KeyStore for RefusesDelete<'_> {
    fn get(&self, id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        self.inner.get(id)
    }
    fn set(&self, id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
        self.inner.set(id, key)
    }
    fn delete(&self, id: &StoreId) -> Result<(), Error> {
        if self.refuse.get() {
            return Err(Error::StoreKeyRejected);
        }
        self.inner.delete(id)
    }
    fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
        self.inner.computer_id()
    }
    fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
        self.inner.set_computer_id(id)
    }
    fn store_ids(&self) -> StoreIds {
        KeyStore::store_ids(self.inner)
    }
}

/// Addendum 2 section D item 1 (break SR3: the outcome dropped when a record stays): a start that undoes an
/// interrupted restore tells the owner in that same start, though the keychain refuses the delete and a Done
/// record stays to retry it. The later starts that only retry the delete say nothing.
#[test]
fn a_rollback_with_a_refused_keychain_delete_is_told_once() {
    let row = row();
    let spec = "restore.record.swapping=terminate";
    let code = child_op(&row, "restore-commit", spec);
    assert_eq!(code, child_exit::TERMINATED);
    let inner = FileKeyStore::at(&row.keychain);
    let keys = RefusesDelete {
        inner: &inner,
        refuse: Cell::new(true),
    };
    let first: Vec<MessageId> = told(&row, &keys).iter().map(|m| m.id).collect();
    assert_eq!(first, [MessageId::RestoreUndoneAtStart]);
    assert_eq!(phase(&row), Some(Phase::Done), "the record stays");
    assert!(told(&row, &keys).is_empty(), "told once");
    keys.refuse.set(false);
    assert!(told(&row, &keys).is_empty());
    assert_eq!(phase(&row), None);
    assert_eq!(inner.store_ids().unwrap(), vec![row.old]);
}

/// With no failpoint, the child's restore finishes: the next start opens the new store.
#[test]
fn a_restore_the_child_commits_opens_the_new_store() {
    let row = row();
    assert_eq!(child_op(&row, "restore-commit", ""), child_exit::OK);
    assert_eq!(phase(&row), None);
    next_start_rolls_forward(&row);
}

/// #175: an earlier restore's safety copy must not pre-empt C1 or C2 recovery.
#[test]
fn earlier_safety_copy_does_not_mask_an_interrupted_swap() {
    for spec in [
        "restore.old.moved=terminate@2",
        "restore.old.moved=terminate@1",
        "restore.new.moved=terminate@1",
        "restore.new.moved=terminate@2",
        "restore.safety.verified=terminate",
    ] {
        let row = row();
        let earlier = earlier_copy(&row);
        assert_eq!(
            child_op(&row, "restore-commit", spec),
            child_exit::TERMINATED,
            "{spec}"
        );
        assert_eq!(phase(&row), Some(Phase::Swapping));
        next_start_rolls_back(&row);
        assert_eq!(std::fs::read(earlier).unwrap(), b"earlier");
    }
}

fn earlier_copy(row: &Row) -> PathBuf {
    let folder = row.dir.join("safety/earlier");
    std::fs::create_dir_all(&folder).unwrap();
    let earlier = folder.join("store.db");
    std::fs::write(&earlier, b"earlier").unwrap();
    earlier
}

#[test]
fn earlier_safety_copy_does_not_mask_a_swap_with_a_pending_log() {
    for spec in [
        "restore.old.moved=terminate@3",
        "restore.old.moved=terminate@2",
        "restore.old.moved=terminate@1",
        "restore.new.moved=terminate@1",
        "restore.new.moved=terminate@2",
        "restore.safety.verified=terminate",
    ] {
        let (row, files) = damaged_row();
        let earlier = earlier_copy(&row);
        assert_eq!(
            child_op(&row, "restore-commit", spec),
            child_exit::TERMINATED,
            "{spec}"
        );
        assert_eq!(phase(&row), Some(Phase::Swapping));
        next_start_rolls_the_damaged_store_back(&row, &files);
        assert_eq!(std::fs::read(earlier).unwrap(), b"earlier");
    }
}
