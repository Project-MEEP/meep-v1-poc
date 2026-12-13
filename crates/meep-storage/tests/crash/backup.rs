//! A backup killed or failed at every step (spec 002 T086; SC-015, FR-043; owner decisions
//! D98-A, D102-A, D103-A; WDP-7b, 7b2c Revision 1). A child process makes an owner backup into a
//! folder of the test's own and is terminated at each backup failpoint, or gets an injected error.
//! After each row the parent checks the invariant (i) to (v) and the acknowledged-save rule, then
//! makes a second backup into the same folder. These tests prove process-crash ordering; power-loss
//! durability rests on the sync, link and folder-sync order, which review checks. Synthetic values
//! only.

use super::support::{self, child_exit};
use meep_backup::verify::verify_file;
use meep_backup::write_backup;
use meep_core::address::Address;
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::ports::{BackupLedger, Provenance, RecordStore};
use meep_core::testing::SampleFragment;
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const FILL: u8 = 0x5b;
const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
const TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
const FIRST: &str = "2026-12-08T10:00:00Z";
const SECOND: &str = "2026-12-08T11:00:00Z";
const FIRST_FINAL: &str = "meep-backup-20261208T100000Z.zip";
const FIRST_PARTIAL: &str = "meep-backup-20261208T100000Z.zip.partial";
const SAVED_TEXT: &[u8] = b"Synthetic record saved during the backup.";
/// The writer's chunk: `backup.partial.write` is hit once per chunk.
const CHUNK: u64 = 64 * 1024;
/// Records in each test store: 120 of 1 KiB pseudo-random hex, so the archive spans two chunks.
const RECORDS: usize = 120;

/// What a row leaves of the first backup's partial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Partial {
    None,
    Empty,
    /// One chunk written: a torn, non-empty file.
    Torn,
    /// Fully written (it verifies).
    Full,
    /// After the hard link: a second name for the final file.
    SecondName,
}

struct Row {
    spec: &'static str,
    exit: i32,
    final_file: bool,
    partial: Partial,
    time_set: bool,
}

fn records(dir: &Path, as_of: &str) -> Records {
    let data_key = DataKey::from_bytes([FILL; 32]);
    let clock = Arc::new(FixedClock::new(parse_rfc3339(as_of).unwrap()));
    let store = Store::open(dir, &data_key.db_key().unwrap()).unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock,
        Access::ReadWrite,
    )
    .unwrap()
    .with_snapshot_source(dir, data_key.db_key().unwrap());
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    records
        .register_address(Address::parse(TASKS).unwrap())
        .unwrap();
    records
}

/// A store with `RECORDS` synthetic records of 1 KiB pseudo-random hex (seeded, so every run
/// writes the same bytes).
fn store_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let data_key = DataKey::from_bytes([FILL; 32]);
    let clock = FixedClock::new(parse_rfc3339("2026-12-08T09:00:00Z").unwrap());
    drop(Store::create(dir.path(), &data_key.db_key().unwrap(), &clock).unwrap());
    let r = records(dir.path(), "2026-12-08T09:00:00Z");
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    for _ in 0..RECORDS {
        let mut text = String::with_capacity(1024);
        while text.len() < 1024 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            text.push_str(&format!("{x:016x}"));
        }
        r.save(NOTES, text.into_bytes(), Provenance::Entered, vec![])
            .unwrap();
    }
    dir
}

/// The decoys every row plants in the target folder; all must survive both backups.
fn plant(target: &Path) -> Vec<PathBuf> {
    let mut planted = vec![
        target.join("meep-backup-20250101T000000Z.zip.partial.x"),
        target.join("notes.txt"),
    ];
    std::fs::write(&planted[0], b"synthetic").unwrap();
    std::fs::write(&planted[1], b"synthetic").unwrap();
    let folder = target.join("meep-backup-20250102T000000Z.zip.partial");
    std::fs::create_dir(&folder).unwrap();
    planted.push(folder);
    #[cfg(unix)]
    {
        let link = target.join("meep-backup-20250103T000000Z.zip.partial");
        std::os::unix::fs::symlink(&planted[1], &link).unwrap();
        planted.push(link);
    }
    planted
}

/// Run the child's backup with `spec`; return its exit code and whether it printed `saved`.
fn run_backup(store: &Path, target: &Path, spec: &str) -> (i32, bool) {
    let out = support::launch(
        std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
            .arg("backup")
            .arg(store)
            .arg(FILL.to_string())
            .arg(target)
            .arg(FIRST)
            .arg("save")
            .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped()),
    )
    .wait_with_output()
    .expect("read what crash_child wrote");
    let saw_saved = String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|l| l == "saved");
    (out.status.code().unwrap_or(-1), saw_saved)
}

fn names(target: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(target)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn backup_made_entries(r: &Records) -> usize {
    r.read_log(0..u64::MAX)
        .iter()
        .filter(|e| e.kind.as_str() == "backup_made")
        .count()
}

/// One row: the first backup in a child, the invariant, then a second backup in this process.
fn row(row: Row) {
    let name = row.spec;
    let store = store_dir();
    let target = tempfile::tempdir().unwrap();
    let planted = plant(target.path());
    let (exit, saw_saved) = run_backup(store.path(), target.path(), row.spec);
    assert_eq!(exit, row.exit, "{name}: exit");

    // (i) only the decoys, at most this run's partial, and at most one final file.
    let decoys: Vec<String> = planted
        .iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
        .collect();
    let mut expected: Vec<String> = decoys.clone();
    if row.final_file {
        expected.push(FIRST_FINAL.to_string());
    }
    if row.partial != Partial::None {
        expected.push(FIRST_PARTIAL.to_string());
    }
    expected.sort();
    assert_eq!(
        names(target.path()),
        expected,
        "{name}: (i) folder contents"
    );

    let fragments = (SampleFragment::notes(), SampleFragment::tasks());
    let frags: [&dyn meep_core::fragment::BackupFragment; 2] = [&fragments.0, &fragments.1];
    let partial = target.path().join(FIRST_PARTIAL);
    let final_path = target.path().join(FIRST_FINAL);
    match row.partial {
        Partial::None => {}
        Partial::Empty => assert_eq!(std::fs::metadata(&partial).unwrap().len(), 0, "{name}"),
        Partial::Torn => assert_eq!(std::fs::metadata(&partial).unwrap().len(), CHUNK, "{name}"),
        Partial::Full => assert!(
            verify_file(&partial, &frags).is_ok(),
            "{name}: full partial"
        ),
        Partial::SecondName => assert_eq!(
            std::fs::read(&partial).unwrap(),
            std::fs::read(&final_path).unwrap(),
            "{name}: second name"
        ),
    }

    // (ii) a final file verifies; (iii) time set iff exactly one backup_made, and the log verifies.
    let r = records(store.path(), SECOND);
    if row.final_file {
        let manifest = verify_file(&final_path, &frags).expect("the final file verifies");
        assert!(
            manifest
                .files
                .iter()
                .any(|f| f.path == "data/sample-notes.json")
        );
    }
    let time = r.last_successful_backup().unwrap();
    assert_eq!(
        time.is_some(),
        row.time_set,
        "{name}: (iii) last-backup time"
    );
    if row.time_set {
        assert!(row.final_file, "{name}: (ii) time set implies a final file");
    }
    assert_eq!(
        backup_made_entries(&r),
        usize::from(row.time_set),
        "{name}: (iii) backup_made"
    );
    r.verify().expect("the change log verifies");

    // Acknowledged saves and (iv): the save made after the snapshot is in the store, present iff
    // the child printed `saved`, and never in the backup.
    let saved_present = r
        .list(None)
        .iter()
        .any(|e| r.read(e.id).unwrap().content == SAVED_TEXT);
    assert_eq!(saved_present, saw_saved, "{name}: acknowledged save");
    // (iv) read through the archive, not its compressed bytes (review S1 on #138): the notes
    // fragment holds the 120 records of the snapshot, not the 121st saved after it.
    if row.final_file {
        let manifest = verify_file(&final_path, &frags).expect("the final file verifies");
        let notes = manifest
            .features
            .iter()
            .find(|f| f.fragment_id == "sample-notes")
            .expect("the notes fragment");
        assert_eq!(
            notes.record_count, RECORDS as u64,
            "{name}: (iv) snapshot only"
        );
    }

    // (v) a second backup into the same folder succeeds, removes this run's stale partial, and
    // leaves every decoy.
    let snapshot = r.snapshot().unwrap();
    let clock = FixedClock::new(parse_rfc3339(SECOND).unwrap());
    write_backup(&snapshot, &frags, &r, &clock, target.path()).expect("the second backup");
    drop(snapshot);
    let after = names(target.path());
    assert!(
        !after.contains(&FIRST_PARTIAL.to_string()),
        "{name}: (v) stale partial removed"
    );
    for decoy in &decoys {
        assert!(after.contains(decoy), "{name}: (v) decoy {decoy} kept");
    }
    let finals = after
        .iter()
        .filter(|n| n.starts_with("meep-backup-2026") && n.ends_with(".zip"))
        .count();
    assert_eq!(
        finals,
        usize::from(row.final_file) + 1,
        "{name}: (v) final files"
    );
}

macro_rules! rows {
    ($($test:ident: $spec:expr, $exit:expr, $final_file:expr, $partial:expr, $time:expr;)*) => {
        $(
            #[test]
            fn $test() {
                row(Row {
                    spec: $spec,
                    exit: $exit,
                    final_file: $final_file,
                    partial: $partial,
                    time_set: $time,
                });
            }
        )*
    };
}

use child_exit::{INJECTED, OK, TERMINATED};

rows! {
    t1_killed_after_the_snapshot: "backup.snapshot=terminate", TERMINATED, false, Partial::None, false;
    t2_killed_before_the_first_write: "backup.partial.write=terminate", TERMINATED, false, Partial::Empty, false;
    t3_killed_mid_write: "backup.partial.write=terminate@2", TERMINATED, false, Partial::Torn, false;
    t4_killed_before_the_sync: "backup.partial.sync=terminate", TERMINATED, false, Partial::Full, false;
    t5_killed_after_writing: "backup.partial.written=terminate", TERMINATED, false, Partial::Full, false;
    t6_killed_after_verifying: "backup.verified=terminate", TERMINATED, false, Partial::Full, false;
    t7_killed_before_publishing: "backup.publish=terminate", TERMINATED, false, Partial::Full, false;
    t8_killed_after_publishing: "backup.published=terminate", TERMINATED, true, Partial::SecondName, false;
    t9_killed_after_removing_the_partial: "backup.partial.removed=terminate", TERMINATED, true, Partial::None, false;
    t10_killed_inside_the_ledger_before_its_commit: "ledger.record_backup.before_commit=terminate", TERMINATED, true, Partial::None, false;
    t11_killed_after_the_ledger: "backup.ledger=terminate", TERMINATED, true, Partial::None, true;
    i1_disk_full_while_writing: "backup.partial.write=disk-full", INJECTED, false, Partial::None, false;
    i2_permission_denied_while_writing: "backup.partial.write=permission-denied", INJECTED, false, Partial::None, false;
    i3_a_failed_fsync: "backup.partial.sync=disk-full", INJECTED, false, Partial::None, false;
    c0_no_failpoint: "", OK, true, Partial::None, true;
}

/// The pre-check for T3: the archive is larger than one chunk, so a kill on the second write
/// leaves a torn, non-empty partial.
#[test]
fn the_archive_spans_more_than_one_chunk() {
    let store = store_dir();
    let target = tempfile::tempdir().unwrap();
    let (exit, _) = run_backup(store.path(), target.path(), "");
    assert_eq!(exit, OK);
    let size = std::fs::metadata(target.path().join(FIRST_FINAL))
        .unwrap()
        .len();
    assert!(size > CHUNK, "archive is {size} bytes");
}
