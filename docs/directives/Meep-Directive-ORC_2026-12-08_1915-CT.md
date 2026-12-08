# Meep-Directive-ORC_2026-12-08_1915-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-backup-writer` from `origin/main`. Wave 7b2b2 of spec 002 (Story 5): the owner-backup writer and its verification (T084, T091). Design: `Meep-WDP-7b_2026-12-07_1200-CT`: the 7b2b addendum, 7b2b Revision 1 (items 1 to 15, accepted at design level by Executive Coordination), "D147 design", and "D146 answered, D148 proposed" / "D148 answered" |
| Expected base | `origin/main` at `3d63360` or later. Check F1 to F5 first |
| Owner gate | "7b go" (2026-12-07). D97-A, D98-A, D99-A, D103-A, D144-A, D145-C, D146-A, D147 (owner: "Not A, but not B either. Do it right now to align with the design contract."; Executive Coordination's reading (i-b)), D148-A |
| Not in this directive | Crash tests and the remaining snapshot cases (T085, T086; 7b2c). The rescue backup and the full refusal text (7e). The start-up record check, see-and-delete, and the guide page (7d, D148-A) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**Size, recorded (Revision 1, item 9):** about 1,490 lines. About 600 are product code. The writer, `verify` and the D147 port are one unit, and about 800 are its tests (55%). Splitting the code from its own tests would break tests-first, so the size is accepted rather than split again.

**What it builds:**
- **`meep_backup::write_backup(snapshot, fragments, ledger, clock, target_dir) -> Result<BackupOutcome, Error>`.** The steps:
  - The D145-C check on `left_out`.
  - D103-A cleanup of exact stale `.partial` names.
  - The D104-A read-me and `build_archive`, with a no-wildcard `classify` of build errors.
  - Writing the `.partial` on one handle, then `sync_all` and close.
  - `verify_file` on a fresh open.
  - Publishing by `hard_link`, which never replaces a file (check-then-rename only where the file system has no links). The early existence check is a fail-fast only.
  - Then `record_backup` (D98-A on failure) and `changed_after` (an error shows the pair).
  - Codes go in `BackupOutcome::diagnostics` (`meep_backup::codes`).
- **`verify::{verify_file, verify_bytes}`:** the zip and manifest read; each listed entry's size and SHA-256; no unlisted entry; each fragment's own count; and a read-me that is not empty. Every failure is `BackupFailed`.
- **Errors:**
  - `BackupFailed { cause }` (`E-BACKUP-FAILED`, maps to `backup-failed`).
  - `BackupRecordsLeftOut { count }` (`E-BACKUP-RECORDS-LEFT-OUT`, maps to `backup-records-unreadable-interim` with `count`, per D146-A and D148-A).
  - Two new messages: `backup-records-unreadable` (used from 7e) and its interim form.
- **D147 (i-b):**
  - `Snapshot::key_destroyed()`: in the port, in `StoreSnapshot` (a declared `NOT EXISTS` query), and in `FakeSnapshot`.
  - `SampleFragment::export` skips those ids.
  - `read` and `list` are unchanged.
- **The `meep-backup` `failpoints` feature:** eight failpoints, each named with its position in Revision 1, item 11.
- **S3, its own commit, `.github/`:**
  - `check-unsound-offset.sh`, in the guard job;
  - its planted test, `test-unsound-offset.sh`, in the agent-rules job;
  - `cargo test -p meep-backup --features failpoints`, in the unit job.

  **This commit needs the owner's `review-path-owner-approved` label** (D142-A).

**Stop-if facts:**
- F1. `crates/meep-backup/src/` has no `writer.rs` and no `verify.rs`.
- F2. `crates/meep-core/src/fragment.rs` has no `key_destroyed`.
- F3. `crates/meep-core/src/errors.rs` has no `BackupFailed`.
- F4. `crates/meep-backup/templates/READ-ME-FIRST.txt` exists (7b2b1, #133).
- F5. `.github/scripts/` has no `check-unsound-offset.sh`.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.lock` changes by exactly one line: `+ "tempfile",` (the dev-dependency edge for `meep-backup`; no new crate).
- T086 stays open; 7b2c closes it.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-08_1915-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/Cargo.lock b/Cargo.lock
index 33da677..1adcd35 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -1729,6 +1729,7 @@ dependencies = [
  "serde",
  "serde_json",
  "sha2",
+ "tempfile",
  "time",
  "zip",
 ]
diff --git a/crates/meep-backup/Cargo.toml b/crates/meep-backup/Cargo.toml
index 870bdac..509a001 100644
--- a/crates/meep-backup/Cargo.toml
+++ b/crates/meep-backup/Cargo.toml
@@ -9,6 +9,11 @@ publish.workspace = true
 [lints]
 workspace = true
 
+[features]
+# Crash hooks for the backup writer's failpoint tests (PLAN-18); test-only, never in a release
+# build (FOUND-07).
+failpoints = ["meep-core/failpoints"]
+
 [dependencies]
 meep-core = { path = "../meep-core", version = "0.0.0" }
 serde = { version = "1", features = ["derive"] }
@@ -22,3 +27,4 @@ time = "0.3"
 # The synthetic fragments and the fake snapshot; a dev-only edge, so a release build never sees them (FOUND-07).
 meep-core = { path = "../meep-core", version = "0.0.0", features = ["testing"] }
 jsonschema = { version = "0.64.1", default-features = false }
+tempfile = "3"
diff --git a/crates/meep-backup/tests/verify.rs b/crates/meep-backup/tests/verify.rs
new file mode 100644
index 0000000..984c9c6
--- /dev/null
+++ b/crates/meep-backup/tests/verify.rs
@@ -0,0 +1,135 @@
+//! Verifying a written backup by reading it back (spec 002 T084, T091; FR-043; WDP-7b 7b2b
+//! Revision 1, item 2). Each case changes one thing in a good archive and keeps everything else
+//! consistent, so only the check under test can refuse it. Synthetic values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_backup::build_archive;
+use meep_backup::manifest::Manifest;
+use meep_backup::verify::verify_bytes;
+use meep_core::errors::{Cause, Error};
+use sha2::{Digest, Sha256};
+use std::io::{Cursor, Write};
+use zip::write::SimpleFileOptions;
+use zip::{CompressionMethod, ZipWriter};
+
+const FAILED: Result<(), Error> = Err(Error::BackupFailed { cause: Cause::None });
+
+fn good() -> Vec<u8> {
+    let (store, _) = support::store(2);
+    let (notes, tasks) = support::fragments();
+    build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap()
+}
+
+fn check(archive: &[u8]) -> Result<(), Error> {
+    let (notes, tasks) = support::fragments();
+    verify_bytes(archive, &[&notes, &tasks]).map(|_| ())
+}
+
+fn manifest(entries: &[(String, Vec<u8>)]) -> Manifest {
+    let (_, bytes) = entries.iter().find(|(n, _)| n == "manifest.json").unwrap();
+    serde_json::from_slice(bytes).unwrap()
+}
+
+fn hex(bytes: &[u8]) -> String {
+    Sha256::digest(bytes)
+        .iter()
+        .map(|b| format!("{b:02x}"))
+        .collect()
+}
+
+/// A valid zip of `entries`, each with a correct CRC for its content.
+fn zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
+    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
+    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
+    for (name, bytes) in entries {
+        zip.start_file(name.as_str(), options).unwrap();
+        zip.write_all(bytes).unwrap();
+    }
+    zip.finish().unwrap().into_inner()
+}
+
+/// `entries` with `name`'s content replaced, and, when `reseal`, the manifest's size and SHA-256
+/// for it updated to match, so only a later check can refuse it.
+fn replace(entries: &mut [(String, Vec<u8>)], name: &str, content: Vec<u8>, reseal: bool) {
+    if reseal {
+        let mut m = manifest(entries);
+        let entry = m.files.iter_mut().find(|f| f.path == name).unwrap();
+        entry.size = content.len() as u64;
+        entry.sha256 = hex(&content);
+        let slot = entries
+            .iter_mut()
+            .find(|(n, _)| n == "manifest.json")
+            .unwrap();
+        slot.1 = serde_json::to_vec_pretty(&m).unwrap();
+    }
+    entries.iter_mut().find(|(n, _)| n == name).unwrap().1 = content;
+}
+
+#[test]
+fn a_good_archive_verifies() {
+    assert_eq!(check(&good()), Ok(()));
+}
+
+/// Revision 1, item 2 (break B6: skip the SHA-256 comparison): an entry whose content changed but
+/// whose length, record count and zip CRC all agree. Only the manifest's SHA-256 can refuse it.
+#[test]
+fn changed_content_with_a_valid_crc_is_refused_by_the_checksum() {
+    let mut entries = support::entries(&good());
+    let path = "data/sample-notes.json";
+    let original = entries.iter().find(|(n, _)| n == path).unwrap().1.clone();
+    let text = String::from_utf8(original.clone()).unwrap();
+    let changed = text
+        .replacen("synthetic note 0", "synthetic note 9", 1)
+        .into_bytes();
+    assert_eq!(changed.len(), original.len());
+    assert_ne!(changed, original);
+    replace(&mut entries, path, changed, false);
+    assert_eq!(check(&zip(&entries)), FAILED);
+}
+
+/// A flipped byte in the stored data fails the zip CRC when read.
+#[test]
+fn a_flipped_byte_is_refused() {
+    let mut archive = good();
+    let at = archive.len() / 2;
+    archive[at] ^= 0x01;
+    assert_eq!(check(&archive), FAILED);
+}
+
+#[test]
+fn a_missing_entry_is_refused() {
+    let mut entries = support::entries(&good());
+    entries.retain(|(n, _)| n != "schema/store.schema.json");
+    assert_eq!(check(&zip(&entries)), FAILED);
+}
+
+#[test]
+fn an_unlisted_entry_is_refused() {
+    let mut entries = support::entries(&good());
+    entries.push(("extra.txt".to_string(), b"synthetic".to_vec()));
+    assert_eq!(check(&zip(&entries)), FAILED);
+}
+
+/// The data is resealed in the manifest, so its checksum matches; only the fragment's own count
+/// (one record fewer than the manifest says) refuses it.
+#[test]
+fn a_wrong_record_count_is_refused() {
+    let mut entries = support::entries(&good());
+    let path = "data/sample-notes.json";
+    let mut data = support::json(&zip(&entries), path);
+    data["records"].as_array_mut().unwrap().pop();
+    replace(&mut entries, path, serde_json::to_vec(&data).unwrap(), true);
+    assert_eq!(check(&zip(&entries)), FAILED);
+}
+
+/// The read-me is emptied and resealed, so only the "not empty" check refuses it.
+#[test]
+fn an_empty_readme_is_refused() {
+    let mut entries = support::entries(&good());
+    replace(&mut entries, "READ-ME-FIRST.txt", Vec::new(), true);
+    assert_eq!(check(&zip(&entries)), FAILED);
+}
diff --git a/crates/meep-backup/tests/write_failpoints.rs b/crates/meep-backup/tests/write_failpoints.rs
new file mode 100644
index 0000000..4610719
--- /dev/null
+++ b/crates/meep-backup/tests/write_failpoints.rs
@@ -0,0 +1,72 @@
+//! A failure at each step before the file is named (spec 002 T084; FR-043, FOUND-06 item 3; WDP-7b
+//! 7b2b Revision 1, item 11). Each test arms one failpoint in-process (`failpoint::armed`, which
+//! runs them one at a time), and every test in this file arms one, so no test here can hit another
+//! test's failpoint. Run with `--features failpoints`. Synthetic values only.
+
+#![cfg(feature = "failpoints")]
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_backup::write_backup;
+use meep_core::errors::{Cause, Error};
+use meep_core::failpoint::{Action, armed};
+use meep_core::ports::BackupLedger;
+use std::io::ErrorKind;
+
+/// Arm `name` with `kind`, make a backup, and check it failed with that cause and left no file of
+/// its own and nothing recorded.
+fn fails_cleanly_at(name: &str, kind: ErrorKind) {
+    let _armed = armed(name, Action::Error(kind));
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(2);
+    let (notes, tasks) = support::fragments();
+    let result = write_backup(
+        &store.snapshot(),
+        &[&notes, &tasks],
+        &store,
+        clock.as_ref(),
+        dir.path(),
+    );
+    assert_eq!(
+        result,
+        Err(Error::BackupFailed {
+            cause: Cause::Io(kind)
+        }),
+        "{name}"
+    );
+    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "{name}");
+    assert_eq!(store.last_successful_backup().unwrap(), None, "{name}");
+}
+
+#[test]
+fn disk_full_while_writing_leaves_nothing() {
+    fails_cleanly_at("backup.partial.write", ErrorKind::StorageFull);
+}
+
+#[test]
+fn permission_denied_while_writing_leaves_nothing() {
+    fails_cleanly_at("backup.partial.write", ErrorKind::PermissionDenied);
+}
+
+#[test]
+fn a_failure_after_writing_leaves_nothing() {
+    fails_cleanly_at("backup.partial.written", ErrorKind::StorageFull);
+}
+
+#[test]
+fn a_failure_after_verifying_leaves_nothing() {
+    fails_cleanly_at("backup.verified", ErrorKind::StorageFull);
+}
+
+/// An injected error at `backup.publish` stands for a refused link.
+#[test]
+fn a_refused_publish_leaves_nothing() {
+    fails_cleanly_at("backup.publish", ErrorKind::PermissionDenied);
+}
+
+#[test]
+fn a_failure_after_the_snapshot_leaves_nothing() {
+    fails_cleanly_at("backup.snapshot", ErrorKind::StorageFull);
+}
diff --git a/crates/meep-backup/tests/write_verify.rs b/crates/meep-backup/tests/write_verify.rs
new file mode 100644
index 0000000..73a6a8a
--- /dev/null
+++ b/crates/meep-backup/tests/write_verify.rs
@@ -0,0 +1,457 @@
+//! Writing an owner backup (spec 002 T084, T091; FR-023, FR-041 to FR-044, FOUND-06; owner
+//! decisions D97-A, D98-A, D103-A, D144-A, D145-C, D146-A, D147; WDP-7b 7b2b Revision 1). The
+//! failpoint cases are in `write_failpoints.rs`. Synthetic values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_backup::codes;
+use meep_backup::verify::verify_file;
+use meep_backup::writer::{Class, classify, is_stale_partial};
+use meep_backup::{BackupOutcome, write_backup};
+use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
+use meep_core::detail::DetailKey;
+use meep_core::errors::{AddressReason, Cause, Error};
+use meep_core::ids::RecordId;
+use meep_core::messages::MessageId;
+use meep_core::ports::{BackupLedger, ChangeLog, KeyCustody, Provenance, RecordStore};
+use meep_core::testing::FakeStore;
+use std::cell::Cell;
+use std::path::Path;
+use time::{OffsetDateTime, UtcOffset};
+
+fn names(dir: &Path) -> Vec<String> {
+    let mut names: Vec<String> = std::fs::read_dir(dir)
+        .unwrap()
+        .map(|e| e.unwrap().file_name().into_string().unwrap())
+        .collect();
+    names.sort();
+    names
+}
+
+fn backup(store: &FakeStore, clock: &dyn Clock, dir: &Path) -> Result<BackupOutcome, Error> {
+    let (notes, tasks) = support::fragments();
+    let snapshot = store.snapshot();
+    write_backup(&snapshot, &[&notes, &tasks], store, clock, dir)
+}
+
+fn ids(outcome: &BackupOutcome) -> Vec<MessageId> {
+    outcome.messages.iter().map(|m| m.id).collect()
+}
+
+/// A ledger that delegates to the fake store, but can fail either step, and records whether the
+/// final file existed when `record_backup` ran.
+struct Ledger<'a> {
+    store: &'a FakeStore,
+    dir: &'a Path,
+    fail_record: bool,
+    fail_changed: bool,
+    file_there_when_recorded: Cell<Option<bool>>,
+}
+
+impl<'a> Ledger<'a> {
+    fn new(store: &'a FakeStore, dir: &'a Path) -> Self {
+        Ledger {
+            store,
+            dir,
+            fail_record: false,
+            fail_changed: false,
+            file_there_when_recorded: Cell::new(None),
+        }
+    }
+}
+
+impl BackupLedger for Ledger<'_> {
+    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error> {
+        let final_named = names(self.dir)
+            .iter()
+            .any(|n| n.starts_with("meep-backup-") && n.ends_with(".zip"));
+        self.file_there_when_recorded.set(Some(final_named));
+        if self.fail_record {
+            return Err(Error::StoreFailed { cause: Cause::None });
+        }
+        self.store.record_backup(as_of, record_count)
+    }
+
+    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error> {
+        if self.fail_changed {
+            return Err(Error::StoreFailed { cause: Cause::None });
+        }
+        self.store.changed_after(snapshot_seq, own)
+    }
+
+    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
+        self.store.last_successful_backup()
+    }
+}
+
+/// T084, FR-043: the backup is written, verified and named; only the final name is left, and it
+/// reads back and matches its manifest.
+#[test]
+fn a_backup_is_written_verified_and_named() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(2);
+    support::save(&store, support::TASKS, "synthetic task");
+    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
+    assert_eq!(outcome.file_name, "meep-backup-20261122T080000Z.zip");
+    assert_eq!(names(dir.path()), std::slice::from_ref(&outcome.file_name));
+    assert_eq!(outcome.record_count, 3);
+    assert_eq!(outcome.key_destroyed_skipped, 0);
+    assert!(outcome.diagnostics.is_empty());
+    let (notes, tasks) = support::fragments();
+    let manifest = verify_file(&dir.path().join(&outcome.file_name), &[&notes, &tasks]).unwrap();
+    assert_eq!(manifest.as_of, "2026-11-22T08:00:00Z");
+}
+
+/// FR-044, D97-A: the backup is recorded only after the file has its final name.
+#[test]
+fn the_backup_is_recorded_only_after_the_file_is_named() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let (notes, tasks) = support::fragments();
+    let ledger = Ledger::new(&store, dir.path());
+    write_backup(
+        &store.snapshot(),
+        &[&notes, &tasks],
+        &ledger,
+        clock.as_ref(),
+        dir.path(),
+    )
+    .unwrap();
+    assert_eq!(ledger.file_there_when_recorded.get(), Some(true));
+    assert_eq!(
+        store.last_successful_backup().unwrap(),
+        Some(support::taken_at())
+    );
+}
+
+/// FR-043, review item 3 (break: `rename` in place of `hard_link`): a file already holding the
+/// final name is never replaced; the backup fails and leaves nothing of its own.
+#[test]
+fn an_existing_final_name_is_never_overwritten() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let planted = dir.path().join("meep-backup-20261122T080000Z.zip");
+    std::fs::write(&planted, b"an earlier synthetic file").unwrap();
+    let result = backup(&store, clock.as_ref(), dir.path());
+    assert!(matches!(result, Err(Error::BackupFailed { .. })));
+    assert_eq!(
+        std::fs::read(&planted).unwrap(),
+        b"an earlier synthetic file"
+    );
+    assert_eq!(names(dir.path()), ["meep-backup-20261122T080000Z.zip"]);
+    assert_eq!(store.last_successful_backup().unwrap(), None);
+}
+
+/// -05:00 from April to October and -06:00 otherwise.
+fn two_seasons(t: OffsetDateTime) -> UtcOffset {
+    let summer = (4..=10).contains(&u8::from(t.month()));
+    UtcOffset::from_hms(if summer { -5 } else { -6 }, 0, 0).unwrap()
+}
+
+/// FR-023, FR-043, D144-A: the warning, then `backup-made` with the local time at `as_of`, the
+/// offset in force then (summer here), and nothing else when no change came after.
+#[test]
+fn the_outcome_lists_the_warning_then_backup_made_with_the_local_time() {
+    let dir = tempfile::tempdir().unwrap();
+    let july = parse_rfc3339("2026-07-06T14:30:00Z").unwrap();
+    let clock = std::sync::Arc::new(FixedClock::with_zone(july, two_seasons));
+    let store = FakeStore::new(clock.clone());
+    store
+        .register_address(meep_core::address::Address::parse(support::NOTES).unwrap())
+        .unwrap();
+    support::save(&store, support::NOTES, "synthetic note");
+    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
+    assert_eq!(
+        ids(&outcome),
+        [MessageId::BackupNotEncryptedWarning, MessageId::BackupMade]
+    );
+    assert_eq!(
+        outcome.messages[1].args,
+        vec![("time", "6 July 2026, 09:30".to_string())]
+    );
+}
+
+/// FR-042, SC-016: the changes-after pair appears exactly when a change came after `as_of`.
+#[test]
+fn backup_changes_after_appears_exactly_when_a_later_change_exists() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let (notes, tasks) = support::fragments();
+    let snapshot = store.snapshot();
+    support::save(&store, support::NOTES, "saved after the snapshot");
+    let outcome = write_backup(
+        &snapshot,
+        &[&notes, &tasks],
+        &store,
+        clock.as_ref(),
+        dir.path(),
+    )
+    .unwrap();
+    assert_eq!(
+        ids(&outcome),
+        [
+            MessageId::BackupNotEncryptedWarning,
+            MessageId::BackupMade,
+            MessageId::BackupChangesAfter,
+            MessageId::BackupMakeAnother
+        ]
+    );
+    assert_eq!(outcome.messages[2].args, outcome.messages[1].args);
+}
+
+/// F9: "after" is decided by sequence number, not by clock; a clock stepped back between the
+/// snapshot and a save still shows the later change.
+#[test]
+fn a_clock_stepped_back_still_shows_the_later_change() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let (notes, tasks) = support::fragments();
+    let snapshot = store.snapshot();
+    clock.set(parse_rfc3339("2026-01-01T00:00:00Z").unwrap());
+    support::save(&store, support::NOTES, "saved under an earlier clock");
+    let outcome = write_backup(
+        &snapshot,
+        &[&notes, &tasks],
+        &store,
+        clock.as_ref(),
+        dir.path(),
+    )
+    .unwrap();
+    assert!(ids(&outcome).contains(&MessageId::BackupChangesAfter));
+}
+
+/// D98-A, F11: recording fails after the file is in place; the backup counts as made, with the
+/// success messages, the older last-backup time, and the code.
+#[test]
+fn a_failed_record_still_counts_as_made() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let (notes, tasks) = support::fragments();
+    let mut ledger = Ledger::new(&store, dir.path());
+    ledger.fail_record = true;
+    let outcome = write_backup(
+        &store.snapshot(),
+        &[&notes, &tasks],
+        &ledger,
+        clock.as_ref(),
+        dir.path(),
+    )
+    .unwrap();
+    assert_eq!(names(dir.path()), std::slice::from_ref(&outcome.file_name));
+    assert_eq!(outcome.diagnostics, [codes::BACKUP_RECORD_FAILED]);
+    assert_eq!(
+        ids(&outcome)[..2],
+        [MessageId::BackupNotEncryptedWarning, MessageId::BackupMade]
+    );
+    assert_eq!(store.last_successful_backup().unwrap(), None);
+}
+
+/// Review item 5 (break: step 7 treats an error as "no change"): when a later change cannot be
+/// ruled out, the changes-after pair is shown and the code is reported.
+#[test]
+fn an_unknown_later_change_shows_the_pair() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let (notes, tasks) = support::fragments();
+    let mut ledger = Ledger::new(&store, dir.path());
+    ledger.fail_changed = true;
+    let outcome = write_backup(
+        &store.snapshot(),
+        &[&notes, &tasks],
+        &ledger,
+        clock.as_ref(),
+        dir.path(),
+    )
+    .unwrap();
+    assert!(ids(&outcome).contains(&MessageId::BackupChangesAfter));
+    assert_eq!(outcome.diagnostics, [codes::BACKUP_CHANGES_UNKNOWN]);
+}
+
+/// D145-C (break: the `left_out` check removed): a snapshot that left rows out is refused with
+/// their count, and nothing is written.
+#[test]
+fn a_snapshot_that_left_records_out_is_refused() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let (notes, tasks) = support::fragments();
+    let mut snapshot = store.snapshot();
+    snapshot.set_left_out(1);
+    let result = write_backup(
+        &snapshot,
+        &[&notes, &tasks],
+        &store,
+        clock.as_ref(),
+        dir.path(),
+    );
+    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 1 }));
+    assert!(names(dir.path()).is_empty());
+    assert_eq!(store.last_successful_backup().unwrap(), None);
+}
+
+/// D145-C, review N4 (break: the `Unreadable` mapping removed): a record that fails to read
+/// while the backup is written refuses it too, and is counted.
+#[test]
+fn a_record_that_cannot_be_read_refuses_the_backup() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    store
+        .save(
+            support::NOTES,
+            vec![0xff, 0xfe],
+            Provenance::Entered,
+            vec![],
+        )
+        .unwrap();
+    let result = backup(&store, clock.as_ref(), dir.path());
+    assert_eq!(result, Err(Error::BackupRecordsLeftOut { count: 1 }));
+    assert!(names(dir.path()).is_empty());
+}
+
+/// D147 (break K1: the fragment does not skip; K3: destroyed keys counted as left out): a record
+/// whose key alone was destroyed neither blocks the backup nor appears in it, and the manifest
+/// counts what was exported.
+#[test]
+fn a_destroyed_key_does_not_block_the_backup_and_is_not_exported() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(2);
+    let gone = store.list(None)[0].id;
+    store.destroy_record_key(gone).unwrap();
+    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
+    assert_eq!(outcome.key_destroyed_skipped, 1);
+    assert_eq!(outcome.record_count, 1);
+    let bytes = std::fs::read(dir.path().join(&outcome.file_name)).unwrap();
+    let data = support::json(&bytes, "data/sample-notes.json");
+    let exported = data["records"].as_array().unwrap();
+    assert_eq!(exported.len(), 1);
+    assert!(exported.iter().all(|r| r["id"] != gone.to_string()));
+}
+
+/// D103-A, F12 (break: a prefix match, or the cleanup not run): exactly the partial names Meep
+/// makes are removed, and nothing else.
+#[test]
+fn only_exact_stale_partials_are_removed() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let keep = [
+        "meep-backup-20250101T000000Z.zip.partial.x",
+        "meep-backup-20250101T000000Z.zip",
+        "notes.txt",
+        "meep-backup-2025010T000000Z.zip.partial",
+        "meep-backup-20250101T0000000Z.zip.partial",
+        "old-meep-backup-20250101T000000Z.zip.partial",
+    ];
+    for name in keep
+        .iter()
+        .chain(["meep-backup-20250101T000000Z.zip.partial"].iter())
+    {
+        std::fs::write(dir.path().join(name), b"synthetic").unwrap();
+    }
+    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
+    let mut expected: Vec<String> = keep.iter().map(|s| s.to_string()).collect();
+    expected.push(outcome.file_name.clone());
+    expected.sort();
+    assert_eq!(names(dir.path()), expected);
+    assert!(is_stale_partial("meep-backup-20261122T080000Z.zip.partial"));
+    assert!(!is_stale_partial(
+        "meep-backup-20261122T080000Z.zip.partial "
+    ));
+}
+
+/// Review item 7: a folder that does not exist fails the backup before anything is written.
+#[test]
+fn a_missing_folder_fails_the_backup() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let missing = dir.path().join("not-there");
+    let result = backup(&store, clock.as_ref(), &missing);
+    assert!(matches!(result, Err(Error::BackupFailed { .. })));
+    assert!(!missing.exists());
+}
+
+/// Review item 7: a stale partial that cannot be removed (held open with no sharing, so Windows
+/// refuses the delete) is kept, and the backup goes on and reports it (warn, never block).
+#[cfg(windows)]
+#[test]
+fn a_stale_partial_that_cannot_be_removed_is_kept_and_reported() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    let stale = dir.path().join("meep-backup-20250101T000000Z.zip.partial");
+    std::fs::write(&stale, b"synthetic").unwrap();
+    // No sharing at all, so Windows refuses the delete while this handle is open.
+    use std::os::windows::fs::OpenOptionsExt;
+    let _held = std::fs::OpenOptions::new()
+        .read(true)
+        .share_mode(0)
+        .open(&stale)
+        .unwrap();
+    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
+    assert!(stale.exists());
+    assert_eq!(outcome.diagnostics, [codes::BACKUP_STALE_PARTIAL_KEPT]);
+}
+
+/// Review item 8: every error from building the archive has one place, and a new variant does
+/// not compile until it is given one (the match in `classify` has no wildcard).
+#[test]
+fn every_build_error_is_classified() {
+    let left_out = [Error::Unreadable {
+        id: RecordId::new(),
+    }];
+    let as_is = [
+        Error::BackupBuildRefused,
+        Error::BackupRecordsLeftOut { count: 1 },
+        Error::BackupFailed { cause: Cause::None },
+    ];
+    let failed = [
+        Error::RecordKeyDestroyed,
+        Error::NotFound,
+        Error::AddressInvalid {
+            reason: AddressReason::BadSegment,
+        },
+        Error::StoreReadOnly,
+        Error::StoreFailed { cause: Cause::None },
+        Error::Stale,
+        Error::KindExists,
+        Error::UnknownKind,
+        Error::DetailRefused {
+            key: DetailKey::Address,
+        },
+        Error::ChainBroken { first_seq: 1 },
+        Error::StoreKeyRejected,
+        Error::StoreMissing,
+        Error::StoreExists,
+        Error::StoreOpenFailed { cause: Cause::None },
+        Error::TestBuildRefused,
+        Error::StoreTooNew,
+        Error::BackupTooNew,
+        Error::BackupDamaged,
+    ];
+    for e in left_out {
+        assert_eq!(classify(&e), Class::LeftOut, "{e}");
+    }
+    for e in as_is {
+        assert_eq!(classify(&e), Class::AsIs, "{e}");
+    }
+    for e in failed {
+        assert_eq!(classify(&e), Class::Failed, "{e}");
+    }
+}
+
+/// Review item 6: every code the writer reports is in the registry.
+#[test]
+fn every_backup_code_is_registered() {
+    let registry = std::fs::read_to_string(concat!(
+        env!("CARGO_MANIFEST_DIR"),
+        "/../../specs/002-foundation/contracts/diagnostic-codes.md"
+    ))
+    .unwrap();
+    let refusals = [
+        Error::BackupFailed { cause: Cause::None }.diagnostic_code(),
+        Error::BackupRecordsLeftOut { count: 1 }.diagnostic_code(),
+    ];
+    for code in codes::ALL.iter().chain(refusals.iter()) {
+        assert!(registry.contains(&format!("`{code}`")), "{code}");
+    }
+}
diff --git a/crates/meep-core/tests/errors.rs b/crates/meep-core/tests/errors.rs
index 4b136f5..55e9173 100644
--- a/crates/meep-core/tests/errors.rs
+++ b/crates/meep-core/tests/errors.rs
@@ -40,6 +40,8 @@ fn ordinal(e: &Error) -> usize {
         Error::BackupTooNew => 17,
         Error::BackupDamaged => 18,
         Error::BackupBuildRefused => 19,
+        Error::BackupFailed { .. } => 20,
+        Error::BackupRecordsLeftOut { .. } => 21,
     }
 }
 
@@ -94,6 +96,8 @@ fn expected_code(e: &Error) -> &'static str {
         Error::BackupTooNew => "E-BACKUP-TOO-NEW",
         Error::BackupDamaged => "E-BACKUP-DAMAGED",
         Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
+        Error::BackupFailed { .. } => "E-BACKUP-FAILED",
+        Error::BackupRecordsLeftOut { .. } => "E-BACKUP-RECORDS-LEFT-OUT",
     }
 }
 
@@ -134,6 +138,10 @@ fn every_error() -> Vec<Error> {
         Error::BackupTooNew,
         Error::BackupDamaged,
         Error::BackupBuildRefused,
+        Error::BackupFailed {
+            cause: Cause::Io(std::io::ErrorKind::StorageFull),
+        },
+        Error::BackupRecordsLeftOut { count: 2 },
     ]
 }
 
@@ -209,11 +217,28 @@ fn backup_failures_map_to_their_messages() {
         Error::BackupTooNew,
         Error::BackupDamaged,
         Error::BackupBuildRefused,
+        Error::BackupRecordsLeftOut { count: 2 },
     ] {
         assert_eq!(e.cause(), Cause::None);
     }
 }
 
+/// FR-043, T091; owner decisions D145-C, D146-A: a backup that did not finish shows
+/// `backup-failed` with its content-free cause; one refused for unreadable records shows the
+/// interim text until the rescue backup exists (7e), naming how many records could not be read
+/// (D148-A).
+#[test]
+fn writing_a_backup_maps_its_two_failures_to_their_messages() {
+    let disk_full = Cause::Io(std::io::ErrorKind::StorageFull);
+    let failed = Error::BackupFailed { cause: disk_full };
+    assert_eq!(id_of(&failed), Some(MessageId::BackupFailed));
+    assert_eq!(failed.cause(), disk_full);
+    let left_out = Error::BackupRecordsLeftOut { count: 2 };
+    let m = left_out.message().unwrap();
+    assert_eq!(m.id, MessageId::BackupRecordsUnreadableInterim);
+    assert_eq!(m.args, vec![("count", "2".to_string())]);
+}
+
 #[test]
 fn a_broken_chain_names_the_first_broken_entry() {
     let m = Error::ChainBroken { first_seq: 17 }.message().unwrap();
diff --git a/crates/meep-core/tests/messages.rs b/crates/meep-core/tests/messages.rs
index 96f2bf7..e7f253b 100644
--- a/crates/meep-core/tests/messages.rs
+++ b/crates/meep-core/tests/messages.rs
@@ -47,7 +47,7 @@ fn message_ids_are_lowercase_hyphenated_and_unique() {
         );
         assert!(seen.insert(id), "duplicate {id}");
     }
-    assert_eq!(MessageId::ALL.len(), 39);
+    assert_eq!(MessageId::ALL.len(), 41);
 }
 
 #[test]
@@ -203,3 +203,21 @@ fn the_owner_approved_backup_damaged_text_is_exact() {
         "This backup was made by a newer version of Meep and cannot be read by this one. Nothing was changed. Update Meep and try again."
     );
 }
+
+/// Owner-approved wording (D146-A, amended by D148-A to name the count, 2026-12-08): the refusal for unreadable records, and its
+/// interim form until the rescue backup exists, which is the same text without its last sentence
+/// (as D75-A). Exact; do not reword.
+#[test]
+fn the_owner_approved_records_unreadable_texts_are_exact() {
+    let c = catalog();
+    let offer = " You can make a rescue backup of what can be read.";
+    let full = &c["backup-records-unreadable"];
+    assert_eq!(
+        full,
+        "{ $count } of your records could not be read, so no backup file was made. Your data is unchanged. You can make a rescue backup of what can be read."
+    );
+    assert_eq!(
+        c["backup-records-unreadable-interim"],
+        full[..full.len() - offer.len()]
+    );
+}
diff --git a/crates/meep-core/tests/snapshot_fake.rs b/crates/meep-core/tests/snapshot_fake.rs
index b1de86f..9e9fca8 100644
--- a/crates/meep-core/tests/snapshot_fake.rs
+++ b/crates/meep-core/tests/snapshot_fake.rs
@@ -8,8 +8,9 @@
 
 use meep_core::address::Address;
 use meep_core::clock::FixedClock;
+use meep_core::errors::Error;
 use meep_core::fragment::Snapshot;
-use meep_core::ports::{ChangeLog, Provenance, RecordStore};
+use meep_core::ports::{ChangeLog, KeyCustody, Provenance, RecordStore};
 use meep_core::testing::FakeStore;
 use std::sync::Arc;
 use time::macros::datetime;
@@ -40,3 +41,16 @@ fn a_test_can_set_the_count_and_it_stays_the_same() {
     snapshot.list(Some("Beta"));
     assert_eq!(snapshot.left_out(), 2);
 }
+
+/// D147: the fake reports a record whose key alone was destroyed, and still reads it as
+/// `Unreadable`, as the store does.
+#[test]
+fn a_fake_snapshot_reports_a_destroyed_key() {
+    let s = store();
+    let id = s.list(None)[0].id;
+    s.destroy_record_key(id).unwrap();
+    let snapshot = s.snapshot();
+    assert_eq!(snapshot.key_destroyed(), [id]);
+    assert_eq!(snapshot.left_out(), 0);
+    assert_eq!(snapshot.read(id), Err(Error::Unreadable { id }));
+}
diff --git a/crates/meep-storage/tests/snapshot.rs b/crates/meep-storage/tests/snapshot.rs
index fee520b..7610fe0 100644
--- a/crates/meep-storage/tests/snapshot.rs
+++ b/crates/meep-storage/tests/snapshot.rs
@@ -14,7 +14,7 @@ use meep_core::address::Address;
 use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
 use meep_core::errors::{Cause, Error};
 use meep_core::fragment::Snapshot;
-use meep_core::ports::{Envelope, Provenance, RecordStore};
+use meep_core::ports::{Envelope, KeyCustody, Provenance, RecordStore};
 use meep_storage::keys::DataKey;
 use meep_storage::records::{Access, Records};
 use meep_storage::store::Store;
@@ -357,3 +357,45 @@ fn a_record_store_without_a_source_refuses_a_snapshot() {
         Err(Error::StoreFailed { cause: Cause::None })
     ));
 }
+
+/// D147 (as Executive Coordination reads it): a record whose key alone was destroyed (D55-A) is
+/// reported by `key_destroyed`, not counted in `left_out`; it still lists and still reads as
+/// `Unreadable`, as `ports.md` and `delete.rs` say.
+#[test]
+fn a_destroyed_key_is_reported_apart_from_left_out() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let kept = save(&f.records, CONTENT);
+    let destroyed = save(&f.records, CONTENT);
+    f.records.destroy_record_key(destroyed.id).unwrap();
+    let snapshot = f.records.snapshot().unwrap();
+    assert_eq!(snapshot.key_destroyed(), [destroyed.id]);
+    assert_eq!(snapshot.left_out(), 0);
+    assert_eq!(snapshot.list(None).len(), 2);
+    assert_eq!(
+        snapshot.read(destroyed.id),
+        Err(Error::Unreadable { id: destroyed.id })
+    );
+    assert_eq!(snapshot.read(kept.id).unwrap().content, CONTENT);
+}
+
+/// D147, break K2: a key row that is there but damaged (cut to 47 bytes) is not "destroyed". The
+/// record is unreadable, so the backup still refuses it (D145-C).
+#[test]
+fn a_damaged_key_is_not_reported_as_destroyed() {
+    let dir = tempfile::tempdir().unwrap();
+    let f = fixture(dir.path());
+    let damaged = save(&f.records, CONTENT);
+    support::keyed(dir.path(), &f.data_key)
+        .execute(
+            "UPDATE record_keys SET wrapped_key = substr(wrapped_key, 1, 47) WHERE record_id = ?1",
+            params![damaged.id.to_string()],
+        )
+        .unwrap();
+    let snapshot = f.records.snapshot().unwrap();
+    assert!(snapshot.key_destroyed().is_empty());
+    assert_eq!(
+        snapshot.read(damaged.id),
+        Err(Error::Unreadable { id: damaged.id })
+    );
+}
diff --git a/crates/meep-web/tests/i18n.rs b/crates/meep-web/tests/i18n.rs
index ece7c0c..5869ded 100644
--- a/crates/meep-web/tests/i18n.rs
+++ b/crates/meep-web/tests/i18n.rs
@@ -11,7 +11,7 @@ use std::collections::BTreeMap;
 const CATALOG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/locales/en/foundation.ftl");
 
 /// A value for every named value a foundation message uses.
-const VALUES: [(&str, &str); 7] = [
+const VALUES: [(&str, &str); 8] = [
     ("seq", "42"),
     ("time", "2026-11-30 09:15"),
     ("problems", "the file is cut short"),
@@ -19,6 +19,7 @@ const VALUES: [(&str, &str); 7] = [
     ("code", "E-KIND-EXISTS"),
     ("group", "7"),
     ("key_id", "1234 5678"),
+    ("count", "3"),
 ];
 
 /// The catalog's `id = text` lines (every foundation message is a single line).
````

- **S1.2** Commit S0.1 and S1.1 with the subject `Backup: writer and verification tests first (002:T084, T091; D98-A, D145-C, D147, D148-A)`.
- **S1.3** First side: `cargo test -p meep-backup --test write_verify --test verify`, `cargo test -p meep-core --features testing --test errors --test messages --test snapshot_fake` and `cargo test -p meep-storage --test snapshot` do not compile. The errors name only the missing API: `write_backup`, `BackupOutcome`, `codes`, `verify`, `writer`, `BackupFailed`, `BackupRecordsLeftOut`, `BackupRecordsUnreadable(Interim)`, `key_destroyed`. `meep-web`'s `i18n` test passes, because the extra value goes unused until S2.

## S2. The writer, verification and the destroyed-key port

- **S2.1** Apply:

````diff
diff --git a/crates/meep-backup/src/codes.rs b/crates/meep-backup/src/codes.rs
new file mode 100644
index 0000000..e171adf
--- /dev/null
+++ b/crates/meep-backup/src/codes.rs
@@ -0,0 +1,23 @@
+//! Diagnostic codes an owner backup returns in `BackupOutcome::diagnostics` when it still counts
+//! as made (contracts/diagnostic-codes.md; WDP-7b, 7b2b Revision 1, item 6). They are codes only,
+//! with no record content (LOG-01); until the diagnostic log exists, the caller drops them. A
+//! refused backup carries its code through `Error::diagnostic_code()` instead.
+
+/// The verified file is in place, but recording it failed, so the last-backup time stays older
+/// (owner decision D98-A).
+pub const BACKUP_RECORD_FAILED: &str = "E-BACKUP-RECORD-FAILED";
+
+/// Whether a change came after the backup could not be read, so the changes-after messages are
+/// shown, the safe direction.
+pub const BACKUP_CHANGES_UNKNOWN: &str = "E-BACKUP-CHANGES-UNKNOWN";
+
+/// A `.partial` file left by an earlier crash could not be removed (owner decision D103-A); the
+/// backup goes on (warn, never block).
+pub const BACKUP_STALE_PARTIAL_KEPT: &str = "E-BACKUP-STALE-PARTIAL-KEPT";
+
+/// Every code above, for the registry test.
+pub const ALL: &[&str] = &[
+    BACKUP_RECORD_FAILED,
+    BACKUP_CHANGES_UNKNOWN,
+    BACKUP_STALE_PARTIAL_KEPT,
+];
diff --git a/crates/meep-backup/src/lib.rs b/crates/meep-backup/src/lib.rs
index b20f6e2..bc6a7dd 100644
--- a/crates/meep-backup/src/lib.rs
+++ b/crates/meep-backup/src/lib.rs
@@ -3,16 +3,21 @@
 //! Wave 7a builds the archive in memory and reads its manifest (contracts/backup-archive-format.md;
 //! FR-016, FR-036, FR-039, FR-041, FOUND-05, FOUND-10). It depends only on `meep-core`: the store
 //! reaches it through the `Snapshot` port, and each feature through `BackupFragment` (FOUND-01).
-//! Wave 7b1 adds the last-backup message and the as-of time text (FR-044, D99-A).
+//! Wave 7b1 adds the last-backup message and the as-of time text (FR-044, D99-A); 7b2b1 the
+//! read-me; 7b2b2 the writer and its verification (FR-043, T091).
 #![forbid(unsafe_code)]
 
 mod archive;
+pub mod codes;
 mod fragment;
 mod ledger;
 pub mod manifest;
 pub mod readme;
 pub mod time_text;
+pub mod verify;
+pub mod writer;
 
 pub use archive::build_archive;
 pub use ledger::last_backup_message;
 pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
+pub use writer::{BackupOutcome, write_backup};
diff --git a/crates/meep-backup/src/verify.rs b/crates/meep-backup/src/verify.rs
new file mode 100644
index 0000000..8c290a4
--- /dev/null
+++ b/crates/meep-backup/src/verify.rs
@@ -0,0 +1,93 @@
+//! Verifying a written owner backup by reading it back (spec 002 T091; FR-043, FOUND-06 item 3).
+//! The writer calls `verify_file` on the closed `.partial` file, opened again from disk, before
+//! the file gets its final name. Every failure is `BackupFailed`, never `BackupDamaged`: that one
+//! is for a restore (owner decision D91-B).
+
+use crate::manifest::{Manifest, read_archive_manifest};
+use meep_core::errors::{Cause, Error};
+use meep_core::fragment::BackupFragment;
+use sha2::{Digest, Sha256};
+use std::collections::BTreeSet;
+use std::io::{Cursor, Read};
+use std::path::Path;
+
+/// Read the file at `path` from disk and verify it (`verify_bytes`).
+pub fn verify_file(path: &Path, fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
+    let bytes = std::fs::read(path).map_err(|e| Error::BackupFailed {
+        cause: Cause::Io(e.kind()),
+    })?;
+    verify_bytes(&bytes, fragments)
+}
+
+/// Check an archive as the writer made it:
+/// - it opens as a zip, and its manifest reads (`read_archive_manifest`);
+/// - every entry the manifest lists is there, with the recorded size and SHA-256;
+/// - no entry is unlisted, except `manifest.json` itself;
+/// - each fragment's data, counted the fragment's own way, holds the manifest's record count;
+/// - `READ-ME-FIRST.txt` is there and not empty.
+pub fn verify_bytes(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
+    let failed = || Error::BackupFailed { cause: Cause::None };
+    let manifest = read_archive_manifest(bytes).map_err(|_| failed())?;
+    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| failed())?;
+
+    let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
+    if listed.len() != manifest.files.len() {
+        return Err(failed());
+    }
+    for name in zip.file_names() {
+        let name = name.map_err(|_| failed())?;
+        if name != "manifest.json" && !listed.contains(name.as_ref()) {
+            return Err(failed());
+        }
+    }
+    for entry in &manifest.files {
+        let content = read_entry(&mut zip, &entry.path, entry.size).ok_or_else(failed)?;
+        if u64::try_from(content.len()).ok() != Some(entry.size) || hex(&content) != entry.sha256 {
+            return Err(failed());
+        }
+        if entry.path == "READ-ME-FIRST.txt" && content.is_empty() {
+            return Err(failed());
+        }
+    }
+    if !listed.contains("READ-ME-FIRST.txt") {
+        return Err(failed());
+    }
+    for feature in &manifest.features {
+        let fragment = fragments
+            .iter()
+            .find(|f| f.fragment_id() == feature.fragment_id)
+            .ok_or_else(failed)?;
+        let path = format!("data/{}.json", feature.fragment_id);
+        let size = manifest
+            .files
+            .iter()
+            .find(|f| f.path == path)
+            .map(|f| f.size)
+            .ok_or_else(failed)?;
+        let content = read_entry(&mut zip, &path, size).ok_or_else(failed)?;
+        let data: serde_json::Value = serde_json::from_slice(&content).map_err(|_| failed())?;
+        if fragment.record_count(&data) != Some(feature.record_count) {
+            return Err(failed());
+        }
+    }
+    Ok(manifest)
+}
+
+/// An entry's content, read up to one byte past `size`, so a longer entry shows as a mismatch
+/// instead of being read whole. `None` when it is missing or does not read (a bad CRC included).
+fn read_entry(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, path: &str, size: u64) -> Option<Vec<u8>> {
+    let entry = zip.by_name(path).ok()?;
+    let mut content = Vec::new();
+    entry
+        .take(size.saturating_add(1))
+        .read_to_end(&mut content)
+        .ok()?;
+    Some(content)
+}
+
+fn hex(bytes: &[u8]) -> String {
+    Sha256::digest(bytes)
+        .iter()
+        .map(|b| format!("{b:02x}"))
+        .collect()
+}
diff --git a/crates/meep-backup/src/writer.rs b/crates/meep-backup/src/writer.rs
new file mode 100644
index 0000000..d416a87
--- /dev/null
+++ b/crates/meep-backup/src/writer.rs
@@ -0,0 +1,394 @@
+//! Writing an owner backup (spec 002 T091; FR-023, FR-041 to FR-044, FOUND-06, PLAN-21; owner
+//! decisions D97-A, D98-A, D99-A, D103-A, D144-A, D145-C, D146-A, D147; WDP-7b, the 7b2b addendum
+//! and Revision 1).
+//!
+//! The file is written under a `.partial` name, closed, read back from disk and verified, then
+//! published under its final name with a hard link, which fails if the name is taken, so a good
+//! file is never replaced. Only then is the backup recorded. A failure before publishing leaves
+//! no file with a final name and the store unchanged (`BackupFailed`). After publishing, the
+//! backup counts as made whatever happens; what could not be done is reported in `diagnostics`.
+
+use crate::build_archive;
+use crate::codes;
+use crate::manifest::FORMAT_VERSION;
+use crate::readme::render_owner;
+use crate::time_text;
+use crate::verify::verify_file;
+use meep_core::clock::Clock;
+use meep_core::errors::{Cause, Error};
+use meep_core::fragment::{BackupFragment, Snapshot};
+use meep_core::ids::RecordId;
+use meep_core::messages::{MessageId, OwnerMessage};
+use meep_core::ports::BackupLedger;
+use std::collections::BTreeSet;
+use std::fs::{self, OpenOptions};
+use std::io::{self, Write};
+use std::path::Path;
+use time::{OffsetDateTime, UtcOffset};
+
+/// Bytes written per `write_all`; the `backup.partial.write` failpoint sits before each one.
+const CHUNK: usize = 64 * 1024;
+
+/// What a backup that counts as made returns (T091).
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct BackupOutcome {
+    /// The final file name, `meep-backup-<as-of compact UTC>.zip` (contracts/backup-archive-format.md).
+    pub file_name: String,
+    /// The moment the backup shows (FR-041).
+    pub as_of: OffsetDateTime,
+    /// The records in the backup, summed over its fragments as the manifest counts them.
+    pub record_count: u64,
+    /// Records whose key alone was destroyed, skipped and not in the backup (D147).
+    pub key_destroyed_skipped: u64,
+    /// In order: `backup-not-encrypted-warning`; `backup-made` with `time`; then, exactly when a
+    /// change came after `as_of` or that could not be read, `backup-changes-after` with `time`
+    /// and `backup-make-another`.
+    pub messages: Vec<OwnerMessage>,
+    /// Content-free codes from `crate::codes` for what could not be done after the file was in
+    /// place, or a stale partial that could not be removed.
+    pub diagnostics: Vec<&'static str>,
+}
+
+/// Write an owner backup of `snapshot` into `target_dir` (steps 0 to 7 of the 7b2b addendum).
+pub fn write_backup(
+    snapshot: &dyn Snapshot,
+    fragments: &[&dyn BackupFragment],
+    ledger: &dyn BackupLedger,
+    clock: &dyn Clock,
+    target_dir: &Path,
+) -> Result<BackupOutcome, Error> {
+    // Step 0 (D145-C): a snapshot that could not read every row is refused before anything else.
+    if snapshot.left_out() > 0 {
+        return Err(Error::BackupRecordsLeftOut {
+            count: count_unreadable(snapshot, None),
+        });
+    }
+    let mut diagnostics = Vec::new();
+    // Step 1 (D103-A): stale partial files from an earlier crash, and nothing else.
+    remove_stale_partials(target_dir, &mut diagnostics)?;
+    point("backup.snapshot")?;
+
+    // Step 2: the read-me and the archive, in memory, from the one snapshot.
+    let as_of = snapshot.as_of().to_offset(UtcOffset::UTC);
+    let offset = clock.offset_at(as_of);
+    let mut ordered: Vec<&&dyn BackupFragment> = fragments.iter().collect();
+    ordered.sort_by(|a, b| a.fragment_id().cmp(b.fragment_id()));
+    let sections: Vec<String> = ordered.iter().map(|f| f.readme_section()).collect();
+    let readme = render_owner(
+        &FORMAT_VERSION.to_string(),
+        &time_text::read_me(as_of, offset),
+        &sections,
+    )?;
+    let head = snapshot.log_head().ok_or(Error::BackupBuildRefused)?;
+    let bytes = build_archive(snapshot, fragments, &readme).map_err(|e| match classify(&e) {
+        Class::LeftOut => Error::BackupRecordsLeftOut {
+            count: count_unreadable(snapshot, unreadable_id(&e)),
+        },
+        Class::AsIs => e,
+        Class::Failed => Error::BackupFailed { cause: e.cause() },
+    })?;
+
+    // Steps 3 to 5: write, close, verify from disk, publish. Any failure removes the partial.
+    let file_name = final_name(as_of);
+    let final_path = target_dir.join(&file_name);
+    let partial = target_dir.join(format!("{file_name}.partial"));
+    let manifest = match write_verify_publish(&bytes, fragments, &partial, &final_path) {
+        Ok(manifest) => manifest,
+        Err(e) => {
+            // Best effort: the partial name never looks like a finished backup (FR-043), and the
+            // next backup removes it if this does not (D103-A).
+            let _ = fs::remove_file(&partial);
+            return Err(e);
+        }
+    };
+    if fs::remove_file(&partial).is_err() && partial.exists() {
+        diagnostics.push(codes::BACKUP_STALE_PARTIAL_KEPT);
+    }
+    // From here the backup counts as made. Failpoints after publishing are for crash tests
+    // (terminate); an injected error there is ignored, as the backup already exists.
+    let _ = point("backup.partial.removed");
+
+    // Step 6 (D97-A, D98-A): record it.
+    let record_count: u64 = manifest.features.iter().map(|f| f.record_count).sum();
+    let own = match u32::try_from(record_count)
+        .map_err(|_| Error::BackupFailed { cause: Cause::None })
+        .and_then(|count| ledger.record_backup(as_of, count))
+    {
+        Ok(seq) => {
+            let _ = point("backup.ledger");
+            Some(seq)
+        }
+        Err(_) => {
+            diagnostics.push(codes::BACKUP_RECORD_FAILED);
+            None
+        }
+    };
+
+    // Step 7 (FR-042): a later change, decided by seq; an error shows the pair (the safe way).
+    let changed = ledger.changed_after(head.seq, own).unwrap_or_else(|_| {
+        diagnostics.push(codes::BACKUP_CHANGES_UNKNOWN);
+        true
+    });
+
+    let time = time_text::on_screen(as_of, offset);
+    let mut messages = vec![
+        message(MessageId::BackupNotEncryptedWarning, None),
+        message(MessageId::BackupMade, Some(&time)),
+    ];
+    if changed {
+        messages.push(message(MessageId::BackupChangesAfter, Some(&time)));
+        messages.push(message(MessageId::BackupMakeAnother, None));
+    }
+    Ok(BackupOutcome {
+        file_name,
+        as_of,
+        record_count,
+        key_destroyed_skipped: snapshot.key_destroyed().len() as u64,
+        messages,
+        diagnostics,
+    })
+}
+
+/// Steps 3 to 5 on named handles (Revision 1, item 4): write on one handle, flush, `sync_all`,
+/// close; verify on a fresh open; publish by hard link.
+fn write_verify_publish(
+    bytes: &[u8],
+    fragments: &[&dyn BackupFragment],
+    partial: &Path,
+    final_path: &Path,
+) -> Result<crate::manifest::Manifest, Error> {
+    // Fail fast, before writing a large file, when the name is already taken. This is only an
+    // early exit: `publish` is what guarantees no file is ever replaced.
+    if final_path.exists() {
+        return Err(io_failed(io::ErrorKind::AlreadyExists));
+    }
+    let mut file = OpenOptions::new()
+        .write(true)
+        .create_new(true)
+        .open(partial)
+        .map_err(|e| io_failed(e.kind()))?;
+    for chunk in bytes.chunks(CHUNK) {
+        point("backup.partial.write")?;
+        file.write_all(chunk).map_err(|e| io_failed(e.kind()))?;
+    }
+    file.flush().map_err(|e| io_failed(e.kind()))?;
+    file.sync_all().map_err(|e| io_failed(e.kind()))?;
+    drop(file);
+    point("backup.partial.written")?;
+
+    let manifest = verify_file(partial, fragments)?;
+    point("backup.verified")?;
+
+    point("backup.publish")?;
+    publish(partial, final_path)?;
+    sync_folder(final_path);
+    let _ = point("backup.published");
+    Ok(manifest)
+}
+
+/// Give the verified file its final name without ever replacing a file (FR-043). A hard link
+/// fails if the name exists (link(2), CreateHardLinkW). Where the file system has no hard links
+/// (FAT32 and exFAT, for example a USB stick), the name is checked and the file renamed; the
+/// window left is another program creating that exact name in between. Meep cannot race itself:
+/// the store lock admits one running copy (FR-024).
+fn publish(partial: &Path, final_path: &Path) -> Result<(), Error> {
+    match fs::hard_link(partial, final_path) {
+        Ok(()) => Ok(()),
+        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
+            Err(io_failed(io::ErrorKind::AlreadyExists))
+        }
+        Err(_) => {
+            if final_path.exists() {
+                return Err(io_failed(io::ErrorKind::AlreadyExists));
+            }
+            fs::rename(partial, final_path).map_err(|e| io_failed(e.kind()))
+        }
+    }
+}
+
+/// On POSIX, flush the folder so the new name survives a crash. Windows cannot open a folder to
+/// flush it, and NTFS makes the name durable once the call returns. A failure here leaves a
+/// verified file in place, so it is not an error.
+fn sync_folder(final_path: &Path) {
+    #[cfg(unix)]
+    if let Some(dir) = final_path.parent() {
+        if let Ok(folder) = std::fs::File::open(dir) {
+            let _ = folder.sync_all();
+        }
+    }
+    #[cfg(not(unix))]
+    let _ = final_path;
+}
+
+/// Remove `meep-backup-<8 digits>T<6 digits>Z.zip.partial` files in `target_dir`, and nothing
+/// else (D103-A). A folder that cannot be read fails the backup before anything is written; a
+/// file that cannot be removed is kept and reported (Revision 1, item 7).
+fn remove_stale_partials(
+    target_dir: &Path,
+    diagnostics: &mut Vec<&'static str>,
+) -> Result<(), Error> {
+    let entries = fs::read_dir(target_dir).map_err(|e| io_failed(e.kind()))?;
+    let mut kept = false;
+    for entry in entries {
+        let entry = entry.map_err(|e| io_failed(e.kind()))?;
+        let name = entry.file_name();
+        if name.to_str().is_some_and(is_stale_partial) && fs::remove_file(entry.path()).is_err() {
+            kept = true;
+        }
+    }
+    if kept {
+        diagnostics.push(codes::BACKUP_STALE_PARTIAL_KEPT);
+    }
+    Ok(())
+}
+
+/// Exactly `meep-backup-YYYYMMDDTHHMMSSZ.zip.partial`.
+pub fn is_stale_partial(name: &str) -> bool {
+    let Some(stamp) = name
+        .strip_prefix("meep-backup-")
+        .and_then(|rest| rest.strip_suffix("Z.zip.partial"))
+    else {
+        return false;
+    };
+    let bytes = stamp.as_bytes();
+    bytes.len() == 15
+        && bytes[8] == b'T'
+        && bytes[..8].iter().all(u8::is_ascii_digit)
+        && bytes[9..].iter().all(u8::is_ascii_digit)
+}
+
+/// `meep-backup-<as-of compact UTC>.zip`.
+fn final_name(as_of: OffsetDateTime) -> String {
+    format!(
+        "meep-backup-{:04}{:02}{:02}T{:02}{:02}{:02}Z.zip",
+        as_of.year(),
+        u8::from(as_of.month()),
+        as_of.day(),
+        as_of.hour(),
+        as_of.minute(),
+        as_of.second()
+    )
+}
+
+/// How an error from building the archive is reported (Revision 1, item 8). No wildcard: a new
+/// variant does not compile until it is placed here.
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+pub enum Class {
+    /// A record could not be read: the backup is refused (D145-C).
+    LeftOut,
+    /// Kept as it is: a programmer error, or already a backup refusal.
+    AsIs,
+    /// Anything else: the backup did not finish.
+    Failed,
+}
+
+pub fn classify(e: &Error) -> Class {
+    match e {
+        Error::Unreadable { .. } => Class::LeftOut,
+        Error::BackupBuildRefused
+        | Error::BackupRecordsLeftOut { .. }
+        | Error::BackupFailed { .. } => Class::AsIs,
+        // D147: a destroyed key never reaches the writer through `read` (it reads as
+        // `Unreadable`, and fragments skip it); if one did, it did not finish.
+        Error::RecordKeyDestroyed
+        // Inside one snapshot, a listed id that is not found is a fragment fault.
+        | Error::NotFound
+        | Error::AddressInvalid { .. }
+        | Error::StoreReadOnly
+        | Error::StoreFailed { .. }
+        | Error::Stale
+        | Error::KindExists
+        | Error::UnknownKind
+        | Error::DetailRefused { .. }
+        | Error::ChainBroken { .. }
+        | Error::StoreKeyRejected
+        | Error::StoreMissing
+        | Error::StoreExists
+        | Error::StoreOpenFailed { .. }
+        | Error::TestBuildRefused
+        | Error::StoreTooNew
+        | Error::BackupTooNew
+        | Error::BackupDamaged => Class::Failed,
+    }
+}
+
+/// The distinct records that could not be read: the rows the snapshot left out, every listed
+/// record (other than a destroyed key, D147) whose read fails, and `reported`, the one a fragment
+/// found unreadable. Only on the refusal path.
+fn count_unreadable(snapshot: &dyn Snapshot, reported: Option<RecordId>) -> u64 {
+    let destroyed: BTreeSet<RecordId> = snapshot.key_destroyed().iter().copied().collect();
+    let mut failing: BTreeSet<RecordId> = snapshot
+        .list(None)
+        .iter()
+        .filter(|e| !destroyed.contains(&e.id) && snapshot.read(e.id).is_err())
+        .map(|e| e.id)
+        .collect();
+    failing.extend(reported);
+    snapshot.left_out() + failing.len() as u64
+}
+
+fn unreadable_id(e: &Error) -> Option<RecordId> {
+    match e {
+        Error::Unreadable { id } => Some(*id),
+        _ => None,
+    }
+}
+
+fn message(id: MessageId, time: Option<&str>) -> OwnerMessage {
+    OwnerMessage {
+        id,
+        args: time
+            .map(|t| vec![("time", t.to_string())])
+            .unwrap_or_default(),
+    }
+}
+
+fn io_failed(kind: io::ErrorKind) -> Error {
+    Error::BackupFailed {
+        cause: Cause::Io(kind),
+    }
+}
+
+/// A named failpoint (PLAN-18); compiled out without `failpoints`.
+fn point(name: &str) -> Result<(), Error> {
+    meep_core::failpoint!(name).map_err(|e| io_failed(e.kind()))
+}
+
+#[cfg(test)]
+mod tests {
+    // ERR-01: tests may unwrap and expect.
+    #![allow(clippy::unwrap_used, clippy::expect_used)]
+
+    use super::publish;
+    use meep_core::errors::{Cause, Error};
+    use std::io::ErrorKind;
+
+    /// FR-043, Revision 1 item 3 (break: `rename` in place of `hard_link`): publishing never
+    /// replaces a file that already holds the final name, even when it appears after the early
+    /// check, and the file left there is untouched.
+    #[test]
+    fn publishing_never_replaces_an_existing_file() {
+        let dir = tempfile::tempdir().unwrap();
+        let partial = dir.path().join("b.zip.partial");
+        let final_path = dir.path().join("b.zip");
+        std::fs::write(&partial, b"new").unwrap();
+        std::fs::write(&final_path, b"earlier").unwrap();
+        assert_eq!(
+            publish(&partial, &final_path),
+            Err(Error::BackupFailed {
+                cause: Cause::Io(ErrorKind::AlreadyExists)
+            })
+        );
+        assert_eq!(std::fs::read(&final_path).unwrap(), b"earlier");
+    }
+
+    #[test]
+    fn publishing_to_a_free_name_gives_the_file_that_name() {
+        let dir = tempfile::tempdir().unwrap();
+        let partial = dir.path().join("b.zip.partial");
+        let final_path = dir.path().join("b.zip");
+        std::fs::write(&partial, b"new").unwrap();
+        publish(&partial, &final_path).unwrap();
+        assert_eq!(std::fs::read(&final_path).unwrap(), b"new");
+    }
+}
diff --git a/crates/meep-core/src/errors.rs b/crates/meep-core/src/errors.rs
index b6be02f..95c78b5 100644
--- a/crates/meep-core/src/errors.rs
+++ b/crates/meep-core/src/errors.rs
@@ -87,6 +87,18 @@ pub enum Error {
     /// (a duplicate or malformed fragment ID, data its own count cannot read, an empty change log).
     /// A programmer error, shown with `internal-error`.
     BackupBuildRefused,
+    /// An owner backup did not finish: writing, verifying, flushing or naming the file failed, so
+    /// no backup file was made and the store is unchanged (FR-043, T091). `cause` is content-free.
+    BackupFailed {
+        cause: Cause,
+    },
+    /// An owner backup was refused because `count` records could not be read: rows the snapshot
+    /// left out, and records whose read failed while the backup was written (owner decisions
+    /// D145-C, D146-A; EXE review N4). No file is written. Shown with the interim text until the
+    /// rescue backup exists (7e); the text names the count (owner decision D148-A).
+    BackupRecordsLeftOut {
+        count: u64,
+    },
 }
 
 impl fmt::Display for Error {
@@ -133,6 +145,12 @@ impl Error {
             Error::StoreTooNew => (MessageId::StoreVersionTooNew, Vec::new()),
             Error::BackupTooNew => (MessageId::RestoreVersionTooNew, Vec::new()),
             Error::BackupDamaged => (MessageId::RestoreBackupDamaged, Vec::new()),
+            Error::BackupFailed { .. } => (MessageId::BackupFailed, Vec::new()),
+            // D148-A: the refusal names how many records could not be read.
+            Error::BackupRecordsLeftOut { count } => (
+                MessageId::BackupRecordsUnreadableInterim,
+                vec![("count", count.to_string())],
+            ),
             Error::KindExists
             | Error::UnknownKind
             | Error::DetailRefused { .. }
@@ -181,6 +199,8 @@ impl Error {
             Error::BackupTooNew => "E-BACKUP-TOO-NEW",
             Error::BackupDamaged => "E-BACKUP-DAMAGED",
             Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
+            Error::BackupFailed { .. } => "E-BACKUP-FAILED",
+            Error::BackupRecordsLeftOut { .. } => "E-BACKUP-RECORDS-LEFT-OUT",
         }
     }
 
@@ -206,7 +226,9 @@ impl Error {
             | Error::StoreTooNew
             | Error::BackupTooNew
             | Error::BackupDamaged
-            | Error::BackupBuildRefused => None,
+            | Error::BackupBuildRefused
+            | Error::BackupFailed { .. }
+            | Error::BackupRecordsLeftOut { .. } => None,
         }
     }
 
@@ -214,7 +236,9 @@ impl Error {
     /// variant wraps no underlying failure.
     pub fn cause(&self) -> Cause {
         match self {
-            Error::StoreFailed { cause } | Error::StoreOpenFailed { cause } => *cause,
+            Error::StoreFailed { cause }
+            | Error::StoreOpenFailed { cause }
+            | Error::BackupFailed { cause } => *cause,
             Error::AddressInvalid { .. }
             | Error::StoreReadOnly
             | Error::Stale
@@ -232,7 +256,8 @@ impl Error {
             | Error::StoreTooNew
             | Error::BackupTooNew
             | Error::BackupDamaged
-            | Error::BackupBuildRefused => Cause::None,
+            | Error::BackupBuildRefused
+            | Error::BackupRecordsLeftOut { .. } => Cause::None,
         }
     }
 }
diff --git a/crates/meep-core/src/fragment.rs b/crates/meep-core/src/fragment.rs
index 4feaa88..32e606a 100644
--- a/crates/meep-core/src/fragment.rs
+++ b/crates/meep-core/src/fragment.rs
@@ -83,6 +83,13 @@ pub trait Snapshot {
     /// How many records the snapshot could not read and so left out of `list` (owner decisions
     /// D51-C, D54-A). The writer decides what a non-zero count means for a backup (D145).
     fn left_out(&self) -> u64;
+
+    /// The records in this snapshot whose key alone was destroyed (D55-A, FR-010), fixed when the
+    /// snapshot is taken, in `id` order (owner decision D147, as Executive Coordination reads
+    /// it). They still list, and `read` still returns `Unreadable` for them; they are not in
+    /// `left_out`. A fragment skips them, so deliberate destruction neither blocks an owner backup
+    /// nor appears in it.
+    fn key_destroyed(&self) -> &[RecordId];
 }
 
 /// A problem found in imported data. The restore refusal lists every problem (FR-017). A problem
@@ -108,7 +115,10 @@ pub trait BackupFragment {
     /// fragment's shape.
     fn record_count(&self, data: &Value) -> Option<u64>;
 
-    /// The feature's data, read from one snapshot.
+    /// The feature's data, read from one snapshot. It skips every id in
+    /// `snapshot.key_destroyed()` (D147) and returns every other read `Err`, so the backup writer
+    /// can refuse when a record could not be read (D145-C). `record_count` then counts only what
+    /// was exported.
     fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error>;
 
     /// The machine-readable schema of that data (FR-036).
diff --git a/crates/meep-core/src/messages.rs b/crates/meep-core/src/messages.rs
index 6277eb1..9aa8327 100644
--- a/crates/meep-core/src/messages.rs
+++ b/crates/meep-core/src/messages.rs
@@ -38,6 +38,8 @@ messages! {
     BackupChangesAfter => "backup-changes-after",
     BackupMakeAnother => "backup-make-another",
     BackupFailed => "backup-failed",
+    BackupRecordsUnreadable => "backup-records-unreadable",
+    BackupRecordsUnreadableInterim => "backup-records-unreadable-interim",
     LastSuccessfulBackup => "last-successful-backup",
     LastSuccessfulBackupNone => "last-successful-backup-none",
     RestoreNeedsReplaceEverything => "restore-needs-replace-everything",
diff --git a/crates/meep-core/src/testing.rs b/crates/meep-core/src/testing.rs
index eba9226..814c9d3 100644
--- a/crates/meep-core/src/testing.rs
+++ b/crates/meep-core/src/testing.rs
@@ -106,6 +106,14 @@ impl FakeStore {
             as_of: self.clock.now(),
             state: guard.clone(),
             left_out: 0,
+            // A record whose key alone was destroyed (`destroy_record_key`) keeps its row and loses
+            // its key: the fake's model of D55-A. In id order, as the store gives them.
+            key_destroyed: guard
+                .records
+                .keys()
+                .filter(|id| !guard.keys.contains_key(id))
+                .copied()
+                .collect(),
         }
     }
 
@@ -458,6 +466,7 @@ pub struct FakeSnapshot {
     as_of: OffsetDateTime,
     state: State,
     left_out: u64,
+    key_destroyed: Vec<RecordId>,
 }
 
 impl FakeSnapshot {
@@ -515,6 +524,10 @@ impl Snapshot for FakeSnapshot {
     fn left_out(&self) -> u64 {
         self.left_out
     }
+
+    fn key_destroyed(&self) -> &[RecordId] {
+        &self.key_destroyed
+    }
 }
 
 /// A synthetic backup fragment (spec 002 T082, owner decision D87-A): plain-text records under one
@@ -587,7 +600,10 @@ impl BackupFragment for SampleFragment {
 
     /// The records under this fragment's prefix, sorted by address and then ID.
     fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
+        // D147: a record whose key alone was destroyed is skipped, not refused.
+        let destroyed = snapshot.key_destroyed();
         let mut envelopes = snapshot.list(Some(self.prefix));
+        envelopes.retain(|e| !destroyed.contains(&e.id));
         envelopes.sort_by(|a, b| (a.address.as_str(), a.id).cmp(&(b.address.as_str(), b.id)));
         let records = envelopes
             .iter()
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 4bf0ca2..caa598a 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -25,7 +25,7 @@ use crate::keys::{self, Subkey};
 use crate::lock::StoreLock;
 use crate::log_store::{self, NewEntry, store_failed};
 use crate::shred;
-use crate::snapshot::StoreSnapshot;
+use crate::snapshot::{Fixed, StoreSnapshot};
 use crate::sql;
 use crate::store::{DbKey, Store};
 use chacha20poly1305::aead::{AeadInOut, KeyInit};
@@ -280,6 +280,12 @@ const SELECT_RECORD: &str = "SELECT r.alias, r.address, r.provenance, r.authorit
     r.updated_at, r.content_ct, r.content_nonce, k.wrapped_key, k.wrap_nonce
     FROM records r LEFT JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1";
 
+/// Records whose key alone was destroyed (D55-A): the row is there and its `record_keys` row is
+/// not, which is how `shred::destroy_key` leaves it (both key columns are NOT NULL). A key row that
+/// is there but damaged is not matched: that record is unreadable, not destroyed (D147).
+const SELECT_KEY_DESTROYED: &str = "SELECT r.id FROM records r
+    WHERE NOT EXISTS (SELECT 1 FROM record_keys k WHERE k.record_id = r.id) ORDER BY r.id";
+
 const SELECT_ENVELOPES: &str =
     "SELECT id, address, provenance, authority, created_at, updated_at FROM records";
 
@@ -409,14 +415,18 @@ impl Records {
         };
         let left_out = AtomicU64::new(0);
         list_in(self.account_id, store.conn(), None, &left_out);
+        let key_destroyed = key_destroyed_in(store.conn(), &left_out)?;
         Ok(StoreSnapshot::new(
             self,
             &self.wrap_subkey,
             self.account_id,
             store,
-            as_of,
-            head,
-            left_out.into_inner(),
+            Fixed {
+                as_of,
+                head,
+                left_out: left_out.into_inner(),
+                key_destroyed,
+            },
         ))
     }
 
@@ -1101,6 +1111,27 @@ pub(crate) fn read_in(
     })
 }
 
+/// The ids of records whose key alone was destroyed, in `id` order (D147). An id that does not
+/// parse adds one to `left_out` and is not listed (D51-C); a query that fails is `StoreFailed`,
+/// because the snapshot could not tell destroyed records from unreadable ones.
+pub(crate) fn key_destroyed_in(
+    conn: &Connection,
+    left_out: &AtomicU64,
+) -> Result<Vec<RecordId>, Error> {
+    let rows = sql::query_rows(conn, SELECT_KEY_DESTROYED, [], |r| r.get::<_, String>(0))
+        .map_err(|e| store_failed(&e))?;
+    let mut ids = Vec::with_capacity(rows.len());
+    for id in rows {
+        match id.parse() {
+            Ok(id) => ids.push(id),
+            Err(_) => {
+                left_out.fetch_add(1, Ordering::Relaxed);
+            }
+        }
+    }
+    Ok(ids)
+}
+
 /// Envelopes ordered by `created_at`, then `id` (D49-A). A row that cannot be read as an envelope
 /// is left out, and a query that fails lists nothing; each adds one to `left_out` (D51-C,
 /// D54-A). Shared by the record store and the snapshot (T092).
diff --git a/crates/meep-storage/src/snapshot.rs b/crates/meep-storage/src/snapshot.rs
index 5fe40ef..7cbdddb 100644
--- a/crates/meep-storage/src/snapshot.rs
+++ b/crates/meep-storage/src/snapshot.rs
@@ -23,6 +23,14 @@ use meep_core::ports::{Envelope, Record};
 use std::sync::atomic::AtomicU64;
 use time::OffsetDateTime;
 
+/// What `Records::snapshot` reads at the snapshot's moment, in its transaction.
+pub(crate) struct Fixed {
+    pub(crate) as_of: OffsetDateTime,
+    pub(crate) head: Option<LogHead>,
+    pub(crate) left_out: u64,
+    pub(crate) key_destroyed: Vec<RecordId>,
+}
+
 /// A read transaction on a read-only connection, held open until the snapshot is dropped.
 pub struct StoreSnapshot<'a> {
     records: &'a Records,
@@ -33,28 +41,28 @@ pub struct StoreSnapshot<'a> {
     as_of: OffsetDateTime,
     head: Option<LogHead>,
     left_out: u64,
+    key_destroyed: Vec<RecordId>,
 }
 
 impl<'a> StoreSnapshot<'a> {
-    /// A snapshot over `store`, whose read transaction has already begun, with the head and
-    /// `as_of` read at its moment and `left_out` counted in it (`Records::snapshot`).
+    /// A snapshot over `store`, whose read transaction has already begun, with what was read at
+    /// its moment (`Records::snapshot`).
     pub(crate) fn new(
         records: &'a Records,
         wrap_subkey: &'a Subkey,
         account_id: AccountId,
         store: Store,
-        as_of: OffsetDateTime,
-        head: Option<LogHead>,
-        left_out: u64,
+        fixed: Fixed,
     ) -> StoreSnapshot<'a> {
         StoreSnapshot {
             records,
             wrap_subkey,
             account_id,
             store: Some(store),
-            as_of,
-            head,
-            left_out,
+            as_of: fixed.as_of,
+            head: fixed.head,
+            left_out: fixed.left_out,
+            key_destroyed: fixed.key_destroyed,
         }
     }
 
@@ -99,6 +107,10 @@ impl Snapshot for StoreSnapshot<'_> {
     fn left_out(&self) -> u64 {
         self.left_out
     }
+
+    fn key_destroyed(&self) -> &[RecordId] {
+        &self.key_destroyed
+    }
 }
 
 impl Drop for StoreSnapshot<'_> {
diff --git a/crates/meep-web/locales/en/foundation.ftl b/crates/meep-web/locales/en/foundation.ftl
index 2c80fc7..1c44fdf 100644
--- a/crates/meep-web/locales/en/foundation.ftl
+++ b/crates/meep-web/locales/en/foundation.ftl
@@ -16,6 +16,8 @@ backup-made = Backup saved. It shows your data as of { $time }.
 backup-changes-after = Changes you made after { $time } aren't in this backup.
 backup-make-another = Make another backup
 backup-failed = The backup did not finish, so no backup file was made. Your data is unchanged. Try again.
+backup-records-unreadable = { $count } of your records could not be read, so no backup file was made. Your data is unchanged. You can make a rescue backup of what can be read.
+backup-records-unreadable-interim = { $count } of your records could not be read, so no backup file was made. Your data is unchanged.
 last-successful-backup = Last successful backup: { $time }
 last-successful-backup-none = You have not made a backup yet.
 restore-needs-replace-everything = This store already holds data. Restoring will replace everything in it. Choose "Replace everything" to continue.
diff --git a/specs/002-foundation/contracts/diagnostic-codes.md b/specs/002-foundation/contracts/diagnostic-codes.md
index 1265551..6861c4c 100644
--- a/specs/002-foundation/contracts/diagnostic-codes.md
+++ b/specs/002-foundation/contracts/diagnostic-codes.md
@@ -34,7 +34,11 @@ The registry of every diagnostic code the foundation can produce (ERR-01, NAMING
 | `E-BACKUP-TOO-NEW` | `BackupTooNew` | A backup's format, or one of its fragments, has a greater major version than this Meep reads, so nothing is read from it and nothing is guessed (FR-039, CHK042) | `restore-version-too-new` |
 | `E-BACKUP-DAMAGED` | `BackupDamaged` | A backup file is damaged or incomplete: no readable manifest, or a manifest member that does not read as this version writes it (D91-B) | `restore-backup-damaged` |
 | `E-BACKUP-BUILD-REFUSED` | `BackupBuildRefused` | A backup could not be assembled: a duplicate, reserved or malformed fragment ID, data a fragment's own count cannot read, or a snapshot with no change log (programmer error) | `internal-error` |
+| `E-BACKUP-FAILED` | `BackupFailed` | An owner backup did not finish: writing, verifying, flushing or naming the file failed, or the target folder could not be read; no backup file was made and the store is unchanged (FR-043, T091) | `backup-failed` |
+| `E-BACKUP-RECORDS-LEFT-OUT` | `BackupRecordsLeftOut` | An owner backup was refused because records could not be read: rows the snapshot left out, or records whose read failed while it was written; nothing is written (D145-C, D146-A) | `backup-records-unreadable-interim` (until 7e) |
 
 Not an `Error` variant: `E-CLOCK-NO-LOCAL-OFFSET` is reported once per process when the local offset cannot be determined and times are shown in UTC (D99-A; `meep_core::clock`). It is code only; until the diagnostic log exists, it is dropped.
 
+Not `Error` variants: three codes an owner backup returns in `BackupOutcome::diagnostics` when it still counts as made (`meep_backup::codes`). `E-BACKUP-RECORD-FAILED`: the verified file is in place but recording it failed, so the last-backup time stays older (D98-A). `E-BACKUP-CHANGES-UNKNOWN`: whether a change came after the backup could not be read, so the changes-after messages are shown (the safe direction). `E-BACKUP-STALE-PARTIAL-KEPT`: a `.partial` file left by an earlier crash could not be removed (D103-A; warn, never block). Until the diagnostic log exists, the caller drops them.
+
 Not an `Error` variant: `E-PANIC` is the fixed code the panic hook writes (ERR-01 item 1), followed by a repository path and line, or `<dep>` for a panic outside the repository.
diff --git a/specs/002-foundation/contracts/owner-messages.md b/specs/002-foundation/contracts/owner-messages.md
index 4f438b8..2d5e3d2 100644
--- a/specs/002-foundation/contracts/owner-messages.md
+++ b/specs/002-foundation/contracts/owner-messages.md
@@ -19,6 +19,8 @@ Every message the foundation shows or returns, with its Fluent message ID (R10,
 | `backup-changes-after` | Changes exist after the as-of time (FR-042, FOUND-06) | "Changes you made after {time} aren't in this backup." |
 | `backup-make-another` | Action label next to the message above | "Make another backup" |
 | `backup-failed` | A backup was interrupted or failed (FR-043) | "The backup did not finish, so no backup file was made. Your data is unchanged. Try again." |
+| `backup-records-unreadable` | An owner backup refused because some records could not be read, once the rescue backup exists (7e): owner decisions D145-C, D146-A, D148-A (the count) | "{count} of your records could not be read, so no backup file was made. Your data is unchanged. You can make a rescue backup of what can be read." |
+| `backup-records-unreadable-interim` | The same, until the rescue backup exists (D146-A; as D75-A did for `store-damaged-readonly-interim`). Its text is `backup-records-unreadable` without its last sentence | "{count} of your records could not be read, so no backup file was made. Your data is unchanged." |
 | `last-successful-backup` | Shown by the Settings screen (FR-044) | "Last successful backup: {time}" |
 | `last-successful-backup-none` | No backup yet | "You have not made a backup yet." |
 | `restore-needs-replace-everything` | Restoring into a store that holds data (FR-017) | "This store already holds data. Restoring will replace everything in it. Choose \"Replace everything\" to continue." |
diff --git a/specs/002-foundation/contracts/ports.md b/specs/002-foundation/contracts/ports.md
index 9e2e0a4..df267b4 100644
--- a/specs/002-foundation/contracts/ports.md
+++ b/specs/002-foundation/contracts/ports.md
@@ -59,13 +59,13 @@ The record of owner backups. `meep-backup` reaches the store only through it, so
 | `fragment_id()` | Stable id, for example `names`: lowercase letters, digits and hyphens, starting with a letter; `store` and `manifest` are reserved |
 | `fragment_version()` | The `major.minor` version of the fragment's data, kept in the manifest (CHK042; owner decision D90-A) |
 | `record_count(data)` | How many records `data` holds, counted the feature's way, so the count can be checked again from data read back or restored; none when `data` is not in the fragment's shape (owner decision D90-A) |
-| `export(snapshot)` | Returns the feature's data for the owner backup, read from one consistent snapshot (FR-041) |
+| `export(snapshot)` | Returns the feature's data for the owner backup, read from one consistent snapshot (FR-041). It skips every id in `snapshot.key_destroyed()` and returns every other read `Err`, so the writer can refuse a backup with unreadable records (D145-C, D147); `record_count` then counts what was exported |
 | `schema()` | Returns the machine-readable schema of that data (FR-036) |
 | `readme_section()` | Returns the feature's part of READ-ME-FIRST.txt, including how its fields map to standard formats where relevant (FR-037) |
 | `validate(data)` | Checks imported data against the feature's own rules and returns every problem found (FR-017) |
 | `apply(data)` | Writes validated data through `RecordStore` during a restore |
 
-The foundation's `Snapshot`, which `export` reads, is one consistent read of the store (FR-041): `as_of()`, `list(prefix)` and `read(id)`, plus `account_id()` and `log_head()` (the last change-log entry's `seq` and hash, FOUND-10), all from the same moment (owner decision D90-A). `left_out()` is how many records the snapshot could not read and so left out of `list`, counted once when it is taken and the same on every call (D51-C, D54-A); what a non-zero count means for a backup is the writer's decision (D145). The fake's is zero unless a test sets it with `FakeSnapshot::set_left_out`. The store's snapshot (`Records::snapshot`, T092) opens its own read-only connection with no lock held, then under the write mutex begins its read transaction with the log head as the first read (checked as every write checks it) and takes `as_of`; a save made while it is open commits at once and is not in it. When it closes, the record store retries an owed checkpoint (D56-A, D101-A).
+The foundation's `Snapshot`, which `export` reads, is one consistent read of the store (FR-041): `as_of()`, `list(prefix)` and `read(id)`, plus `account_id()` and `log_head()` (the last change-log entry's `seq` and hash, FOUND-10), all from the same moment (owner decision D90-A). `left_out()` is how many records the snapshot could not read and so left out of `list`, counted once when it is taken and the same on every call (D51-C, D54-A); what a non-zero count means for a backup is the writer's decision (D145). The fake's is zero unless a test sets it with `FakeSnapshot::set_left_out`. The store's snapshot (`Records::snapshot`, T092) opens its own read-only connection with no lock held, then under the write mutex begins its read transaction with the log head as the first read (checked as every write checks it) and takes `as_of`; a save made while it is open commits at once and is not in it. When it closes, the record store retries an owed checkpoint (D56-A, D101-A). `key_destroyed()` lists the records whose key alone was destroyed (D55-A), fixed when the snapshot is taken, in id order; they still list and still read as `Unreadable`, and they are not in `left_out` (D147).
 
 ## Test doubles
 
diff --git a/specs/002-foundation/spec.md b/specs/002-foundation/spec.md
index 148f417..dc94111 100644
--- a/specs/002-foundation/spec.md
+++ b/specs/002-foundation/spec.md
@@ -52,6 +52,9 @@
 
 - Q: What is the exact text of READ-ME-FIRST.txt (T090, D88-A)? → A: The text proposed in directive `Meep-Directive-ORC_2026-12-06_1150-CT`, approved as written, its rescue section included. The template `crates/meep-backup/templates/READ-ME-FIRST.txt` and the published `docs/format/READ-ME-FIRST.txt` are that text byte for byte, and a test pins its SHA-256. The rescue section's explanation of the unverified history is fixed text, so its only placeholder is the unread-items list (owner, D104-A).
 - Q: T083 asks for "no jargon list violations", but the project has no jargon list. What is checked? → A: A fixed list, approved with the text, that the read-me's fixed text may not use: SQLCipher, SQLite, WAL, write-ahead, hash, chain, envelope, fragment, payload, serialize, UTF-8, RFC, API, endpoint, seq, byte, plaintext, ciphertext. Placeholders are exempt, because each feature owns its own section (owner, D100-A).
+- Q: The verified backup file is in place, but recording it (the last-backup time and `backup_made`) fails. Is the backup made? → A: Yes. The owner sees the success messages and the file stays; the last-backup time stays older, which is the safe direction, and the failure is reported with its code (`E-BACKUP-RECORD-FAILED`). This is an exception to FR-044's "MUST record" (owner, D98-A).
+- Q: What happens to an owner backup whose snapshot could not read every record? → A: It is refused and nothing is written; the owner is pointed to the rescue backup. The refusal says how many records could not be read; until the rescue backup exists it does not offer one (`backup-records-unreadable-interim`) (owner, D148-A). A record counts as unreadable when the snapshot left it out or its read failed while the backup was written (owner, D145-C, D146-A).
+- Q: A record whose key alone was destroyed (D55-A) reads as unreadable. Does it block an owner backup? → A: No. The snapshot reports such records apart from unreadable ones, the backup skips them, and they are not in it; `read` is unchanged. Truly unreadable records still refuse the backup (owner, D147).
 
 ## User Scenarios & Testing *(mandatory)*
 
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 3b4766b..ed3615c 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -214,7 +214,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-06 (owner, D87-A, D90-A):** done in `crates/meep-backup/tests/archive.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`) with two synthetic fragments, `SampleFragment::notes()` and `tasks()` in `meep-core::testing` (D87-A): the entries and their order, each data file and the manifest valid against its draft 2020-12 schema, every other entry listed with its size and SHA-256, the format version, as-of, kind and account ID, each fragment's version and record count, one snapshot, no encryption, and the fragment-ID rules. The store-level data has its own schema, `schema/store.schema.json` (FR-036). Manifest damage is in `version.rs`.
 - [ ] T083 [P] [US5] Write failing tests in `crates/meep-backup/tests/readme.rs`: the rendered read-me contains every required topic (what Meep is, what each part holds, how fields map to the standard name formats from each feature's section, how to restore, that the file is not encrypted, the as-of moment, the format version), is plain text with no jargon list violations, and a rescue backup's read-me also lists what could not be read and explains the unverified history archive (FR-037, FR-038, FOUND-02, FOUND-05)
   - **Note 2026-12-07 (orchestrator, reversible):** owner-backup half done in 7b2b1 (WDP-7b, 7b2b Revision 1, item 9): `crates/meep-backup/tests/readme.rs` checks the six topics in order, the format version and as-of moment, each feature's section once in fragment-ID order, no placeholder left, no rescue section, the D100-A jargon list, and ASCII with LF line endings. The rescue half (what could not be read) is 7e, so the box stays open.
-- [ ] T084 [P] [US5] Write failing tests in `crates/meep-backup/tests/write_verify.rs`: a backup is written under a `.partial` name, verified (archive readable, every file's SHA-256 matches, every record present, read-me present), flushed and renamed; a failure at any step leaves no file with a final name and returns `backup-failed`; `data-model.md store_header.last_successful_backup_at` is written only after the rename (FR-043, FR-044, SC-015, FOUND-06)
+- [x] T084 [P] [US5] Write failing tests in `crates/meep-backup/tests/write_verify.rs`: a backup is written under a `.partial` name, verified (archive readable, every file's SHA-256 matches, every record present, read-me present), flushed and renamed; a failure at any step leaves no file with a final name and returns `backup-failed`; `data-model.md store_header.last_successful_backup_at` is written only after the rename (FR-043, FR-044, SC-015, FOUND-06)
+  - **Note 2026-12-08 (orchestrator, reversible):** done in 7b2b2: `crates/meep-backup/tests/write_verify.rs`, `verify.rs` and `write_failpoints.rs` (the failpoints run in-process; killing a child at each is T086, 7b2c). Verification refuses a changed entry whose zip CRC is valid by its SHA-256 alone (7b2b Revision 1, item 2).
 - [ ] T085 [P] [US5] Write failing tests in `crates/meep-storage/tests/backup_snapshot.rs`: saves made while a backup runs are not delayed and are not in the backup, which shows the store as of its start; after the backup, the "changes after <time>" information is available exactly when a later change exists; a multi-record change is either wholly in or wholly out (FR-018, FR-041, FR-042, SC-016)
 - [ ] T086 [P] [US5] Write failing crash tests in `crates/meep-storage/tests/crash/backup.rs`: terminating the process at every failpoint during a backup, and injecting disk-full and permission-denied errors while writing it, leaves either a verified backup or no backup-named file, and saves made during the backup survive (SC-015, FR-043)
 - [x] T087 [P] [US5] Write failing tests in `crates/meep-backup/tests/version.rs`: the manifest carries the format version; a newer major version is refused with `restore-version-too-new` and nothing is guessed; a newer minor version with the same major is read and unknown members are ignored (FR-039, FOUND-05)
@@ -225,7 +226,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-07 (orchestrator, reversible):** owner-backup part done in 7b2b1: the D104-A template, the published copy (byte for byte; 7f adds the CI comparison, FR-040), and `meep_backup::readme::render_owner`, which fills the format version, the D99-A as-of text and the feature sections and drops the rescue block whole. Filling the rescue block is 7e, so the box stays open (as F10 did for T089).
 - [x] T090 [US5] **[OWNER QUESTION]** Ask the owner to review the exact text of `crates/meep-backup/templates/READ-ME-FIRST.txt` (plain language, no jargon, what each part holds, how to restore, that the file is not encrypted) before it is treated as final (FR-037, FOUND-05, research.md open item 5)
   - **Note 2026-12-07 (owner, D104-A):** the owner approved the text as written, its rescue section included; the template and the published copy are that text, and `the_template_equals_the_owner_approved_text` pins its SHA-256.
-- [ ] T091 [US5] Implement the backup writer in `crates/meep-backup/src/writer.rs` and `verify.rs`: temporary name, full verification, flush, rename, then record data-model.md store_header.last_successful_backup_at and append `backup_made`; the `backup-not-encrypted-warning` and `backup-made` messages are produced here (FR-023, FR-043, FR-044, PLAN-21, FOUND-06)
+- [x] T091 [US5] Implement the backup writer in `crates/meep-backup/src/writer.rs` and `verify.rs`: temporary name, full verification, flush, rename, then record data-model.md store_header.last_successful_backup_at and append `backup_made`; the `backup-not-encrypted-warning` and `backup-made` messages are produced here (FR-023, FR-043, FR-044, PLAN-21, FOUND-06)
+  - **Note 2026-12-08 (orchestrator, reversible):** done in 7b2b2: `meep_backup::write_backup` in `crates/meep-backup/src/writer.rs` and `verify.rs`. The file is written as `.partial`, closed, verified from disk, then published by hard link, which never replaces a file (check-then-rename where the file system has no links). Recording happens after publishing (D97-A, D98-A). D103-A cleanup; D145-C refusal (`BackupRecordsLeftOut`, interim text per D146-A; D148 open); D147 skips destroyed keys. T086 stays open; 7b2c closes it.
 - [x] T092 [US5] Implement the as-of snapshot in `crates/meep-storage/src/records.rs` (one read transaction for the whole export) and the post-backup check that returns the time for `backup-changes-after` when a change is newer than as-of (FR-018, FR-041, FR-042, FOUND-06)
   - **Note 2026-12-07 (orchestrator, reversible):** 7b2a (WDP-7b addendum): the snapshot is `Records::snapshot` and `StoreSnapshot` in `crates/meep-storage/src/snapshot.rs`, on its own read-only connection opened with no lock held, its moment fixed under the write mutex, closing with an owed-checkpoint retry (D101-A); reads share the record store's `list_in` and `read_in`. The port gained `Snapshot::left_out`, counted once per snapshot (D51-C, D54-A; its meaning for a backup is D145), and the fake `FakeSnapshot::set_left_out`. Executive Coordination's review (revision 1, 12 items) is folded in. The post-backup check is `BackupLedger::changed_after` (7b1, D97-A); the writer (T091) calls both in 7b2b.
 - [ ] T093 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore.rs` (5b, restore): restore into an empty store reproduces every record and re-exporting gives an equal backup; a non-empty store warns and requires "Replace everything"; "Replace everything" destroys the old keys and records and its outcome is stated in the owner-facing message (FR-017, FR-018, SC-004, NAMES-05)
````

- **S2.2** Commit with the subject `Backup: the owner-backup writer and its verification (002:T084, T091; D97-A, D98-A, D103-A, D145-C, D146-A, D147, D148-A)`.
- **S2.3** Second side:
  - `write_verify` 16 passed, `verify` 7 passed;
  - `write_failpoints` 6 passed with `--features failpoints`;
  - `cargo test -p meep-backup --lib writer` 2 passed;
  - `snapshot` (storage) 15 passed, `snapshot_fake` 3 passed;
  - `errors` 15 passed, `messages` 12 passed.

## S3. The CI guard and the failpoint step (own commit; owner label)

- **S3.1** Apply:

````diff
diff --git a/.github/scripts/check-unsound-offset.sh b/.github/scripts/check-unsound-offset.sh
new file mode 100644
index 0000000..3af9d3d
--- /dev/null
+++ b/.github/scripts/check-unsound-offset.sh
@@ -0,0 +1,28 @@
+#!/usr/bin/env bash
+# The `time` crate's local-offset lookup is sound only without `--cfg unsound_local_offset` (D99-A;
+# WDP-7b, the 7b1 fact). This fails if that flag appears where it would reach a build: a RUSTFLAGS
+# or rustflags line in a workflow, a Cargo config file, or a build script (WDP-7b 7b2b Revision 1,
+# item 12). Usage: check-unsound-offset.sh [root], default the current folder. This script names
+# the flag only in comments and in the pattern below, and it is not in any scanned place.
+set -u
+root="${1:-.}"
+[ -d "$root" ] || { echo "FAIL: $root is not a folder, so the check cannot run"; exit 1; }
+flag='unsound_local_offset'
+found=0
+
+report() { echo "FAIL: $1 sets $flag (time's local offset is then unsound)"; found=1; }
+
+if [ -d "$root/.github/workflows" ]; then
+  while IFS= read -r -d '' f; do
+    if grep -iE 'rustflags' "$f" | grep -q "$flag"; then report "${f#"$root"/}"; fi
+  done < <(find "$root/.github/workflows" -type f \( -name '*.yml' -o -name '*.yaml' \) -print0)
+fi
+for f in "$root/.cargo/config" "$root/.cargo/config.toml"; do
+  if [ -f "$f" ] && grep -q "$flag" "$f"; then report "${f#"$root"/}"; fi
+done
+while IFS= read -r -d '' f; do
+  if grep -q "$flag" "$f"; then report "${f#"$root"/}"; fi
+done < <(find "$root" -path "$root/target" -prune -o -path "$root/.git" -prune -o -type f -name 'build.rs' -print0)
+
+[ "$found" -eq 0 ] && echo "check-unsound-offset: clean"
+exit "$found"
diff --git a/.github/scripts/test-unsound-offset.sh b/.github/scripts/test-unsound-offset.sh
new file mode 100644
index 0000000..b040966
--- /dev/null
+++ b/.github/scripts/test-unsound-offset.sh
@@ -0,0 +1,30 @@
+#!/usr/bin/env bash
+# Proves check-unsound-offset.sh fails on each planted flag and passes clean (WDP-7b 7b2b
+# Revision 1, item 12). Each case plants the flag in a temporary folder; nothing in the repository
+# is changed. Run from the repository root.
+set -u
+check="$(pwd)/.github/scripts/check-unsound-offset.sh"
+flag='unsound_local_offset'
+fail=0
+n=0
+
+expect() { # expect <pass|fail> <name> <setup>
+  local want="$1" name="$2" setup="$3" dir got
+  dir="$(mktemp -d)"
+  ( cd "$dir" && eval "$setup" )
+  if bash "$check" "$dir" > /dev/null 2>&1; then got=pass; else got=fail; fi
+  n=$((n + 1))
+  if [ "$got" != "$want" ]; then echo "FAIL: $name: expected $want, got $got"; fail=1; fi
+  rm -rf "$dir"
+}
+
+expect pass "clean folder" "mkdir -p .github/workflows .cargo; echo 'env: {RUSTFLAGS: \"-D warnings\"}' > .github/workflows/ci.yml"
+expect fail "workflow RUSTFLAGS" "mkdir -p .github/workflows; echo 'RUSTFLAGS: --cfg $flag' > .github/workflows/ci.yml"
+expect pass "workflow mention outside rustflags" "mkdir -p .github/workflows; echo '# about $flag' > .github/workflows/ci.yml"
+expect fail ".cargo/config.toml" "mkdir -p .cargo; printf '[build]\nrustflags = [\"--cfg\", \"$flag\"]\n' > .cargo/config.toml"
+expect fail ".cargo/config" "mkdir -p .cargo; echo '$flag' > .cargo/config"
+expect fail "build.rs" "mkdir -p crates/x; echo 'println!(\"cargo:rustc-cfg=$flag\");' > crates/x/build.rs"
+expect pass "build.rs under target/" "mkdir -p target/x; echo '$flag' > target/x/build.rs"
+
+[ "$fail" = 0 ] && echo "unsound offset check: $n cases as expected"
+exit "$fail"
diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml
index e01b236..57b6673 100644
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -30,6 +30,9 @@ jobs:
         env:
           GH_TOKEN: ${{ github.token }}
           PR_NUMBER: ${{ github.event.pull_request.number }}
+      # D99-A: the time crate's local offset is sound only without --cfg unsound_local_offset.
+      - name: No unsound local-offset flag
+        run: bash .github/scripts/check-unsound-offset.sh
       - name: Injection and logging checks (SEC-05, LOG-01)
         run: |
           bash .github/scripts/check-sec05.sh
@@ -91,6 +94,12 @@ jobs:
         env:
           # FOUND-07 item 3 (D13): runs with a test-only feature compiled in need the test variable.
           MEEP_ALLOW_TEST_FEATURES: "1"
+      # T084: the backup writer's failure at each step before the file is named (failpoints).
+      - if: hashFiles('Cargo.toml') != ''
+        run: cargo test -p meep-backup --features failpoints
+        env:
+          # FOUND-07 item 3 (D13): runs with a test-only feature compiled in need the test variable.
+          MEEP_ALLOW_TEST_FEATURES: "1"
       - if: hashFiles('Cargo.toml') == ''
         run: echo "No Cargo.toml yet; unit tests skipped."
 
@@ -287,6 +296,7 @@ jobs:
       - run: bash .github/scripts/check-agent-rules-sync.sh
       - run: bash .github/scripts/test-secret-hook.sh
       - run: bash .github/scripts/test-precommit.sh
+      - run: bash .github/scripts/test-unsound-offset.sh
 
   commit-identity:
     name: commit-identity
````

- **S3.2** Commit with the subject `CI: no unsound local-offset flag, and the backup writer's failpoint tests (D99-A; 002:T084)`.
- **S3.3** `bash .github/scripts/check-unsound-offset.sh` prints `clean`, and `bash .github/scripts/test-unsound-offset.sh` reports 7 cases as expected.

## S4. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = ".github/scripts/check-unsound-offset.sh .github/scripts/test-unsound-offset.sh .github/workflows/ci.yml Cargo.lock crates/meep-backup/Cargo.toml crates/meep-backup/src/codes.rs crates/meep-backup/src/lib.rs crates/meep-backup/src/verify.rs crates/meep-backup/src/writer.rs crates/meep-backup/tests/verify.rs crates/meep-backup/tests/write_failpoints.rs crates/meep-backup/tests/write_verify.rs crates/meep-core/src/errors.rs crates/meep-core/src/fragment.rs crates/meep-core/src/messages.rs crates/meep-core/src/testing.rs crates/meep-core/tests/errors.rs crates/meep-core/tests/messages.rs crates/meep-core/tests/snapshot_fake.rs crates/meep-storage/src/records.rs crates/meep-storage/src/snapshot.rs crates/meep-storage/tests/snapshot.rs crates/meep-web/locales/en/foundation.ftl crates/meep-web/tests/i18n.rs docs/directives/Meep-Directive-ORC_2026-12-08_1915-CT.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/contracts/owner-messages.md specs/002-foundation/contracts/ports.md specs/002-foundation/spec.md specs/002-foundation/tasks.md " ]
[ "$(git diff origin/main...HEAD -- Cargo.lock | grep -E '^[+-][^+-]')" = '+ "tempfile",' ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 460 --workspace
run 67 -p meep-backup
run 73 -p meep-backup --features failpoints
run 163 -p meep-core --features testing
run 195 -p meep-storage --features plaintext-test-store
run 221 -p meep-storage --features in-memory-key-store
run 184 -p meep-storage --features failpoints
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
bash .github/scripts/check-unsound-offset.sh
bash .github/scripts/test-unsound-offset.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

**Fail-side breaks (checked on the prototype, one at a time; each is caught):**

| # | Break | Caught by |
|---|---|---|
| B4 | Write the final name directly | `write_verify` (10 tests) |
| B5 | Record before publishing | `write_verify` |
| B6 | Skip the SHA-256 comparison | `verify` `changed_content_with_a_valid_crc_is_refused_by_the_checksum` only |
| — | `rename` in place of `hard_link` | `writer` unit test `publishing_never_replaces_an_existing_file` |
| D145 | `left_out` check removed | `a_snapshot_that_left_records_out_is_refused` |
| N4 | `Unreadable` not classed as left out | `a_record_that_cannot_be_read_refuses_the_backup`, `every_build_error_is_classified` |
| D98 | Recording failure returns `BackupFailed` | `a_failed_record_still_counts_as_made` |
| 5 | Step 7 ignores errors | `an_unknown_later_change_shows_the_pair` |
| D103 | Cleanup not run; pattern loosened | `only_exact_stale_partials_are_removed` |
| K1 | Fragment does not skip destroyed keys | `a_destroyed_key_does_not_block_the_backup_and_is_not_exported` |
| K2 | Query also matches damaged keys | `a_damaged_key_is_not_reported_as_destroyed` |
| K3 | Destroyed keys counted in `left_out` | `a_destroyed_key_does_not_block_the_backup_and_is_not_exported` |

The early existence check before writing is a fail-fast only. `publish` is the guarantee, so removing that check is not a break.

## S5. Finish

Push, then open a draft PR titled `Backup: the owner-backup writer and its verification (002:T084, T091; D97-A, D98-A, D103-A, D145-C, D146-A, D147, D148-A)`. The body includes:
- all three sides and the accept output;
- the breaks table;
- the size note;
- the S3 label request to the owner;
- what stays open: T085 and T086 (7b2c), and the 7d and 7e items of D148-A.

Wait for CI. Don't mark it ready or merge.
