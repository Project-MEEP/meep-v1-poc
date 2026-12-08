# Meep-Directive-ORC_2026-12-08_2232-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-backup-crash` from `origin/main`. Wave 7b2c of spec 002 (Story 5): the crash tests and the last snapshot cases (T085, T086), and the 7b2c follow-ups from PL-81. Design: `Meep-WDP-7b_2026-12-07_1200-CT`, the 7b2c addendum and its Revision 1 (accepted at design level by Executive Coordination) |
| Expected base | `origin/main` at `e44a0a3` or later. Check F1 to F4 first |
| Owner gate | "7b go" (2026-12-07). D101-A, D102-A, D103-A, D145-C, D147; STD-02 as amended 2026-12-08 (D151: invariants, ownership) |
| Not in this directive | Restore (7c), damaged stores and the 7d items from PL-81 (`slots.rs` rewrap; `-wal`/`-shm` ownership by `exists()`), rescue backups (7e) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**What it builds:**
- **Failpoints:** `terminate@N`, `disk-full@N` and `permission-denied@N` act on the N-th hit only (`Action::TerminateAt`, `Action::ErrorAt`), with unit tests.
- **The writer:** a new failpoint, `backup.partial.sync`, sits before `sync_all`, so an injected error there stands for a failed fsync. The `PartialFile` doc is corrected: a panic in a release build aborts without Drop, so the next D103 sweep removes the file. The doc also states the durability scope.
- **The fake snapshot:**
  - `FakeSnapshot::set_left_out(n)` is replaced by `leave_out(id)`, which takes the record out of `list`, so the partition holds by construction.
  - `set_unreadable(id)` is added.
  - Changed tests: `snapshot_fake::a_test_can_set_the_count_and_it_stays_the_same` becomes `a_test_can_leave_a_record_out_and_the_count_stays_the_same`, and `write_verify::a_snapshot_that_left_records_out_is_refused` now calls `leave_out`. Neither loses coverage.
- **D102-A:** `meep-storage`'s `failpoints` feature gains `dep:meep-backup`, `meep-backup/failpoints` and `meep-core/testing`, with `meep-backup` as an optional dependency. `crash_child backup <dir> <fill> <target> <as_of> [save]` prints `saved` once the post-snapshot save returns. Its exits: Io gives INJECTED, `BackupRecordsLeftOut` gives REFUSED, anything else gives STORE_ERROR.
- **T086:** `tests/crash/backup.rs` has 15 rows (T1 to T11, I1 to I3, C0) and a pre-check that the archive spans two chunks. Every row checks the invariant (i) to (v) and the acknowledged-save rule.
- **T085 and the PL-81 nits:**
  - T085, in `tests/snapshot.rs`: the snapshot equals the log replayed to its head, by seq, with a clock stepped backwards giving the same result; and a batch is wholly in or wholly out.
  - The PL-81 nits: the link test checks the target's content, and there is a dangling-link test; the mixed-damage count is 2; and the fake's partition test.

**Stop-if facts:**
- F1. `crates/meep-core/src/failpoint.rs` has no `TerminateAt`.
- F2. `crates/meep-storage/Cargo.toml` has no `meep-backup`.
- F3. `crates/meep-storage/tests/crash/` has no `backup.rs`.
- F4. `crates/meep-core/src/testing.rs` has `pub fn set_left_out`.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.lock` changes by exactly one line, `+ "meep-backup",` (a workspace edge under `meep-storage`).

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-08_2232-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/crates/meep-backup/tests/write_verify.rs b/crates/meep-backup/tests/write_verify.rs
index f644d49..f5c3e90 100644
--- a/crates/meep-backup/tests/write_verify.rs
+++ b/crates/meep-backup/tests/write_verify.rs
@@ -12,6 +12,7 @@ use meep_backup::verify::verify_file;
 use meep_backup::{BackupOutcome, write_backup};
 use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
 use meep_core::errors::{Cause, Error};
+use meep_core::fragment::Snapshot;
 use meep_core::messages::MessageId;
 use meep_core::ports::{BackupLedger, ChangeLog, KeyCustody, Provenance, RecordStore};
 use meep_core::testing::FakeStore;
@@ -275,7 +276,8 @@ fn a_snapshot_that_left_records_out_is_refused() {
     let (store, clock) = support::store(1);
     let (notes, tasks) = support::fragments();
     let mut snapshot = store.snapshot();
-    snapshot.set_left_out(1);
+    let id = snapshot.list(None)[0].id;
+    snapshot.leave_out(id);
     let result = write_backup(
         &snapshot,
         &[&notes, &tasks],
@@ -462,5 +464,47 @@ fn a_link_at_this_backups_partial_name_is_not_deleted_on_failure() {
     let result = backup(&store, clock.as_ref(), dir.path());
     assert!(matches!(result, Err(Error::BackupFailed { .. })));
     assert!(std::fs::symlink_metadata(&link).is_ok());
-    assert!(target.exists());
+    assert_eq!(std::fs::read(&target).unwrap(), b"synthetic");
+}
+
+/// PL-81 N2: a dangling link at this backup's exact partial name is kept too, and the backup
+/// fails with the name taken.
+#[cfg(unix)]
+#[test]
+fn a_dangling_link_at_this_backups_partial_name_is_kept() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let link = dir.path().join("meep-backup-20261122T080000Z.zip.partial");
+    std::os::unix::fs::symlink(dir.path().join("nowhere"), &link).unwrap();
+    let result = backup(&store, clock.as_ref(), dir.path());
+    assert_eq!(
+        result,
+        Err(Error::BackupFailed {
+            cause: Cause::Io(std::io::ErrorKind::AlreadyExists)
+        })
+    );
+    assert!(std::fs::symlink_metadata(&link).is_ok());
+}
+
+/// Partition N2: mixed damage counts each record once. One left out (1), one listed but unreadable
+/// (1), one whose key alone was destroyed (0, skipped by D147): the refusal names 2.
+#[test]
+fn mixed_damage_is_counted_once_per_record() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(3);
+    let (notes, tasks) = support::fragments();
+    let ids: Vec<_> = store.list(None).iter().map(|e| e.id).collect();
+    store.destroy_record_key(ids[2]).unwrap();
+    let mut snapshot = store.snapshot();
+    snapshot.leave_out(ids[0]);
+    snapshot.set_unreadable(ids[1]);
+    let result = write_backup(
+        &snapshot,
+        &[&notes, &tasks],
+        &store,
+        clock.as_ref(),
+        dir.path(),
+    );
+    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 2 }));
+    assert!(names(dir.path()).is_empty());
 }
diff --git a/crates/meep-core/tests/snapshot_fake.rs b/crates/meep-core/tests/snapshot_fake.rs
index 9e9fca8..04a43b0 100644
--- a/crates/meep-core/tests/snapshot_fake.rs
+++ b/crates/meep-core/tests/snapshot_fake.rs
@@ -32,14 +32,52 @@ fn a_fake_snapshot_leaves_nothing_out_by_default() {
     assert_eq!(snapshot.list(None).len(), 1);
 }
 
+/// A record a test leaves out is no longer listed and counts once, whatever is listed after
+/// (replaces the old `set_left_out` count test, WDP-7b 7b2c Revision 1).
 #[test]
-fn a_test_can_set_the_count_and_it_stays_the_same() {
-    let mut snapshot = store().snapshot();
-    snapshot.set_left_out(2);
-    assert_eq!(snapshot.left_out(), 2);
-    snapshot.list(None);
+fn a_test_can_leave_a_record_out_and_the_count_stays_the_same() {
+    let s = store();
+    let mut snapshot = s.snapshot();
+    let id = snapshot.list(None)[0].id;
+    snapshot.leave_out(id);
+    assert_eq!(snapshot.left_out(), 1);
+    assert!(snapshot.list(None).is_empty());
     snapshot.list(Some("Beta"));
-    assert_eq!(snapshot.left_out(), 2);
+    assert_eq!(snapshot.left_out(), 1);
+    assert_eq!(snapshot.read(id), Err(Error::Unreadable { id }));
+}
+
+/// Partition N3: the fake's rows partition exactly as a real snapshot's do. Every record is
+/// listed or left out, never both, and destroyed keys are a subset of the listed records,
+/// whatever a test leaves out, makes unreadable or destroys.
+#[test]
+fn the_fake_snapshot_partitions_its_rows() {
+    let s = store();
+    for text in ["b", "c", "d"] {
+        s.save(ADDR, text.as_bytes().to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+    }
+    let ids: Vec<_> = s.list(None).iter().map(|e| e.id).collect();
+    s.destroy_record_key(ids[2]).unwrap();
+    s.destroy_record_key(ids[3]).unwrap();
+    let mut snapshot = s.snapshot();
+    snapshot.leave_out(ids[0]);
+    snapshot.set_unreadable(ids[1]);
+    snapshot.leave_out(ids[3]);
+    let listed: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
+    assert_eq!(listed.len() as u64 + snapshot.left_out(), 4);
+    assert!(
+        listed
+            .iter()
+            .all(|id| !snapshot.key_destroyed().contains(id) || ids[2] == *id)
+    );
+    assert_eq!(snapshot.key_destroyed(), [ids[2]]);
+    assert!(
+        snapshot
+            .key_destroyed()
+            .iter()
+            .all(|id| listed.contains(id))
+    );
 }
 
 /// D147: the fake reports a record whose key alone was destroyed, and still reads it as
diff --git a/crates/meep-storage/tests/crash/backup.rs b/crates/meep-storage/tests/crash/backup.rs
new file mode 100644
index 0000000..f7964ce
--- /dev/null
+++ b/crates/meep-storage/tests/crash/backup.rs
@@ -0,0 +1,318 @@
+//! A backup killed or failed at every step (spec 002 T086; SC-015, FR-043; owner decisions
+//! D98-A, D102-A, D103-A; WDP-7b, 7b2c Revision 1). A child process makes an owner backup into a
+//! folder of the test's own and is terminated at each backup failpoint, or gets an injected error.
+//! After each row the parent checks the invariant (i) to (v) and the acknowledged-save rule, then
+//! makes a second backup into the same folder. These tests prove process-crash ordering; power-loss
+//! durability rests on the sync, link and folder-sync order, which review checks. Synthetic values
+//! only.
+
+use super::support::child_exit;
+use meep_backup::verify::verify_file;
+use meep_backup::write_backup;
+use meep_core::address::Address;
+use meep_core::clock::{FixedClock, parse_rfc3339};
+use meep_core::ports::{BackupLedger, Provenance, RecordStore};
+use meep_core::testing::SampleFragment;
+use meep_storage::keys::DataKey;
+use meep_storage::records::{Access, Records};
+use meep_storage::store::Store;
+use std::path::{Path, PathBuf};
+use std::sync::Arc;
+
+const FILL: u8 = 0x5b;
+const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
+const TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
+const FIRST: &str = "2026-12-08T10:00:00Z";
+const SECOND: &str = "2026-12-08T11:00:00Z";
+const FIRST_FINAL: &str = "meep-backup-20261208T100000Z.zip";
+const FIRST_PARTIAL: &str = "meep-backup-20261208T100000Z.zip.partial";
+const SAVED_TEXT: &[u8] = b"Synthetic record saved during the backup.";
+/// The writer's chunk: `backup.partial.write` is hit once per chunk.
+const CHUNK: u64 = 64 * 1024;
+/// Records in each test store: 120 of 1 KiB pseudo-random hex, so the archive spans two chunks.
+const RECORDS: usize = 120;
+
+/// What a row leaves of the first backup's partial.
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+enum Partial {
+    None,
+    Empty,
+    /// One chunk written: a torn, non-empty file.
+    Torn,
+    /// Fully written (it verifies).
+    Full,
+    /// After the hard link: a second name for the final file.
+    SecondName,
+}
+
+struct Row {
+    spec: &'static str,
+    exit: i32,
+    final_file: bool,
+    partial: Partial,
+    time_set: bool,
+}
+
+fn records(dir: &Path, as_of: &str) -> Records {
+    let data_key = DataKey::from_bytes([FILL; 32]);
+    let clock = Arc::new(FixedClock::new(parse_rfc3339(as_of).unwrap()));
+    let store = Store::open(dir, &data_key.db_key().unwrap()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock,
+        Access::ReadWrite,
+    )
+    .unwrap()
+    .with_snapshot_source(dir, data_key.db_key().unwrap());
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    records
+        .register_address(Address::parse(TASKS).unwrap())
+        .unwrap();
+    records
+}
+
+/// A store with `RECORDS` synthetic records of 1 KiB pseudo-random hex (seeded, so every run
+/// writes the same bytes).
+fn store_dir() -> tempfile::TempDir {
+    let dir = tempfile::tempdir().unwrap();
+    let data_key = DataKey::from_bytes([FILL; 32]);
+    let clock = FixedClock::new(parse_rfc3339("2026-12-08T09:00:00Z").unwrap());
+    drop(Store::create(dir.path(), &data_key.db_key().unwrap(), &clock).unwrap());
+    let r = records(dir.path(), "2026-12-08T09:00:00Z");
+    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
+    for _ in 0..RECORDS {
+        let mut text = String::with_capacity(1024);
+        while text.len() < 1024 {
+            x ^= x << 13;
+            x ^= x >> 7;
+            x ^= x << 17;
+            text.push_str(&format!("{x:016x}"));
+        }
+        r.save(NOTES, text.into_bytes(), Provenance::Entered, vec![])
+            .unwrap();
+    }
+    dir
+}
+
+/// The decoys every row plants in the target folder; all must survive both backups.
+fn plant(target: &Path) -> Vec<PathBuf> {
+    let mut planted = vec![
+        target.join("meep-backup-20250101T000000Z.zip.partial.x"),
+        target.join("notes.txt"),
+    ];
+    std::fs::write(&planted[0], b"synthetic").unwrap();
+    std::fs::write(&planted[1], b"synthetic").unwrap();
+    let folder = target.join("meep-backup-20250102T000000Z.zip.partial");
+    std::fs::create_dir(&folder).unwrap();
+    planted.push(folder);
+    #[cfg(unix)]
+    {
+        let link = target.join("meep-backup-20250103T000000Z.zip.partial");
+        std::os::unix::fs::symlink(&planted[1], &link).unwrap();
+        planted.push(link);
+    }
+    planted
+}
+
+/// Run the child's backup with `spec`; return its exit code and whether it printed `saved`.
+fn run_backup(store: &Path, target: &Path, spec: &str) -> (i32, bool) {
+    let out = std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
+        .arg("backup")
+        .arg(store)
+        .arg(FILL.to_string())
+        .arg(target)
+        .arg(FIRST)
+        .arg("save")
+        .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
+        .output()
+        .expect("start crash_child");
+    let saw_saved = String::from_utf8_lossy(&out.stdout)
+        .lines()
+        .any(|l| l == "saved");
+    (out.status.code().unwrap_or(-1), saw_saved)
+}
+
+fn names(target: &Path) -> Vec<String> {
+    let mut names: Vec<String> = std::fs::read_dir(target)
+        .unwrap()
+        .map(|e| e.unwrap().file_name().into_string().unwrap())
+        .collect();
+    names.sort();
+    names
+}
+
+fn backup_made_entries(r: &Records) -> usize {
+    r.read_log(0..u64::MAX)
+        .iter()
+        .filter(|e| e.kind.as_str() == "backup_made")
+        .count()
+}
+
+/// One row: the first backup in a child, the invariant, then a second backup in this process.
+fn row(row: Row) {
+    let name = row.spec;
+    let store = store_dir();
+    let target = tempfile::tempdir().unwrap();
+    let planted = plant(target.path());
+    let (exit, saw_saved) = run_backup(store.path(), target.path(), row.spec);
+    assert_eq!(exit, row.exit, "{name}: exit");
+
+    // (i) only the decoys, at most this run's partial, and at most one final file.
+    let decoys: Vec<String> = planted
+        .iter()
+        .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
+        .collect();
+    let mut expected: Vec<String> = decoys.clone();
+    if row.final_file {
+        expected.push(FIRST_FINAL.to_string());
+    }
+    if row.partial != Partial::None {
+        expected.push(FIRST_PARTIAL.to_string());
+    }
+    expected.sort();
+    assert_eq!(
+        names(target.path()),
+        expected,
+        "{name}: (i) folder contents"
+    );
+
+    let fragments = (SampleFragment::notes(), SampleFragment::tasks());
+    let frags: [&dyn meep_core::fragment::BackupFragment; 2] = [&fragments.0, &fragments.1];
+    let partial = target.path().join(FIRST_PARTIAL);
+    let final_path = target.path().join(FIRST_FINAL);
+    match row.partial {
+        Partial::None => {}
+        Partial::Empty => assert_eq!(std::fs::metadata(&partial).unwrap().len(), 0, "{name}"),
+        Partial::Torn => assert_eq!(std::fs::metadata(&partial).unwrap().len(), CHUNK, "{name}"),
+        Partial::Full => assert!(
+            verify_file(&partial, &frags).is_ok(),
+            "{name}: full partial"
+        ),
+        Partial::SecondName => assert_eq!(
+            std::fs::read(&partial).unwrap(),
+            std::fs::read(&final_path).unwrap(),
+            "{name}: second name"
+        ),
+    }
+
+    // (ii) a final file verifies; (iii) time set iff exactly one backup_made, and the log verifies.
+    let r = records(store.path(), SECOND);
+    if row.final_file {
+        let manifest = verify_file(&final_path, &frags).expect("the final file verifies");
+        assert!(
+            manifest
+                .files
+                .iter()
+                .any(|f| f.path == "data/sample-notes.json")
+        );
+    }
+    let time = r.last_successful_backup().unwrap();
+    assert_eq!(
+        time.is_some(),
+        row.time_set,
+        "{name}: (iii) last-backup time"
+    );
+    if row.time_set {
+        assert!(row.final_file, "{name}: (ii) time set implies a final file");
+    }
+    assert_eq!(
+        backup_made_entries(&r),
+        usize::from(row.time_set),
+        "{name}: (iii) backup_made"
+    );
+    r.verify().expect("the change log verifies");
+
+    // Acknowledged saves and (iv): the save made after the snapshot is in the store, present iff
+    // the child printed `saved`, and never in the backup.
+    let saved_present = r
+        .list(None)
+        .iter()
+        .any(|e| r.read(e.id).unwrap().content == SAVED_TEXT);
+    assert_eq!(saved_present, saw_saved, "{name}: acknowledged save");
+    if row.final_file {
+        let bytes = std::fs::read(&final_path).unwrap();
+        let text = String::from_utf8_lossy(&bytes);
+        assert!(
+            !text.contains("saved during the backup"),
+            "{name}: (iv) snapshot only"
+        );
+    }
+
+    // (v) a second backup into the same folder succeeds, removes this run's stale partial, and
+    // leaves every decoy.
+    let snapshot = r.snapshot().unwrap();
+    let clock = FixedClock::new(parse_rfc3339(SECOND).unwrap());
+    write_backup(&snapshot, &frags, &r, &clock, target.path()).expect("the second backup");
+    drop(snapshot);
+    let after = names(target.path());
+    assert!(
+        !after.contains(&FIRST_PARTIAL.to_string()),
+        "{name}: (v) stale partial removed"
+    );
+    for decoy in &decoys {
+        assert!(after.contains(decoy), "{name}: (v) decoy {decoy} kept");
+    }
+    let finals = after
+        .iter()
+        .filter(|n| n.starts_with("meep-backup-2026") && n.ends_with(".zip"))
+        .count();
+    assert_eq!(
+        finals,
+        usize::from(row.final_file) + 1,
+        "{name}: (v) final files"
+    );
+}
+
+macro_rules! rows {
+    ($($test:ident: $spec:expr, $exit:expr, $final_file:expr, $partial:expr, $time:expr;)*) => {
+        $(
+            #[test]
+            fn $test() {
+                row(Row {
+                    spec: $spec,
+                    exit: $exit,
+                    final_file: $final_file,
+                    partial: $partial,
+                    time_set: $time,
+                });
+            }
+        )*
+    };
+}
+
+use child_exit::{INJECTED, OK, TERMINATED};
+
+rows! {
+    t1_killed_after_the_snapshot: "backup.snapshot=terminate", TERMINATED, false, Partial::None, false;
+    t2_killed_before_the_first_write: "backup.partial.write=terminate", TERMINATED, false, Partial::Empty, false;
+    t3_killed_mid_write: "backup.partial.write=terminate@2", TERMINATED, false, Partial::Torn, false;
+    t4_killed_before_the_sync: "backup.partial.sync=terminate", TERMINATED, false, Partial::Full, false;
+    t5_killed_after_writing: "backup.partial.written=terminate", TERMINATED, false, Partial::Full, false;
+    t6_killed_after_verifying: "backup.verified=terminate", TERMINATED, false, Partial::Full, false;
+    t7_killed_before_publishing: "backup.publish=terminate", TERMINATED, false, Partial::Full, false;
+    t8_killed_after_publishing: "backup.published=terminate", TERMINATED, true, Partial::SecondName, false;
+    t9_killed_after_removing_the_partial: "backup.partial.removed=terminate", TERMINATED, true, Partial::None, false;
+    t10_killed_inside_the_ledger_before_its_commit: "ledger.record_backup.before_commit=terminate", TERMINATED, true, Partial::None, false;
+    t11_killed_after_the_ledger: "backup.ledger=terminate", TERMINATED, true, Partial::None, true;
+    i1_disk_full_while_writing: "backup.partial.write=disk-full", INJECTED, false, Partial::None, false;
+    i2_permission_denied_while_writing: "backup.partial.write=permission-denied", INJECTED, false, Partial::None, false;
+    i3_a_failed_fsync: "backup.partial.sync=disk-full", INJECTED, false, Partial::None, false;
+    c0_no_failpoint: "", OK, true, Partial::None, true;
+}
+
+/// The pre-check for T3: the archive is larger than one chunk, so a kill on the second write
+/// leaves a torn, non-empty partial.
+#[test]
+fn the_archive_spans_more_than_one_chunk() {
+    let store = store_dir();
+    let target = tempfile::tempdir().unwrap();
+    let (exit, _) = run_backup(store.path(), target.path(), "");
+    assert_eq!(exit, OK);
+    let size = std::fs::metadata(target.path().join(FIRST_FINAL))
+        .unwrap()
+        .len();
+    assert!(size > CHUNK, "archive is {size} bytes");
+}
diff --git a/crates/meep-storage/tests/crash/main.rs b/crates/meep-storage/tests/crash/main.rs
index bdd8318..1253bdf 100644
--- a/crates/meep-storage/tests/crash/main.rs
+++ b/crates/meep-storage/tests/crash/main.rs
@@ -9,6 +9,7 @@
 mod support;
 
 mod apply;
+mod backup;
 mod delete;
 mod save;
 mod unexpected_stop;
diff --git a/crates/meep-storage/tests/snapshot.rs b/crates/meep-storage/tests/snapshot.rs
index 6b33d34..252c04f 100644
--- a/crates/meep-storage/tests/snapshot.rs
+++ b/crates/meep-storage/tests/snapshot.rs
@@ -14,7 +14,7 @@ use meep_core::address::Address;
 use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
 use meep_core::errors::{Cause, Error};
 use meep_core::fragment::Snapshot;
-use meep_core::ports::{Envelope, KeyCustody, Provenance, RecordStore};
+use meep_core::ports::{Change, Envelope, KeyCustody, Provenance, RecordStore};
 use meep_storage::keys::DataKey;
 use meep_storage::records::{Access, Records};
 use meep_storage::store::Store;
@@ -536,3 +536,147 @@ fn every_corruption_is_classified_once() {
         );
     }
 }
+
+/// Per record: each change's seq and the content after it (`None` once deleted).
+type History = std::collections::BTreeMap<meep_core::ids::RecordId, Vec<(u64, Option<Vec<u8>>)>>;
+
+/// The newest change-log seq.
+fn log_seq(records: &Records) -> u64 {
+    records.read_log(0..u64::MAX).last().unwrap().seq
+}
+
+/// T085 (FR-041, FR-042), by seq only (WDP-7b 7b2c Revision 1, item 6): replaying every change
+/// whose seq is at or before the snapshot's head gives exactly what the snapshot lists and reads.
+/// No clock value is used: `backwards` steps the clock back between operations, and the result is
+/// the same.
+fn the_snapshot_is_the_log_replayed_to_its_head(backwards: bool) {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    // Per record: its history as (seq of the change, content after it, or None once deleted).
+    let mut history: History = std::collections::BTreeMap::new();
+    let step = |f: &Fixture| {
+        if backwards {
+            let earlier = f.clock.now() - time::Duration::hours(1);
+            f.clock.set(earlier);
+        }
+    };
+    let a = save(&f.records, b"a1");
+    history
+        .entry(a.id)
+        .or_default()
+        .push((log_seq(&f.records), Some(b"a1".to_vec())));
+    step(&f);
+    let b = save(&f.records, b"b1");
+    history
+        .entry(b.id)
+        .or_default()
+        .push((log_seq(&f.records), Some(b"b1".to_vec())));
+    step(&f);
+    let a2 = f
+        .records
+        .update(a.id, a.updated_at, b"a2".to_vec(), vec![])
+        .unwrap();
+    history
+        .entry(a.id)
+        .or_default()
+        .push((log_seq(&f.records), Some(b"a2".to_vec())));
+
+    let snapshot = f.records.snapshot().unwrap();
+    let head = snapshot.log_head().unwrap().seq;
+    assert_eq!(head, log_seq(&f.records));
+
+    step(&f);
+    let c = save(&f.records, b"c1");
+    history
+        .entry(c.id)
+        .or_default()
+        .push((log_seq(&f.records), Some(b"c1".to_vec())));
+    step(&f);
+    f.records
+        .update(a.id, a2.updated_at, b"a3".to_vec(), vec![])
+        .unwrap();
+    history
+        .entry(a.id)
+        .or_default()
+        .push((log_seq(&f.records), Some(b"a3".to_vec())));
+    step(&f);
+    f.records.delete(b.id, vec![]).unwrap();
+    history
+        .entry(b.id)
+        .or_default()
+        .push((log_seq(&f.records), None));
+
+    // The expected view: each record's last change at or before the head.
+    let mut expected = std::collections::BTreeMap::new();
+    for (id, changes) in &history {
+        if let Some((_, Some(content))) = changes.iter().rfind(|(seq, _)| *seq <= head) {
+            expected.insert(*id, content.clone());
+        }
+    }
+    let listed: std::collections::BTreeMap<_, _> = snapshot
+        .list(None)
+        .iter()
+        .map(|e| (e.id, snapshot.read(e.id).unwrap().content))
+        .collect();
+    assert_eq!(listed, expected, "backwards clock: {backwards}");
+    assert_eq!(snapshot.log_head().unwrap().seq, head);
+}
+
+#[test]
+fn the_snapshot_is_the_log_replayed_to_its_head_by_seq() {
+    the_snapshot_is_the_log_replayed_to_its_head(false);
+}
+
+#[test]
+fn the_snapshot_is_the_log_replayed_to_its_head_with_the_clock_stepped_back() {
+    the_snapshot_is_the_log_replayed_to_its_head(true);
+}
+
+fn batch(f: &Fixture, texts: &[&str]) -> Vec<Envelope> {
+    f.records
+        .apply(
+            texts
+                .iter()
+                .map(|t| Change::Save {
+                    address: NOTES.to_string(),
+                    content: t.as_bytes().to_vec(),
+                    provenance: Provenance::Entered,
+                    events: vec![],
+                })
+                .collect(),
+        )
+        .unwrap()
+}
+
+/// T085, FR-018 (Revision 1, item 7): a batch committed before the snapshot is wholly in it, and
+/// one committed while it is open is wholly out of it, with the snapshot's head unchanged. This
+/// proves the commit boundary; WAL gives the mid-batch guarantee. Break: a snapshot read outside
+/// its pinned transaction makes "wholly out" fail.
+#[test]
+fn a_batch_is_wholly_in_or_wholly_out_of_a_snapshot() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let before = batch(&f, &["one", "two", "three"]);
+    let snapshot = f.records.snapshot().unwrap();
+    let head = snapshot.log_head();
+    let during = batch(&f, &["four", "five", "six"]);
+    let listed: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
+    for e in &before {
+        assert!(
+            listed.contains(&e.id),
+            "a batch before the snapshot is wholly in"
+        );
+    }
+    for e in &during {
+        assert!(
+            !listed.contains(&e.id),
+            "a batch during the snapshot is wholly out"
+        );
+        assert_eq!(snapshot.read(e.id), Err(Error::NotFound));
+    }
+    assert_eq!(
+        snapshot.log_head(),
+        head,
+        "a later commit does not move the head"
+    );
+}
````

- **S1.2** Commit S0.1 and S1.1 with the subject `Backup: crash and snapshot tests first (002:T085, T086; D102-A, D147; PL-81)`.
- **S1.3** First side:
  - `cargo test -p meep-core --features testing --test snapshot_fake` and `cargo test -p meep-backup --test write_verify` do not compile. They fail only for the missing `leave_out` and `set_unreadable`.
  - `cargo test -p meep-storage --features failpoints --test crash` does not compile. The only error is the unresolved crate `meep_backup`.
  - `cargo test -p meep-storage --test snapshot` passes: 19 passed. The T085 tests pin behaviour 7b2a already built.

## S2. Failpoints, the child, the fake and the doc

- **S2.1** Apply:

````diff
diff --git a/Cargo.lock b/Cargo.lock
index 1adcd35..fd0b9ef 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -1761,6 +1761,7 @@ dependencies = [
  "hmac",
  "keyring",
  "keyring-core",
+ "meep-backup",
  "meep-core",
  "proptest",
  "rand",
diff --git a/crates/meep-backup/src/writer.rs b/crates/meep-backup/src/writer.rs
index 3576a34..778079b 100644
--- a/crates/meep-backup/src/writer.rs
+++ b/crates/meep-backup/src/writer.rs
@@ -144,10 +144,15 @@ pub fn write_backup(
 
 /// The `.partial` file this backup created, and nothing else (D150; Codex P2 on #134). Only a
 /// successful `create_new` makes one, so no path can remove a name this call did not create: a
-/// link, folder or file that already held the name is left alone. Dropped while armed (an error,
-/// an early return or a panic before publishing) it removes the file, best effort: the name never
-/// looks like a finished backup (FR-043), and the next backup removes it if this does not
-/// (D103-A).
+/// link, folder or file that already held the name is left alone. Dropped while armed (an error
+/// or an early return before publishing, or an unwinding panic in a test build) it removes the
+/// file, best effort: the name never looks like a finished backup (FR-043). A release build aborts
+/// on panic without running Drop, and a crash or kill does not run it either: there the next
+/// backup's D103-A sweep removes the stale partial.
+///
+/// Durability: these steps give process-crash ordering. Power-loss durability rests on the order
+/// `sync_all` on the partial, then the hard link, then the folder sync on POSIX, checked by
+/// review (WDP-7b 7b2c Revision 1, item 5).
 struct PartialFile<'a> {
     path: &'a Path,
     armed: bool,
@@ -210,6 +215,8 @@ fn write_verify_publish(
         file.write_all(chunk).map_err(|e| io_failed(e.kind()))?;
     }
     file.flush().map_err(|e| io_failed(e.kind()))?;
+    // An injected error here stands for a failed fsync (WDP-7b 7b2c Revision 1).
+    point("backup.partial.sync")?;
     file.sync_all().map_err(|e| io_failed(e.kind()))?;
     drop(file);
     point("backup.partial.written")?;
diff --git a/crates/meep-core/src/failpoint.rs b/crates/meep-core/src/failpoint.rs
index 894d593..cc88f9f 100644
--- a/crates/meep-core/src/failpoint.rs
+++ b/crates/meep-core/src/failpoint.rs
@@ -16,9 +16,15 @@ pub enum Action {
     Terminate,
     /// Return an I/O error of this kind (for example `StorageFull`, `PermissionDenied`).
     Error(io::ErrorKind),
+    /// `Terminate` on the N-th hit of the name only (N counts from 1); earlier and later hits pass.
+    /// Lets a crash test stop part-way through a loop, for example a torn write (WDP-7b 7b2c).
+    TerminateAt(u32),
+    /// `Error` on the N-th hit only.
+    ErrorAt(io::ErrorKind, u32),
 }
 
-/// Parse `name=action;name=action`; actions are `terminate`, `disk-full`, `permission-denied`.
+/// Parse `name=action;name=action`; actions are `terminate`, `disk-full`, `permission-denied`,
+/// each optionally followed by `@N` (N >= 1) to act on the N-th hit only.
 pub fn parse_spec(spec: &str) -> Result<Vec<(String, Action)>, String> {
     if spec.is_empty() {
         return Ok(Vec::new());
@@ -31,11 +37,23 @@ pub fn parse_spec(spec: &str) -> Result<Vec<(String, Action)>, String> {
             if name.is_empty() {
                 return Err(format!("failpoint entry {part:?} has no name"));
             }
-            let action = match action {
-                "terminate" => Action::Terminate,
-                "disk-full" => Action::Error(io::ErrorKind::StorageFull),
-                "permission-denied" => Action::Error(io::ErrorKind::PermissionDenied),
-                other => return Err(format!("unknown failpoint action {other:?}")),
+            let (kind, nth) = match action.split_once('@') {
+                None => (action, None),
+                Some((kind, n)) => match n.parse::<u32>() {
+                    Ok(n) if n >= 1 => (kind, Some(n)),
+                    _ => return Err(format!("failpoint entry {part:?} has a bad hit number")),
+                },
+            };
+            let action = match (kind, nth) {
+                ("terminate", None) => Action::Terminate,
+                ("terminate", Some(n)) => Action::TerminateAt(n),
+                ("disk-full", None) => Action::Error(io::ErrorKind::StorageFull),
+                ("disk-full", Some(n)) => Action::ErrorAt(io::ErrorKind::StorageFull, n),
+                ("permission-denied", None) => Action::Error(io::ErrorKind::PermissionDenied),
+                ("permission-denied", Some(n)) => {
+                    Action::ErrorAt(io::ErrorKind::PermissionDenied, n)
+                }
+                (other, _) => return Err(format!("unknown failpoint action {other:?}")),
             };
             Ok((name.to_string(), action))
         })
@@ -49,8 +67,9 @@ mod active {
     use std::io;
     use std::sync::{Mutex, OnceLock, PoisonError};
 
-    fn registry() -> &'static Mutex<HashMap<String, Action>> {
-        static REGISTRY: OnceLock<Mutex<HashMap<String, Action>>> = OnceLock::new();
+    /// Each armed name: its action and how many times it has been hit since it was set.
+    fn registry() -> &'static Mutex<HashMap<String, (Action, u32)>> {
+        static REGISTRY: OnceLock<Mutex<HashMap<String, (Action, u32)>>> = OnceLock::new();
         REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
     }
 
@@ -59,7 +78,7 @@ mod active {
             .lock()
             // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
             .unwrap_or_else(PoisonError::into_inner)
-            .insert(name.to_string(), action);
+            .insert(name.to_string(), (action, 0));
     }
 
     pub fn remove(name: &str) {
@@ -108,12 +127,24 @@ mod active {
     }
 
     pub fn hit(name: &str) -> io::Result<()> {
-        let action = registry()
-            .lock()
-            // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
-            .unwrap_or_else(PoisonError::into_inner)
-            .get(name)
-            .copied();
+        let action = {
+            let mut registry = registry()
+                .lock()
+                // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
+                .unwrap_or_else(PoisonError::into_inner);
+            match registry.get_mut(name) {
+                None => None,
+                Some((action, hits)) => {
+                    *hits = hits.saturating_add(1);
+                    match *action {
+                        Action::TerminateAt(n) if *hits == n => Some(Action::Terminate),
+                        Action::ErrorAt(kind, n) if *hits == n => Some(Action::Error(kind)),
+                        Action::TerminateAt(_) | Action::ErrorAt(..) => None,
+                        other => Some(other),
+                    }
+                }
+            }
+        };
         match action {
             None => Ok(()),
             Some(Action::Error(kind)) => Err(io::Error::new(
@@ -121,6 +152,7 @@ mod active {
                 format!("injected failure at failpoint {name}"),
             )),
             Some(Action::Terminate) => std::process::exit(FAILPOINT_EXIT_CODE),
+            Some(Action::TerminateAt(_) | Action::ErrorAt(..)) => Ok(()),
         }
     }
 }
@@ -242,4 +274,34 @@ mod tests {
             .unwrap();
         assert_eq!(status.code(), Some(FAILPOINT_EXIT_CODE));
     }
+
+    /// WDP-7b 7b2c: `@N` acts on the N-th hit only; earlier and later hits pass.
+    #[test]
+    fn an_nth_hit_failpoint_acts_once_on_that_hit() {
+        set("test.nth", Action::ErrorAt(io::ErrorKind::StorageFull, 2));
+        assert!(hit("test.nth").is_ok());
+        assert_eq!(
+            hit("test.nth").unwrap_err().kind(),
+            io::ErrorKind::StorageFull
+        );
+        assert!(hit("test.nth").is_ok());
+        remove("test.nth");
+    }
+
+    #[test]
+    fn a_spec_string_parses_hit_numbers_and_refuses_bad_ones() {
+        assert_eq!(
+            parse_spec("a=terminate@2;b=disk-full@3").unwrap(),
+            vec![
+                ("a".to_string(), Action::TerminateAt(2)),
+                (
+                    "b".to_string(),
+                    Action::ErrorAt(io::ErrorKind::StorageFull, 3)
+                ),
+            ]
+        );
+        for bad in ["a=terminate@0", "a=terminate@x", "a=terminate@"] {
+            assert!(parse_spec(bad).is_err(), "{bad}");
+        }
+    }
 }
diff --git a/crates/meep-core/src/testing.rs b/crates/meep-core/src/testing.rs
index 814c9d3..543c36b 100644
--- a/crates/meep-core/src/testing.rs
+++ b/crates/meep-core/src/testing.rs
@@ -21,7 +21,7 @@ use crate::ports::{
 };
 use serde_json::{Value, json};
 use sha2::{Digest, Sha256};
-use std::collections::BTreeMap;
+use std::collections::{BTreeMap, BTreeSet};
 use std::ops::Range;
 use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
 use time::{Duration, OffsetDateTime, Time, UtcOffset};
@@ -105,7 +105,8 @@ impl FakeStore {
         FakeSnapshot {
             as_of: self.clock.now(),
             state: guard.clone(),
-            left_out: 0,
+            left_out: BTreeSet::new(),
+            unreadable: BTreeSet::new(),
             // A record whose key alone was destroyed (`destroy_record_key`) keeps its row and loses
             // its key: the fake's model of D55-A. In id order, as the store gives them.
             key_destroyed: guard
@@ -465,15 +466,26 @@ impl KeyCustody for FakeStore {
 pub struct FakeSnapshot {
     as_of: OffsetDateTime,
     state: State,
-    left_out: u64,
+    /// Records this snapshot left out, as a real snapshot leaves out a row whose id or envelope
+    /// does not read (D51-C). Not listed; `left_out` is their number.
+    left_out: BTreeSet<RecordId>,
+    /// Listed records whose read fails, as for a damaged key or content.
+    unreadable: BTreeSet<RecordId>,
     key_destroyed: Vec<RecordId>,
 }
 
 impl FakeSnapshot {
-    /// Make the snapshot report `n` records it could not read, as a real store's snapshot does
-    /// for damaged rows (D51-C), so a writer's handling of a non-zero count can be tested (D145).
-    pub fn set_left_out(&mut self, n: u64) {
-        self.left_out = n;
+    /// Leave record `id` out, as a real snapshot does for a damaged row (D51-C): it is no longer
+    /// listed, it counts in `left_out`, and it is never a destroyed key. The partition holds by
+    /// construction: every record is either listed or left out (WDP-7b 7b2c Revision 1).
+    pub fn leave_out(&mut self, id: RecordId) {
+        self.left_out.insert(id);
+        self.key_destroyed.retain(|d| *d != id);
+    }
+
+    /// Make record `id` list but fail to read, as for a damaged key or content (D145-C).
+    pub fn set_unreadable(&mut self, id: RecordId) {
+        self.unreadable.insert(id);
     }
 }
 
@@ -487,13 +499,17 @@ impl Snapshot for FakeSnapshot {
             .records
             .values()
             .filter(|r| address_prefix.is_none_or(|p| r.envelope.address.has_prefix(p)))
+            .filter(|r| !self.left_out.contains(&r.envelope.id))
             .map(|r| r.envelope.clone())
             .collect()
     }
 
     fn read(&self, id: RecordId) -> Result<Record, Error> {
         let stored = self.state.records.get(&id).ok_or(Error::NotFound)?;
-        if !self.state.keys.contains_key(&id) {
+        if self.left_out.contains(&id)
+            || self.unreadable.contains(&id)
+            || !self.state.keys.contains_key(&id)
+        {
             return Err(Error::Unreadable { id });
         }
         Ok(Record {
@@ -520,9 +536,9 @@ impl Snapshot for FakeSnapshot {
         head
     }
 
-    /// Zero unless a test set a count with `set_left_out`.
+    /// How many records a test left out with `leave_out`.
     fn left_out(&self) -> u64 {
-        self.left_out
+        u64::try_from(self.left_out.len()).unwrap_or(u64::MAX)
     }
 
     fn key_destroyed(&self) -> &[RecordId] {
diff --git a/crates/meep-storage/Cargo.toml b/crates/meep-storage/Cargo.toml
index ea17852..bb09e0a 100644
--- a/crates/meep-storage/Cargo.toml
+++ b/crates/meep-storage/Cargo.toml
@@ -29,6 +29,9 @@ tempfile = "3"
 serde_json = "1"
 serde_json_canonicalizer = "0.4.1"
 time = "0.3"
+# The backup writer, only for the crash-test child's `backup` command (owner decision D102-A):
+# reachable through the test-only `failpoints` feature, so a release build never has it.
+meep-backup = { path = "../meep-backup", version = "0.0.0", optional = true }
 
 # SQLCipher: vendored OpenSSL on Windows; bundled elsewhere, which uses the system OpenSSL on Linux
 # and Apple CommonCrypto on macOS (T038, PLAN-14; checked by tests/cipher_build.rs).
@@ -47,7 +50,9 @@ proptest = "1.12.0"
 plaintext-test-store = []
 in-memory-key-store = []
 # Crash hooks and the crash-test child process (PLAN-18, T031).
-failpoints = ["meep-core/failpoints"]
+# With it, the crash child can make a backup (D102-A): the writer, its failpoints, and the
+# synthetic sample fragments from meep-core's test fakes.
+failpoints = ["meep-core/failpoints", "dep:meep-backup", "meep-backup/failpoints", "meep-core/testing"]
 
 # The crash-test child process: built only with the test-only `failpoints` feature, so a release
 # build never contains it (FOUND-07, T031).
diff --git a/crates/meep-storage/src/bin/crash_child.rs b/crates/meep-storage/src/bin/crash_child.rs
index aaa9759..f683088 100644
--- a/crates/meep-storage/src/bin/crash_child.rs
+++ b/crates/meep-storage/src/bin/crash_child.rs
@@ -4,7 +4,10 @@
 //! Usage: `crash_child <create|open|hold|save> <absolute store dir> <key fill byte>`,
 //! `crash_child delete <absolute store dir> <key fill byte> <record id>`, or
 //! `crash_child apply <absolute store dir> <key fill byte> <record id to update> <record id to
-//! delete>`. Failpoints come from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after`
+//! delete>`, or `crash_child backup <absolute store dir> <key fill byte> <target dir> <as_of RFC
+//! 3339> [save]` (T086, D102-A): an owner backup of the two sample fragments into the target folder
+//! at a fixed `as_of`; with `save`, one record is saved after the snapshot and `saved` is printed
+//! as soon as that save returns, before the backup is written. Failpoints come from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after`
 //! wrap the operation; the store's own failpoints fire inside it. `hold` opens the store, writes
 //! `ready` on stdout and keeps it open until stdin closes (the two-process helper). `delete`, `save`
 //! and `apply` open the store under the data key of 32 fill bytes with the record store, where the
@@ -67,6 +70,16 @@ fn main() -> ExitCode {
             };
         }
         "save" => return exit(save(dir, fill)),
+        "backup" => {
+            let (Some(target), Some(as_of)) = (args.get(4), args.get(5)) else {
+                return ExitCode::from(EXIT_USAGE);
+            };
+            let Ok(as_of) = meep_core::clock::parse_rfc3339(as_of) else {
+                return ExitCode::from(EXIT_USAGE);
+            };
+            let with_save = args.get(6).is_some_and(|a| a == "save");
+            return backup(dir, fill, Path::new(target), as_of, with_save);
+        }
         "apply" => {
             let (Some(update), Some(delete)) = (id(4), id(5)) else {
                 return ExitCode::from(EXIT_USAGE);
@@ -128,6 +141,88 @@ fn save(dir: &Path, fill: u8) -> Result<(), Error> {
         .map(|_| ())
 }
 
+/// T086 (D102-A): an owner backup of the two sample fragments into `target` at a fixed `as_of`.
+/// It writes only inside `target`, which the test made (L11). Exit codes: OK; INJECTED for an
+/// injected I/O error (`BackupFailed { cause: Io }`); REFUSED for `BackupRecordsLeftOut`;
+/// STORE_ERROR for anything else. A `terminate` failpoint ends the process with its own code.
+fn backup(
+    dir: &Path,
+    fill: u8,
+    target: &Path,
+    as_of: time::OffsetDateTime,
+    with_save: bool,
+) -> ExitCode {
+    use meep_backup::write_backup;
+    use meep_core::errors::Cause;
+    use meep_core::testing::SampleFragment;
+    let clock = Arc::new(meep_core::clock::FixedClock::new(as_of));
+    let records = match sample_records(dir, fill, clock.clone()) {
+        Ok(records) => records,
+        Err(_) => return ExitCode::from(EXIT_STORE_ERROR),
+    };
+    let Ok(snapshot) = records.snapshot() else {
+        return ExitCode::from(EXIT_STORE_ERROR);
+    };
+    if with_save {
+        let saved = records.save(
+            SAMPLE_NOTES,
+            b"Synthetic record saved during the backup.".to_vec(),
+            Provenance::Entered,
+            Vec::new(),
+        );
+        if saved.is_err() {
+            return ExitCode::from(EXIT_STORE_ERROR);
+        }
+        let mut out = std::io::stdout();
+        if out
+            .write_all(b"saved\n")
+            .and_then(|()| out.flush())
+            .is_err()
+        {
+            return ExitCode::from(EXIT_STORE_ERROR);
+        }
+    }
+    let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
+    match write_backup(
+        &snapshot,
+        &[&notes, &tasks],
+        &records,
+        clock.as_ref(),
+        target,
+    ) {
+        Ok(_) => ExitCode::from(EXIT_OK),
+        Err(Error::BackupFailed {
+            cause: Cause::Io(_),
+        }) => ExitCode::from(EXIT_INJECTED),
+        Err(Error::BackupRecordsLeftOut { .. }) => ExitCode::from(EXIT_REFUSED),
+        Err(_) => ExitCode::from(EXIT_STORE_ERROR),
+    }
+}
+
+/// The sample fragments' note address and its task twin (meep-core's synthetic fragments).
+const SAMPLE_NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
+const SAMPLE_TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
+
+/// The record store with a snapshot source and the sample addresses registered, on `clock`.
+fn sample_records(
+    dir: &Path,
+    fill: u8,
+    clock: Arc<meep_core::clock::FixedClock>,
+) -> Result<Records, Error> {
+    let data_key = DataKey::from_bytes([fill; 32]);
+    let store = Store::open(dir, &data_key.db_key()?)?;
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey()?,
+        clock,
+        Access::ReadWrite,
+    )?
+    .with_snapshot_source(dir, data_key.db_key()?);
+    records.register_address(Address::parse(SAMPLE_NOTES)?)?;
+    records.register_address(Address::parse(SAMPLE_TASKS)?)?;
+    Ok(records)
+}
+
 /// One batch: update `update`, delete `delete`, save a new record (T057).
 fn apply(dir: &Path, fill: u8, update: RecordId, delete: RecordId) -> Result<(), ApplyError> {
     let whole = |error| ApplyError { index: None, error };
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index ed3615c..03a0667 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -216,8 +216,10 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-07 (orchestrator, reversible):** owner-backup half done in 7b2b1 (WDP-7b, 7b2b Revision 1, item 9): `crates/meep-backup/tests/readme.rs` checks the six topics in order, the format version and as-of moment, each feature's section once in fragment-ID order, no placeholder left, no rescue section, the D100-A jargon list, and ASCII with LF line endings. The rescue half (what could not be read) is 7e, so the box stays open.
 - [x] T084 [P] [US5] Write failing tests in `crates/meep-backup/tests/write_verify.rs`: a backup is written under a `.partial` name, verified (archive readable, every file's SHA-256 matches, every record present, read-me present), flushed and renamed; a failure at any step leaves no file with a final name and returns `backup-failed`; `data-model.md store_header.last_successful_backup_at` is written only after the rename (FR-043, FR-044, SC-015, FOUND-06)
   - **Note 2026-12-08 (orchestrator, reversible):** done in 7b2b2: `crates/meep-backup/tests/write_verify.rs`, `verify.rs` and `write_failpoints.rs` (the failpoints run in-process; killing a child at each is T086, 7b2c). Verification refuses a changed entry whose zip CRC is valid by its SHA-256 alone (7b2b Revision 1, item 2).
-- [ ] T085 [P] [US5] Write failing tests in `crates/meep-storage/tests/backup_snapshot.rs`: saves made while a backup runs are not delayed and are not in the backup, which shows the store as of its start; after the backup, the "changes after <time>" information is available exactly when a later change exists; a multi-record change is either wholly in or wholly out (FR-018, FR-041, FR-042, SC-016)
-- [ ] T086 [P] [US5] Write failing crash tests in `crates/meep-storage/tests/crash/backup.rs`: terminating the process at every failpoint during a backup, and injecting disk-full and permission-denied errors while writing it, leaves either a verified backup or no backup-named file, and saves made during the backup survive (SC-015, FR-043)
+- [x] T085 [P] [US5] Write failing tests in `crates/meep-storage/tests/backup_snapshot.rs`: saves made while a backup runs are not delayed and are not in the backup, which shows the store as of its start; after the backup, the "changes after <time>" information is available exactly when a later change exists; a multi-record change is either wholly in or wholly out (FR-018, FR-041, FR-042, SC-016)
+  - **Note 2026-12-08 (orchestrator, reversible):** done across 7b2a and 7b2c (WDP-7b 7b2c Revision 1) in `crates/meep-storage/tests/snapshot.rs`. A save during a backup is not delayed and is not in it (7b2a). The snapshot equals the change log replayed to its head, by seq only, with a clock stepped backwards giving the same result. A batch committed before the snapshot is wholly in, and one committed during it is wholly out, with the head unchanged. "Changes after" is `changed_after` by seq (7b1).
+- [x] T086 [P] [US5] Write failing crash tests in `crates/meep-storage/tests/crash/backup.rs`: terminating the process at every failpoint during a backup, and injecting disk-full and permission-denied errors while writing it, leaves either a verified backup or no backup-named file, and saves made during the backup survive (SC-015, FR-043)
+  - **Note 2026-12-08 (orchestrator, reversible):** done in 7b2c: `crates/meep-storage/tests/crash/backup.rs`, through `crash_child backup` (D102-A). There are 15 rows: a kill at each backup failpoint, including a torn write (`terminate@2`) and inside the ledger's transaction, plus disk-full, permission-denied and a failed fsync injected, plus a control. Each row checks the invariant: the folder holds the decoys, at most one partial and at most one final file; a final file verifies; the last-backup time is set exactly when one `backup_made` exists; the log verifies; an acknowledged save survives and is not in the backup; a second backup succeeds, removes the stale partial and keeps the decoys. These tests prove process-crash ordering; power-loss durability rests on the sync, link and folder-sync order, checked by review.
 - [x] T087 [P] [US5] Write failing tests in `crates/meep-backup/tests/version.rs`: the manifest carries the format version; a newer major version is refused with `restore-version-too-new` and nothing is guessed; a newer minor version with the same major is read and unknown members are ignored (FR-039, FOUND-05)
   - **Note 2026-12-06 (owner, D91-B, D127-A):** done in `crates/meep-backup/tests/version.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): `read_manifest` refuses a greater major format with `BackupTooNew` before parsing the rest, reads a greater minor ignoring unknown members, and gives `BackupDamaged` (`restore-backup-damaged`, D91-B) for every manifest that does not read; `check_fragment_versions` applies the same rule per fragment (CHK042, D127-A).
 - [x] T088 [US5] Implement the fragment collection and the manifest in `crates/meep-backup/src/manifest.rs` and `fragment.rs` over the `BackupFragment` trait: export within one read snapshot, schema per fragment (`schemars`), counts and checksums (FR-016, FR-036, FOUND-01, PLAN-21) **[UNBLOCKS 001]**
````

- **S2.2** Commit with the subject `Backup: the crash tests and the last snapshot cases (002:T085, T086; D102-A, D103-A, D147; PL-81)`.
- **S2.3** Second side: `crash` backup rows 16 passed (with `--features failpoints`); `snapshot_fake` 4 passed; `write_verify` 17 passed on Windows (19 on unix, where the two link tests run); `cargo test -p meep-core --lib failpoint` 10 passed.

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-backup/src/writer.rs crates/meep-backup/tests/write_verify.rs crates/meep-core/src/failpoint.rs crates/meep-core/src/testing.rs crates/meep-core/tests/snapshot_fake.rs crates/meep-storage/Cargo.toml crates/meep-storage/src/bin/crash_child.rs crates/meep-storage/tests/crash/backup.rs crates/meep-storage/tests/crash/main.rs crates/meep-storage/tests/snapshot.rs docs/directives/Meep-Directive-ORC_2026-12-08_2232-CT.md specs/002-foundation/tasks.md " ]
[ "$(git diff origin/main...HEAD -- Cargo.lock | grep -E '^[+-][^+-]')" = '+ "meep-backup",' ]
if cargo tree -q -p meep-storage -e normal | grep -q meep-backup; then echo 'meep-backup reachable without failpoints'; exit 1; fi
cargo tree -q -p meep-storage -e normal --features failpoints | grep -q meep-backup
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 473 --workspace
run 73 -p meep-backup
run 82 -p meep-backup --features failpoints
run 166 -p meep-core --features testing
run 199 -p meep-storage --features plaintext-test-store
run 225 -p meep-storage --features in-memory-key-store
run 204 -p meep-storage --features failpoints
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
bash .github/scripts/check-unsound-offset.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

**Fail-side breaks (checked on the prototype, one at a time; each is caught):**

| Break | Caught by |
|---|---|
| B4: the writer writes the final name directly | all 15 rows and the chunk pre-check |
| Recording before publishing | 14 rows (every row but T1) |
| The guard disarmed | I1, I2, I3 |
| The sweep removed | T2 to T8: (v) finds the stale partial |
| The sweep loosened to a prefix | every row: (v) finds a decoy gone |
| `@N` ignored | T3 |
| A snapshot read outside its pinned transaction | `a_batch_is_wholly_in_or_wholly_out_of_a_snapshot`, both by-seq replays, and 5 more snapshot tests |

## S4. Finish

Push, then open a draft PR titled `Backup: the crash tests and the last snapshot cases (002:T085, T086; D102-A, D103-A, D147; PL-81)`. The body includes:
- the test that proves each invariant clause (i) to (v), and each break;
- every existing test that changed because `set_left_out` became `leave_out`;
- the durability scope;
- one correction: the T085 rule replays the log up to the head, because Revision 1's one-line form ("listed iff last change ≤ head") would fail for a record updated after the snapshot.

Wait for CI. Don't mark it ready or merge.
