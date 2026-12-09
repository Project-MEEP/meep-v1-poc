# Meep-Directive-ORC_2026-12-08_1130-CT

| Field | Value |
|---|---|
| Targets | New branch `fix/002-first-run-proof` from `origin/main`. A data-loss defect in merged first-run code (spec 002 T041, D26), found by Executive Coordination's independent no-data-loss review (XDL8) and confirmed in the code. Design: `Meep-WDP-7c`, the data-loss table (XDL8 row) |
| Expected base | `origin/main` at `213f2a4` or later. Check F1 to F3 first. Merge order (D166): after #139 and the no-silent-skip PR; update the branch then |
| Owner gate | Executive Coordination (owner relay), 2026-12-08: start XDL8 now as its own small, high-priority PR, within the owner's no-data-loss direction (D155, D156). A plain interim message, its owner text Proposed for the D153 batch. The merge go is the owner's |
| Not in this directive | D165's first-run key confirmation (the marker's removal after confirmation); the no-silent-skip PR; 7c |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**The defect:** `startup::start` calls `clean_up_first_run` whenever `store.creating` exists. That call deletes `store.db`, `-wal`, `-shm` and `store.keys` unconditionally. A marker copied or synced back beside a live store (a folder copy, a sync service, a restored backup of the folder) deletes the owner's data.

**What it builds:**
- **`proven_first_run`:** the store beside a marker is deleted only if it is proven to be an unfinished first run. Either nothing was made yet, or this computer's keychain key opens the store, read-only, and it holds no records and no log entry past its first. Any doubt is "not proven", because deleting cannot be undone:
  - no key on this computer (a store synced in);
  - a slot file or store that does not read;
  - records;
  - history.
- **`StoreFirstRunUnproven`:** the refusal, a new error with its own diagnostic code and message. Nothing is opened or deleted.
- **`discard_unfinished_first_run`:** the owner's explicit "start over". It takes the store lock and refuses unless the marker is there, so it never deletes an ordinary store. The shell calls it only after the owner confirms.
- **Message:** `store-first-run-unproven`, interim text "Meep found an unfinished first start beside your data, so it did not open or delete anything. Your data is unchanged.", marked **Proposed** in `owner-messages.md` for the owner's D153 batch. The message count test moves from 41 to 42.
- **D26's existing behaviour is kept:** a complete first run with its marker put back (genesis only, key in the keychain) is still removed and made again (`an_interrupted_first_run_is_removed_and_made_again`, unchanged).

**Stop-if facts:**
- F1. `crates/meep-storage/src/startup.rs` has no `proven_first_run`.
- F2. `crates/meep-core/src/errors.rs` has no `StoreFirstRunUnproven`.
- F3. `crates/meep-core/tests/messages.rs` asserts `MessageId::ALL.len(), 41`.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.toml` and `Cargo.lock` do not change.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-08_1130-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/crates/meep-backup/src/writer.rs b/crates/meep-backup/src/writer.rs
index b86cbd1..0b0524f 100644
--- a/crates/meep-backup/src/writer.rs
+++ b/crates/meep-backup/src/writer.rs
@@ -323,6 +323,7 @@ fn classify(e: &Error) -> Class {
         | Error::StoreKeyRejected
         | Error::StoreMissing
         | Error::StoreExists
+        | Error::StoreFirstRunUnproven
         | Error::StoreOpenFailed { .. }
         | Error::TestBuildRefused
         | Error::StoreTooNew
@@ -424,6 +425,7 @@ mod tests {
             Error::StoreKeyRejected,
             Error::StoreMissing,
             Error::StoreExists,
+            Error::StoreFirstRunUnproven,
             Error::StoreOpenFailed { cause: Cause::None },
             Error::TestBuildRefused,
             Error::StoreTooNew,
diff --git a/crates/meep-core/src/errors.rs b/crates/meep-core/src/errors.rs
index 95c78b5..f3bea88 100644
--- a/crates/meep-core/src/errors.rs
+++ b/crates/meep-core/src/errors.rs
@@ -67,6 +67,11 @@ pub enum Error {
     StoreMissing,
     /// Create was asked to write where a store already exists (a programmer error).
     StoreExists,
+    /// A first-run marker (`store.creating`) sits beside a store that start-up cannot prove is an
+    /// unfinished first run: no key for it on this computer, or records, or history past its first
+    /// entry. Nothing is opened or deleted (no-data-loss review XDL8; owner direction with D155 and
+    /// D156). The owner may discard it explicitly (`startup::discard_unfinished_first_run`).
+    StoreFirstRunUnproven,
     /// Creating or opening the store failed for another reason; the cause is content-free.
     StoreOpenFailed {
         cause: Cause,
@@ -151,6 +156,7 @@ impl Error {
                 MessageId::BackupRecordsUnreadableInterim,
                 vec![("count", count.to_string())],
             ),
+            Error::StoreFirstRunUnproven => (MessageId::StoreFirstRunUnproven, Vec::new()),
             Error::KindExists
             | Error::UnknownKind
             | Error::DetailRefused { .. }
@@ -193,6 +199,7 @@ impl Error {
             Error::StoreKeyRejected => "E-STORE-KEY-REJECTED",
             Error::StoreMissing => "E-STORE-MISSING",
             Error::StoreExists => "E-STORE-EXISTS",
+            Error::StoreFirstRunUnproven => "E-STORE-FIRST-RUN-UNPROVEN",
             Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",
             Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
             Error::StoreTooNew => "E-STORE-TOO-NEW",
@@ -221,6 +228,7 @@ impl Error {
             | Error::StoreKeyRejected
             | Error::StoreMissing
             | Error::StoreExists
+            | Error::StoreFirstRunUnproven
             | Error::StoreOpenFailed { .. }
             | Error::TestBuildRefused
             | Error::StoreTooNew
@@ -252,6 +260,7 @@ impl Error {
             | Error::StoreKeyRejected
             | Error::StoreMissing
             | Error::StoreExists
+            | Error::StoreFirstRunUnproven
             | Error::TestBuildRefused
             | Error::StoreTooNew
             | Error::BackupTooNew
diff --git a/crates/meep-core/src/messages.rs b/crates/meep-core/src/messages.rs
index 9aa8327..fc973f9 100644
--- a/crates/meep-core/src/messages.rs
+++ b/crates/meep-core/src/messages.rs
@@ -31,6 +31,7 @@ messages! {
     StoreDamagedReadonly => "store-damaged-readonly",
     StoreDamagedReadonlyInterim => "store-damaged-readonly-interim",
     StoreUnreadable => "store-unreadable",
+    StoreFirstRunUnproven => "store-first-run-unproven",
     StoreVersionTooNew => "store-version-too-new",
     HistoryDoesNotVerify => "history-does-not-verify",
     BackupNotEncryptedWarning => "backup-not-encrypted-warning",
diff --git a/crates/meep-core/tests/errors.rs b/crates/meep-core/tests/errors.rs
index 55e9173..d41a6c1 100644
--- a/crates/meep-core/tests/errors.rs
+++ b/crates/meep-core/tests/errors.rs
@@ -34,6 +34,7 @@ fn ordinal(e: &Error) -> usize {
         Error::StoreKeyRejected => 11,
         Error::StoreMissing => 12,
         Error::StoreExists => 13,
+        Error::StoreFirstRunUnproven => 22,
         Error::StoreOpenFailed { .. } => 14,
         Error::TestBuildRefused => 15,
         Error::StoreTooNew => 16,
@@ -90,6 +91,7 @@ fn expected_code(e: &Error) -> &'static str {
         Error::StoreKeyRejected => "E-STORE-KEY-REJECTED",
         Error::StoreMissing => "E-STORE-MISSING",
         Error::StoreExists => "E-STORE-EXISTS",
+        Error::StoreFirstRunUnproven => "E-STORE-FIRST-RUN-UNPROVEN",
         Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",
         Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
         Error::StoreTooNew => "E-STORE-TOO-NEW",
@@ -132,6 +134,7 @@ fn every_error() -> Vec<Error> {
         Error::StoreKeyRejected,
         Error::StoreMissing,
         Error::StoreExists,
+        Error::StoreFirstRunUnproven,
         Error::StoreOpenFailed { cause: Cause::None },
         Error::TestBuildRefused,
         Error::StoreTooNew,
diff --git a/crates/meep-core/tests/messages.rs b/crates/meep-core/tests/messages.rs
index e7f253b..ff493d3 100644
--- a/crates/meep-core/tests/messages.rs
+++ b/crates/meep-core/tests/messages.rs
@@ -47,7 +47,8 @@ fn message_ids_are_lowercase_hyphenated_and_unique() {
         );
         assert!(seen.insert(id), "duplicate {id}");
     }
-    assert_eq!(MessageId::ALL.len(), 41);
+    // 42 with `store-first-run-unproven` (no-data-loss review XDL8).
+    assert_eq!(MessageId::ALL.len(), 42);
 }
 
 #[test]
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index 0e05032..dbee2c1 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -354,6 +354,12 @@ fn clean_up_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error>
     remove_durably(dir, &dir.join(CREATING_FILE))
 }
 
+/// The owner's explicit "start over" for an unproven first run (XDL8). Stub until S2: discards nothing.
+pub fn discard_unfinished_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
+    let _ = (dir, key_store);
+    Err(Error::StoreFirstRunUnproven)
+}
+
 /// Every later run.
 fn open(
     dir: &Path,
diff --git a/crates/meep-storage/tests/first_run.rs b/crates/meep-storage/tests/first_run.rs
index f520edb..5ab53bd 100644
--- a/crates/meep-storage/tests/first_run.rs
+++ b/crates/meep-storage/tests/first_run.rs
@@ -200,3 +200,125 @@ fn the_first_run_flushes_the_marker_before_the_store_and_its_removal_after() {
     assert!(last.iter().any(|n| n == STORE_FILE), "{flushes:?}");
     assert!(last.iter().any(|n| n == SLOTS_FILE), "{flushes:?}");
 }
+
+/// A store made by a real first run, with `records` saved and then `deleted` of them deleted, and
+/// its first-run marker put back afterwards, as a copy or a sync could. Its id.
+fn live_store_with_marker(
+    dir: &std::path::Path,
+    keys: &Keys,
+    records: usize,
+    deleted: usize,
+) -> meep_core::ids::StoreId {
+    use meep_core::ports::{Provenance, RecordStore};
+    let Started::Created { open, .. } = start(dir, keys, Recovery::NotGiven).unwrap() else {
+        panic!("the first start creates the store");
+    };
+    let store_id = open.store().header().unwrap().store_id;
+    let records_api = open.into_records(std::sync::Arc::new(clock())).unwrap();
+    records_api
+        .register_address(
+            meep_core::address::Address::parse("Alpha.Meep.Sample.Notes.Item").unwrap(),
+        )
+        .unwrap();
+    let mut saved = Vec::new();
+    for i in 0..records {
+        saved.push(
+            records_api
+                .save(
+                    "Alpha.Meep.Sample.Notes.Item",
+                    format!("synthetic {i}").into_bytes(),
+                    Provenance::Entered,
+                    vec![],
+                )
+                .unwrap()
+                .id,
+        );
+    }
+    for id in saved.iter().take(deleted) {
+        records_api.delete(*id, vec![]).unwrap();
+    }
+    drop(records_api);
+    std::fs::write(dir.join(CREATING_FILE), b"").unwrap();
+    store_id
+}
+
+/// XDL8 (break: no proof asked for before deleting; or records not counted): a first-run marker
+/// beside a store holding records deletes nothing. The start is refused, and every file and the
+/// keychain entry stay.
+#[test]
+fn a_marker_beside_a_store_with_records_deletes_nothing() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    let store_id = live_store_with_marker(dir.path(), &keys, 1, 0);
+    let before = names(dir.path());
+    assert_eq!(
+        start(dir.path(), &keys, Recovery::NotGiven).err(),
+        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
+    );
+    assert_eq!(names(dir.path()), before);
+    assert!(keys.get(&store_id).unwrap().is_some());
+}
+
+/// XDL8 (break: history past the first entry not checked): a store whose only record was deleted
+/// still has history, so it is not a first run either.
+#[test]
+fn a_marker_beside_a_store_with_history_deletes_nothing() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    live_store_with_marker(dir.path(), &keys, 1, 1);
+    let before = names(dir.path());
+    assert_eq!(
+        start(dir.path(), &keys, Recovery::NotGiven).err(),
+        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
+    );
+    assert_eq!(names(dir.path()), before);
+}
+
+/// XDL8 (break: a missing key taken as proof): with no key for the store on this computer (a store
+/// synced in from another one), nothing can be proven, so nothing is deleted.
+#[test]
+fn a_marker_with_no_key_on_this_computer_deletes_nothing() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    let store_id = made_store(dir.path(), &keys);
+    keys.delete(&store_id).unwrap();
+    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
+    let before = names(dir.path());
+    assert_eq!(
+        start(dir.path(), &keys, Recovery::NotGiven).err(),
+        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
+    );
+    assert_eq!(names(dir.path()), before);
+}
+
+/// XDL8: the owner's explicit "start over" removes an unproven first run, and the next start makes
+/// a new store.
+#[test]
+fn the_owner_can_discard_an_unproven_first_run() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    let old_id = live_store_with_marker(dir.path(), &keys, 1, 0);
+    meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys).unwrap();
+    assert!(keys.get(&old_id).unwrap().is_none());
+    let Started::Created { open, .. } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
+    else {
+        panic!("a new store is made");
+    };
+    assert_ne!(open.store().header().unwrap().store_id, old_id);
+}
+
+/// XDL8 (break: discard without its marker): the explicit discard refuses when there is no
+/// first-run marker, so it can never delete an ordinary store.
+#[test]
+fn discarding_without_a_marker_deletes_nothing() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    live_store_with_marker(dir.path(), &keys, 1, 0);
+    std::fs::remove_file(dir.path().join(CREATING_FILE)).unwrap();
+    let before = names(dir.path());
+    assert_eq!(
+        meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys),
+        Err(Error::NotFound)
+    );
+    assert_eq!(names(dir.path()), before);
+}
diff --git a/crates/meep-web/locales/en/foundation.ftl b/crates/meep-web/locales/en/foundation.ftl
index 1c44fdf..26551c6 100644
--- a/crates/meep-web/locales/en/foundation.ftl
+++ b/crates/meep-web/locales/en/foundation.ftl
@@ -9,6 +9,7 @@ store-wrong-key = That key does not open this store. Check it and try again.
 store-damaged-readonly = Some of your data could not be read. Meep has opened what it can, and you cannot make changes. You can make a rescue backup of what can be read.
 store-damaged-readonly-interim = Some of your data could not be read. Meep has opened what it can, and you cannot make changes.
 store-unreadable = Meep cannot read your data file. It has not been changed. Restore your latest owner backup into a new store.
+store-first-run-unproven = Meep found an unfinished first start beside your data, so it did not open or delete anything. Your data is unchanged.
 store-version-too-new = This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed.
 history-does-not-verify = Your history does not verify. The first entry that does not match is number { $seq }. The most likely causes are a software fault or the store being edited outside Meep.
 backup-not-encrypted-warning = This backup is not encrypted. Anyone who has the file can read everything in it. Keep it somewhere safe.
diff --git a/specs/002-foundation/contracts/diagnostic-codes.md b/specs/002-foundation/contracts/diagnostic-codes.md
index d830cb7..2aaece6 100644
--- a/specs/002-foundation/contracts/diagnostic-codes.md
+++ b/specs/002-foundation/contracts/diagnostic-codes.md
@@ -28,6 +28,7 @@ The registry of every diagnostic code the foundation can produce (ERR-01, NAMING
 | `E-STORE-KEY-REJECTED` | `StoreKeyRejected` | No key, a wrong key, or a file that is not a Meep store; SQLCipher cannot tell these apart, and telling them apart would reveal something about the file (FR-003) | `store-wrong-key` |
 | `E-STORE-MISSING` | `StoreMissing` | The store file to open does not exist | `store-unreadable` |
 | `E-STORE-EXISTS` | `StoreExists` | Create was asked to write where a store already exists, and refused so nothing is overwritten (programmer error) | `internal-error` |
+| `E-STORE-FIRST-RUN-UNPROVEN` | `StoreFirstRunUnproven` | A first-run marker beside a store that start-up cannot prove is an unfinished first run: no key on this computer, records, or history past its first entry; nothing is opened or deleted (XDL8) | `store-first-run-unproven` |
 | `E-STORE-OPEN-FAILED` | `StoreOpenFailed` | Creating or opening the store failed for another reason (permission, disk I/O, locked); carries a content-free `Cause` | `store-unreadable` |
 | `E-BUILD-TEST-FEATURES` | `TestBuildRefused` | A test-only cargo feature is compiled in (meep-storage `plaintext-test-store`, `in-memory-key-store` or `failpoints`; meep-core `testing` or `failpoints`) and the build is a release build or runs without `MEEP_ALLOW_TEST_FEATURES=1`, so no store is created or opened (FOUND-07 item 3, D13) | `internal-error` |
 | `E-STORE-TOO-NEW` | `StoreTooNew` | The store's `format_version`, or its `store.keys` layout, is newer than this Meep opens, so it is not opened and nothing in it is changed (T051, D24) | `store-version-too-new` |
diff --git a/specs/002-foundation/contracts/owner-messages.md b/specs/002-foundation/contracts/owner-messages.md
index 2d5e3d2..e98cf09 100644
--- a/specs/002-foundation/contracts/owner-messages.md
+++ b/specs/002-foundation/contracts/owner-messages.md
@@ -12,6 +12,7 @@ Every message the foundation shows or returns, with its Fluent message ID (R10,
 | `store-damaged-readonly` | Partly damaged store opened read-only (FR-028, FOUND-03) | "Some of your data could not be read. Meep has opened what it can, and you cannot make changes. You can make a rescue backup of what can be read." |
 | `store-damaged-readonly-interim` | The same, until the rescue backup exists (User Story 5): owner decision D75-A. Its text is `store-damaged-readonly` without its last sentence; User Story 5 goes back to `store-damaged-readonly` and removes this ID | "Some of your data could not be read. Meep has opened what it can, and you cannot make changes." |
 | `store-unreadable` | Nothing can be read (FR-028) | "Meep cannot read your data file. It has not been changed. Restore your latest owner backup into a new store." |
+| `store-first-run-unproven` | A first-run marker beside a store that start-up cannot prove is an unfinished first run, so nothing is opened or deleted (no-data-loss review XDL8) | "Meep found an unfinished first start beside your data, so it did not open or delete anything. Your data is unchanged." **Proposed, interim:** for the owner's D153 batch |
 | `store-version-too-new` | The store or its key-slot file was made by a newer version of Meep (T051, D24) | "This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed." |
 | `history-does-not-verify` | Chain check fails (FR-033) | "Your history does not verify. The first entry that does not match is number {seq}. The most likely causes are a software fault or the store being edited outside Meep." |
 | `backup-not-encrypted-warning` | Making an owner backup (FR-023, FOUND-02) | "This backup is not encrypted. Anyone who has the file can read everything in it. Keep it somewhere safe." |
````

- **S1.2** Commit S0.1 and S1.1 with the subject `First run: a marker deletes only a proven first run, tests first (002:T041; D26; no-data-loss review XDL8)`.
- **S1.3** First side: everything compiles; `discard_unfinished_first_run` is a stub that refuses. Exactly these tests fail, all in `first_run`: `a_marker_beside_a_store_with_history_deletes_nothing`, `a_marker_beside_a_store_with_records_deletes_nothing`, `a_marker_with_no_key_on_this_computer_deletes_nothing`, `discarding_without_a_marker_deletes_nothing` and `the_owner_can_discard_an_unproven_first_run`.

## S2. The proof and the explicit discard

- **S2.1** Apply:

````diff
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index dbee2c1..e5d3b5d 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -342,8 +342,65 @@ fn undo(dir: &Path, key_store: &dyn KeyStore, entry: Option<&StoreId>) {
     }
 }
 
-/// A first run stopped before the owner saw the recovery key: remove what it made (D26).
+/// A first run stopped before the owner saw the recovery key: remove what it made (D26), but only
+/// a store PROVEN to be that unfinished first run (`proven_first_run`). Anything less, for example
+/// a marker copied or synced back beside a live store, is `StoreFirstRunUnproven`, and nothing is
+/// opened or deleted (no-data-loss review XDL8). The owner may then discard it explicitly
+/// (`discard_unfinished_first_run`).
 fn clean_up_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
+    if !proven_first_run(dir, key_store) {
+        return Err(Error::StoreFirstRunUnproven);
+    }
+    remove_first_run(dir, key_store)
+}
+
+/// Whether the store beside a first-run marker is provably an unfinished first run, with nothing an
+/// owner could have saved: either nothing was made yet (no store file, no slot file and no side
+/// files), or this computer's keychain key opens it, read-only, and it holds no records and no log
+/// entry past its first. Any doubt (no key here, a slot file or store that does not read, records,
+/// history) is "not proven", because deleting is the one thing that cannot be undone.
+fn proven_first_run(dir: &Path, key_store: &dyn KeyStore) -> bool {
+    let present = |name: &str| dir.join(name).try_exists().unwrap_or(true);
+    if MADE_BY_A_FIRST_RUN.iter().all(|name| !present(name)) {
+        return true;
+    }
+    let Ok(Some(data_key)) = slots::unwrap_with_keychain(dir, key_store) else {
+        return false;
+    };
+    let Ok(db_key) = data_key.db_key() else {
+        return false;
+    };
+    let Ok(store) = Store::open_read_only(dir, &db_key) else {
+        return false;
+    };
+    let records = sql::query_row(store.conn(), "SELECT count(*) FROM records", [], |r| {
+        r.get::<_, i64>(0)
+    });
+    let head = log_store::head(store.conn()).map(|h| h.map(|h| h.seq));
+    // Every saved record also adds a log entry, so "no records" alone is backed by "no history".
+    let no_records = matches!(records, Ok(0));
+    let at_first_entry = matches!(head, Ok(None | Some(0)));
+    no_records && at_first_entry
+}
+
+/// The owner's explicit "start over" for a first-run marker that start-up could not prove was an
+/// unfinished first run (XDL8): remove the store, its side files, its slot file and its keychain
+/// entry, then the marker. It takes the store's lock, and it refuses unless the marker is there, so
+/// it never deletes a store that is not marked as a first run. Only the shell calls it, after the
+/// owner confirms.
+pub fn discard_unfinished_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
+    let _lock = match lock::acquire(dir) {
+        LockOutcome::Acquired(lock) => lock,
+        LockOutcome::Held | LockOutcome::CannotTell(_) => return Err(Error::StoreReadOnly),
+    };
+    if !exists(&dir.join(CREATING_FILE))? {
+        return Err(Error::NotFound);
+    }
+    remove_first_run(dir, key_store)
+}
+
+/// Remove what a first run made, keychain entry included, then the marker (D26).
+fn remove_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
     // The keychain entry is named by the store id, which only the slot file holds in the clear.
     if let Ok(found) = slots::read(dir) {
         key_store.delete(&found.store_id)?;
@@ -354,12 +411,6 @@ fn clean_up_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error>
     remove_durably(dir, &dir.join(CREATING_FILE))
 }
 
-/// The owner's explicit "start over" for an unproven first run (XDL8). Stub until S2: discards nothing.
-pub fn discard_unfinished_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
-    let _ = (dir, key_store);
-    Err(Error::StoreFirstRunUnproven)
-}
-
 /// Every later run.
 fn open(
     dir: &Path,
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 468ddd3..00c6b26 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -97,6 +97,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T039 [P] [US1] Write failing tests in `crates/meep-storage/tests/open_keys.rs`: a store refuses to open with no key and with a wrong key and reveals nothing about its contents, and opens with the normal key and with the recovery key (FR-001, FR-003, FR-004, SC-001, R2)
 - [x] T040 [P] [US1] Write a failing test in `crates/meep-storage/tests/file_unreadable.rs`: the raw bytes of the store file contain none of the synthetic content, and a copy of the file in another folder cannot be opened without the key (FR-001, R2)
 - [x] T041 [P] [US1] Write failing tests in `crates/meep-storage/tests/first_run.rs`: first run creates the store and returns a recovery key once; the recovery key is absent from every file Meep manages and from the keychain after display; the next start opens with no typing (FR-002, FR-003, R5, R7, FOUND-02)
+  - **Note 2026-12-08 (orchestrator, reversible):** a first-run marker now deletes only a store PROVEN to be an unfinished first run (no-data-loss review XDL8; owner direction with D155 and D156): nothing was made yet, or this computer's keychain key opens the store, read-only, and it holds no records and no log entry past its first. Anything else (a marker copied or synced back beside a live store, no key on this computer, records or history) is refused with `StoreFirstRunUnproven` (`store-first-run-unproven`, interim text Proposed for the owner's D153 batch), and nothing is opened or deleted. The owner's explicit "start over" is `startup::discard_unfinished_first_run`, which takes the lock and refuses unless the marker is there.
 - [x] T042 [P] [US1] Write failing tests in `crates/meep-storage/tests/lost_keys.rs`: with the normal key missing the recovery key opens the store; with both missing the store stays closed with the `store-lost-both-keys` message and no bypass of any kind exists (FR-004, R7)
 - [x] T043 [P] [US1] Write failing tests in `crates/meep-storage/tests/key_hierarchy.rs`: HKDF labels (`meep/db-key/v1`, `meep/record-wrap/v1`, `meep/recovery-wrap/v1`) give distinct keys, derivation is deterministic, secrets are zeroized on drop and never appear in `Debug`, logs or messages (FR-005, principle 15, PLAN-15)
 - [x] T044 [P] [US1] Write failing tests in `crates/meep-storage/tests/store_header.rs` for data-model.md store_header.store_id, store_header.account_id, store_header.format_version, store_header.created_at, and key_slots.wrapped_data_key, key_slots.wrap_nonce: formats, a fresh nonce on every wrap, a format version newer than supported is refused (FR-007, R7, R9)
````

- **S2.2** Commit with the subject `First run: a marker deletes only a proven first run (002:T041; D26; no-data-loss review XDL8)`.
- **S2.3** Second side: `cargo test -p meep-storage --features in-memory-key-store --test first_run` gives 13 passed.

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-backup/src/writer.rs crates/meep-core/src/errors.rs crates/meep-core/src/messages.rs crates/meep-core/tests/errors.rs crates/meep-core/tests/messages.rs crates/meep-storage/src/startup.rs crates/meep-storage/tests/first_run.rs crates/meep-web/locales/en/foundation.ftl docs/directives/Meep-Directive-ORC_2026-12-08_1130-CT.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/contracts/owner-messages.md specs/002-foundation/tasks.md " ]
[ -z "$(git diff origin/main...HEAD -- Cargo.toml Cargo.lock '*/Cargo.toml')" ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 496 --workspace
run 166 -p meep-core --features testing
run 71 -p meep-backup
run 202 -p meep-storage --features plaintext-test-store
run 234 -p meep-storage --features in-memory-key-store
run 207 -p meep-storage --features failpoints
run 13 -p meep-storage --features in-memory-key-store --test first_run
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
bash .github/scripts/check-unsound-offset.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

The counts are for Windows, on `213f2a4`. After #139 and the no-silent-skip PR merge, the branch is updated and the counts move by their tests; CI's own counts are the check then.

**Clauses and fail-side breaks (each applied alone and run mechanically; each test must compile and fail):**

| # | Clause | Break | Must fail |
|---|---|---|---|
| F1 | A marker never deletes a store without proof | the proof skipped | `a_marker_beside_a_store_with_records_deletes_nothing` |
| F2 | No records (backed by: no history) | both clauses always true | same |
| F3 | No history past the first entry | that clause always true | `a_marker_beside_a_store_with_history_deletes_nothing` |
| F4 | A missing key is not proof | "no key" taken as proof | `a_marker_with_no_key_on_this_computer_deletes_nothing` |
| F5 | The explicit discard needs the marker | the marker check removed | `discarding_without_a_marker_deletes_nothing` |

F2 removes both clauses because every saved record also adds a log entry, so "no records" alone is always backed by "no history"; stated rather than hidden.

## S4. Finish

Push, then open a draft PR titled `First run: a first-run marker deletes only a proven first run (002:T041; D26; no-data-loss review XDL8)`. The body gives:
- the defect;
- the proof's clauses;
- the clause and break table;
- the interim message, marked Proposed;
- the merge order (D166).

Wait for CI. Don't mark it ready or merge.
