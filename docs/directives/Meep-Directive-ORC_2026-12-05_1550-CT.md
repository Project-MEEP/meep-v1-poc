# Meep-Directive-ORC_2026-12-05_1550-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-batch` from `origin/main`. Wave 4d2 of spec 002 (Phase 4, User Story 2), the last of the record store: the batch `apply` (closes T062), its T057 cases, and T058's crash tests for save. |
| Expected base | `origin/main` with wave 4e merged (directive `Meep-Directive-ORC_2026-12-05_0555-CT` and its addendum `Meep-Directive-ORC_2026-12-05_1507-CT`; dry-run on `8b44dcc`, `main` after PR #93 merged), or a later `main` that contains it. Check F1 to F5 first; stop if any is false. |
| Supersedes | The draft `Meep-Directive-ORC_2026-12-05_1534-CT` (scope and owner question D61). |
| Not in this directive | T063 (the envelope acceptance run) and T070 (the deletion acceptance run) go with the acceptance wave (D57-A). |
| Standard | STD-02 |

**Owner confirmation:**
- **D61-A (2026-12-05):** in `apply`, each change is validated and then written, in order, inside the one transaction. The first failure rolls everything back and is reported with its position. Nothing lands partly, and a change sees the changes before it, so a second update of one record in a batch is `Stale` (NAMES-05, spec 001 FR-031). `contracts/ports.md` and the `RecordStore::apply` doc comment get a note saying so.
- **D62 (owner answered 2026-12-05: D62-A; one PR):** a batch must report a deleted record by its last envelope (ports contract). A record whose stored envelope does not read (D51-C) has none. **A:** in a batch it is `Unreadable { id }` at its position and nothing lands; the single `delete` still deletes it. **B:** the single `delete` refuses it too, so the two match, and a damaged record can no longer be deleted (against FR-010's owner control). **C:** the batch deletes it and reports a made-up envelope (a fabricated record, against R9). If the owner answers other than A, the orchestrator revises S1 and S2 before a builder starts.
- **Earlier, unchanged:** D43-A (an alias named by the log is never given again), D47-A (the shared registry), D48-A + B (the batch refusal and its pin go now), D50-A, D52-A, D55-A, D56-A, FOUND-08, FOUND-09, FOUND-13.

**Settled by the orchestrator (technical, reversible):**
- The bodies of `save`, `update` and `delete` move into `save_in`, `update_in` and `delete_in`, which take the open transaction and the call's time. Each single call is `writable`, then one `transact` (an owed checkpoint retried, one transaction, commit, then a checkpoint only for a delete) around its one `*_in`. `apply` is `writable`, then one `transact` around every change's `*_in`, in order (`change_in`), at one time for the whole batch. No SQL statement is duplicated, so the batch and the single calls cannot drift (T062).
- Error positions: a change's own refusal carries its `index`. `StoreReadOnly`, and any `StoreFailed` (a failed write, an injected I/O error, a failed commit), concern the whole batch and carry `index: None`, as the ports contract lists them. An empty batch is `Ok` with nothing written, as in the fake.
- A batch that holds a `Change::Delete` is checkpointed once after its commit, by the same owed-and-retried rule as a single delete (D56-A, PL-63). The deletion's entries keep the date only (R8).
- Failpoints, all inside the shared code and none in the retry before a write (lesson of 1507-CT): `save.after_record`, `save.after_key`, `save.after_log`, `update.after_row`, `update.after_log`, the existing `delete.*`, and `apply.before_commit`. A batch reaches the failpoints of each change it holds.
- `crash_child` gains `save` and `apply`. For both, exit code 4 means `StoreFailed` (shown as `save-failed`); for `apply`, only when it names no change. Any other refusal is the new exit code 5 (`REFUSED`), so a test catches a store failure reported as one change's. The child's record store registers the fixture address, `delete` included.
- The fake needs no change. Two fake tests pin the behaviour the real store now shares: a change sees the ones before it, and a deleted record is reported by its last envelope.
- The plaintext scan test proves a delete inside a batch leaves no bytes, and that the batch's own checkpoint truncates the log.

**How to apply the steps.** Each code step is one patch. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository, run `git apply --check <file>` from the repository root and, if it passes, `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: test keys are drawn at random. Never pass a literal byte array to a key parameter, in tests or code.
- Nothing in `records.rs` logs. The change log carries the record's alias, never its id or content (FR-048).

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 4e: `docs/directives/Meep-Directive-ORC_2026-12-05_0555-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-05_1507-CT.md` exist, and `crates/meep-storage/src/records.rs` has the line `    /// Not yet: the batch is wave 4d2 (T062, FOUND-09). Until then it is refused as a whole.` once.
- F2. Neither `crates/meep-storage/tests/crash/save.rs` nor `crates/meep-storage/tests/crash/apply.rs` exists.
- F3. `crates/meep-storage/tests/record_ops.rs` has the line `fn the_batch_is_refused_until_its_wave() {` once.
- F4. `crates/meep-storage/src/bin/crash_child.rs` has the line `const EXIT_STORE_ERROR: u8 = 4;` once and no `EXIT_REFUSED`.
- F5. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T057 [P] [US2]`, `- [ ] T058 [P] [US2]`, `- [ ] T062 [US2]`.

---

## S0. Record

- **S0.1** Create branch `feat/002-batch` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_1550-CT.md`.

## S1. Tests first (T057 batch cases, T058; the D48-B batch pin removed)

- **S1.1** Apply this patch. It adds `crates/meep-storage/tests/crash/save.rs` and `crates/meep-storage/tests/crash/apply.rs`, the `save` and `apply` operations of `crash_child`, the batch cases in `record_ops.rs` (replacing the batch refusal pin), a batch scan test in `destruction_scan.rs`, and two fake tests in `fakes.rs`.

````diff
diff --git a/crates/meep-core/tests/fakes.rs b/crates/meep-core/tests/fakes.rs
index f49ea90..c9188db 100644
--- a/crates/meep-core/tests/fakes.rs
+++ b/crates/meep-core/tests/fakes.rs
@@ -425,6 +425,50 @@ fn a_bad_event_in_a_batch_names_its_position_and_changes_nothing() {
     assert_eq!(s.log_text(), before);
 }
 
+/// D61-A: each change sees the ones before it, as on the real store: a second update of one
+/// record is `Stale`, and a record deleted earlier in the batch is `NotFound` later in it.
+#[test]
+fn a_change_sees_the_changes_before_it_in_the_batch() {
+    let (s, _) = store();
+    let a = save(&s, b"a");
+    let update = |content: &[u8]| Change::Update {
+        id: a.id,
+        expected_updated_at: a.updated_at,
+        content: content.to_vec(),
+        events: vec![],
+    };
+    let err = s
+        .apply(vec![update(b"first"), update(b"second")])
+        .unwrap_err();
+    assert_eq!((err.index, err.error), (Some(1), Error::Stale));
+    let delete = Change::Delete {
+        id: a.id,
+        events: vec![],
+    };
+    let err = s.apply(vec![delete.clone(), update(b"x")]).unwrap_err();
+    assert_eq!((err.index, err.error), (Some(1), Error::NotFound));
+    assert_eq!(s.read(a.id).unwrap().content, b"a");
+}
+
+/// The ports contract: a deleted record is reported by its last envelope; an empty batch changes
+/// nothing.
+#[test]
+fn a_batch_reports_a_deleted_record_by_its_last_envelope() {
+    let (s, _) = store();
+    let a = save(&s, b"a");
+    let before = s.log_text();
+    assert_eq!(s.apply(vec![]).unwrap(), Vec::<Envelope>::new());
+    assert_eq!(s.log_text(), before);
+    let done = s
+        .apply(vec![Change::Delete {
+            id: a.id,
+            events: vec![],
+        }])
+        .unwrap();
+    assert_eq!(done, std::slice::from_ref(&a));
+    assert_eq!(s.read(a.id), Err(Error::NotFound));
+}
+
 #[test]
 fn a_batch_of_one_behaves_like_the_single_call() {
     let (s, _) = store();
diff --git a/crates/meep-storage/src/bin/crash_child.rs b/crates/meep-storage/src/bin/crash_child.rs
index 7ab2d6b..aaa9759 100644
--- a/crates/meep-storage/src/bin/crash_child.rs
+++ b/crates/meep-storage/src/bin/crash_child.rs
@@ -1,19 +1,24 @@
 //! Crash-test child process (spec 002 T031; PLAN-18, PLAN-27, FR-015). Built only with the
 //! test-only `failpoints` feature, so a release build never contains it (FOUND-07).
 //!
-//! Usage: `crash_child <create|open|hold> <absolute store dir> <key fill byte>`, or
-//! `crash_child delete <absolute store dir> <key fill byte> <record id>`. Failpoints come from
-//! `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after` wrap the operation; the store's
-//! own failpoints fire inside it. `hold` opens the store, writes `ready` on stdout and keeps it open
-//! until stdin closes (the two-process helper). `delete` opens the store under the data key of 32
-//! fill bytes and deletes the record with the record store, where the `delete.*` failpoints fire
-//! (T067).
+//! Usage: `crash_child <create|open|hold|save> <absolute store dir> <key fill byte>`,
+//! `crash_child delete <absolute store dir> <key fill byte> <record id>`, or
+//! `crash_child apply <absolute store dir> <key fill byte> <record id to update> <record id to
+//! delete>`. Failpoints come from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after`
+//! wrap the operation; the store's own failpoints fire inside it. `hold` opens the store, writes
+//! `ready` on stdout and keeps it open until stdin closes (the two-process helper). `delete`, `save`
+//! and `apply` open the store under the data key of 32 fill bytes with the record store, where the
+//! `delete.*` (T067), `save.*` (T058), `update.*` and `apply.*` (T057) failpoints fire. `save`
+//! saves one record at the fixture address; `apply` runs one batch that updates the first record,
+//! deletes the second and saves a new one.
 
 #![forbid(unsafe_code)]
 
+use meep_core::address::Address;
 use meep_core::clock::SystemClock;
+use meep_core::errors::Error;
 use meep_core::ids::RecordId;
-use meep_core::ports::RecordStore;
+use meep_core::ports::{ApplyError, Change, Provenance, RecordStore};
 use meep_storage::keys::DataKey;
 use meep_storage::records::{Access, Records};
 use meep_storage::store::{DbKey, Store};
@@ -28,8 +33,15 @@ const EXIT_OK: u8 = 0;
 const EXIT_USAGE: u8 = 2;
 /// A failpoint returned an injected I/O error.
 const EXIT_INJECTED: u8 = 3;
-/// The store refused or failed the operation.
+/// The store refused or failed the operation; for `save` and `apply`, the store failed it
+/// (`StoreFailed`, shown as `save-failed`), and for `apply` the failure names no change.
 const EXIT_STORE_ERROR: u8 = 4;
+/// `save` or `apply` was refused for another reason than a store failure, or `apply` reported a
+/// store failure as one change's.
+const EXIT_REFUSED: u8 = 5;
+
+/// The fixture address `save` and `apply` write at (a synthetic address).
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
 
 fn main() -> ExitCode {
     let args: Vec<String> = std::env::args().collect();
@@ -43,14 +55,32 @@ fn main() -> ExitCode {
         return ExitCode::from(EXIT_USAGE);
     }
     let dir = Path::new(dir);
-    if op == "delete" {
-        let Some(Ok(id)) = args.get(4).map(|id| id.parse::<RecordId>()) else {
-            return ExitCode::from(EXIT_USAGE);
-        };
-        return match delete(dir, fill, id) {
-            Ok(()) => ExitCode::from(EXIT_OK),
-            Err(_) => ExitCode::from(EXIT_STORE_ERROR),
-        };
+    let id = |n: usize| args.get(n).and_then(|id| id.parse::<RecordId>().ok());
+    match op.as_str() {
+        "delete" => {
+            let Some(id) = id(4) else {
+                return ExitCode::from(EXIT_USAGE);
+            };
+            return match records(dir, fill).and_then(|r| r.delete(id, Vec::new())) {
+                Ok(()) => ExitCode::from(EXIT_OK),
+                Err(_) => ExitCode::from(EXIT_STORE_ERROR),
+            };
+        }
+        "save" => return exit(save(dir, fill)),
+        "apply" => {
+            let (Some(update), Some(delete)) = (id(4), id(5)) else {
+                return ExitCode::from(EXIT_USAGE);
+            };
+            return match apply(dir, fill, update, delete) {
+                Ok(()) => ExitCode::from(EXIT_OK),
+                Err(ApplyError {
+                    index: None,
+                    error: Error::StoreFailed { .. },
+                }) => ExitCode::from(EXIT_STORE_ERROR),
+                Err(_) => ExitCode::from(EXIT_REFUSED),
+            };
+        }
+        _ => {}
     }
     let key = DbKey::from_bytes([fill; 32]);
     if meep_core::failpoint!("crash_child.before").is_err() {
@@ -75,8 +105,9 @@ fn main() -> ExitCode {
     ExitCode::from(EXIT_OK)
 }
 
-/// Delete record `id` with the record store over the store in `dir` (T067).
-fn delete(dir: &Path, fill: u8, id: RecordId) -> Result<(), meep_core::errors::Error> {
+/// The record store over the store in `dir` under the data key of 32 `fill` bytes, with the
+/// fixture address registered.
+fn records(dir: &Path, fill: u8) -> Result<Records, Error> {
     let data_key = DataKey::from_bytes([fill; 32]);
     let store = Store::open(dir, &data_key.db_key()?)?;
     let records = Records::new(
@@ -85,7 +116,52 @@ fn delete(dir: &Path, fill: u8, id: RecordId) -> Result<(), meep_core::errors::E
         Arc::new(SystemClock),
         Access::ReadWrite,
     )?;
-    records.delete(id, Vec::new())
+    records.register_address(Address::parse(NOTES)?)?;
+    Ok(records)
+}
+
+/// Save one record at the fixture address (T058).
+fn save(dir: &Path, fill: u8) -> Result<(), Error> {
+    let content = b"Synthetic content saved by the crash child.".to_vec();
+    records(dir, fill)?
+        .save(NOTES, content, Provenance::Entered, Vec::new())
+        .map(|_| ())
+}
+
+/// One batch: update `update`, delete `delete`, save a new record (T057).
+fn apply(dir: &Path, fill: u8, update: RecordId, delete: RecordId) -> Result<(), ApplyError> {
+    let whole = |error| ApplyError { index: None, error };
+    let records = records(dir, fill).map_err(whole)?;
+    let expected_updated_at = records.read(update).map_err(whole)?.envelope.updated_at;
+    records
+        .apply(vec![
+            Change::Update {
+                id: update,
+                expected_updated_at,
+                content: b"Synthetic content updated in a batch.".to_vec(),
+                events: Vec::new(),
+            },
+            Change::Delete {
+                id: delete,
+                events: Vec::new(),
+            },
+            Change::Save {
+                address: NOTES.to_string(),
+                content: b"Synthetic content saved in a batch.".to_vec(),
+                provenance: Provenance::Entered,
+                events: Vec::new(),
+            },
+        ])
+        .map(|_| ())
+}
+
+/// The exit code for `save`: a store failure is told apart from a refusal.
+fn exit(result: Result<(), Error>) -> ExitCode {
+    match result {
+        Ok(()) => ExitCode::from(EXIT_OK),
+        Err(Error::StoreFailed { .. }) => ExitCode::from(EXIT_STORE_ERROR),
+        Err(_) => ExitCode::from(EXIT_REFUSED),
+    }
 }
 
 /// Tell the parent the store is open, then wait until the parent closes stdin.
diff --git a/crates/meep-storage/tests/crash/apply.rs b/crates/meep-storage/tests/crash/apply.rs
new file mode 100644
index 0000000..2bcbb16
--- /dev/null
+++ b/crates/meep-storage/tests/crash/apply.rs
@@ -0,0 +1,217 @@
+//! Crash and fault tests for the batch (spec 002 T057; FOUND-09, FR-058, FR-015, SC-005). A child
+//! process runs one batch that updates one record, deletes another and saves a new one, and is
+//! terminated at each failpoint inside it, or gets an injected disk-full error. Afterwards the
+//! store holds none of the batch; terminated after the commit, it holds all of it. Every key is
+//! drawn at random (PL-57).
+
+use super::support::{self, child_exit};
+use meep_core::address::Address;
+use meep_core::errors::Error;
+use meep_core::ids::RecordId;
+use meep_core::ports::{Provenance, RecordStore};
+use meep_storage::keys::DataKey;
+use meep_storage::records::{Access, Records};
+use meep_storage::store::Store;
+use std::path::Path;
+use std::sync::Arc;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+const FIRST: &[u8] = b"first";
+const SECOND: &[u8] = b"second";
+const UPDATED: &[u8] = b"Synthetic content updated in a batch.";
+
+/// Every failpoint the batch reaches before its commit, in order: the update, the delete, the
+/// save, then the batch's own.
+const BEFORE_COMMIT: [&str; 10] = [
+    "update.after_row",
+    "update.after_log",
+    "delete.before_zero",
+    "delete.after_zero",
+    "delete.after_rows",
+    "delete.after_log",
+    "save.after_record",
+    "save.after_key",
+    "save.after_log",
+    "apply.before_commit",
+];
+
+fn open(dir: &Path, fill: u8, create: bool) -> Records {
+    let data_key = DataKey::from_bytes([fill; 32]);
+    let db_key = data_key.db_key().unwrap();
+    let store = if create {
+        Store::create(dir, &db_key, &support::clock())
+    } else {
+        Store::open(dir, &db_key)
+    }
+    .unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        Arc::new(support::clock()),
+        Access::ReadWrite,
+    )
+    .unwrap();
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    records
+}
+
+/// A store under the data key of 32 random `fill` bytes, holding two saved records.
+fn two_saved() -> (tempfile::TempDir, u8, RecordId, RecordId) {
+    let dir = tempfile::tempdir().unwrap();
+    let fill: u8 = rand::random();
+    let records = open(dir.path(), fill, true);
+    let save = |content: &[u8]| {
+        records
+            .save(NOTES, content.to_vec(), Provenance::Entered, vec![])
+            .unwrap()
+            .id
+    };
+    let (first, second) = (save(FIRST), save(SECOND));
+    (dir, fill, first, second)
+}
+
+/// Run `crash_child apply`, updating `first` and deleting `second`; its exit code.
+fn run_apply(dir: &Path, fill: u8, first: RecordId, second: RecordId, spec: &str) -> i32 {
+    std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
+        .arg("apply")
+        .arg(dir)
+        .arg(fill.to_string())
+        .arg(first.to_string())
+        .arg(second.to_string())
+        .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
+        .status()
+        .expect("start crash_child")
+        .code()
+        .expect("crash_child exited with a code")
+}
+
+/// What the store holds: the first record's content, whether the second still reads, and the
+/// record rows, key rows and log entries.
+#[derive(Debug, PartialEq, Eq)]
+struct Held {
+    first: Vec<u8>,
+    second: bool,
+    records: i64,
+    keys: i64,
+    entries: i64,
+}
+
+fn held(dir: &Path, fill: u8, first: RecordId, second: RecordId) -> Held {
+    let records = open(dir, fill, false);
+    let second = match records.read(second) {
+        Ok(_) => true,
+        Err(error) => {
+            assert_eq!(error, Error::NotFound, "a half-deleted record");
+            false
+        }
+    };
+    let first = records.read(first).unwrap().content;
+    drop(records);
+    let conn = support::keyed(dir, &[fill; 32]);
+    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
+    Held {
+        first,
+        second,
+        records: count("SELECT count(*) FROM records"),
+        keys: count("SELECT count(*) FROM record_keys"),
+        entries: count("SELECT count(*) FROM change_log"),
+    }
+}
+
+/// The store before the batch: both records, as saved.
+fn untouched(entries: i64) -> Held {
+    Held {
+        first: FIRST.to_vec(),
+        second: true,
+        records: 2,
+        keys: 2,
+        entries,
+    }
+}
+
+/// The store after the batch: the first record updated, the second gone, a new one saved, and
+/// one log entry per change.
+fn landed(entries: i64) -> Held {
+    Held {
+        first: UPDATED.to_vec(),
+        second: false,
+        records: 2,
+        keys: 2,
+        entries: entries + 3,
+    }
+}
+
+fn entries(dir: &Path, fill: u8) -> i64 {
+    support::keyed(dir, &[fill; 32])
+        .query_row("SELECT count(*) FROM change_log", [], |r| r.get(0))
+        .unwrap()
+}
+
+/// FOUND-09, FR-015: terminated anywhere inside the batch, none of it is stored.
+#[test]
+fn a_batch_terminated_before_its_commit_leaves_none_of_it() {
+    for point in BEFORE_COMMIT {
+        let (dir, fill, first, second) = two_saved();
+        let before = entries(dir.path(), fill);
+        let code = run_apply(
+            dir.path(),
+            fill,
+            first,
+            second,
+            &format!("{point}=terminate"),
+        );
+        assert_eq!(code, child_exit::TERMINATED, "{point}");
+        assert_eq!(
+            held(dir.path(), fill, first, second),
+            untouched(before),
+            "{point}"
+        );
+    }
+}
+
+/// FOUND-09, FR-015: a disk-full error anywhere inside the batch fails it as a store failure of
+/// the whole batch (no change's position) and stores none of it.
+#[test]
+fn an_injected_error_inside_a_batch_leaves_none_of_it() {
+    for point in BEFORE_COMMIT {
+        let (dir, fill, first, second) = two_saved();
+        let before = entries(dir.path(), fill);
+        let code = run_apply(
+            dir.path(),
+            fill,
+            first,
+            second,
+            &format!("{point}=disk-full"),
+        );
+        assert_eq!(code, child_exit::STORE_ERROR, "{point}");
+        assert_eq!(
+            held(dir.path(), fill, first, second),
+            untouched(before),
+            "{point}"
+        );
+    }
+}
+
+/// FR-015, D56-A: terminated after the commit and before the checkpoint, all of the batch is
+/// stored; with no failpoint, the same.
+#[test]
+fn a_batch_past_its_commit_is_stored_whole() {
+    for spec in ["delete.checkpoint=terminate", ""] {
+        let (dir, fill, first, second) = two_saved();
+        let before = entries(dir.path(), fill);
+        let code = run_apply(dir.path(), fill, first, second, spec);
+        let expected = if spec.is_empty() {
+            child_exit::OK
+        } else {
+            child_exit::TERMINATED
+        };
+        assert_eq!(code, expected, "{spec}");
+        assert_eq!(
+            held(dir.path(), fill, first, second),
+            landed(before),
+            "{spec}"
+        );
+    }
+}
diff --git a/crates/meep-storage/tests/crash/main.rs b/crates/meep-storage/tests/crash/main.rs
index b0199bb..112e1ad 100644
--- a/crates/meep-storage/tests/crash/main.rs
+++ b/crates/meep-storage/tests/crash/main.rs
@@ -8,7 +8,9 @@
 #[path = "../support/mod.rs"]
 mod support;
 
+mod apply;
 mod delete;
+mod save;
 
 use meep_storage::store::Store;
 use support::{HeldStore, child_exit, key, run_child, temp_store};
diff --git a/crates/meep-storage/tests/crash/save.rs b/crates/meep-storage/tests/crash/save.rs
new file mode 100644
index 0000000..ec9c626
--- /dev/null
+++ b/crates/meep-storage/tests/crash/save.rs
@@ -0,0 +1,95 @@
+//! Crash and fault tests for save (spec 002 T058; FR-015, SC-005, PLAN-18). A child process saves
+//! one record and is terminated at each failpoint, or gets an injected disk-full or
+//! permission-denied error. Afterwards the store holds no new record, no new key and no new log
+//! entry, and an injected error fails the save with `StoreFailed` (`save-failed`). Every key is
+//! drawn at random (PL-57).
+
+use super::support::{self, child_exit};
+use meep_core::address::Address;
+use meep_core::ports::{Provenance, RecordStore};
+use meep_storage::keys::DataKey;
+use meep_storage::records::{Access, Records};
+use meep_storage::store::Store;
+use std::path::Path;
+use std::sync::Arc;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+
+/// Failpoints inside the save's transaction, in the order they are reached.
+const POINTS: [&str; 3] = ["save.after_record", "save.after_key", "save.after_log"];
+
+/// A store under the data key of 32 random `fill` bytes, holding one saved record.
+fn saved_store() -> (tempfile::TempDir, u8) {
+    let dir = tempfile::tempdir().unwrap();
+    let fill: u8 = rand::random();
+    let data_key = DataKey::from_bytes([fill; 32]);
+    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &support::clock()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        Arc::new(support::clock()),
+        Access::ReadWrite,
+    )
+    .unwrap();
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    records
+        .save(NOTES, b"first".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    (dir, fill)
+}
+
+/// Record rows, key rows and log entries in the store.
+fn counts(dir: &Path, fill: u8) -> (i64, i64, i64) {
+    let conn = support::keyed(dir, &[fill; 32]);
+    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
+    (
+        count("SELECT count(*) FROM records"),
+        count("SELECT count(*) FROM record_keys"),
+        count("SELECT count(*) FROM change_log"),
+    )
+}
+
+/// FR-015, SC-005: terminated anywhere inside the save, nothing of it is stored.
+#[test]
+fn a_save_terminated_at_any_failpoint_leaves_nothing() {
+    for point in POINTS {
+        let (dir, fill) = saved_store();
+        let before = counts(dir.path(), fill);
+        let code = support::run_child("save", dir.path(), fill, &format!("{point}=terminate"));
+        assert_eq!(code, child_exit::TERMINATED, "{point}");
+        assert_eq!(counts(dir.path(), fill), before, "{point}");
+    }
+}
+
+/// FR-015, PLAN-18: a disk-full or permission-denied error inside the save fails it with
+/// `StoreFailed` (`save-failed`) and stores nothing of it.
+#[test]
+fn an_injected_error_inside_a_save_fails_it_and_leaves_nothing() {
+    for point in POINTS {
+        for action in ["disk-full", "permission-denied"] {
+            let (dir, fill) = saved_store();
+            let before = counts(dir.path(), fill);
+            let code = support::run_child("save", dir.path(), fill, &format!("{point}={action}"));
+            assert_eq!(code, child_exit::STORE_ERROR, "{point} {action}");
+            assert_eq!(counts(dir.path(), fill), before, "{point} {action}");
+        }
+    }
+}
+
+/// The control: with no failpoint armed, the save lands whole, with its record, its key and its
+/// one log entry.
+#[test]
+fn a_save_with_no_failpoint_lands_whole() {
+    let (dir, fill) = saved_store();
+    let (records, keys, entries) = counts(dir.path(), fill);
+    assert_eq!(
+        support::run_child("save", dir.path(), fill, ""),
+        child_exit::OK
+    );
+    assert_eq!(
+        counts(dir.path(), fill),
+        (records + 1, keys + 1, entries + 1)
+    );
+}
diff --git a/crates/meep-storage/tests/destruction_scan.rs b/crates/meep-storage/tests/destruction_scan.rs
index feea736..fa856c5 100644
--- a/crates/meep-storage/tests/destruction_scan.rs
+++ b/crates/meep-storage/tests/destruction_scan.rs
@@ -3,6 +3,7 @@
 //! record's random content, its sealed content, its wrapped key nor its own key is in the store
 //! file, its write-ahead log or its free pages, and the log is truncated. On the encrypted store,
 //! there is no key row left. A checkpoint blocked by a reader is retried before the next write.
+//! A delete inside a batch (`apply`, FOUND-09) leaves nothing either.
 //! Synthetic values only; every key is drawn at random (PL-57).
 
 // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
@@ -63,6 +64,7 @@ fn key_rows(conn: &rusqlite::Connection, id: RecordId) -> i64 {
 #[cfg(feature = "plaintext-test-store")]
 mod plaintext {
     use super::*;
+    use meep_core::ports::Change;
     use meep_storage::keys::Subkey;
     use rusqlite::Connection;
     use std::path::Path;
@@ -214,4 +216,41 @@ mod plaintext {
             assert!(!found.anywhere(), "{found:?}");
         }
     }
+
+    /// FOUND-09, SC-002, D56-A: a delete inside a batch leaves no bytes either; the batch is
+    /// checkpointed after its commit, and the log is truncated.
+    #[test]
+    fn a_delete_in_a_batch_leaves_no_bytes_anywhere() {
+        let dir = tempfile::tempdir().unwrap();
+        let (records, wrap) = plaintext(dir.path());
+        let content = content();
+        let saved = records
+            .save(NOTES, content.clone(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = Connection::open(dir.path().join(support::STORE_FILE)).unwrap();
+        let mut needles = needles(&conn, &wrap, saved.id);
+        needles.push(content);
+        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
+            .unwrap();
+        records
+            .apply(vec![
+                Change::Delete {
+                    id: saved.id,
+                    events: vec![],
+                },
+                Change::Save {
+                    address: NOTES.to_string(),
+                    content: b"kept".to_vec(),
+                    provenance: Provenance::Entered,
+                    events: vec![],
+                },
+            ])
+            .unwrap();
+        for needle in &needles {
+            let found = scan(dir.path(), needle);
+            assert!(!found.anywhere(), "{found:?}");
+        }
+        assert_eq!(wal_len(dir.path()), 0);
+        assert_eq!(records.checkpoints_failed(), 0);
+    }
 }
diff --git a/crates/meep-storage/tests/record_ops.rs b/crates/meep-storage/tests/record_ops.rs
index 0e9bba1..23f25b3 100644
--- a/crates/meep-storage/tests/record_ops.rs
+++ b/crates/meep-storage/tests/record_ops.rs
@@ -1,9 +1,11 @@
-//! The record store's single operations (spec 002 T057, the parts that need no batch; T062;
-//! FR-006, FR-008, FR-014, FR-015, FR-028, FOUND-08, FOUND-13, D47 to D52): save, read, list with
-//! an address prefix, update with `expected_updated_at`, `NotFound`, `StoreReadOnly`, the feature's
-//! events after the foundation's own entry, and nothing changed when anything is refused. The
-//! batch (`apply`) is wave 4d2 and is refused until then (D48-A); delete is tested in `delete.rs`.
-//! Synthetic values only; every key is drawn at random (PL-57).
+//! The record store's operations (spec 002 T057; T062; FR-006, FR-008, FR-014, FR-015, FR-028,
+//! FR-058, FOUND-08, FOUND-09, FOUND-13, D47 to D52, D61-A): save, read, list with an address
+//! prefix, update with `expected_updated_at`, `NotFound`, `StoreReadOnly`, the feature's events
+//! after the foundation's own entry, and nothing changed when anything is refused; and the batch
+//! (`apply`): changes land together with the log in the order given, and a refusal anywhere leaves
+//! every record and the log unchanged and names its position. Delete is tested in `delete.rs`, and
+//! crashes inside a batch in `crash/apply.rs`. Synthetic values only; every key is drawn at random
+//! (PL-57).
 
 // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
 #![allow(clippy::unwrap_used, clippy::expect_used)]
@@ -13,9 +15,9 @@ mod support;
 use meep_core::address::Address;
 use meep_core::clock::{Clock, FixedClock};
 use meep_core::detail::{DetailKey, DetailValue, PartRole};
-use meep_core::errors::{AddressReason, Cause, Error};
+use meep_core::errors::{AddressReason, Error};
 use meep_core::ids::RecordId;
-use meep_core::ports::{ApplyError, Change, Event, EventKind, Provenance, RecordStore};
+use meep_core::ports::{ApplyError, Change, Envelope, Event, EventKind, Provenance, RecordStore};
 use meep_storage::keys::DataKey;
 use meep_storage::records::{Access, Records};
 use meep_storage::store::Store;
@@ -351,30 +353,259 @@ fn a_read_only_store_refuses_every_write_and_still_reads() {
     assert_eq!(records.list(None), [saved]);
 }
 
+fn batch_save(address: &str, content: &[u8], events: Vec<Event>) -> Change {
+    Change::Save {
+        address: address.to_string(),
+        content: content.to_vec(),
+        provenance: Provenance::Entered,
+        events,
+    }
+}
+
+fn batch_update(saved: &Envelope, content: &[u8], events: Vec<Event>) -> Change {
+    Change::Update {
+        id: saved.id,
+        expected_updated_at: saved.updated_at,
+        content: content.to_vec(),
+        events,
+    }
+}
+
+/// FOUND-09, FR-058: two updates and one save land together, each reported in order.
 #[test]
-fn the_batch_is_refused_until_its_wave() {
-    // D48-A: the batch is wave 4d2; until then it is refused and changes nothing.
+fn two_updates_and_a_save_land_together() {
     let dir = tempfile::tempdir().unwrap();
     let clock = clock();
     let (records, _) = records_in(dir.path(), &clock);
-    let saved = records
-        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+    let a = records
+        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    let b = records
+        .save(NAMES, b"b".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    let done = records
+        .apply(vec![
+            batch_update(&a, b"a2", vec![name_added()]),
+            batch_update(&b, b"b2", vec![]),
+            batch_save(NOTES, b"c", vec![name_added()]),
+        ])
+        .unwrap();
+    assert_eq!(done.len(), 3);
+    assert_eq!((done[0].id, done[1].id), (a.id, b.id));
+    assert!(done[0].updated_at > a.updated_at && done[1].updated_at > b.updated_at);
+    for (envelope, content) in done.iter().zip([&b"a2"[..], b"b2", b"c"]) {
+        let read = records.read(envelope.id).unwrap();
+        assert_eq!(
+            (&read.envelope, read.content.as_slice()),
+            (envelope, content)
+        );
+    }
+    assert_eq!(records.list(None).len(), 3);
+}
+
+/// FOUND-09, D61-A: a refusal in any change leaves every record unchanged and names the change's
+/// position; the records before it in the batch do not land either.
+#[test]
+fn a_refusal_anywhere_in_a_batch_changes_nothing_and_names_its_position() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = clock();
+    let (records, _) = records_in(dir.path(), &clock);
+    let a = records
+        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    let stale = Change::Update {
+        id: a.id,
+        expected_updated_at: a.updated_at - Duration::seconds(1),
+        content: Vec::new(),
+        events: vec![],
+    };
+    let refused_detail = Event {
+        kind: EventKind::new("name_added"),
+        details: vec![DetailValue::Address(Address::parse(NOTES).unwrap())],
+    };
+    let cases = [
+        (
+            vec![batch_save(NOTES, b"x", vec![]), stale],
+            1,
+            Error::Stale,
+        ),
+        (
+            vec![
+                batch_update(&a, b"x", vec![]),
+                batch_save(NOTES, b"y", vec![unknown_event()]),
+            ],
+            1,
+            Error::UnknownKind,
+        ),
+        (
+            vec![batch_save(NOTES, b"x", vec![refused_detail])],
+            0,
+            Error::DetailRefused {
+                key: DetailKey::Address,
+            },
+        ),
+        (
+            vec![
+                batch_save(NOTES, b"x", vec![]),
+                batch_save(NOTES, b"y", vec![]),
+                Change::Delete {
+                    id: RecordId::new(),
+                    events: vec![],
+                },
+            ],
+            2,
+            Error::NotFound,
+        ),
+        (
+            vec![
+                batch_update(&a, b"x", vec![]),
+                batch_save("Alpha.Meep.Personal.Never.Registered", b"y", vec![]),
+            ],
+            1,
+            Error::AddressInvalid {
+                reason: AddressReason::Unregistered,
+            },
+        ),
+    ];
+    for (changes, index, error) in cases {
+        assert_eq!(
+            records.apply(changes),
+            Err(ApplyError {
+                index: Some(index),
+                error
+            })
+        );
+        assert_eq!(records.list(None), std::slice::from_ref(&a));
+        assert_eq!(records.read(a.id).unwrap().content, b"a");
+    }
+}
+
+/// D61-A, NAMES-05: each change sees the ones before it, so changing one record twice in a batch
+/// is `Stale` at the second, and a record deleted earlier in the batch is `NotFound` later in it.
+#[test]
+fn a_change_sees_the_changes_before_it_in_the_batch() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = clock();
+    let (records, _) = records_in(dir.path(), &clock);
+    let a = records
+        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
         .unwrap();
-    let refused = Error::StoreFailed { cause: Cause::None };
     assert_eq!(
-        records.apply(vec![Change::Save {
+        records.apply(vec![
+            batch_update(&a, b"first", vec![]),
+            batch_update(&a, b"second", vec![]),
+        ]),
+        Err(ApplyError {
+            index: Some(1),
+            error: Error::Stale
+        })
+    );
+    let delete = Change::Delete {
+        id: a.id,
+        events: vec![],
+    };
+    assert_eq!(
+        records.apply(vec![delete.clone(), batch_update(&a, b"x", vec![])]),
+        Err(ApplyError {
+            index: Some(1),
+            error: Error::NotFound
+        })
+    );
+    assert_eq!(
+        records.apply(vec![delete.clone(), delete]),
+        Err(ApplyError {
+            index: Some(1),
+            error: Error::NotFound
+        })
+    );
+    assert_eq!(records.read(a.id).unwrap().content, b"a");
+}
+
+/// The ports contract: a deleted record is reported by its last envelope, and is gone (D55-A).
+#[test]
+fn a_batch_reports_a_deleted_record_by_its_last_envelope() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = clock();
+    let (records, _) = records_in(dir.path(), &clock);
+    let a = records
+        .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    let done = records
+        .apply(vec![
+            Change::Delete {
+                id: a.id,
+                events: vec![name_added()],
+            },
+            batch_save(NOTES, b"b", vec![]),
+        ])
+        .unwrap();
+    assert_eq!(done[0], a);
+    assert_eq!(records.read(a.id), Err(Error::NotFound));
+    assert_eq!(records.list(None), [done[1].clone()]);
+}
+
+/// The ports contract: a batch of one behaves like the matching single call; an empty batch
+/// changes nothing; a read-only store refuses any batch as a whole.
+#[test]
+fn a_batch_of_one_behaves_like_the_single_call() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = clock();
+    let (records, data_key) = records_in(dir.path(), &clock);
+    let single = records
+        .save(NOTES, b"a".to_vec(), Provenance::Imported, vec![])
+        .unwrap();
+    let batch = records
+        .apply(vec![Change::Save {
             address: NOTES.to_string(),
-            content: Vec::new(),
-            provenance: Provenance::Entered,
+            content: b"a".to_vec(),
+            provenance: Provenance::Imported,
             events: vec![],
-        }]),
+        }])
+        .unwrap()
+        .remove(0);
+    assert_eq!(
+        (
+            &batch.address,
+            batch.provenance,
+            batch.created_at,
+            batch.updated_at
+        ),
+        (
+            &single.address,
+            single.provenance,
+            single.created_at,
+            single.updated_at
+        )
+    );
+    let updated = records
+        .apply(vec![batch_update(&batch, b"b", vec![])])
+        .unwrap()
+        .remove(0);
+    assert_eq!(records.read(batch.id).unwrap().envelope, updated);
+    assert_eq!(
+        records.apply(vec![batch_update(&batch, b"c", vec![])]),
+        Err(ApplyError {
+            index: Some(0),
+            error: records
+                .update(batch.id, batch.updated_at, b"c".to_vec(), vec![])
+                .unwrap_err()
+        })
+    );
+    assert_eq!(records.apply(vec![]), Ok(vec![]));
+    // Both were made in the same instant, so the list orders them by id (D49-A).
+    let mut expected = vec![single, updated];
+    expected.sort_by_key(|e| (e.created_at, e.id));
+    assert_eq!(records.list(None), expected);
+    drop(records);
+    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
+    let read_only = over(store, &data_key, &clock, Access::ReadOnly);
+    assert_eq!(
+        read_only.apply(vec![]),
         Err(ApplyError {
             index: None,
-            error: refused
+            error: Error::StoreReadOnly
         })
     );
-    assert_eq!(records.list(None), std::slice::from_ref(&saved));
-    assert_eq!(records.read(saved.id).unwrap().content, CONTENT);
 }
 
 #[test]
@@ -595,6 +826,134 @@ mod stored {
         assert_eq!(records.left_out(), 3);
     }
 
+    /// FOUND-08, FOUND-09: per change in the order given, the foundation's entry and then that
+    /// change's events, each under its own record's alias; one time for the batch, the date only
+    /// for the deletion's entries (R8).
+    #[test]
+    fn a_batch_logs_each_change_then_its_events_in_the_order_given() {
+        let dir = tempfile::tempdir().unwrap();
+        let clock = clock();
+        let records = plaintext_records(dir.path(), &clock);
+        let a = records
+            .save(NOTES, b"a".to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let b = records
+            .save(NOTES, b"b".to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = raw(dir.path());
+        let (alias_a, alias_b) = (stored_alias(&conn, a.id), stored_alias(&conn, b.id));
+        let before = log(&conn).len();
+        let done = records
+            .apply(vec![
+                batch_update(&a, b"a2", vec![name_added()]),
+                batch_save(NAMES, b"c", vec![name_added()]),
+                Change::Delete {
+                    id: b.id,
+                    events: vec![name_added()],
+                },
+            ])
+            .unwrap();
+        let alias_c = stored_alias(&conn, done[1].id);
+        let entries: Vec<(String, Option<String>)> = log(&conn)[before..]
+            .iter()
+            .map(|e| (e.0.clone(), e.1.clone()))
+            .collect();
+        let expected: Vec<(String, Option<String>)> = [
+            ("record_updated", &alias_a),
+            ("name_added", &alias_a),
+            ("record_created", &alias_c),
+            ("name_added", &alias_c),
+            ("record_deleted", &alias_b),
+            ("name_added", &alias_b),
+        ]
+        .iter()
+        .map(|(kind, alias)| (kind.to_string(), Some(alias.to_string())))
+        .collect();
+        assert_eq!(entries, expected);
+        let mut statement = conn
+            .prepare("SELECT ts FROM change_log ORDER BY seq")
+            .unwrap();
+        let times: Vec<String> = statement
+            .query_map([], |r| r.get(0))
+            .unwrap()
+            .map(Result::unwrap)
+            .collect();
+        let now = support::CREATED_AT;
+        let date = "2026-11-29T00:00:00Z";
+        assert_eq!(times[before..], [now, now, now, now, date, date]);
+    }
+
+    /// FOUND-09, FR-015: a batch refused at its last change leaves no row and no entry of the
+    /// changes before it.
+    #[test]
+    fn a_refused_batch_leaves_no_row_and_no_entry() {
+        let dir = tempfile::tempdir().unwrap();
+        let clock = clock();
+        let records = plaintext_records(dir.path(), &clock);
+        let a = records
+            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = raw(dir.path());
+        let before = log(&conn);
+        let refused = records.apply(vec![
+            batch_save(NOTES, b"x", vec![name_added()]),
+            batch_update(&a, b"y", vec![]),
+            Change::Delete {
+                id: a.id,
+                events: vec![unknown_event()],
+            },
+        ]);
+        assert_eq!(
+            refused,
+            Err(ApplyError {
+                index: Some(2),
+                error: Error::UnknownKind
+            })
+        );
+        assert_eq!(log(&conn), before);
+        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
+        assert_eq!(
+            (
+                count("SELECT count(*) FROM records"),
+                count("SELECT count(*) FROM record_keys")
+            ),
+            (1, 1)
+        );
+        assert_eq!(records.read(a.id).unwrap().content, CONTENT);
+    }
+
+    /// D62: a record whose stored envelope does not read is `Unreadable` in a batch, which must
+    /// report a deleted record by its envelope; the single delete still deletes it (D51-C).
+    #[test]
+    fn a_damaged_record_is_unreadable_in_a_batch_and_still_deletes_alone() {
+        let dir = tempfile::tempdir().unwrap();
+        let clock = clock();
+        let records = plaintext_records(dir.path(), &clock);
+        let a = records
+            .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+            .unwrap();
+        let conn = raw(dir.path());
+        conn.execute(
+            "UPDATE records SET authority = 'full' WHERE id = ?1",
+            params![a.id.to_string()],
+        )
+        .unwrap();
+        let before = log(&conn);
+        assert_eq!(
+            records.apply(vec![Change::Delete {
+                id: a.id,
+                events: vec![]
+            }]),
+            Err(ApplyError {
+                index: Some(0),
+                error: Error::Unreadable { id: a.id }
+            })
+        );
+        assert_eq!(log(&conn), before);
+        assert_eq!(records.delete(a.id, vec![]), Ok(()));
+        assert_eq!(records.read(a.id), Err(Error::NotFound));
+    }
+
     #[test]
     fn moved_content_or_a_missing_key_is_unreadable() {
         let dir = tempfile::tempdir().unwrap();
diff --git a/crates/meep-storage/tests/support/mod.rs b/crates/meep-storage/tests/support/mod.rs
index b02cc94..97f2ffc 100644
--- a/crates/meep-storage/tests/support/mod.rs
+++ b/crates/meep-storage/tests/support/mod.rs
@@ -91,6 +91,7 @@ pub mod child_exit {
     pub const USAGE: i32 = 2;
     pub const INJECTED: i32 = 3;
     pub const STORE_ERROR: i32 = 4;
+    pub const REFUSED: i32 = 5;
     /// A `terminate` failpoint (meep-core `FAILPOINT_EXIT_CODE`).
     pub const TERMINATED: i32 = meep_core::failpoint::FAILPOINT_EXIT_CODE;
 }
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Batch: tests first (002:T057, T058; D61-A)`. No trailers.
- **S1.3** First side. Use `cargo test --no-fail-fast` so every target runs. Report each result line.
  - `-p meep-storage --test record_ops`: 10 passed, 5 failed (`two_updates_and_a_save_land_together`, `a_refusal_anywhere_in_a_batch_changes_nothing_and_names_its_position`, `a_change_sees_the_changes_before_it_in_the_batch`, `a_batch_reports_a_deleted_record_by_its_last_envelope`, `a_batch_of_one_behaves_like_the_single_call`).
  - `-p meep-storage --features plaintext-test-store --test record_ops --test destruction_scan`: `record_ops` 14 passed, 8 failed (the five above and `stored::a_batch_logs_each_change_then_its_events_in_the_order_given`, `stored::a_refused_batch_leaves_no_row_and_no_entry`, `stored::a_damaged_record_is_unreadable_in_a_batch_and_still_deletes_alone`); `destruction_scan` 4 passed, 1 failed (`plaintext::a_delete_in_a_batch_leaves_no_bytes_anywhere`).
  - `-p meep-storage --features failpoints --test crash`: 11 passed, 4 failed (`apply::a_batch_past_its_commit_is_stored_whole`, `apply::a_batch_terminated_before_its_commit_leaves_none_of_it`, `save::a_save_terminated_at_any_failpoint_leaves_nothing`, `save::an_injected_error_inside_a_save_fails_it_and_leaves_nothing`).
  - `-p meep-core --features testing --test fakes`: 25 passed (the fake already behaves this way).

## S2. The batch (T062; FOUND-09, FR-058, FR-015, D56-A, D61-A)

- **S2.1** Apply this patch. It moves the bodies of `save`, `update` and `delete` in `crates/meep-storage/src/records.rs` into `save_in`, `update_in` and `delete_in` with their failpoints, adds `transact`, `change_in` and `date_only`, implements `apply`, and adds the D61-A note to `crates/meep-core/src/ports.rs` and `specs/002-foundation/contracts/ports.md`.

````diff
diff --git a/crates/meep-core/src/ports.rs b/crates/meep-core/src/ports.rs
index b0dfabf..0e390e4 100644
--- a/crates/meep-core/src/ports.rs
+++ b/crates/meep-core/src/ports.rs
@@ -133,9 +133,11 @@ pub trait RecordStore {
     /// and the feature's `events` (FR-010, FR-011).
     fn delete(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error>;
 
-    /// Apply an ordered list of changes in one transaction: all are validated first, then all
-    /// land or none do. The log gets, per change in the order given, the foundation's entry and
-    /// then that change's events. A deleted record is reported by its last envelope.
+    /// Apply an ordered list of changes in one transaction: all land or none do. Each change is
+    /// validated and then written, in order, so it sees the changes before it; the first failure
+    /// rolls everything back and is reported with its position (D61-A). The log gets, per change
+    /// in the order given, the foundation's entry and then that change's events. A deleted record
+    /// is reported by its last envelope.
     fn apply(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError>;
 }
 
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 6e0e75c..7ea2884 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -16,8 +16,10 @@
 //! record in `shred.rs` (T069) and logs only the date. `Records` is also the key custody (T068):
 //! purpose values and destroying a record's key. After a full delete nothing is kept about the
 //! record, so every call for its id is `NotFound`; `RecordKeyDestroyed` is only for a record whose
-//! key alone was destroyed (D55-A). The batch (`apply`) comes later (wave 4d2). Nothing here logs;
-//! the change log carries the record's alias, never its id or content (FR-048).
+//! key alone was destroyed (D55-A). The batch (`apply`, wave 4d2) runs the same `save_in`,
+//! `update_in` and `delete_in` as the single calls, in order, inside one transaction; the first
+//! failure rolls everything back and is reported with its position (FOUND-09, FR-058, D61-A).
+//! Nothing here logs; the change log carries the record's alias, never its id or content (FR-048).
 
 use crate::keys::{self, Subkey};
 use crate::lock::StoreLock;
@@ -283,6 +285,8 @@ const UPDATE_CONTENT: &str =
 
 const SELECT_ALIAS: &str = "SELECT alias FROM records WHERE id = ?1";
 
+const SELECT_DELETING: &str = "SELECT alias, address, provenance, authority, created_at, updated_at FROM records WHERE id = ?1";
+
 const SELECT_KEY: &str = "SELECT k.wrapped_key, k.wrap_nonce
     FROM records r LEFT JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1";
 
@@ -407,6 +411,210 @@ impl Records {
         }
     }
 
+    /// One write transaction (FR-015): an owed checkpoint is retried first (D56-A), `body` runs
+    /// inside the transaction, and it commits only when `body` succeeded; any error rolls all of
+    /// it back. When `shreds`, the log is checkpointed after the commit (D56-A).
+    fn transact<T>(
+        &self,
+        shreds: bool,
+        body: impl FnOnce(&Transaction<'_>) -> Result<T, Error>,
+    ) -> Result<T, Error> {
+        let mut store = self.store()?;
+        self.settle(store.conn_mut());
+        let tx = store
+            .conn_mut()
+            .transaction()
+            .map_err(|e| store_failed(&e))?;
+        let done = body(&tx)?;
+        tx.commit().map_err(|e| store_failed(&e))?;
+        if shreds {
+            self.checkpoint(store.conn_mut());
+        }
+        Ok(done)
+    }
+
+    /// One change of a batch, by the same code as its single call (T062, D61-A). A deleted
+    /// record is reported by its last envelope; one whose stored envelope does not read is
+    /// `Unreadable { id }` in a batch (D62).
+    fn change_in(
+        &self,
+        tx: &Transaction<'_>,
+        now: OffsetDateTime,
+        change: Change,
+    ) -> Result<Envelope, Error> {
+        match change {
+            Change::Save {
+                address,
+                content,
+                provenance,
+                events,
+            } => self.save_in(tx, now, &address, content, provenance, events),
+            Change::Update {
+                id,
+                expected_updated_at,
+                content,
+                events,
+            } => self.update_in(tx, now, id, expected_updated_at, content, events),
+            Change::Delete { id, events } => self
+                .delete_in(tx, date_only(now), id, events)?
+                .ok_or(Error::Unreadable { id }),
+        }
+    }
+
+    /// Save a new record inside `tx` at `now`: the address and every event are checked first,
+    /// then the record row, its key row, `record_created` and the feature's events are written
+    /// (FR-006, FR-008, FR-014, FOUND-08, FOUND-13). The `save.*` failpoints are for the crash
+    /// tests (T058).
+    fn save_in(
+        &self,
+        tx: &Transaction<'_>,
+        now: OffsetDateTime,
+        address: &str,
+        content: Vec<u8>,
+        provenance: Provenance,
+        events: Vec<Event>,
+    ) -> Result<Envelope, Error> {
+        let address = Address::parse(address)?;
+        {
+            let registry = self.registry()?;
+            registry.check_address(&address)?;
+            registry.check_events(&events)?;
+        }
+        let id = RecordId::new();
+        let key = RecordKey::generate();
+        let wrapped = wrap_key(&self.wrap_subkey, &id, &key)?;
+        let sealed = seal_content(&key, &id, &address, &content)?;
+        let stamp = stamp(now)?;
+        let alias = fresh_alias(tx)?;
+        sql::execute(
+            tx,
+            INSERT_RECORD,
+            params![
+                id.to_string(),
+                alias.as_str(),
+                address.as_str(),
+                provenance.as_str(),
+                AUTHORITY,
+                stamp,
+                stamp,
+                sealed.content_ct,
+                sealed.content_nonce.as_slice(),
+            ],
+        )
+        .map_err(|e| store_failed(&e))?;
+        shred::failpoint("save.after_record")?;
+        sql::execute(
+            tx,
+            INSERT_KEY,
+            params![
+                id.to_string(),
+                wrapped.wrapped_key.as_slice(),
+                wrapped.wrap_nonce.as_slice(),
+            ],
+        )
+        .map_err(|e| store_failed(&e))?;
+        shred::failpoint("save.after_key")?;
+        let created = vec![DetailValue::Address(address.clone())];
+        append_entries(tx, now, &alias, "record_created", created, events)?;
+        shred::failpoint("save.after_log")?;
+        Ok(Envelope {
+            id,
+            account_id: self.account_id,
+            address,
+            provenance,
+            created_at: now,
+            updated_at: now,
+        })
+    }
+
+    /// Update record `id` inside `tx` at `now`: `NotFound`, then `Stale`, then the stored address
+    /// and every event are checked (NAMES-05, FOUND-13 items 4 and 6), then the content and
+    /// `record_updated` and the feature's events are written. The `update.*` failpoints are for
+    /// the crash tests (T057).
+    fn update_in(
+        &self,
+        tx: &Transaction<'_>,
+        now: OffsetDateTime,
+        id: RecordId,
+        expected_updated_at: OffsetDateTime,
+        content: Vec<u8>,
+        events: Vec<Event>,
+    ) -> Result<Envelope, Error> {
+        let stored = self.stored(tx, id)?;
+        if stored.envelope.updated_at != expected_updated_at {
+            return Err(Error::Stale);
+        }
+        {
+            // The stored address is checked on every update, not only at save, so a store opened
+            // again before its feature registered the address writes nothing (FOUND-13 items 4, 6).
+            let registry = self.registry()?;
+            registry.check_address(&stored.envelope.address)?;
+            registry.check_events(&events)?;
+        }
+        let key = unwrap_key(&self.wrap_subkey, &id, &stored.wrapped)?;
+        // Strictly later than before, so a clock that went back never puts it before
+        // `created_at`, and two updates in one instant still conflict (D50-A).
+        let updated_at = now.max(stored.envelope.updated_at + Duration::nanoseconds(1));
+        let address = stored.envelope.address.clone();
+        let sealed = seal_content(&key, &id, &address, &content)?;
+        sql::execute(
+            tx,
+            UPDATE_CONTENT,
+            params![
+                id.to_string(),
+                sealed.content_ct,
+                sealed.content_nonce.as_slice(),
+                stamp(updated_at)?,
+            ],
+        )
+        .map_err(|e| store_failed(&e))?;
+        shred::failpoint("update.after_row")?;
+        // The foundation's entry carries the address only (D52-A).
+        let updated = vec![DetailValue::Address(address)];
+        append_entries(tx, now, &stored.alias, "record_updated", updated, events)?;
+        shred::failpoint("update.after_log")?;
+        Ok(Envelope {
+            updated_at,
+            ..stored.envelope
+        })
+    }
+
+    /// Delete record `id` inside `tx`, logging `date` (T069): `NotFound`, then every event is
+    /// checked, then the key and the record are shredded and `record_deleted` and the feature's
+    /// events are appended. The stored address is not checked: FOUND-13 item 4 names save and
+    /// update, and a record must stay deletable whatever is registered. Returns the record's last
+    /// envelope, or `None` when its stored envelope does not read; a single delete still deletes
+    /// it (D51-C).
+    fn delete_in(
+        &self,
+        tx: &Transaction<'_>,
+        date: OffsetDateTime,
+        id: RecordId,
+        events: Vec<Event>,
+    ) -> Result<Option<Envelope>, Error> {
+        let (alias, row) = sql::query_row(tx, SELECT_DELETING, [id.to_string()], |r| {
+            Ok((
+                r.get::<_, String>(0)?,
+                EnvelopeRow {
+                    address: r.get(1)?,
+                    provenance: r.get(2)?,
+                    authority: r.get(3)?,
+                    created_at: r.get(4)?,
+                    updated_at: r.get(5)?,
+                },
+            ))
+        })
+        .optional()
+        .map_err(|e| store_failed(&e))?
+        .ok_or(Error::NotFound)?;
+        let alias = Alias::from_stored(&alias).ok_or(Error::Unreadable { id })?;
+        self.registry()?.check_events(&events)?;
+        shred::shred(tx, &id)?;
+        append_entries(tx, date, &alias, "record_deleted", Vec::new(), events)?;
+        shred::failpoint("delete.after_log")?;
+        Ok(self.envelope(id, &row))
+    }
+
     fn registry(&self) -> Result<MutexGuard<'_, Registry>, Error> {
         self.registry.lock().map_err(|_| poisoned())
     }
@@ -524,61 +732,9 @@ impl RecordStore for Records {
         events: Vec<Event>,
     ) -> Result<Envelope, Error> {
         self.writable()?;
-        let address = Address::parse(address)?;
-        {
-            let registry = self.registry()?;
-            registry.check_address(&address)?;
-            registry.check_events(&events)?;
-        }
         let now = self.now();
-        let id = RecordId::new();
-        let key = RecordKey::generate();
-        let wrapped = wrap_key(&self.wrap_subkey, &id, &key)?;
-        let sealed = seal_content(&key, &id, &address, &content)?;
-        let stamp = stamp(now)?;
-        let mut store = self.store()?;
-        self.settle(store.conn_mut());
-        let tx = store
-            .conn_mut()
-            .transaction()
-            .map_err(|e| store_failed(&e))?;
-        let alias = fresh_alias(&tx)?;
-        sql::execute(
-            &tx,
-            INSERT_RECORD,
-            params![
-                id.to_string(),
-                alias.as_str(),
-                address.as_str(),
-                provenance.as_str(),
-                AUTHORITY,
-                stamp,
-                stamp,
-                sealed.content_ct,
-                sealed.content_nonce.as_slice(),
-            ],
-        )
-        .map_err(|e| store_failed(&e))?;
-        sql::execute(
-            &tx,
-            INSERT_KEY,
-            params![
-                id.to_string(),
-                wrapped.wrapped_key.as_slice(),
-                wrapped.wrap_nonce.as_slice(),
-            ],
-        )
-        .map_err(|e| store_failed(&e))?;
-        let created = vec![DetailValue::Address(address.clone())];
-        append_entries(&tx, now, &alias, "record_created", created, events)?;
-        tx.commit().map_err(|e| store_failed(&e))?;
-        Ok(Envelope {
-            id,
-            account_id: self.account_id,
-            address,
-            provenance,
-            created_at: now,
-            updated_at: now,
+        self.transact(false, |tx| {
+            self.save_in(tx, now, address, content, provenance, events)
         })
     }
 
@@ -590,48 +746,9 @@ impl RecordStore for Records {
         events: Vec<Event>,
     ) -> Result<Envelope, Error> {
         self.writable()?;
-        let mut store = self.store()?;
-        self.settle(store.conn_mut());
-        let tx = store
-            .conn_mut()
-            .transaction()
-            .map_err(|e| store_failed(&e))?;
-        let stored = self.stored(&tx, id)?;
-        if stored.envelope.updated_at != expected_updated_at {
-            return Err(Error::Stale);
-        }
-        {
-            // The stored address is checked on every update, not only at save, so a store opened
-            // again before its feature registered the address writes nothing (FOUND-13 items 4, 6).
-            let registry = self.registry()?;
-            registry.check_address(&stored.envelope.address)?;
-            registry.check_events(&events)?;
-        }
-        let key = unwrap_key(&self.wrap_subkey, &id, &stored.wrapped)?;
         let now = self.now();
-        // Strictly later than before, so a clock that went back never puts it before
-        // `created_at`, and two updates in one instant still conflict (D50-A).
-        let updated_at = now.max(stored.envelope.updated_at + Duration::nanoseconds(1));
-        let address = stored.envelope.address.clone();
-        let sealed = seal_content(&key, &id, &address, &content)?;
-        sql::execute(
-            &tx,
-            UPDATE_CONTENT,
-            params![
-                id.to_string(),
-                sealed.content_ct,
-                sealed.content_nonce.as_slice(),
-                stamp(updated_at)?,
-            ],
-        )
-        .map_err(|e| store_failed(&e))?;
-        // The foundation's entry carries the address only (D52-A).
-        let updated = vec![DetailValue::Address(address)];
-        append_entries(&tx, now, &stored.alias, "record_updated", updated, events)?;
-        tx.commit().map_err(|e| store_failed(&e))?;
-        Ok(Envelope {
-            updated_at,
-            ..stored.envelope
+        self.transact(false, |tx| {
+            self.update_in(tx, now, id, expected_updated_at, content, events)
         })
     }
 
@@ -684,35 +801,44 @@ impl RecordStore for Records {
 
     /// One transaction: the record's key is zeroed and deleted, the record is deleted, and
     /// `record_deleted` and the feature's events are appended with the date only (T069; FR-010,
-    /// FR-011, R8). The stored address is not checked: FOUND-13 item 4 names save and update, and
-    /// a record must stay deletable whatever is registered. Then the log is checkpointed (D56-A).
+    /// FR-011, R8). Then the log is checkpointed (D56-A).
     fn delete(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error> {
         self.writable()?;
-        let mut store = self.store()?;
-        self.settle(store.conn_mut());
-        let tx = store
-            .conn_mut()
-            .transaction()
-            .map_err(|e| store_failed(&e))?;
-        let alias = self.alias(&tx, id)?;
-        self.registry()?.check_events(&events)?;
-        shred::shred(&tx, &id)?;
-        // Only the date is kept for a deletion (FR-011, R8).
-        let date = self.now().replace_time(Time::MIDNIGHT);
-        append_entries(&tx, date, &alias, "record_deleted", Vec::new(), events)?;
-        shred::failpoint("delete.after_log")?;
-        tx.commit().map_err(|e| store_failed(&e))?;
-        self.checkpoint(store.conn_mut());
-        Ok(())
-    }
-
-    /// Not yet: the batch is wave 4d2 (T062, FOUND-09). Until then it is refused as a whole.
-    fn apply(&self, _changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
-        let error = match self.writable() {
-            Ok(()) => Error::StoreFailed { cause: Cause::None },
-            Err(e) => e,
-        };
-        Err(ApplyError { index: None, error })
+        let date = date_only(self.now());
+        self.transact(true, |tx| self.delete_in(tx, date, id, events))
+            .map(|_| ())
+    }
+
+    /// One transaction for the whole batch (T062; FOUND-09, FR-058). Each change runs the same
+    /// code as its single call, in order, at one time for the batch; the first failure rolls
+    /// everything back (D61-A). A change's own refusal carries its position; a read-only store
+    /// and a store failure (`StoreFailed`, a failed commit included) concern the whole batch and
+    /// carry none. A batch that deleted anything is checkpointed after its commit (D56-A).
+    fn apply(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
+        self.writable()
+            .map_err(|error| ApplyError { index: None, error })?;
+        let now = self.now();
+        let shreds = changes
+            .iter()
+            .any(|change| matches!(change, Change::Delete { .. }));
+        let mut failed = None;
+        self.transact(shreds, |tx| {
+            let mut done = Vec::with_capacity(changes.len());
+            for (index, change) in changes.into_iter().enumerate() {
+                failed = Some(index);
+                done.push(self.change_in(tx, now, change)?);
+            }
+            failed = None;
+            shred::failpoint("apply.before_commit")?;
+            Ok(done)
+        })
+        .map_err(|error| ApplyError {
+            index: match error {
+                Error::StoreFailed { .. } => None,
+                _ => failed,
+            },
+            error,
+        })
     }
 }
 
@@ -818,6 +944,11 @@ fn fresh_alias(conn: &Connection) -> Result<Alias, Error> {
     Err(Error::StoreFailed { cause: Cause::None })
 }
 
+/// Only the date of `t`: a deletion keeps nothing finer (FR-011, R8).
+fn date_only(t: OffsetDateTime) -> OffsetDateTime {
+    t.replace_time(Time::MIDNIGHT)
+}
+
 /// The stored text of a time.
 fn stamp(t: OffsetDateTime) -> Result<String, Error> {
     to_rfc3339(t).map_err(|_| Error::StoreFailed { cause: Cause::None })
diff --git a/specs/002-foundation/contracts/ports.md b/specs/002-foundation/contracts/ports.md
index d107eef..febfea9 100644
--- a/specs/002-foundation/contracts/ports.md
+++ b/specs/002-foundation/contracts/ports.md
@@ -11,7 +11,7 @@ The three capabilities from FOUND-01 and FR-025, described as behavior with the
 | `read(id)` | Returns the envelope and decrypted content | `NotFound`; `Unreadable{id}` (the record cannot be decrypted or validated) |
 | `list(address_prefix?)` | Returns envelopes, optionally for one feature's address | none beyond store state |
 | `delete(id, events)` | One transaction: destroy the record key, delete the record, append `record_deleted` with only the date and the calling feature's `events` (FR-010, FR-011, FOUND-08) | `NotFound`; `UnknownKind`; `DetailRefused{key}`; `StoreReadOnly` |
-| `apply(changes)` (FOUND-09) | Applies an ordered list of `save`, `update` and `delete` changes, each with its own `events`, in **one transaction**: every change and every event is validated first (stale checks included), then all land or none do. The log gets, for each change in the order given, the foundation's own entry and then that change's events. No intermediate state is ever stored | The error of the first failing change plus its position `index`; `StoreReadOnly`; `StoreFailed` (nothing changed) |
+| `apply(changes)` (FOUND-09) | Applies an ordered list of `save`, `update` and `delete` changes, each with its own `events`, in **one transaction**: every change and every event is validated first (stale checks included), then all land or none do. Each change is validated and then written, in order, inside the one transaction, so a change sees the changes before it (a second update of one record is `Stale`); the first failure rolls everything back, so nothing lands partly (D61-A). The log gets, for each change in the order given, the foundation's own entry and then that change's events. No intermediate state is ever stored | The error of the first failing change plus its position `index`; `StoreReadOnly`; `StoreFailed` (nothing changed) |
 
 **Feature events (FOUND-08).** The calling feature passes `events`, a list of `{kind, details}` (the record concerned is the one the call is about). The foundation validates **every** event before writing anything, with the same rules as the change log: the kind must be registered and the detail keys must be registered for that kind, and details that look like content or key material are refused (FR-014, R8). The foundation's own entry (`record_created`, `record_updated` or `record_deleted`) is appended first, then the feature's events in the order given, all in the same transaction as the record change. One invalid event fails the whole call and nothing changes (FR-015).
 
````

- **S2.2** Commit S2.1 as one commit with the subject `Records: the batch (002:T062; FOUND-09, FR-058, D61-A)`. No trailers.
- **S2.3** Second side: the four commands of S1.3 now pass with no failures (`record_ops` 15, then 22 with the plaintext store; `destruction_scan` 5; `crash` 15; `fakes` 25).

## S3. Tasks (T057, T058 and T062 ticked and noted)

- **S3.1** Apply this patch.

````diff
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 8d9d08e..f49df96 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -132,16 +132,19 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T056 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_crypto.rs`: content is encrypted with the record's own key; moving the ciphertext to another record id or address makes it unreadable; each record has a different key; cite data-model.md records.content_ct, records.content_nonce, record_keys.record_id, record_keys.wrapped_key, record_keys.wrap_nonce (FR-009, PLAN-15)
   - **Note 2026-12-04 (orchestrator, reversible):** the parts that need no record store are tested in `crates/meep-storage/tests/record_crypto.rs` (directive `Meep-Directive-ORC_2026-12-04_0845-CT`): each record's own key, content and key bound to the record id and address (D44, D45), a different key per record, a fresh nonce per seal. That a saved record's row holds exactly this is tested with T062.
   - **Note 2026-12-04 (orchestrator, reversible):** the store parts are tested in `crates/meep-storage/tests/record_ops.rs` (directive `Meep-Directive-ORC_2026-12-04_1924-CT`): another record's ciphertext moved into a row, or a missing `record_keys` row, makes the record `Unreadable`.
-- [ ] T057 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_ops.rs`: save, read, list (with an address prefix), update with `expected_updated_at` (a changed record returns `Stale`), `NotFound`, `StoreReadOnly` (FR-006, FR-015, ports contract); every call also takes the feature's events: valid events are appended after the foundation's own entry in the same transaction, and one invalid event fails the call with nothing changed (FOUND-08, FR-014); and the batch: `apply` with two updates and one save lands together with the log entries in the order given; a stale update, an unknown kind or an invalid event in any change leaves every record and the log unchanged and reports the failing position; a crash failpoint inside a batch leaves none of it (FOUND-09, FR-058, FR-015)
+- [x] T057 [P] [US2] Write failing tests in `crates/meep-storage/tests/record_ops.rs`: save, read, list (with an address prefix), update with `expected_updated_at` (a changed record returns `Stale`), `NotFound`, `StoreReadOnly` (FR-006, FR-015, ports contract); every call also takes the feature's events: valid events are appended after the foundation's own entry in the same transaction, and one invalid event fails the call with nothing changed (FOUND-08, FR-014); and the batch: `apply` with two updates and one save lands together with the log entries in the order given; a stale update, an unknown kind or an invalid event in any change leaves every record and the log unchanged and reports the failing position; a crash failpoint inside a batch leaves none of it (FOUND-09, FR-058, FR-015)
   - **Note 2026-12-04 (orchestrator, reversible):** the single operations are tested in `crates/meep-storage/tests/record_ops.rs` (directive `Meep-Directive-ORC_2026-12-04_1924-CT`): save, read, list with a prefix in `created_at`-then-id order (D49-A), update with `Stale`, `NotFound`, `StoreReadOnly`, the feature's events after the foundation's entry, and a refused call that leaves no row and no entry. The batch cases are wave 4d2.
-- [ ] T058 [P] [US2] Write failing crash tests in `crates/meep-storage/tests/crash/save.rs`: terminating the process at each failpoint during a save, and injecting disk-full and permission-denied errors, leaves no record, no key and no log entry and returns `save-failed` (FR-015, SC-005, PLAN-18)
+  - **Note 2026-12-05 (orchestrator, reversible):** the batch cases are in `record_ops.rs` and crashes inside a batch in `crates/meep-storage/tests/crash/apply.rs` (directive `Meep-Directive-ORC_2026-12-05_1550-CT`): changes land together with the log in the order given; a refusal anywhere names its position and changes nothing; each change sees the ones before it, so a second update of one record is `Stale` (D61-A); a deleted record is reported by its last envelope; an empty batch changes nothing; a store failure names no position.
+- [x] T058 [P] [US2] Write failing crash tests in `crates/meep-storage/tests/crash/save.rs`: terminating the process at each failpoint during a save, and injecting disk-full and permission-denied errors, leaves no record, no key and no log entry and returns `save-failed` (FR-015, SC-005, PLAN-18)
+  - **Note 2026-12-05 (orchestrator, reversible):** done (directive `Meep-Directive-ORC_2026-12-05_1550-CT`). The failpoints are `save.after_record`, `save.after_key` and `save.after_log`, in the code a batch shares; the crash child exits with its store-failure code only for `StoreFailed` (`save-failed`).
 - [x] T059 [US2] Implement the address checker in `crates/meep-core/src/address.rs` per R16 with the refusal reasons mapped to `address-invalid-segments` and `address-invalid-segment`; used for data-model.md records.address (FR-008, R6, R16, PLAN-24) **[UNBLOCKS 001/010]**
 - [x] T060 [US2] Implement the envelope in `crates/meep-core/src/envelope.rs`: all fields and the rule that `authority` is always `none`; cite data-model.md records.id, records.provenance, records.authority, records.created_at, records.updated_at (FR-006, FR-007)
   - **Note 2026-12-02 (orchestrator, reversible):** done. `Envelope` and `Provenance` moved from `ports.rs` (T019) to `envelope.rs`, which plan.md's layout names; `ports` re-exports both, so no caller changes. Added `AUTHORITY` (`none`), `Provenance::ALL`, `as_str` and `from_stored` for the text kept in records.provenance (exact match).
 - [x] T061 [US2] Implement per-record keys in `crates/meep-storage/src/records.rs`: a random 256-bit key per record wrapped under the record-wrapping subkey with the record id as associated data; cite data-model.md record_keys.record_id, record_keys.wrapped_key, record_keys.wrap_nonce (FR-009, PLAN-15)
   - **Note 2026-12-04 (orchestrator, reversible):** done in `crates/meep-storage/src/records.rs` (directive `Meep-Directive-ORC_2026-12-04_0845-CT`): `RecordKey`, `wrap_key`/`unwrap_key` under the record-wrapping subkey with `meep/record-key/v1` and the record id's 16 raw bytes as associated data (D44), and `seal_content`/`open_content` for T062, binding `meep/record-content/v1`, the record id and the address as written (D44, D45). Keeping them in `record_keys` and `records` lands with T062.
-- [ ] T062 [US2] Implement `RecordStore` in `crates/meep-storage/src/records.rs`: save, update, read, list, each one transaction holding the record, its key and its log entry; content encrypted with XChaCha20-Poly1305 binding the record id and address; cite data-model.md records.address, records.content_ct, records.content_nonce, records.created_at, records.updated_at (FR-006, FR-009, FR-015, FOUND-01, PLAN-18) **[UNBLOCKS 001]**; accept and validate the feature's events on each write and append them after the foundation's own entry in the same transaction (FOUND-08, FR-014); implement `apply(changes)` as one transaction over the same code paths, validating every change and event before writing, so the batch and the single calls cannot drift apart (FOUND-09, FR-058, PLAN-18); needs T127 (SQL wrapper) and T129 (alias) done first (FR-051, FR-048)
+- [x] T062 [US2] Implement `RecordStore` in `crates/meep-storage/src/records.rs`: save, update, read, list, each one transaction holding the record, its key and its log entry; content encrypted with XChaCha20-Poly1305 binding the record id and address; cite data-model.md records.address, records.content_ct, records.content_nonce, records.created_at, records.updated_at (FR-006, FR-009, FR-015, FOUND-01, PLAN-18) **[UNBLOCKS 001]**; accept and validate the feature's events on each write and append them after the foundation's own entry in the same transaction (FOUND-08, FR-014); implement `apply(changes)` as one transaction over the same code paths, validating every change and event before writing, so the batch and the single calls cannot drift apart (FOUND-09, FR-058, PLAN-18); needs T127 (SQL wrapper) and T129 (alias) done first (FR-051, FR-048)
   - **Note 2026-12-04 (orchestrator, reversible):** save, update, read and list are done in `crates/meep-storage/src/records.rs` (`Records`, directive `Meep-Directive-ORC_2026-12-04_1924-CT`): the `records` and `record_keys` tables made with the store (no migration, D53-A), one transaction per write, events checked by the shared `Registry` (D47-A), an update keeps the record key and is strictly later than the last change (D50-A), `record_updated` carries the address only (D52-A), and a row that is not what the store writes is `Unreadable` on read and left out of `list`, counted with any failed list query (D51-C, D54-A). `apply` is wave 4d2; `delete` and `apply` are refused until then (D48-A).
+  - **Note 2026-12-05 (orchestrator, reversible):** `apply` is done (directive `Meep-Directive-ORC_2026-12-05_1550-CT`): one transaction running `save_in`, `update_in` and `delete_in`, the same code as the single calls, in order, at one time for the batch; the first failure rolls everything back (D61-A). A batch that deleted anything is checkpointed after its commit (D56-A). A record whose stored envelope does not read is `Unreadable` in a batch, which must report it by its envelope; the single delete still deletes it (D62).
 - [ ] T063 [US2] Run the acceptance feature `tests/acceptance/features/envelope.feature` (Story 2 scenarios 1 to 6) and quickstart scenarios 5 and 6; fix until green (ENG-02)
 
 ---
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: batch tasks (002:T057, T058, T062)`. No trailers.

## S4. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed.

```
set -euo pipefail
count() { # $1 = output file, $2 = expected passed
  grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'
}
run() { # $1 = expected passed, then the cargo test arguments
  local want="$1"; shift
  local out; out="$(mktemp)"
  MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
  count "$out" "$want"
}
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/ports.rs crates/meep-core/tests/fakes.rs crates/meep-storage/src/bin/crash_child.rs crates/meep-storage/src/records.rs crates/meep-storage/tests/crash/apply.rs crates/meep-storage/tests/crash/main.rs crates/meep-storage/tests/crash/save.rs crates/meep-storage/tests/destruction_scan.rs crates/meep-storage/tests/record_ops.rs crates/meep-storage/tests/support/mod.rs docs/directives/Meep-Directive-ORC_2026-12-05_1550-CT.md specs/002-foundation/contracts/ports.md specs/002-foundation/tasks.md " ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 291 --workspace
run 137 -p meep-storage --features plaintext-test-store
run 155 -p meep-storage --features in-memory-key-store
run 127 -p meep-storage --features failpoints
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=291`, `passed=137`, `passed=155` and `passed=127`, each with `failed=0`. On the 4e base they are 285, 129, 151 and 117. `Cargo.lock` and every `Cargo.toml` are unchanged (the file list says so). `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the owner decisions this directive cites, and the tasks ticked.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
