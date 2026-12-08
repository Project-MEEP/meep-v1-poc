# Meep-Directive-ORC_2026-12-07_2351-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-restore-check` from `origin/main`. Wave 7c1 of spec 002 (Story 5): the read-only half of restore (T094's check, T143's "empty" and problem list). Design: `Meep-WDP-7c_2026-12-08_2350-CT`, Revision 2, item 15 (7c1 ships the preview without the history comparison; T159 moved to 7c2a). Executive Coordination cleared 7c1 on 2026-12-07: the Revision 2 close-out findings (W1 to W6) are all in prepare, commit and recovery, which are 7c2b |
| Expected base | `origin/main` at `d5c71d6` or later. Check F1 to F3 first |
| Owner gate | "7b go" covers Story 5's backup half; 7c1 is cleared by Executive Coordination (owner relay). D91-B (`BackupDamaged` for a restore, `BackupFailed` for the writer), D127-A; STD-02 as amended (D151) |
| Not in this directive | Any store write: prepare, commit, the plan file, start recovery, identity, "Replace everything" (7c2b); the `RestoreSink` port, `log_hash_at` and T159's history comparison (7c2a) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**What it builds:**
- **One archive check, two readings** (`crates/meep-backup/src/verify.rs`):
  - The writer's verification is split around a shared `check_archive`, which returns `Fault::Damaged` or `Fault::TooNew` and collects the ids of fragments the reader does not know.
  - The writer (`verify_file`, `verify_bytes`) still calls every fault, an unknown fragment included, `BackupFailed`. Every existing meep-backup test passes unchanged.
  - The shared check now also applies `check_fragment_versions`, so a fragment with a newer major version is `TooNew` instead of a count mismatch.
- **The restore check** (`crates/meep-backup/src/restore_check.rs`, new):
  - `check_backup(bytes, fragments) -> Result<Checked, Error>`. A damaged archive is `BackupDamaged`, a newer one `BackupTooNew` (D91-B, FR-039).
  - Every problem is collected first. An unknown fragment is a problem named by its id, `RESTORE-FRAGMENT-UNKNOWN` (FR-019). Each known fragment's own `validate` rules come next, in manifest order.
  - Any problem gives `Checked::Refused(ProblemReport)`. At most `PROBLEM_LIMIT` (100) problems are listed, grouped by fragment, and the rest are counted in `more` (FR-017, CHK033). `message()` gives `restore-refused` with `fragment: RULE at location; ...; +N`: rule ids and field paths only, never data.
  - `store_is_empty(snapshot)`: no records, none left out, and the log head none or seq 0 (T143).
  - `restore_preview(snapshot, bytes, fragments) -> Result<Preview, Error>` gives the check and `needs_replace_everything`, and writes nothing.
- **T094's location:** the tasks name `crates/meep-storage/tests/restore_refuse.rs`. The check is read-only and lives with the archive format, so it is in `meep-backup`. The tasks.md notes record this, and T094 stays open for 7c2b's `restore_prepare`.

**Stop-if facts:**
- F1. `crates/meep-backup/src/` has no `restore_check.rs`.
- F2. `crates/meep-backup/src/verify.rs` has no `check_archive`.
- F3. `crates/meep-backup/tests/` has no `restore_check.rs`.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.toml` and `Cargo.lock` do not change.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-07_2351-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/crates/meep-backup/tests/restore_check.rs b/crates/meep-backup/tests/restore_check.rs
new file mode 100644
index 0000000..020e0bf
--- /dev/null
+++ b/crates/meep-backup/tests/restore_check.rs
@@ -0,0 +1,240 @@
+//! Checking a backup before a restore, writing nothing (spec 002 T094, T143; FR-017, FR-019,
+//! FR-039; D91-B; WDP-7c Revision 2, wave 7c1). Synthetic values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_backup::build_archive;
+use meep_backup::restore_check::{
+    Checked, PROBLEM_LIMIT, UNKNOWN_FRAGMENT, check_backup, restore_preview, store_is_empty,
+};
+use meep_backup::verify::verify_bytes;
+use meep_core::errors::{Cause, Error};
+use meep_core::fragment::{BackupFragment, FormatVersion, Problem, Snapshot};
+use meep_core::messages::MessageId;
+use meep_core::ports::RecordStore;
+use meep_core::testing::SampleFragment;
+use serde_json::Value;
+
+/// The notes fragment, with `validate` returning `n` synthetic problems.
+struct Strict {
+    inner: SampleFragment,
+    n: usize,
+}
+
+impl BackupFragment for Strict {
+    fn fragment_id(&self) -> &str {
+        self.inner.fragment_id()
+    }
+    fn fragment_version(&self) -> FormatVersion {
+        self.inner.fragment_version()
+    }
+    fn record_count(&self, data: &Value) -> Option<u64> {
+        self.inner.record_count(data)
+    }
+    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
+        self.inner.export(snapshot)
+    }
+    fn schema(&self) -> Value {
+        self.inner.schema()
+    }
+    fn readme_section(&self) -> String {
+        self.inner.readme_section()
+    }
+    fn validate(&self, _data: &Value) -> Vec<Problem> {
+        (0..self.n)
+            .map(|i| Problem {
+                rule_id: "SAMPLE-09".to_string(),
+                location: format!("records[{i}]"),
+            })
+            .collect()
+    }
+    fn apply(&self, data: &Value, store: &dyn RecordStore) -> Result<(), Error> {
+        self.inner.apply(data, store)
+    }
+}
+
+fn archive(fragments: &[&dyn BackupFragment]) -> Vec<u8> {
+    let (store, _) = support::store(2);
+    support::save(&store, support::TASKS, "synthetic task");
+    build_archive(&store.snapshot(), fragments, support::README).unwrap()
+}
+
+fn sample() -> Vec<u8> {
+    let (notes, tasks) = support::fragments();
+    archive(&[&notes, &tasks])
+}
+
+#[test]
+fn a_good_backup_is_ready() {
+    let (notes, tasks) = support::fragments();
+    assert_eq!(
+        check_backup(&sample(), &[&notes, &tasks]),
+        Ok(Checked::Ready)
+    );
+}
+
+/// FR-019 (break: an unknown fragment skipped): a fragment this Meep does not know is reported
+/// by name, and the restore is refused, never dropped silently.
+#[test]
+fn an_unknown_fragment_is_reported_by_name() {
+    let (notes, _) = support::fragments();
+    let Ok(Checked::Refused(report)) = check_backup(&sample(), &[&notes]) else {
+        panic!("an unknown fragment must refuse the restore");
+    };
+    assert_eq!(
+        report.groups,
+        vec![(
+            "sample-tasks".to_string(),
+            vec![Problem {
+                rule_id: UNKNOWN_FRAGMENT.to_string(),
+                location: "sample-tasks".to_string(),
+            }]
+        )]
+    );
+}
+
+/// D91-B: the writer still calls an archive with a fragment it does not know a failure, while a
+/// restore names it (one check, two readings).
+#[test]
+fn the_writer_still_fails_on_an_unknown_fragment() {
+    let (notes, _) = support::fragments();
+    assert_eq!(
+        verify_bytes(&sample(), &[&notes]),
+        Err(Error::BackupFailed { cause: Cause::None })
+    );
+}
+
+/// FR-017, T143 (breaks: the limit removed; the rest not counted): every problem is either
+/// listed or counted, at most 100 are listed, and the message names the count of the rest.
+#[test]
+fn at_most_100_problems_are_listed_and_the_rest_counted() {
+    let strict = Strict {
+        inner: SampleFragment::notes(),
+        n: 150,
+    };
+    let tasks = SampleFragment::tasks();
+    let fragments: [&dyn BackupFragment; 2] = [&strict, &tasks];
+    let bytes = archive(&fragments);
+    let Ok(Checked::Refused(report)) = check_backup(&bytes, &fragments) else {
+        panic!("problems must refuse the restore");
+    };
+    let listed: usize = report.groups.iter().map(|(_, p)| p.len()).sum();
+    assert_eq!(listed, PROBLEM_LIMIT);
+    assert_eq!(report.more, 50);
+    assert_eq!(report.total(), 150);
+    let message = report.message();
+    assert_eq!(message.id, MessageId::RestoreRefused);
+    assert!(message.args[0].1.ends_with("; +50"));
+    assert!(
+        message.args[0]
+            .1
+            .starts_with("sample-notes: SAMPLE-09 at records[0]")
+    );
+}
+
+/// FR-017, T143: problems are grouped by fragment, in manifest order, each fragment once.
+#[test]
+fn problems_are_grouped_by_fragment_in_manifest_order() {
+    let notes = Strict {
+        inner: SampleFragment::notes(),
+        n: 3,
+    };
+    let tasks = Strict {
+        inner: SampleFragment::tasks(),
+        n: 2,
+    };
+    let bytes = archive(&[&notes, &tasks]);
+    let Ok(Checked::Refused(report)) = check_backup(&bytes, &[&notes, &tasks]) else {
+        panic!("problems must refuse the restore");
+    };
+    let shape: Vec<(String, usize)> = report
+        .groups
+        .iter()
+        .map(|(id, p)| (id.clone(), p.len()))
+        .collect();
+    assert_eq!(
+        shape,
+        [
+            ("sample-notes".to_string(), 3),
+            ("sample-tasks".to_string(), 2)
+        ]
+    );
+    assert_eq!(report.more, 0);
+}
+
+/// D91-B (break: a damaged archive reported as a refusal): a damaged archive is
+/// `BackupDamaged`, never a problem list.
+#[test]
+fn a_damaged_backup_is_backup_damaged() {
+    let (notes, tasks) = support::fragments();
+    let mut bytes = sample();
+    let at = bytes.len() / 2;
+    bytes[at] ^= 0x01;
+    assert_eq!(
+        check_backup(&bytes, &[&notes, &tasks]),
+        Err(Error::BackupDamaged)
+    );
+}
+
+/// T143 (break: the log head ignored): "empty" means no records, none left out, and no log entry
+/// beyond the first. A store whose only record was deleted still holds history, so it is not
+/// empty.
+#[test]
+fn empty_means_no_records_and_no_history_beyond_the_first_entry() {
+    let (store, _) = support::store(0);
+    assert!(store_is_empty(&store.snapshot()));
+
+    let (saved, _) = support::store(1);
+    assert!(!store_is_empty(&saved.snapshot()));
+
+    let id = saved.list(None)[0].id;
+    saved.delete(id, vec![]).unwrap();
+    let snapshot = saved.snapshot();
+    assert!(snapshot.list(None).is_empty());
+    assert!(!store_is_empty(&snapshot), "history beyond the first entry");
+}
+
+/// T143 (break: left-out rows ignored): a store whose only record could not be read is not empty.
+#[test]
+fn a_store_with_a_record_left_out_is_not_empty() {
+    let (store, _) = support::store(1);
+    let mut snapshot = store.snapshot();
+    let id = snapshot.list(None)[0].id;
+    snapshot.leave_out(id);
+    assert!(snapshot.list(None).is_empty());
+    assert!(!store_is_empty(&snapshot));
+}
+
+/// FR-017: the preview says whether "Replace everything" is needed, and writes nothing.
+#[test]
+fn the_preview_says_whether_replace_everything_is_needed() {
+    let (notes, tasks) = support::fragments();
+    let bytes = sample();
+    let (empty, _) = support::store(0);
+    let preview = restore_preview(&empty.snapshot(), &bytes, &[&notes, &tasks]).unwrap();
+    assert_eq!(preview.checked, Checked::Ready);
+    assert!(!preview.needs_replace_everything);
+
+    let (full, _) = support::store(1);
+    let before = full.list(None);
+    let preview = restore_preview(&full.snapshot(), &bytes, &[&notes, &tasks]).unwrap();
+    assert!(preview.needs_replace_everything);
+    assert_eq!(full.list(None), before, "a preview writes nothing");
+}
+
+/// FR-039, D91-B (break: a newer archive reported as damaged): a fragment written with a newer
+/// major version is `BackupTooNew`, never `BackupDamaged` and never a problem list.
+#[test]
+fn a_newer_fragment_major_is_backup_too_new() {
+    let newer = SampleFragment::notes().with_version(FormatVersion::new(2, 0));
+    let tasks = SampleFragment::tasks();
+    let bytes = archive(&[&newer, &tasks]);
+    let (notes, tasks) = support::fragments();
+    assert_eq!(
+        check_backup(&bytes, &[&notes, &tasks]),
+        Err(Error::BackupTooNew)
+    );
+}
````

- **S1.2** Commit S0.1 and S1.1 with the subject `Restore: the read-only check's tests first (002:T094, T143; FR-017, FR-019, FR-039; D91-B)`.
- **S1.3** First side: `cargo test -p meep-backup --test restore_check` does not compile. The only errors are the unresolved `meep_backup::restore_check` items. `cargo test -p meep-backup --test write_verify` still passes: 17 passed.

## S2. The shared check, the restore check and the notes

- **S2.1** Apply:

````diff
diff --git a/crates/meep-backup/src/lib.rs b/crates/meep-backup/src/lib.rs
index bc6a7dd..99c3c29 100644
--- a/crates/meep-backup/src/lib.rs
+++ b/crates/meep-backup/src/lib.rs
@@ -13,6 +13,7 @@ mod fragment;
 mod ledger;
 pub mod manifest;
 pub mod readme;
+pub mod restore_check;
 pub mod time_text;
 pub mod verify;
 pub mod writer;
diff --git a/crates/meep-backup/src/restore_check.rs b/crates/meep-backup/src/restore_check.rs
new file mode 100644
index 0000000..d054a44
--- /dev/null
+++ b/crates/meep-backup/src/restore_check.rs
@@ -0,0 +1,146 @@
+//! Checking an owner backup before a restore, writing nothing (spec 002 T094, T097, T143; FR-017,
+//! FR-019, FR-039; PLAN-23; WDP-7c, Revision 2, wave 7c1). Every problem is collected first; a
+//! restore that finds any is refused whole and nothing is written. The store-changing half of
+//! the restore is wave 7c2.
+
+use crate::verify::{Fault, check_archive};
+use meep_core::errors::Error;
+use meep_core::fragment::{BackupFragment, Problem, Snapshot};
+use meep_core::messages::{MessageId, OwnerMessage};
+
+/// The most problems a refusal lists; the rest are counted (FR-017, CHK033).
+pub const PROBLEM_LIMIT: usize = 100;
+
+/// The rule id for a fragment this Meep does not know: reported by name, never dropped (FR-019).
+pub const UNKNOWN_FRAGMENT: &str = "RESTORE-FRAGMENT-UNKNOWN";
+
+/// Every problem found, grouped by fragment in manifest order, at most `PROBLEM_LIMIT` listed in
+/// all; `more` counts the rest.
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct ProblemReport {
+    pub groups: Vec<(String, Vec<Problem>)>,
+    pub more: u64,
+}
+
+impl ProblemReport {
+    /// How many problems were found, listed or not.
+    pub fn total(&self) -> u64 {
+        let listed: usize = self.groups.iter().map(|(_, p)| p.len()).sum();
+        u64::try_from(listed)
+            .unwrap_or(u64::MAX)
+            .saturating_add(self.more)
+    }
+
+    /// `restore-refused` with `problems`: each listed problem as `fragment: RULE at location`,
+    /// separated by "; ", and `+N` for the ones not listed. Rule ids and field paths only, never
+    /// the data itself (the `Problem` contract).
+    pub fn message(&self) -> OwnerMessage {
+        let mut parts: Vec<String> = self
+            .groups
+            .iter()
+            .flat_map(|(fragment, problems)| {
+                problems
+                    .iter()
+                    .map(move |p| format!("{fragment}: {} at {}", p.rule_id, p.location))
+            })
+            .collect();
+        if self.more > 0 {
+            parts.push(format!("+{}", self.more));
+        }
+        OwnerMessage {
+            id: MessageId::RestoreRefused,
+            args: vec![("problems", parts.join("; "))],
+        }
+    }
+}
+
+/// What checking a backup found.
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub enum Checked {
+    /// Nothing wrong: the backup can be restored.
+    Ready,
+    /// The restore is refused whole, listing every problem (FR-017).
+    Refused(ProblemReport),
+}
+
+/// Check a backup for a restore, reading everything and writing nothing:
+/// - a damaged or incomplete archive is `Err(BackupDamaged)` (D91-B);
+/// - a newer format or fragment major version is `Err(BackupTooNew)` (FR-039);
+/// - a fragment this Meep does not know is a problem named by its id (FR-019);
+/// - each known fragment's data is checked against its own rules (`validate`), which include the
+///   shared address checker for every address it holds.
+pub fn check_backup(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Checked, Error> {
+    let checked = check_archive(bytes, fragments).map_err(|fault| match fault {
+        Fault::Damaged => Error::BackupDamaged,
+        Fault::TooNew => Error::BackupTooNew,
+    })?;
+    let mut all: Vec<(String, Vec<Problem>)> = Vec::new();
+    for id in &checked.unknown {
+        all.push((
+            id.clone(),
+            vec![Problem {
+                rule_id: UNKNOWN_FRAGMENT.to_string(),
+                location: id.clone(),
+            }],
+        ));
+    }
+    for (id, data) in &checked.data {
+        let Some(fragment) = fragments.iter().find(|f| f.fragment_id() == id) else {
+            continue;
+        };
+        let problems = fragment.validate(data);
+        if !problems.is_empty() {
+            all.push((id.clone(), problems));
+        }
+    }
+    if all.is_empty() {
+        return Ok(Checked::Ready);
+    }
+    Ok(Checked::Refused(limit(all)))
+}
+
+/// Keep the first `PROBLEM_LIMIT` problems, in group order, and count the rest.
+fn limit(all: Vec<(String, Vec<Problem>)>) -> ProblemReport {
+    let mut room = PROBLEM_LIMIT;
+    let mut more: u64 = 0;
+    let mut groups = Vec::new();
+    for (id, problems) in all {
+        let take = problems.len().min(room);
+        room -= take;
+        more = more.saturating_add(u64::try_from(problems.len() - take).unwrap_or(u64::MAX));
+        if take > 0 {
+            groups.push((id, problems.into_iter().take(take).collect()));
+        }
+    }
+    ProblemReport { groups, more }
+}
+
+/// Whether a store is "empty" for a restore (FR-017, T143): no records, none left out, and no
+/// log entry other than the first.
+pub fn store_is_empty(snapshot: &dyn Snapshot) -> bool {
+    snapshot.list(None).is_empty()
+        && snapshot.left_out() == 0
+        && snapshot.log_head().is_none_or(|head| head.seq == 0)
+}
+
+/// What a restore of this backup into this store would do, before anything is confirmed or
+/// written. The history comparison (FOUND-10, T159) comes with wave 7c2a.
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub struct Preview {
+    /// The backup checked out, or the problems that refuse it.
+    pub checked: Checked,
+    /// The store holds data, so the restore needs "Replace everything" (FR-017).
+    pub needs_replace_everything: bool,
+}
+
+/// Preview a restore: check the backup and whether the live store is empty. Writes nothing.
+pub fn restore_preview(
+    snapshot: &dyn Snapshot,
+    bytes: &[u8],
+    fragments: &[&dyn BackupFragment],
+) -> Result<Preview, Error> {
+    Ok(Preview {
+        checked: check_backup(bytes, fragments)?,
+        needs_replace_everything: !store_is_empty(snapshot),
+    })
+}
diff --git a/crates/meep-backup/src/verify.rs b/crates/meep-backup/src/verify.rs
index 8c290a4..e751f59 100644
--- a/crates/meep-backup/src/verify.rs
+++ b/crates/meep-backup/src/verify.rs
@@ -1,16 +1,39 @@
-//! Verifying a written owner backup by reading it back (spec 002 T091; FR-043, FOUND-06 item 3).
-//! The writer calls `verify_file` on the closed `.partial` file, opened again from disk, before
-//! the file gets its final name. Every failure is `BackupFailed`, never `BackupDamaged`: that one
-//! is for a restore (owner decision D91-B).
+//! Reading an owner backup back and checking it (spec 002 T091, T094, T097; FR-017, FR-039,
+//! FR-043, FOUND-06 item 3). One check, `check_archive`, serves two callers that report its
+//! faults differently:
+//! - the writer (`verify_file`, `verify_bytes`) calls every fault `BackupFailed`, because a file
+//!   it just wrote must be perfect;
+//! - a restore (`restore_check`) calls a broken archive `BackupDamaged` and a newer one
+//!   `BackupTooNew` (owner decision D91-B), and reports a fragment this Meep does not know as a
+//!   problem by name (FR-019) instead of failing.
 
-use crate::manifest::{Manifest, read_archive_manifest};
+use crate::manifest::{Manifest, check_fragment_versions, read_archive_manifest};
 use meep_core::errors::{Cause, Error};
 use meep_core::fragment::BackupFragment;
+use serde_json::Value;
 use sha2::{Digest, Sha256};
 use std::collections::BTreeSet;
 use std::io::{Cursor, Read};
 use std::path::Path;
 
+/// What `check_archive` found wrong with an archive.
+#[derive(Debug, Clone, PartialEq, Eq)]
+pub(crate) enum Fault {
+    /// The archive is damaged or incomplete: no readable manifest, a missing or unlisted entry, a
+    /// size or SHA-256 that does not match, an empty read-me, or data a fragment cannot count.
+    Damaged,
+    /// The format, or one of the fragments, has a greater major version (FR-039).
+    TooNew,
+}
+
+/// A checked archive: its manifest, each known fragment's data in manifest order, and the ids
+/// of fragments this Meep does not know (FR-019).
+pub(crate) struct Checked {
+    pub(crate) manifest: Manifest,
+    pub(crate) data: Vec<(String, Value)>,
+    pub(crate) unknown: Vec<String>,
+}
+
 /// Read the file at `path` from disk and verify it (`verify_bytes`).
 pub fn verify_file(path: &Path, fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
     let bytes = std::fs::read(path).map_err(|e| Error::BackupFailed {
@@ -19,58 +42,93 @@ pub fn verify_file(path: &Path, fragments: &[&dyn BackupFragment]) -> Result<Man
     verify_bytes(&bytes, fragments)
 }
 
-/// Check an archive as the writer made it:
-/// - it opens as a zip, and its manifest reads (`read_archive_manifest`);
-/// - every entry the manifest lists is there, with the recorded size and SHA-256;
-/// - no entry is unlisted, except `manifest.json` itself;
-/// - each fragment's data, counted the fragment's own way, holds the manifest's record count;
-/// - `READ-ME-FIRST.txt` is there and not empty.
+/// Check an archive the writer made, as the writer must see it: any fault, an unknown fragment
+/// included, is `BackupFailed` (D91-B keeps `BackupDamaged` for a restore).
 pub fn verify_bytes(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
     let failed = || Error::BackupFailed { cause: Cause::None };
-    let manifest = read_archive_manifest(bytes).map_err(|_| failed())?;
-    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| failed())?;
+    let checked = check_archive(bytes, fragments).map_err(|_| failed())?;
+    if !checked.unknown.is_empty() {
+        return Err(failed());
+    }
+    Ok(checked.manifest)
+}
+
+/// The one archive check (T091, T097):
+/// - it opens as a zip, and its manifest reads (`read_archive_manifest`), with no newer format;
+/// - every entry the manifest lists is there, once, with the recorded size and SHA-256;
+/// - no entry is unlisted, except `manifest.json` itself;
+/// - `READ-ME-FIRST.txt` is there and not empty;
+/// - no known fragment has a newer major version (`check_fragment_versions`);
+/// - each known fragment's data reads as JSON and, counted the fragment's own way, holds the
+///   manifest's record count.
+///
+/// A fragment the manifest lists that no given fragment knows is returned in `unknown`, not a
+/// fault, so a restore can name it (FR-019).
+pub(crate) fn check_archive(
+    bytes: &[u8],
+    fragments: &[&dyn BackupFragment],
+) -> Result<Checked, Fault> {
+    let manifest = read_archive_manifest(bytes).map_err(|e| match e {
+        Error::BackupTooNew => Fault::TooNew,
+        _ => Fault::Damaged,
+    })?;
+    check_fragment_versions(&manifest, fragments).map_err(|e| match e {
+        Error::BackupTooNew => Fault::TooNew,
+        _ => Fault::Damaged,
+    })?;
+    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Fault::Damaged)?;
 
     let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
     if listed.len() != manifest.files.len() {
-        return Err(failed());
+        return Err(Fault::Damaged);
     }
     for name in zip.file_names() {
-        let name = name.map_err(|_| failed())?;
+        let name = name.map_err(|_| Fault::Damaged)?;
         if name != "manifest.json" && !listed.contains(name.as_ref()) {
-            return Err(failed());
+            return Err(Fault::Damaged);
         }
     }
     for entry in &manifest.files {
-        let content = read_entry(&mut zip, &entry.path, entry.size).ok_or_else(failed)?;
+        let content = read_entry(&mut zip, &entry.path, entry.size).ok_or(Fault::Damaged)?;
         if u64::try_from(content.len()).ok() != Some(entry.size) || hex(&content) != entry.sha256 {
-            return Err(failed());
+            return Err(Fault::Damaged);
         }
         if entry.path == "READ-ME-FIRST.txt" && content.is_empty() {
-            return Err(failed());
+            return Err(Fault::Damaged);
         }
     }
     if !listed.contains("READ-ME-FIRST.txt") {
-        return Err(failed());
+        return Err(Fault::Damaged);
     }
+    let mut data = Vec::new();
+    let mut unknown = Vec::new();
     for feature in &manifest.features {
-        let fragment = fragments
+        let Some(fragment) = fragments
             .iter()
             .find(|f| f.fragment_id() == feature.fragment_id)
-            .ok_or_else(failed)?;
+        else {
+            unknown.push(feature.fragment_id.clone());
+            continue;
+        };
         let path = format!("data/{}.json", feature.fragment_id);
         let size = manifest
             .files
             .iter()
             .find(|f| f.path == path)
             .map(|f| f.size)
-            .ok_or_else(failed)?;
-        let content = read_entry(&mut zip, &path, size).ok_or_else(failed)?;
-        let data: serde_json::Value = serde_json::from_slice(&content).map_err(|_| failed())?;
-        if fragment.record_count(&data) != Some(feature.record_count) {
-            return Err(failed());
+            .ok_or(Fault::Damaged)?;
+        let content = read_entry(&mut zip, &path, size).ok_or(Fault::Damaged)?;
+        let value: Value = serde_json::from_slice(&content).map_err(|_| Fault::Damaged)?;
+        if fragment.record_count(&value) != Some(feature.record_count) {
+            return Err(Fault::Damaged);
         }
+        data.push((feature.fragment_id.clone(), value));
     }
-    Ok(manifest)
+    Ok(Checked {
+        manifest,
+        data,
+        unknown,
+    })
 }
 
 /// An entry's content, read up to one byte past `size`, so a longer entry shows as a mismatch
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 03a0667..5f250b7 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -234,6 +234,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-07 (orchestrator, reversible):** 7b2a (WDP-7b addendum): the snapshot is `Records::snapshot` and `StoreSnapshot` in `crates/meep-storage/src/snapshot.rs`, on its own read-only connection opened with no lock held, its moment fixed under the write mutex, closing with an owed-checkpoint retry (D101-A); reads share the record store's `list_in` and `read_in`. The port gained `Snapshot::left_out`, counted once per snapshot (D51-C, D54-A; its meaning for a backup is D145), and the fake `FakeSnapshot::set_left_out`. Executive Coordination's review (revision 1, 12 items) is folded in. The post-backup check is `BackupLedger::changed_after` (7b1, D97-A); the writer (T091) calls both in 7b2b.
 - [ ] T093 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore.rs` (5b, restore): restore into an empty store reproduces every record and re-exporting gives an equal backup; a non-empty store warns and requires "Replace everything"; "Replace everything" destroys the old keys and records and its outcome is stated in the owner-facing message (FR-017, FR-018, SC-004, NAMES-05)
 - [ ] T094 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore_refuse.rs`: a backup that breaks an address rule, a limit or a feature's own rule is refused whole with every problem listed and nothing written; a fragment for a feature that is not available is reported by name, not dropped (FR-017, FR-019, NAMES-05)
+  - **Note 2026-12-07 (orchestrator, reversible):** the read-only check is done in 7c1 (WDP-7c, Revision 2): `crates/meep-backup/src/restore_check.rs`, tested in `crates/meep-backup/tests/restore_check.rs`. It lives with the archive format, next to the writer's verification, and shares one archive check with it (`check_archive`). A fragment's own rules (`validate`) refuse the backup whole with every problem listed; a fragment this Meep does not know is a problem named by its id (`RESTORE-FRAGMENT-UNKNOWN`), never dropped; checking writes nothing. The restore entry point that refuses before writing (`restore_prepare`) is 7c2b, so the box stays open.
 - [ ] T095 [P] [US5] Write failing crash tests in `crates/meep-storage/tests/crash/restore.rs`: terminating the process at every failpoint during a restore, and injecting disk-full and permission-denied errors, leaves the store exactly as it was before (FR-015, SC-005)
 - [ ] T096 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore_identity.rs`: a restore adopts the backup's account ID, creates a new store key and a new recovery key shown once, and the recovery key from before does not open the new store; cite data-model.md store_header.account_id, key_slots.wrapped_data_key (FR-032, SC-011, R9, FOUND-03)
 - [ ] T097 [US5] Implement restore in `crates/meep-storage/src/restore.rs`: read the manifest and refuse a newer major version, check for an empty store or the "Replace everything" choice, validate every fragment and address first and collect every problem, then apply everything in one transaction; cite data-model.md store_header.format_version, store_header.account_id (FR-017, FR-019, FR-032, FR-039, PLAN-23)
@@ -301,6 +302,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [ ] T141 [P] Write failing tests then implement in `crates/meep-core/src/validation_state.rs`: a stored value that decrypts but fails current validation is returned with a warning and the rule ID, unchanged and flagged for safe rendering; a decrypt or integrity failure is returned as unread with the reason; rules are applied to a field only when it is edited (FR-053, CHK022)
 - [ ] T142 [P] Write failing tests then implement in `crates/meep-backup/src/rescue.rs`: the read-only mode offers viewing and the rescue backup only; a log-only failure keeps the store read-only until a rescue restore; no rescue backup is created when one with an identical content hash exists; repeated damaged starts have no limit (FR-028, FR-030, CHK023, CHK024, CHK026, CHK032)
 - [ ] T143 [P] Write failing tests then implement in `crates/meep-storage/src/restore.rs` (it destroys keys, so it lives with storage, T097 and T105): "empty" means no records and no log entries other than the first; the problem list shows up to 100 grouped by feature with a count of the rest; "Replace everything" requires the NAMES-07 confirmation (typed confirmation, an explicit irreversible-loss warning, an offer to back up first) and leaves nothing recoverable (FR-017, CHK033, CHK034, CHK035)
+  - **Note 2026-12-07 (orchestrator, reversible):** two parts are done in 7c1, in `crates/meep-backup/src/restore_check.rs`. "Empty" (`store_is_empty`) means no records, none left out, and no log entry after the first. The problem list shows at most 100 problems, grouped by fragment in manifest order, with a count of the rest (`+N`). "Replace everything" with the NAMES-07 confirmation, and leaving nothing recoverable, are 7c2b, so the box stays open.
 - [ ] T144 [P] Write failing tests then implement in `crates/meep-backup/src/manifest.rs`: a per-fragment format version, a newer major refused and an older read; the last-successful-backup time ignores restores and backups made elsewhere and reads "none" until the first new backup (FR-039, FR-044, CHK041, CHK042)
   - **Note 2026-12-06 (owner, D127-A):** the per-fragment version half is done in `crates/meep-backup/src/manifest.rs` (`check_fragment_versions`) and `tests/version.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): a greater major is refused, an older version and a greater minor are read. The last-successful-backup half (FR-044, CHK041) is open: it lands with the writer (7b) and restore (7c).
   - **Note 2026-12-07 (orchestrator, reversible):** the reader is done in 7b1: `BackupLedger::last_successful_backup` (`crates/meep-storage/src/records.rs`, the fake in `meep-core`) and `meep_backup::last_backup_message`, which gives `last-successful-backup` with the local time at that instant or `last-successful-backup-none` (`crates/meep-backup/tests/last_backup.rs`, `crates/meep-storage/tests/backup_ledger.rs`). Recording it after a backup lands with the writer (7b2); a restore not setting it, with 7c.
````

- **S2.2** Commit with the subject `Restore: the read-only check, problem list, emptiness and preview (002:T094, T143; FR-017, FR-019, FR-039; D91-B)`.
- **S2.3** Second side: `cargo test -p meep-backup --test restore_check` gives 10 passed. `cargo test -p meep-backup` gives 83 passed.

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-backup/src/lib.rs crates/meep-backup/src/restore_check.rs crates/meep-backup/src/verify.rs crates/meep-backup/tests/restore_check.rs docs/directives/Meep-Directive-ORC_2026-12-07_2351-CT.md specs/002-foundation/tasks.md " ]
[ -z "$(git diff origin/main...HEAD -- Cargo.toml Cargo.lock '*/Cargo.toml')" ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 483 --workspace
run 83 -p meep-backup
run 92 -p meep-backup --features failpoints
run 10 -p meep-backup --test restore_check
run 166 -p meep-core --features testing
run 204 -p meep-storage --features failpoints
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
bash .github/scripts/check-unsound-offset.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

**Invariant clauses and fail-side breaks (checked on the prototype, one at a time; each is caught by an assertion, none by a compile error):**

| # | Clause | Break | Must fail |
|---|---|---|---|
| V1 | A fragment the reader does not know is a problem named by its id, never dropped | the unknown loop skipped | `an_unknown_fragment_is_reported_by_name` |
| V2 | At most 100 problems are listed | the limit removed; the limit off by one | `at_most_100_problems_are_listed_and_the_rest_counted` |
| V3 | Every problem not listed is counted | `more` never added | same |
| V4 | The message names the count of the rest | `+N` dropped | same |
| V5 | A fragment's own rules are applied | `validate` skipped | `problems_are_grouped_by_fragment_in_manifest_order` |
| V6 | "Empty" needs no history after the first entry | the log head ignored | `empty_means_no_records_and_no_history_beyond_the_first_entry` |
| V7 | "Empty" needs no record left out | `left_out` ignored | `a_store_with_a_record_left_out_is_not_empty` |
| V8 | A damaged archive is `BackupDamaged` | `Damaged` mapped to `TooNew` | `a_damaged_backup_is_backup_damaged` |
| V9 | A newer fragment major is `BackupTooNew` | `TooNew` mapped to `Damaged` | `a_newer_fragment_major_is_backup_too_new` |
| V10 | The preview asks for "Replace everything" exactly when the store is not empty | the answer inverted | `the_preview_says_whether_replace_everything_is_needed` |
| V11 | The writer still fails on an unknown fragment (D91-B) | `verify_bytes` ignores `unknown` | `the_writer_still_fails_on_an_unknown_fragment` |

## S4. Finish

Push, then open a draft PR titled `Restore: the read-only check, problem list, emptiness and preview (002:T094, T143; FR-017, FR-019, FR-039; D91-B)`. The body includes:
- the clause and break table above;
- that every existing meep-backup test passes unchanged across the `verify.rs` split;
- T094's location in `meep-backup`, and that T094, T143 and T159 stay open for 7c2a and 7c2b.

Wait for CI. Don't mark it ready or merge.
