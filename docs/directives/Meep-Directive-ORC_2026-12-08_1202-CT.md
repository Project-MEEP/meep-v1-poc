# Meep-Directive-ORC_2026-12-08_1202-CT

| Field | Value |
|---|---|
| Targets | New branch `fix/002-no-silent-skip` from `origin/main`. No silent skip of data: the owner's rule (D152: "A silent skip hides data loss and that is NOT ok") applied to the confirmed findings of the silent-skip audits and Executive Coordination's data-loss review. Design: `Meep-WDP-7c`, the data-loss table (DL6, DL27, DL28, DL35; XDL1, XDL3, XDL7) and the design note for this PR; R8 (D164, D166) |
| Expected base | `origin/main` at `583c2e2` (#139 merged) or later. Check F1 to F4 first |
| Owner gate | Executive Coordination, 2026-12-08: go ahead with DL6, DL26, DL27 and DL28 as one PR ahead of 7c2b, within the owner's direction; XDL7 joins it; R8 in code (owner: "#139 follow-ups, go", D166). The merge go is the owner's |
| Not in this directive | XDL8 (#141); the first-run key confirmation (D165); DL26 (closed: unreachable by construction); D162's own text for the unclaimed refusal (interim: `backup-failed`) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**What it builds:**
- **DL6, D152 B:** `list_in`, the one classifier (#134), also leaves out a row with no `record_keys` row and counts it. A record whose key alone was destroyed is damage: a backup refuses it with its count (D145-C), and it is never skipped. The real snapshot and the test fake both work this way. `key_destroyed` stays empty until D152 C removes it. Six tests that pinned D147's skip change on purpose to expect damage:
  - `snapshot.rs`: `a_destroyed_key_is_damage_not_skipped`, and the "missing key row" case of `every_corruption_is_classified_once`;
  - `write_verify.rs`: `a_destroyed_key_is_damage_and_refuses_the_backup`, and `mixed_damage_is_counted_once_per_record` (now 3);
  - `snapshot_fake.rs`: `a_fake_snapshot_counts_a_destroyed_key_as_left_out`, `the_fake_snapshot_partitions_its_rows`.
- **DL27 (XDL1), the systemic gap:** `collect` refuses unless the fragments' `record_count`s add up to exactly the records the snapshot lists. Fewer means records no fragment claimed; more means one record claimed twice. The refusal is a new error, `BackupRecordsUnclaimed { count }`, with its own code, `E-BACKUP-RECORDS-UNCLAIMED`, and the confirmed `backup-failed` text until D162 gives it its own. The `record_count` contract in `meep-core` says so. One archive test pairs the test double `Named` with the notes fragment, since alone it now leaves the store's note unclaimed, which is refused.
- **DL28:** `slots::decode` refuses a key-slot file with two slots of one method.
- **XDL7:** a recovery-slot rewrap whose folder flush fails is an error. A keychain-slot rewrap still returns `Ok` (#140, N4).
- **DL35:** `log_store::verify_store`, used by health and `Records::verify`, treats an empty store log as `ChainBroken { first_seq: 0 }`. The generic `verify` still accepts an empty log (PLAN-17). `OutsideEdit` gains `erase_history` for the test.
- **R8 in code:** `restore_check::STREAMING = false`. `tests/r8_guard.rs` fails if any product source file calls `check_backup` or `restore_preview` outside meep-backup's `restore_check.rs` and `verify.rs`. It passes on both sides, as a regression guard; its break plants a call (N8). Accepted risk AR-01 cites it.

**Stop-if facts:**
- F1. `crates/meep-backup/src/restore_check.rs` exists (#139 merged) and has no `STREAMING`.
- F2. `crates/meep-core/src/errors.rs` has no `BackupRecordsUnclaimed`.
- F3. `crates/meep-storage/src/records.rs` has `fn key_destroyed_in`.
- F4. `crates/meep-storage/src/log_store.rs` has no `verify_store`.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.toml` and `Cargo.lock` do not change.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-08_1202-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/crates/meep-backup/src/restore_check.rs b/crates/meep-backup/src/restore_check.rs
index 8429f87..fe47780 100644
--- a/crates/meep-backup/src/restore_check.rs
+++ b/crates/meep-backup/src/restore_check.rs
@@ -8,6 +8,13 @@ use meep_core::errors::Error;
 use meep_core::fragment::{BackupFragment, Problem, Snapshot};
 use meep_core::messages::{MessageId, OwnerMessage};
 
+/// Whether reading a supplied archive streams its entries (verify while streaming, keep only known
+/// data, parse per entry). Until it does, the check holds entries in memory up to the D159 limits
+/// (accepted risk AR-01), so no production restore path may call it: build criterion R8, enforced by
+/// `tests/r8_guard.rs` (owner decisions D164, D166). The streaming item sets this to `true` and
+/// lifts the guard in the same change.
+pub const STREAMING: bool = false;
+
 /// The most problems a refusal lists; the rest are counted (FR-017, CHK033).
 pub const PROBLEM_LIMIT: usize = 100;
 
diff --git a/crates/meep-backup/src/writer.rs b/crates/meep-backup/src/writer.rs
index b86cbd1..df34d54 100644
--- a/crates/meep-backup/src/writer.rs
+++ b/crates/meep-backup/src/writer.rs
@@ -306,6 +306,7 @@ fn classify(e: &Error) -> Class {
         Error::Unreadable { .. } => Class::LeftOut,
         Error::BackupBuildRefused
         | Error::BackupRecordsLeftOut { .. }
+        | Error::BackupRecordsUnclaimed { .. }
         | Error::BackupFailed { .. } => Class::AsIs,
         // D147: a destroyed key never reaches the writer through `read` (it reads as
         // `Unreadable`, and fragments skip it); if one did, it did not finish.
diff --git a/crates/meep-backup/tests/archive.rs b/crates/meep-backup/tests/archive.rs
index 30a37d1..00bbdab 100644
--- a/crates/meep-backup/tests/archive.rs
+++ b/crates/meep-backup/tests/archive.rs
@@ -215,7 +215,9 @@ fn a_duplicate_or_malformed_fragment_id_is_refused() {
             "{id:?}"
         );
     }
-    assert!(build_archive(&snapshot, &[&Named("ok-2")], README).is_ok());
+    // A valid id is accepted. `Named` exports no records, so the notes fragment claims the store's one
+    // note; alone, `Named` would leave it unclaimed, which is refused (D152, DL27).
+    assert!(build_archive(&snapshot, &[&notes, &Named("ok-2")], README).is_ok());
 }
 
 /// A real store always has its first log entry; a snapshot with no head cannot be backed up.
diff --git a/crates/meep-backup/tests/r8_guard.rs b/crates/meep-backup/tests/r8_guard.rs
new file mode 100644
index 0000000..a64f4c4
--- /dev/null
+++ b/crates/meep-backup/tests/r8_guard.rs
@@ -0,0 +1,76 @@
+//! Build criterion R8 in code (owner decisions D164, D166; accepted risk AR-01): until reading a supplied
+//! archive streams (`restore_check::STREAMING`), no product code outside the check itself may call
+//! `check_backup` or `restore_preview`, so the in-memory peak is never reachable from a real restore.
+
+// ERR-01: tests may unwrap and expect.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_backup::restore_check::STREAMING;
+use std::path::{Path, PathBuf};
+
+/// The calls R8 forbids in product code while `STREAMING` is false.
+const GUARDED: [&str; 2] = ["check_backup(", "restore_preview("];
+
+/// Where they may appear: the check's own module, and the archive check it builds on.
+const ALLOWED: [&str; 2] = [
+    "crates/meep-backup/src/restore_check.rs",
+    "crates/meep-backup/src/verify.rs",
+];
+
+fn product_sources(dir: &Path, out: &mut Vec<PathBuf>) {
+    for entry in std::fs::read_dir(dir).unwrap() {
+        let path = entry.unwrap().path();
+        if path.is_dir() {
+            product_sources(&path, out);
+        } else if path.extension().is_some_and(|e| e == "rs") {
+            out.push(path);
+        }
+    }
+}
+
+/// Every call to a guarded function in a product source file of the workspace, outside the allowed
+/// files, as `path: line`. Comment lines do not count.
+fn guarded_calls(root: &Path) -> Vec<String> {
+    let mut files = Vec::new();
+    for krate in std::fs::read_dir(root.join("crates")).unwrap() {
+        let src = krate.unwrap().path().join("src");
+        if src.is_dir() {
+            product_sources(&src, &mut files);
+        }
+    }
+    let mut found = Vec::new();
+    for file in files {
+        let relative = file
+            .strip_prefix(root)
+            .unwrap()
+            .to_string_lossy()
+            .replace('\\', "/");
+        if ALLOWED.contains(&relative.as_str()) {
+            continue;
+        }
+        let text = std::fs::read_to_string(&file).unwrap();
+        for (n, line) in text.lines().enumerate() {
+            let code = line.trim_start();
+            if code.starts_with("//") {
+                continue;
+            }
+            if GUARDED.iter().any(|g| code.contains(g)) {
+                found.push(format!("{relative}:{}", n + 1));
+            }
+        }
+    }
+    found
+}
+
+/// R8 (break: a planted call in product code): while the archive check does not stream, nothing in
+/// product code calls it, so no real restore can reach its in-memory peak (AR-01).
+#[test]
+fn no_product_code_calls_the_archive_check_before_it_streams() {
+    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
+    let root = root.canonicalize().unwrap();
+    let calls = guarded_calls(&root);
+    assert!(
+        STREAMING || calls.is_empty(),
+        "R8: product code calls the archive check before it streams: {calls:?}"
+    );
+}
diff --git a/crates/meep-backup/tests/write_verify.rs b/crates/meep-backup/tests/write_verify.rs
index a1f9d29..ecdb16c 100644
--- a/crates/meep-backup/tests/write_verify.rs
+++ b/crates/meep-backup/tests/write_verify.rs
@@ -345,23 +345,20 @@ fn a_record_that_cannot_be_read_refuses_the_backup() {
     assert!(names(dir.path()).is_empty());
 }
 
-/// D147 (break K1: the fragment does not skip; K3: destroyed keys counted as left out): a record
-/// whose key alone was destroyed neither blocks the backup nor appears in it, and the manifest
-/// counts what was exported.
+/// D152 B (owner: "A silent skip hides data loss and that is NOT ok"): a record whose key alone was
+/// destroyed is damage, so the backup is refused with it in the count (D145-C) and no file is made.
+/// This replaces D147's skip on purpose.
 #[test]
-fn a_destroyed_key_does_not_block_the_backup_and_is_not_exported() {
+fn a_destroyed_key_is_damage_and_refuses_the_backup() {
     let dir = tempfile::tempdir().unwrap();
     let (store, clock) = support::store(2);
     let gone = store.list(None)[0].id;
     store.destroy_record_key(gone).unwrap();
-    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
-    assert_eq!(outcome.key_destroyed_skipped, 1);
-    assert_eq!(outcome.record_count, 1);
-    let bytes = std::fs::read(dir.path().join(&outcome.file_name)).unwrap();
-    let data = support::json(&bytes, "data/sample-notes.json");
-    let exported = data["records"].as_array().unwrap();
-    assert_eq!(exported.len(), 1);
-    assert!(exported.iter().all(|r| r["id"] != gone.to_string()));
+    assert_eq!(
+        backup(&store, clock.as_ref(), dir.path()),
+        Err(Error::BackupRecordsLeftOut { count: 1 })
+    );
+    assert!(names(dir.path()).is_empty());
 }
 
 /// D103-A, F12 (break: a prefix match, or the cleanup not run): exactly the partial names Meep
@@ -523,7 +520,7 @@ fn a_dangling_link_at_this_backups_partial_name_is_kept() {
 }
 
 /// Partition N2: mixed damage counts each record once. One left out (1), one listed but unreadable
-/// (1), one whose key alone was destroyed (0, skipped by D147): the refusal names 2.
+/// (1), one whose key alone was destroyed (1, damage under D152 B): the refusal names 3.
 #[test]
 fn mixed_damage_is_counted_once_per_record() {
     let dir = tempfile::tempdir().unwrap();
@@ -541,6 +538,77 @@ fn mixed_damage_is_counted_once_per_record() {
         clock.as_ref(),
         dir.path(),
     );
-    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 2 }));
+    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 3 }));
+    assert!(names(dir.path()).is_empty());
+}
+
+/// D152, no-silent-skip audit DL27 (break: the coverage check removed): a record whose address no
+/// fragment owns is not left out of a backup silently; the backup is refused with it counted, and no
+/// file is made.
+#[test]
+fn a_record_no_fragment_claims_refuses_the_backup() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    store
+        .register_address(
+            meep_core::address::Address::parse("Alpha.Meep.Sample.Other.Item").unwrap(),
+        )
+        .unwrap();
+    support::save(&store, "Alpha.Meep.Sample.Other.Item", "synthetic other");
+    assert_eq!(
+        backup(&store, clock.as_ref(), dir.path()),
+        Err(Error::BackupRecordsUnclaimed { count: 1 })
+    );
+    assert!(names(dir.path()).is_empty());
+}
+
+/// The same fragment under a second id: every record it exports is claimed twice.
+struct Twice(meep_core::testing::SampleFragment);
+
+impl meep_core::fragment::BackupFragment for Twice {
+    fn fragment_id(&self) -> &str {
+        "sample-twice"
+    }
+    fn fragment_version(&self) -> meep_core::fragment::FormatVersion {
+        self.0.fragment_version()
+    }
+    fn record_count(&self, data: &serde_json::Value) -> Option<u64> {
+        self.0.record_count(data)
+    }
+    fn export(&self, snapshot: &dyn Snapshot) -> Result<serde_json::Value, Error> {
+        self.0.export(snapshot)
+    }
+    fn schema(&self) -> serde_json::Value {
+        self.0.schema()
+    }
+    fn readme_section(&self) -> String {
+        self.0.readme_section()
+    }
+    fn validate(&self, data: &serde_json::Value) -> Vec<meep_core::fragment::Problem> {
+        self.0.validate(data)
+    }
+    fn apply(&self, data: &serde_json::Value, store: &dyn RecordStore) -> Result<(), Error> {
+        self.0.apply(data, store)
+    }
+}
+
+/// DL27: a record two fragments both claim is refused too, so the counts can never balance by luck.
+#[test]
+fn a_record_claimed_twice_refuses_the_backup() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let (notes, tasks) = support::fragments();
+    let twice = Twice(meep_core::testing::SampleFragment::notes());
+    let snapshot = store.snapshot();
+    assert_eq!(
+        write_backup(
+            &snapshot,
+            &[&notes, &tasks, &twice],
+            &store,
+            clock.as_ref(),
+            dir.path()
+        ),
+        Err(Error::BackupRecordsUnclaimed { count: 1 })
+    );
     assert!(names(dir.path()).is_empty());
 }
diff --git a/crates/meep-core/src/errors.rs b/crates/meep-core/src/errors.rs
index 95c78b5..f4b7ee5 100644
--- a/crates/meep-core/src/errors.rs
+++ b/crates/meep-core/src/errors.rs
@@ -99,6 +99,14 @@ pub enum Error {
     BackupRecordsLeftOut {
         count: u64,
     },
+    /// An owner backup was refused because the fragments together did not account for exactly the
+    /// records the snapshot lists: `count` records no fragment claimed (an address no fragment
+    /// owns, or a record a fragment left out), or claimed twice. No file is written; nothing is
+    /// skipped silently (owner decision D152; no-silent-skip audit, DL27). Shown with the
+    /// `backup-failed` text until its own text is confirmed (D162).
+    BackupRecordsUnclaimed {
+        count: u64,
+    },
 }
 
 impl fmt::Display for Error {
@@ -151,6 +159,8 @@ impl Error {
                 MessageId::BackupRecordsUnreadableInterim,
                 vec![("count", count.to_string())],
             ),
+            // D162 pending: the confirmed backup-failed text, until this refusal has its own.
+            Error::BackupRecordsUnclaimed { .. } => (MessageId::BackupFailed, Vec::new()),
             Error::KindExists
             | Error::UnknownKind
             | Error::DetailRefused { .. }
@@ -201,6 +211,7 @@ impl Error {
             Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
             Error::BackupFailed { .. } => "E-BACKUP-FAILED",
             Error::BackupRecordsLeftOut { .. } => "E-BACKUP-RECORDS-LEFT-OUT",
+            Error::BackupRecordsUnclaimed { .. } => "E-BACKUP-RECORDS-UNCLAIMED",
         }
     }
 
@@ -228,7 +239,8 @@ impl Error {
             | Error::BackupDamaged
             | Error::BackupBuildRefused
             | Error::BackupFailed { .. }
-            | Error::BackupRecordsLeftOut { .. } => None,
+            | Error::BackupRecordsLeftOut { .. }
+            | Error::BackupRecordsUnclaimed { .. } => None,
         }
     }
 
@@ -257,7 +269,8 @@ impl Error {
             | Error::BackupTooNew
             | Error::BackupDamaged
             | Error::BackupBuildRefused
-            | Error::BackupRecordsLeftOut { .. } => Cause::None,
+            | Error::BackupRecordsLeftOut { .. }
+            | Error::BackupRecordsUnclaimed { .. } => Cause::None,
         }
     }
 }
diff --git a/crates/meep-core/tests/errors.rs b/crates/meep-core/tests/errors.rs
index 55e9173..c5ffeda 100644
--- a/crates/meep-core/tests/errors.rs
+++ b/crates/meep-core/tests/errors.rs
@@ -42,6 +42,7 @@ fn ordinal(e: &Error) -> usize {
         Error::BackupBuildRefused => 19,
         Error::BackupFailed { .. } => 20,
         Error::BackupRecordsLeftOut { .. } => 21,
+        Error::BackupRecordsUnclaimed { .. } => 22,
     }
 }
 
@@ -98,6 +99,7 @@ fn expected_code(e: &Error) -> &'static str {
         Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
         Error::BackupFailed { .. } => "E-BACKUP-FAILED",
         Error::BackupRecordsLeftOut { .. } => "E-BACKUP-RECORDS-LEFT-OUT",
+        Error::BackupRecordsUnclaimed { .. } => "E-BACKUP-RECORDS-UNCLAIMED",
     }
 }
 
@@ -142,6 +144,7 @@ fn every_error() -> Vec<Error> {
             cause: Cause::Io(std::io::ErrorKind::StorageFull),
         },
         Error::BackupRecordsLeftOut { count: 2 },
+        Error::BackupRecordsUnclaimed { count: 1 },
     ]
 }
 
@@ -218,6 +221,7 @@ fn backup_failures_map_to_their_messages() {
         Error::BackupDamaged,
         Error::BackupBuildRefused,
         Error::BackupRecordsLeftOut { count: 2 },
+        Error::BackupRecordsUnclaimed { count: 1 },
     ] {
         assert_eq!(e.cause(), Cause::None);
     }
@@ -237,6 +241,12 @@ fn writing_a_backup_maps_its_two_failures_to_their_messages() {
     let m = left_out.message().unwrap();
     assert_eq!(m.id, MessageId::BackupRecordsUnreadableInterim);
     assert_eq!(m.args, vec![("count", "2".to_string())]);
+    // D152, DL27: records no fragment claimed are refused with the confirmed backup-failed text until
+    // their own text is confirmed (D162).
+    assert_eq!(
+        id_of(&Error::BackupRecordsUnclaimed { count: 1 }),
+        Some(MessageId::BackupFailed)
+    );
 }
 
 #[test]
diff --git a/crates/meep-core/tests/snapshot_fake.rs b/crates/meep-core/tests/snapshot_fake.rs
index 61831c2..2ca1920 100644
--- a/crates/meep-core/tests/snapshot_fake.rs
+++ b/crates/meep-core/tests/snapshot_fake.rs
@@ -48,8 +48,8 @@ fn a_test_can_leave_a_record_out_and_the_count_stays_the_same() {
 }
 
 /// Partition N3: the fake's rows partition exactly as a real snapshot's do. Every record is
-/// listed or left out, never both, and destroyed keys are a subset of the listed records,
-/// whatever a test leaves out, makes unreadable or destroys.
+/// listed or left out, never both, whatever a test leaves out, makes unreadable or destroys; a
+/// destroyed key is left out as damage (D152 B), so `key_destroyed` stays empty.
 #[test]
 fn the_fake_snapshot_partitions_its_rows() {
     let s = store();
@@ -66,7 +66,8 @@ fn the_fake_snapshot_partitions_its_rows() {
     snapshot.leave_out(ids[3]);
     let listed: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
     assert_eq!(listed.len() as u64 + snapshot.left_out(), 4);
-    assert_eq!(snapshot.key_destroyed(), [ids[2]]);
+    assert!(snapshot.key_destroyed().is_empty());
+    assert_eq!(listed, [ids[1]]);
     assert!(
         snapshot
             .key_destroyed()
@@ -75,15 +76,15 @@ fn the_fake_snapshot_partitions_its_rows() {
     );
 }
 
-/// D147: the fake reports a record whose key alone was destroyed, and still reads it as
-/// `Unreadable`, as the store does.
+/// D152 B: the fake counts a record whose key alone was destroyed as left out (damage), as the store
+/// does, never as a skipped "destroyed" key, and still reads it as `Unreadable`.
 #[test]
-fn a_fake_snapshot_reports_a_destroyed_key() {
+fn a_fake_snapshot_counts_a_destroyed_key_as_left_out() {
     let s = store();
     let id = s.list(None)[0].id;
     s.destroy_record_key(id).unwrap();
     let snapshot = s.snapshot();
-    assert_eq!(snapshot.key_destroyed(), [id]);
-    assert_eq!(snapshot.left_out(), 0);
+    assert!(snapshot.key_destroyed().is_empty());
+    assert_eq!(snapshot.left_out(), 1);
     assert_eq!(snapshot.read(id), Err(Error::Unreadable { id }));
 }
diff --git a/crates/meep-storage/src/outside_edit.rs b/crates/meep-storage/src/outside_edit.rs
index 5233a2b..499842e 100644
--- a/crates/meep-storage/src/outside_edit.rs
+++ b/crates/meep-storage/src/outside_edit.rs
@@ -24,6 +24,7 @@ const DROP_TRIGGERS: &str = "DROP TRIGGER IF EXISTS change_log_no_update;
     DROP TRIGGER IF EXISTS change_log_no_delete;";
 const CHANGE_ENTRY: &str = "UPDATE change_log SET kind = 'record_updated' WHERE seq = ?1";
 const REMOVE_ENTRY: &str = "DELETE FROM change_log WHERE seq = ?1";
+const ERASE_HISTORY: &str = "DELETE FROM change_log; DELETE FROM change_log_head;";
 /// Swapping an entry with the one after it, in three steps through a free position past the end.
 const MOVE_PAST_END: &str =
     "UPDATE change_log SET seq = (SELECT max(seq) FROM change_log) + 1 WHERE seq = ?1";
@@ -80,6 +81,14 @@ impl OutsideEdit {
         self.try_remove_entry(seq)
     }
 
+    /// Remove every entry and the head, as a hand edit erasing the whole history would.
+    pub fn erase_history(&mut self) -> Result<(), Error> {
+        self.drop_triggers()?;
+        sql::execute_batch(self.store.conn_mut(), ERASE_HISTORY).map_err(|_| Error::StoreFailed {
+            cause: meep_core::errors::Cause::None,
+        })
+    }
+
     /// Swap entry `seq` with the entry after it, as a hand edit would.
     pub fn move_entry(&mut self, seq: u64) -> Result<(), Error> {
         self.drop_triggers()?;
diff --git a/crates/meep-storage/src/slots.rs b/crates/meep-storage/src/slots.rs
index 3cb8141..4ca78c7 100644
--- a/crates/meep-storage/src/slots.rs
+++ b/crates/meep-storage/src/slots.rs
@@ -478,6 +478,79 @@ mod tests {
         );
     }
 
+    /// DL28, D152 (break: the one-slot-per-method check removed): a key-slot file with two slots of one
+    /// method does not open, so a rewrap can never drop the second slot silently.
+    #[test]
+    fn a_slot_file_with_two_slots_of_one_method_does_not_open() {
+        let dir = tempfile::tempdir().unwrap();
+        let data_key = DataKey::from_bytes([0x5A; 32]);
+        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
+        let store_id = store.header().unwrap().store_id;
+        drop(store);
+        let keychain = KeychainKey::from_bytes(rand::random());
+        let recovery = RecoveryKey::from_bytes(rand::random());
+        create(
+            dir.path(),
+            &store_id,
+            &data_key,
+            &keychain,
+            &recovery,
+            &clock(),
+        )
+        .unwrap();
+        let path = dir.path().join(SLOTS_FILE);
+        let mut doc: serde_json::Value =
+            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
+        let slots = doc["slots"].as_array_mut().unwrap();
+        let mut second = slots
+            .iter()
+            .find(|s| s["method"] == "keychain")
+            .unwrap()
+            .clone();
+        second["slot_id"] = serde_json::Value::from(99);
+        slots.push(second);
+        std::fs::write(&path, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();
+        assert!(matches!(
+            read(dir.path()),
+            Err(Error::StoreOpenFailed { .. })
+        ));
+    }
+
+    /// XDL7 (break: a recovery rewrap's failed flush ignored): a recovery-slot rewrap whose folder flush
+    /// fails is an error, so a recovery key is never treated as in force before its slot is durable.
+    #[test]
+    fn a_recovery_rewrap_with_a_failed_flush_is_an_error() {
+        let dir = tempfile::tempdir().unwrap();
+        let data_key = DataKey::from_bytes([0x5A; 32]);
+        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
+        let store_id = store.header().unwrap().store_id;
+        drop(store);
+        let keychain = KeychainKey::from_bytes(rand::random());
+        let recovery = RecoveryKey::from_bytes(rand::random());
+        create(
+            dir.path(),
+            &store_id,
+            &data_key,
+            &keychain,
+            &recovery,
+            &clock(),
+        )
+        .unwrap();
+        let new_bytes: [u8; 32] = rand::random();
+        meep_durable::probe::fail_next_sync(dir.path());
+        assert!(
+            replace(
+                dir.path(),
+                &data_key,
+                Method::Recovery,
+                &new_bytes,
+                None,
+                &clock(),
+            )
+            .is_err()
+        );
+    }
+
     /// FR-055, FOUND-12: replacing a slot rewraps the data key only. The database file is byte for
     /// byte unchanged, the new wrapping key opens the slot with a fresh nonce, the old one no
     /// longer does, and the other slot is untouched.
diff --git a/crates/meep-storage/tests/outside_edit.rs b/crates/meep-storage/tests/outside_edit.rs
index 86527b9..5764f15 100644
--- a/crates/meep-storage/tests/outside_edit.rs
+++ b/crates/meep-storage/tests/outside_edit.rs
@@ -92,6 +92,23 @@ fn an_edit_of_an_entry_that_does_not_exist_is_an_error() {
     assert_eq!(records(dir.path(), &keys).verify(), Ok(4));
 }
 
+/// DL35, D152 (break: an empty store log verifies): a store's whole history erased, entries and head
+/// alike, is a broken history at its first entry, never a sound history of nothing. Nothing that a
+/// real store holds (its `store_created` entry) may vanish silently.
+#[test]
+fn an_erased_history_is_broken_at_its_first_entry() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = InMemoryKeyStore::new();
+    store_with_three_records(dir.path(), &keys);
+    let mut outside = OutsideEdit::open(dir.path(), &keys).unwrap();
+    outside.erase_history().unwrap();
+    drop(outside);
+    let records = start(dir.path(), &keys)
+        .into_records(Arc::new(support::clock()))
+        .unwrap();
+    assert_eq!(records.verify(), Err(Error::ChainBroken { first_seq: 0 }));
+}
+
 /// FR-033, D75-A: a damaged last page is unreadable data at the next start, not a broken history.
 #[test]
 fn a_damaged_last_page_reads_as_unreadable_data() {
diff --git a/crates/meep-storage/tests/snapshot.rs b/crates/meep-storage/tests/snapshot.rs
index d728bcb..61c26f6 100644
--- a/crates/meep-storage/tests/snapshot.rs
+++ b/crates/meep-storage/tests/snapshot.rs
@@ -358,20 +358,22 @@ fn a_record_store_without_a_source_refuses_a_snapshot() {
     ));
 }
 
-/// D147 (as Executive Coordination reads it): a record whose key alone was destroyed (D55-A) is
-/// reported by `key_destroyed`, not counted in `left_out`; it still lists and still reads as
-/// `Unreadable`, as `ports.md` and `delete.rs` say.
+/// D152 B (owner: "A silent skip hides data loss and that is NOT ok"; break: `list_in` lists
+/// keyless rows again): a record whose key alone was destroyed (D55-A) is damage. It is left out and
+/// counted, so a backup refuses with it in the count (D145-C), and never reported as a destroyed key
+/// to be skipped. It still reads as `Unreadable`, as `ports.md` and `delete.rs` say. This replaces
+/// D147's skip on purpose.
 #[test]
-fn a_destroyed_key_is_reported_apart_from_left_out() {
+fn a_destroyed_key_is_damage_not_skipped() {
     let dir = tempfile::tempdir().unwrap();
     let f = fixture(dir.path());
     let kept = save(&f.records, CONTENT);
     let destroyed = save(&f.records, CONTENT);
     f.records.destroy_record_key(destroyed.id).unwrap();
     let snapshot = f.records.snapshot().unwrap();
-    assert_eq!(snapshot.key_destroyed(), [destroyed.id]);
-    assert_eq!(snapshot.left_out(), 0);
-    assert_eq!(snapshot.list(None).len(), 2);
+    assert!(snapshot.key_destroyed().is_empty());
+    assert_eq!(snapshot.left_out(), 1);
+    assert_eq!(snapshot.list(None).len(), 1);
     assert_eq!(
         snapshot.read(destroyed.id),
         Err(Error::Unreadable { id: destroyed.id })
@@ -451,13 +453,15 @@ fn every_corruption_is_classified_once() {
             key_destroyed: 0,
             refusal_count: 1,
         },
+        // D152 B: a missing key row is damage, left out and counted, no longer a skipped "destroyed"
+        // key (D147).
         Case {
             name: "missing key row",
             damage: &[MISSING_KEY],
-            left_out: 0,
-            listed: 1,
-            key_destroyed: 1,
-            refusal_count: 0,
+            left_out: 1,
+            listed: 0,
+            key_destroyed: 0,
+            refusal_count: 1,
         },
         Case {
             name: "damaged key",
diff --git a/specs/002-foundation/contracts/diagnostic-codes.md b/specs/002-foundation/contracts/diagnostic-codes.md
index d830cb7..ea058b0 100644
--- a/specs/002-foundation/contracts/diagnostic-codes.md
+++ b/specs/002-foundation/contracts/diagnostic-codes.md
@@ -36,6 +36,7 @@ The registry of every diagnostic code the foundation can produce (ERR-01, NAMING
 | `E-BACKUP-BUILD-REFUSED` | `BackupBuildRefused` | A backup could not be assembled: a duplicate, reserved or malformed fragment ID, data a fragment's own count cannot read, or a snapshot with no change log (programmer error) | `internal-error` |
 | `E-BACKUP-FAILED` | `BackupFailed` | An owner backup did not finish: writing, verifying, flushing or naming the file failed, or the target folder could not be read; no backup file was made and the store is unchanged (FR-043, T091) | `backup-failed` |
 | `E-BACKUP-RECORDS-LEFT-OUT` | `BackupRecordsLeftOut` | An owner backup was refused because records could not be read: rows the snapshot left out, or records whose read failed while it was written; nothing is written (D145-C, D146-A) | `backup-records-unreadable-interim` (until 7e) |
+| `E-BACKUP-RECORDS-UNCLAIMED` | `BackupRecordsUnclaimed` | An owner backup was refused because the fragments together did not account for exactly the records the snapshot lists: records no fragment claimed, or claimed twice; nothing is written, nothing is skipped silently (D152; no-silent-skip audit DL27) | `backup-failed` (until D162 gives it its own text) |
 
 Not an `Error` variant: `E-CLOCK-NO-LOCAL-OFFSET` is reported once per process when the local offset cannot be determined and times are shown in UTC (D99-A; `meep_core::clock`). It is code only; until the diagnostic log exists, it is dropped.
 
````

- **S1.2** Commit S0.1 and S1.1 with the subject `No silent skip: tests first (002:T091; D152; WDP-7c DL6, DL27, DL28, DL35, XDL7; R8)`.
- **S1.3** First side. Everything compiles: the new error, its classification in the writer, the test helper `erase_history` and the R8 guard come in S1. Exactly these tests fail:
  - meep-storage with `in-memory-key-store`: `a_destroyed_key_is_damage_not_skipped`, `an_erased_history_is_broken_at_its_first_entry`, `every_corruption_is_classified_once`, `slots::tests::a_recovery_rewrap_with_a_failed_flush_is_an_error`, `slots::tests::a_slot_file_with_two_slots_of_one_method_does_not_open`;
  - meep-backup: `a_destroyed_key_is_damage_and_refuses_the_backup`, `a_record_claimed_twice_refuses_the_backup`, `a_record_no_fragment_claims_refuses_the_backup`, `mixed_damage_is_counted_once_per_record`;
  - meep-core with `testing`: `a_fake_snapshot_counts_a_destroyed_key_as_left_out`, `the_fake_snapshot_partitions_its_rows`.

## S2. The fixes

- **S2.1** Apply:

````diff
diff --git a/crates/meep-backup/src/fragment.rs b/crates/meep-backup/src/fragment.rs
index a24a6bd..027b6eb 100644
--- a/crates/meep-backup/src/fragment.rs
+++ b/crates/meep-backup/src/fragment.rs
@@ -19,7 +19,11 @@ pub(crate) struct Collected {
 }
 
 /// Export every fragment from `snapshot`. A duplicate, reserved or malformed ID, or data the
-/// fragment's own count cannot read, is a programmer error (`BackupBuildRefused`).
+/// fragment's own count cannot read, is a programmer error (`BackupBuildRefused`). The fragments'
+/// counts must together equal the records the snapshot lists (less any `key_destroyed`, empty
+/// since D152 B): fewer means records no fragment claimed, more means a record claimed twice.
+/// Either is refused, `BackupRecordsUnclaimed` with the difference, so no record is ever left out
+/// of a backup silently (owner decision D152; no-silent-skip audit, DL27).
 pub(crate) fn collect(
     snapshot: &dyn Snapshot,
     fragments: &[&dyn BackupFragment],
@@ -31,7 +35,7 @@ pub(crate) fn collect(
             return Err(Error::BackupBuildRefused);
         }
     }
-    by_id
+    let collected: Vec<Collected> = by_id
         .into_iter()
         .map(|(id, fragment)| {
             let data = fragment.export(snapshot)?;
@@ -46,7 +50,21 @@ pub(crate) fn collect(
                 schema: json_bytes(&fragment.schema())?,
             })
         })
-        .collect()
+        .collect::<Result<_, Error>>()?;
+    let claimed = collected
+        .iter()
+        .try_fold(0u64, |sum, c| sum.checked_add(c.record_count))
+        .ok_or(Error::BackupBuildRefused)?;
+    let listed = u64::try_from(snapshot.list(None).len()).map_err(|_| Error::BackupBuildRefused)?;
+    let destroyed =
+        u64::try_from(snapshot.key_destroyed().len()).map_err(|_| Error::BackupBuildRefused)?;
+    let expected = listed.saturating_sub(destroyed);
+    if claimed != expected {
+        return Err(Error::BackupRecordsUnclaimed {
+            count: claimed.abs_diff(expected),
+        });
+    }
+    Ok(collected)
 }
 
 /// `^[a-z][a-z0-9-]*$`, and not an envelope entry's name.
diff --git a/crates/meep-backup/src/writer.rs b/crates/meep-backup/src/writer.rs
index df34d54..e20127a 100644
--- a/crates/meep-backup/src/writer.rs
+++ b/crates/meep-backup/src/writer.rs
@@ -308,8 +308,8 @@ fn classify(e: &Error) -> Class {
         | Error::BackupRecordsLeftOut { .. }
         | Error::BackupRecordsUnclaimed { .. }
         | Error::BackupFailed { .. } => Class::AsIs,
-        // D147: a destroyed key never reaches the writer through `read` (it reads as
-        // `Unreadable`, and fragments skip it); if one did, it did not finish.
+        // A destroyed key never reaches the writer through `read`: the snapshot leaves the record out
+        // as damage (D152 B), and a read of it is `Unreadable`. If one did, it did not finish.
         Error::RecordKeyDestroyed
         // Inside one snapshot, a listed id that is not found is a fragment fault.
         | Error::NotFound
diff --git a/crates/meep-core/src/fragment.rs b/crates/meep-core/src/fragment.rs
index d6e8f36..d2f4a6a 100644
--- a/crates/meep-core/src/fragment.rs
+++ b/crates/meep-core/src/fragment.rs
@@ -114,9 +114,11 @@ pub trait BackupFragment {
     /// The version of this fragment's data, kept in the manifest (CHK042).
     fn fragment_version(&self) -> FormatVersion;
 
-    /// How many records `data` holds, counted the feature's way, so the count can be checked
-    /// again from data read back (FR-043) or restored (FR-017); `None` when `data` is not in this
-    /// fragment's shape.
+    /// How many of the snapshot's listed records `data` holds, one for each record exported, so the
+    /// count can be checked again from data read back (FR-043) or restored (FR-017); `None` when
+    /// `data` is not in this fragment's shape. The backup writer refuses unless the fragments'
+    /// counts together equal the records the snapshot lists (`BackupRecordsUnclaimed`): every
+    /// listed record belongs to exactly one fragment, and none is skipped silently (D152, DL27).
     fn record_count(&self, data: &Value) -> Option<u64>;
 
     /// The feature's data, read from one snapshot. It skips every id in
diff --git a/crates/meep-core/src/testing.rs b/crates/meep-core/src/testing.rs
index 85fce34..c941e3a 100644
--- a/crates/meep-core/src/testing.rs
+++ b/crates/meep-core/src/testing.rs
@@ -105,16 +105,17 @@ impl FakeStore {
         FakeSnapshot {
             as_of: self.clock.now(),
             state: guard.clone(),
-            left_out: BTreeSet::new(),
-            unreadable: BTreeSet::new(),
             // A record whose key alone was destroyed (`destroy_record_key`) keeps its row and loses
-            // its key: the fake's model of D55-A. In id order, as the store gives them.
-            key_destroyed: guard
+            // its key (D55-A). It cannot be read, so it is damage: left out and counted, as the real
+            // store does (owner decision D152 B), never a skipped "destroyed" key.
+            left_out: guard
                 .records
                 .keys()
                 .filter(|id| !guard.keys.contains_key(id))
                 .copied()
                 .collect(),
+            unreadable: BTreeSet::new(),
+            key_destroyed: Vec::new(),
         }
     }
 
diff --git a/crates/meep-storage/src/log_store.rs b/crates/meep-storage/src/log_store.rs
index b96cf17..0cbb1f9 100644
--- a/crates/meep-storage/src/log_store.rs
+++ b/crates/meep-storage/src/log_store.rs
@@ -208,6 +208,17 @@ pub fn verify(conn: &Connection) -> Result<u64, Error> {
     checked
 }
 
+/// `verify` for a store's own log, which always holds at least its `store_created` entry at seq 0.
+/// A store log with no entries (and so no head) has lost its whole history, so it is
+/// `ChainBroken { first_seq: 0 }`, never a sound history of nothing (no-silent-skip audit, DL35;
+/// owner decision D152). The generic `verify` still verifies an empty log (PLAN-17).
+pub fn verify_store(conn: &Connection) -> Result<u64, Error> {
+    match verify(conn)? {
+        0 => Err(Error::ChainBroken { first_seq: 0 }),
+        checked => Ok(checked),
+    }
+}
+
 /// The chain check itself, for `verify`, which runs it inside one read snapshot: the store reads
 /// the rows and the head, and `change_log::verify_chain` judges them (D79-A).
 fn check_chain(conn: &Connection) -> Result<u64, Error> {
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 916492a..1d6645e 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -280,14 +280,11 @@ const SELECT_RECORD: &str = "SELECT r.alias, r.address, r.provenance, r.authorit
     r.updated_at, r.content_ct, r.content_nonce, k.wrapped_key, k.wrap_nonce
     FROM records r LEFT JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1";
 
-/// Rows with no `record_keys` row, which is how `shred::destroy_key` leaves a record whose key
-/// alone was destroyed (both key columns are NOT NULL). This only narrows the listed records; it
-/// never classifies a row on its own (see `key_destroyed_in`).
-const SELECT_KEYLESS: &str = "SELECT r.id FROM records r
-    WHERE NOT EXISTS (SELECT 1 FROM record_keys k WHERE k.record_id = r.id)";
-
-const SELECT_ENVELOPES: &str =
-    "SELECT id, address, provenance, authority, created_at, updated_at FROM records";
+/// Every row's envelope columns, and whether it has its `record_keys` row. A row without one (how
+/// `shred::destroy_key` leaves a record whose key alone was destroyed) cannot be decrypted, so
+/// `list_in` counts it as left out: damage, never a silent skip (owner decision D152 B).
+const SELECT_ENVELOPES: &str = "SELECT id, address, provenance, authority, created_at, updated_at,
+    EXISTS (SELECT 1 FROM record_keys k WHERE k.record_id = records.id) FROM records";
 
 const UPDATE_CONTENT: &str =
     "UPDATE records SET content_ct = ?2, content_nonce = ?3, updated_at = ?4 WHERE id = ?1";
@@ -414,10 +411,11 @@ impl Records {
             (log_store::head(store.conn())?, self.now())
         };
         // One classification (D147; EXE root-cause review on #134): every row is either listed or
-        // left out, and the destroyed keys are a subset of the listed records.
+        // left out. A keyless row is left out as damage (D152 B), so no record is ever called
+        // "key destroyed" and skipped: `key_destroyed` stays empty until the port goes (D152 C).
         let left_out = AtomicU64::new(0);
-        let listed = list_in(self.account_id, store.conn(), None, &left_out);
-        let key_destroyed = key_destroyed_in(store.conn(), &listed)?;
+        let _listed = list_in(self.account_id, store.conn(), None, &left_out);
+        let key_destroyed = Vec::new();
         Ok(StoreSnapshot::new(
             self,
             &self.wrap_subkey,
@@ -485,7 +483,7 @@ impl Records {
     /// FR-013): the number of entries checked, or `ChainBroken { first_seq }` at the first
     /// position where it deviates (D66-A, D67-A). Integrity only (T080).
     pub fn verify(&self) -> Result<u64, Error> {
-        log_store::verify(self.store()?.conn_mut())
+        log_store::verify_store(self.store()?.conn_mut())
     }
 
     fn count_left_out(&self) {
@@ -1113,30 +1111,6 @@ pub(crate) fn read_in(
     })
 }
 
-/// The records whose key alone was destroyed (D147): the `listed` records, which are intact,
-/// that have no `record_keys` row, in `id` order. They are taken only from what `list_in` listed,
-/// so a row that was left out (a malformed id or a damaged envelope) is never also called
-/// destroyed, and nothing here counts or parses on its own: `list_in` is the one classifier
-/// (Codex P2 and EXE root-cause review on #134). A query that fails is `StoreFailed`, because the
-/// snapshot could not tell destroyed records from unreadable ones.
-pub(crate) fn key_destroyed_in(
-    conn: &Connection,
-    listed: &[Envelope],
-) -> Result<Vec<RecordId>, Error> {
-    let keyless: std::collections::BTreeSet<String> =
-        sql::query_rows(conn, SELECT_KEYLESS, [], |r| r.get::<_, String>(0))
-            .map_err(|e| store_failed(&e))?
-            .into_iter()
-            .collect();
-    let mut ids: Vec<RecordId> = listed
-        .iter()
-        .filter(|e| keyless.contains(&e.id.to_string()))
-        .map(|e| e.id)
-        .collect();
-    ids.sort();
-    Ok(ids)
-}
-
 /// Envelopes ordered by `created_at`, then `id` (D49-A). A row that cannot be read as an envelope
 /// is left out, and a query that fails lists nothing; each adds one to `left_out` (D51-C,
 /// D54-A). Shared by the record store and the snapshot (T092).
@@ -1150,14 +1124,23 @@ pub(crate) fn list_in(
         left_out.fetch_add(1, Ordering::Relaxed);
     };
     let rows = sql::query_rows(conn, SELECT_ENVELOPES, [], |r| {
-        Ok((r.get::<_, String>(0)?, EnvelopeRow::read(r)?))
+        Ok((
+            r.get::<_, String>(0)?,
+            EnvelopeRow::read(r)?,
+            r.get::<_, bool>(6)?,
+        ))
     });
     let Ok(rows) = rows else {
         count();
         return Vec::new();
     };
     let mut envelopes = Vec::with_capacity(rows.len());
-    for (id, row) in &rows {
+    for (id, row, has_key) in &rows {
+        // A row without its key cannot be read: damage, counted, never skipped silently (D152 B).
+        if !has_key {
+            count();
+            continue;
+        }
         match id
             .parse()
             .ok()
diff --git a/crates/meep-storage/src/slots.rs b/crates/meep-storage/src/slots.rs
index 4ca78c7..2245dec 100644
--- a/crates/meep-storage/src/slots.rs
+++ b/crates/meep-storage/src/slots.rs
@@ -263,8 +263,13 @@ pub(crate) fn replace(
     // an error (review of #140, N4): if a power loss did bring the old slot back, its wrapping key no
     // longer matches the keychain, and the next start asks for the recovery key, which rewraps again
     // (D27-A). Reporting a failure for a rewrap that took effect would mislead the caller.
-    let _ = meep_durable::sync_dir(dir);
-    Ok(())
+    // A recovery slot is different (XDL7): if a power loss brought back the old one, the recovery key the
+    // owner was just given would no longer open the store. So for `Recovery`, an unflushed rewrap is an
+    // error, and the caller must not treat the new key as in force.
+    match meep_durable::sync_dir(dir) {
+        Err(e) if method == Method::Recovery => Err(io_failed(&e)),
+        _ => Ok(()),
+    }
 }
 
 /// Seal the data key for one slot: XChaCha20-Poly1305, a fresh random nonce, and associated data
@@ -378,6 +383,12 @@ fn decode(bytes: &[u8]) -> Option<Slots> {
             created_at: s.get("created_at")?.as_str()?.to_owned(),
         });
     }
+    // One slot per method (no-silent-skip audit, DL28): a file with two would let a rewrap's `retain` drop
+    // the second without a trace, so it is refused as unreadable, like any other malformed slot file.
+    let mut methods = std::collections::BTreeSet::new();
+    if !slots.iter().all(|s| methods.insert(s.method.as_str())) {
+        return None;
+    }
     Some(Slots {
         format_version,
         store_id,
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index 0e05032..7818fd0 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -480,7 +480,7 @@ fn health(store: &mut Store) -> Health {
     if !pages_read(conn) {
         return Health::Unreadable;
     }
-    match log_store::verify(conn) {
+    match log_store::verify_store(conn) {
         Ok(_) => Health::Sound,
         Err(Error::ChainBroken { first_seq }) => Health::HistoryBroken { first_seq },
         Err(_) => Health::Unreadable,
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index f14d8f4..7df01df 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -231,6 +231,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T091 [US5] Implement the backup writer in `crates/meep-backup/src/writer.rs` and `verify.rs`: temporary name, full verification, flush, rename, then record data-model.md store_header.last_successful_backup_at and append `backup_made`; the `backup-not-encrypted-warning` and `backup-made` messages are produced here (FR-023, FR-043, FR-044, PLAN-21, FOUND-06)
   - **Note 2026-12-08 (orchestrator, reversible):** done in 7b2b2: `meep_backup::write_backup` in `crates/meep-backup/src/writer.rs` and `verify.rs`. The file is written as `.partial`, closed, verified from disk, then published by hard link, which never replaces a file (check-then-rename where the file system has no links). Recording happens after publishing (D97-A, D98-A). D103-A cleanup; D145-C refusal (`BackupRecordsLeftOut`, interim text per D146-A; D148 open); D147 skips destroyed keys. T086 stays open; 7b2c closes it.
   - **Note 2026-12-08 (orchestrator, reversible):** a durability defect fixed (WDP-7c Revision 3, N1; Revision 4, X3). The writer's folder flush after publishing was POSIX-only, so on Windows it did nothing; `std::fs::File::open` cannot open a folder there. It now goes through the new std-only crate `crates/meep-durable` (`sync_dir`, `remove_durably`, `rename_no_replace`), which opens a folder with write access and `FILE_FLAG_BACKUP_SEMANTICS` on Windows. The same fix covers the first-run marker (its creation is now flushed before the store is made, and its removal is flushed on every platform; D26), and the key-slot rewrap (`slots::replace`), which had no folder flush on any platform. A test-only probe (`meep-durable/probe`) records each flush with the names the folder held, so the tests show each flush happens and what it made durable. Microsoft does not document that a folder flush persists name changes or orders them; recovery logic therefore decides from what is on disk (WDP-7c).
+  - **Note 2026-12-08 (orchestrator, reversible):** no silent skip of data (owner decision D152: "A silent skip hides data loss and that is NOT ok"; WDP-7c data-loss table). A record whose key alone was destroyed is now damage: left out and counted, so a backup refuses it (D152 B, replacing D147's skip). A backup is refused unless the fragments together account for exactly the records the snapshot lists (`BackupRecordsUnclaimed`, DL27). A key-slot file with two slots of one method does not open (DL28). A recovery-slot rewrap whose folder flush fails is an error (XDL7). A store's log with no entries is a broken history (DL35). Six tests that pinned D147's skip were changed on purpose to expect damage.
 - [x] T092 [US5] Implement the as-of snapshot in `crates/meep-storage/src/records.rs` (one read transaction for the whole export) and the post-backup check that returns the time for `backup-changes-after` when a change is newer than as-of (FR-018, FR-041, FR-042, FOUND-06)
   - **Note 2026-12-07 (orchestrator, reversible):** 7b2a (WDP-7b addendum): the snapshot is `Records::snapshot` and `StoreSnapshot` in `crates/meep-storage/src/snapshot.rs`, on its own read-only connection opened with no lock held, its moment fixed under the write mutex, closing with an owed-checkpoint retry (D101-A); reads share the record store's `list_in` and `read_in`. The port gained `Snapshot::left_out`, counted once per snapshot (D51-C, D54-A; its meaning for a backup is D145), and the fake `FakeSnapshot::set_left_out`. Executive Coordination's review (revision 1, 12 items) is folded in. The post-backup check is `BackupLedger::changed_after` (7b1, D97-A); the writer (T091) calls both in 7b2b.
 - [ ] T093 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore.rs` (5b, restore): restore into an empty store reproduces every record and re-exporting gives an equal backup; a non-empty store warns and requires "Replace everything"; "Replace everything" destroys the old keys and records and its outcome is stated in the owner-facing message (FR-017, FR-018, SC-004, NAMES-05)
````

- **S2.2** Commit with the subject `No silent skip: keyless rows are damage, every record claimed, one slot per method, a store log never empty (002:T091; D152; WDP-7c DL6, DL27, DL28, DL35, XDL7)`.
- **S2.3** Second side: every suite passes (S3).

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-backup/src/fragment.rs crates/meep-backup/src/restore_check.rs crates/meep-backup/src/writer.rs crates/meep-backup/tests/archive.rs crates/meep-backup/tests/r8_guard.rs crates/meep-backup/tests/write_verify.rs crates/meep-core/src/errors.rs crates/meep-core/src/fragment.rs crates/meep-core/src/testing.rs crates/meep-core/tests/errors.rs crates/meep-core/tests/snapshot_fake.rs crates/meep-storage/src/log_store.rs crates/meep-storage/src/outside_edit.rs crates/meep-storage/src/records.rs crates/meep-storage/src/slots.rs crates/meep-storage/src/startup.rs crates/meep-storage/tests/outside_edit.rs crates/meep-storage/tests/snapshot.rs docs/directives/Meep-Directive-ORC_2026-12-08_1202-CT.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/tasks.md " ]
[ -z "$(git diff origin/main...HEAD -- Cargo.toml Cargo.lock '*/Cargo.toml')" ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 520 --workspace
run 97 -p meep-backup
run 106 -p meep-backup --features failpoints
run 166 -p meep-core --features testing
run 204 -p meep-storage --features plaintext-test-store
run 232 -p meep-storage --features in-memory-key-store
run 209 -p meep-storage --features failpoints
run 1 -p meep-backup --test r8_guard
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
bash .github/scripts/check-unsound-offset.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

The counts are for Windows, on `583c2e2`.

**Clauses and fail-side breaks (each applied alone and run mechanically; each test must compile and fail):**

| # | Clause | Break | Must fail |
|---|---|---|---|
| N1 | A keyless row is damage, never skipped (real store) | `list_in` lists keyless rows again | `a_destroyed_key_is_damage_not_skipped` |
| N2 | The fake does the same | the fake leaves nothing out | `a_fake_snapshot_counts_a_destroyed_key_as_left_out` |
| N3 | Every listed record is claimed | the coverage check removed | `a_record_no_fragment_claims_refuses_the_backup` |
| N4 | No record is claimed twice | only "fewer" refused | `a_record_claimed_twice_refuses_the_backup` |
| N5 | One slot per method | the duplicate check removed | `slots::tests::a_slot_file_with_two_slots_of_one_method_does_not_open` |
| N6 | A store log is never empty | the empty case accepted | `an_erased_history_is_broken_at_its_first_entry` |
| N7 | A recovery rewrap's failed flush is an error | the error arm removed | `slots::tests::a_recovery_rewrap_with_a_failed_flush_is_an_error` |
| N8 | R8: no product call before streaming | a planted call | `no_product_code_calls_the_archive_check_before_it_streams` |

## S4. Finish

Push, then open a draft PR titled `No silent skip: keyless rows are damage, every record claimed, one slot per method, a store log never empty (002:T091; D152; WDP-7c DL6, DL27, DL28, DL35, XDL7; R8)`. The body gives:
- each fix;
- every test changed on purpose;
- the clause and break table;
- D162's interim text;
- AR-01 and R8.

Wait for CI. Don't mark it ready or merge.
