# Meep-Directive-ORC_2026-12-05_2348-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-startup-verify` from `origin/main`. Wave 6c of spec 002 (Phase 6, User Story 4): the start-up check (closes T076, T079 and T080). |
| Expected base | `origin/main` with PR #104 (wave 6a, directive `Meep-Directive-ORC_2026-12-05_2156-CT`), D71 (directive `Meep-Directive-ORC_2026-12-05_2323-CT`) and wave 6b (directive `Meep-Directive-ORC_2026-12-05_2349-CT`) merged, or a later `main` that contains all three. The dry run used `b37b859` (`main` after #103), with #104 at `46b1a91`, D71's patches and 6b's patches applied. **Start only after 6b has merged:** 6b makes `verify` read the chain and its head inside one savepoint, and this wave's start-up path relies on that. Check F1 to F7 first; stop if any is false. |
| Supersedes | Earlier text of this file (reworked 2026-12-06 for D75-A, D76-B and the TPM's check-before-any-write requirement). The plan and owner questions are in the draft `Meep-Directive-ORC_2026-12-05_2329-CT`. |
| Not in this directive | Wave 6d (T072, T081, the D74-B raw-connection hook); the rescue backup and its offer (User Story 5). |
| Standard | STD-02 |

**Owner confirmation (2026-12-05 and 2026-12-06):**
- **D72-A:** until User Story 5, a store whose history does not verify, or whose data cannot be read, opens read-only with the matching message.
- **D75-A:** until User Story 5, unreadable data shows the approved `store-damaged-readonly` text (D29) without its last sentence, "You can make a rescue backup of what can be read." The approved text stays in the catalogue unchanged. An interim ID, `store-damaged-readonly-interim`, carries the shortened text. User Story 5 goes back to `store-damaged-readonly` and removes the interim ID.
- **D76-B:** once the start-up check fails, the store is kept on a SQLite read-only connection, so it cannot write or fold its log in when it closes (FR-029).
- **D77-A:** "byte-identical" leaves out `store.db-shm`, SQLite's index of the write-ahead file. It holds no data and may change, but it keeps its length. The store file, its write-ahead file and the key files stay byte-identical.
- **D78-A:** when the recovery key opens a store that fails the check, Meep stores no fresh keychain key and leaves the key slots in `store.keys` as they were. FR-029 takes precedence over FR-004.
- **D89-A:** in that case the owner sees the approved `store-recovered-key-not-stored` text unchanged, together with the damaged-store warning. No new message ID.
- **Earlier, unchanged:** FR-013, FR-024, FR-028, FR-033, FR-034, SC-013, FOUND-03, FOUND-04, D29 (message texts), D66-A and D67-A (what `verify` reports), D71-A, and principle 26.

**Settled by the orchestrator (technical, reversible):**
- **The TPM's technical requirement (A5 pre-send check):** the start-up check runs before anything can write or checkpoint. D71-A's checkpoint retry at open runs only after the check passes.
- **The check runs first, on a read-only connection.** `startup::open` (keychain or recovery key), after the lock, opens the store with the new `Store::open_read_only`. That proves the key as `open` does, but no read-write connection is ever made. It then runs the check.
  - A store that passes is dropped and opened again with `Store::open`, read-write. Only then does D71-A's checkpoint retry in `Records::with_lock` run.
  - A store that fails keeps its read-only connection, and `into_records` gives an `Access::ReadOnly` record store.
  - A first run has nothing to check.
- **What the check is.** SQLite's checks first: `PRAGMA cipher_integrity_check` must return no rows (research.md, T028), and `PRAGMA quick_check` must return `ok`. Then `log_store::verify`.
  - Any failed query counts as unreadable data.
  - SQLite's checks come first, so unreadable data is never reported as a broken history (FR-033).
- **Side files.** A read-only connection may create `store.db-wal` or `store.db-shm` where none existed. The store records which ones it created and removes them once its connection has closed. It does this through a field that drops after the connection, so no `unsafe` is needed.
- **Fact (tested 2026-12-06).** A read-only connection reads a pending write-ahead file without folding it in or changing it. It does rewrite SQLite's index of that file, `store.db-shm`, in place, at the same length. That file holds no data, and SQLite rebuilds it from the log. Per D77-A, the tests compare every file except `store.db-shm` byte for byte: the store file, the write-ahead file, the key slots and the lock. For `store.db-shm` they compare only its length.
- **How the result is carried.** `OpenStore` gains a private `health` (Sound, HistoryBroken with `first_seq`, or Unreadable) and one public method, `warnings()`. `Started` and `Started::message` are unchanged: how the store was opened and what the check found are separate facts.
- **The warnings.**
  - A history that does not verify gives `history-does-not-verify` with `seq`, then `store-read-only`.
  - Unreadable data gives `store-damaged-readonly-interim` alone (D75-A). Its text already says the store is read-only.
- **No marker after a hard stop.** The lock is the operating system's (FR-024) and goes with the process. `store.creating` exists only during a first run (D26). So a start after a kill needs nothing cleared (FR-034).
- **The recovery-key path (D78-A).** A store that passes the check gets its fresh keychain key, as before (FR-004, D27-A). A store that fails it returns `Started::Recovered { keychain_key_stored: false }` before any key is stored or any slot rewritten, so `store.keys` stays as it was. The owner then sees `store-recovered-key-not-stored`, and is asked for the recovery key again next time.
- **Tests.**
  - `startup_check.rs` runs on stores laid out as a first run leaves them, tampered with outside Meep through a raw connection (`support::keyed`). It covers:
    - a sound store;
    - an edited entry;
    - a damaged page;
    - the recovery-key path;
    - a cut tail;
    - a failed store left byte for byte as it was;
    - a cut log with a pending write-ahead file that is checked before anything writes.
  - `crash/unexpected_stop.rs` kills the crash child inside a save, after a commit, and with the history edited before the restart.
  - The message-catalogue tests check the interim text against the approved one.
  - The D74-B raw-connection hook is not needed here; it stays with 6d.

**How to apply the steps.** Each code step is one patch.
1. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository.
2. Run `git apply --check <file>` from the repository root.
3. If it passes, run `git apply <file>`. If `--check` fails, stop and report; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name. `Cargo.lock` and every `Cargo.toml` stay unchanged.
- Don't change the text of any approved message (D29). This wave adds one ID; it changes none.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.
- PL-57: never pass a literal byte array to a key parameter, in tests or code.
- Nothing in `startup.rs` or `store.rs` logs.

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 6a, D71 and 6b: `docs/directives/Meep-Directive-ORC_2026-12-05_2156-CT.md`, `docs/directives/Meep-Directive-ORC_2026-12-05_2323-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-05_2349-CT.md` all exist, and `crates/meep-storage/src/log_store.rs` has `SAVEPOINT verify_chain` and the line `pub fn verify(conn: &Connection) -> Result<u64, Error> {`.
- F2. Neither `crates/meep-storage/tests/startup_check.rs` nor `crates/meep-storage/tests/crash/unexpected_stop.rs` exists.
- F3. `crates/meep-storage/src/startup.rs` has no `fn warnings(` and no `enum Health`; `crates/meep-storage/src/store.rs` has no `fn open_read_only(`.
- F4. `crates/meep-storage/tests/crash/main.rs` has the line `mod save;` once and no `mod unexpected_stop;`.
- F5. `crates/meep-core/src/messages.rs` has `StoreDamagedReadonly => "store-damaged-readonly",` once and no `store-damaged-readonly-interim`. `crates/meep-core/tests/messages.rs` has `assert_eq!(MessageId::ALL.len(), 37);` once.
- F6. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T076 [US4]`, `- [ ] T079 [US4]`, `- [ ] T080 [US4]`.
- F7. `specs/002-foundation/spec.md` has the line `### Session 2026-12-05` once and no line `### Session 2026-12-06`.

---

## S0. Record

- **S0.1** Create branch `feat/002-startup-verify` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2348-CT.md`.

## S1. Tests first (T076; T079 and T080's tests; D75-A's message test)

- **S1.1** Apply this patch. It adds:
  - `crates/meep-storage/tests/startup_check.rs` and `crates/meep-storage/tests/crash/unexpected_stop.rs`, and registers the crash module;
  - the interim message test, with its ID in `MessageId`, so the tests build;
  - a stub `OpenStore::warnings` that returns nothing.

  The new tests then fail for the right reason.

````diff
diff --git a/crates/meep-core/src/messages.rs b/crates/meep-core/src/messages.rs
index 9244ece..3405fad 100644
--- a/crates/meep-core/src/messages.rs
+++ b/crates/meep-core/src/messages.rs
@@ -29,6 +29,7 @@ messages! {
     StoreLostBothKeys => "store-lost-both-keys",
     StoreWrongKey => "store-wrong-key",
     StoreDamagedReadonly => "store-damaged-readonly",
+    StoreDamagedReadonlyInterim => "store-damaged-readonly-interim",
     StoreUnreadable => "store-unreadable",
     StoreVersionTooNew => "store-version-too-new",
     HistoryDoesNotVerify => "history-does-not-verify",
diff --git a/crates/meep-core/tests/messages.rs b/crates/meep-core/tests/messages.rs
index fae5849..4145217 100644
--- a/crates/meep-core/tests/messages.rs
+++ b/crates/meep-core/tests/messages.rs
@@ -47,7 +47,7 @@ fn message_ids_are_lowercase_hyphenated_and_unique() {
         );
         assert!(seen.insert(id), "duplicate {id}");
     }
-    assert_eq!(MessageId::ALL.len(), 37);
+    assert_eq!(MessageId::ALL.len(), 38);
 }
 
 #[test]
@@ -67,6 +67,24 @@ fn the_two_owner_specified_texts_are_exact() {
 fn history_and_damage_are_different_messages() {
     let c = catalog();
     assert_ne!(c["history-does-not-verify"], c["store-damaged-readonly"]);
+    assert_ne!(
+        c["history-does-not-verify"],
+        c["store-damaged-readonly-interim"]
+    );
+}
+
+/// D75-A: until the rescue backup exists (User Story 5), the damaged-store message is the approved
+/// text (D29) without its last sentence, which offers that backup.
+#[test]
+fn the_interim_damage_message_is_the_approved_text_without_the_rescue_offer() {
+    let c = catalog();
+    let offer = " You can make a rescue backup of what can be read.";
+    let full = &c["store-damaged-readonly"];
+    assert!(full.ends_with(offer), "{full}");
+    assert_eq!(
+        c["store-damaged-readonly-interim"],
+        full[..full.len() - offer.len()]
+    );
 }
 
 #[test]
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index a3ed5ce..2dd1a85 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -71,6 +71,11 @@ impl OpenStore {
         })
     }
 
+    /// The owner's warnings from the start-up check (T080). Not yet: wave 6c's S2 adds the check.
+    pub fn warnings(&self) -> Vec<OwnerMessage> {
+        Vec::new()
+    }
+
     pub fn store(&self) -> &Store {
         &self.store
     }
diff --git a/crates/meep-storage/tests/crash/main.rs b/crates/meep-storage/tests/crash/main.rs
index 112e1ad..bdd8318 100644
--- a/crates/meep-storage/tests/crash/main.rs
+++ b/crates/meep-storage/tests/crash/main.rs
@@ -11,6 +11,7 @@ mod support;
 mod apply;
 mod delete;
 mod save;
+mod unexpected_stop;
 
 use meep_storage::store::Store;
 use support::{HeldStore, child_exit, key, run_child, temp_store};
diff --git a/crates/meep-storage/tests/crash/unexpected_stop.rs b/crates/meep-storage/tests/crash/unexpected_stop.rs
new file mode 100644
index 0000000..403f424
--- /dev/null
+++ b/crates/meep-storage/tests/crash/unexpected_stop.rs
@@ -0,0 +1,152 @@
+//! Crash and restart (spec 002 T076; FR-034, SC-013, FOUND-04, owner decision D72-A). A child
+//! process is killed while it has the store open; the next start finds nothing to clear, checks
+//! the store's pages and its history, and opens it normally. When the history was edited outside
+//! Meep before that start, the damaged path applies: the store opens read-only with its warning.
+//! Every key is drawn at random (PL-57).
+#![allow(clippy::panic)]
+
+use super::support::{self, child_exit};
+use meep_core::address::Address;
+use meep_core::errors::Error;
+use meep_core::ids::StoreId;
+use meep_core::messages::MessageId;
+use meep_core::ports::{Provenance, RecordStore};
+use meep_storage::keychain::{KeyStore, KeychainKey};
+use meep_storage::keys::DataKey;
+use meep_storage::recovery::RecoveryKey;
+use meep_storage::slots;
+use meep_storage::startup::{self, OpenStore, Recovery, Started};
+use meep_storage::store::Store;
+use std::path::Path;
+use std::sync::Arc;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+
+/// The keychain of this test: one key for one store.
+struct OneKey {
+    store_id: StoreId,
+    key: [u8; 32],
+}
+
+impl KeyStore for OneKey {
+    fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
+        Ok((*store_id == self.store_id).then(|| KeychainKey::from_bytes(self.key)))
+    }
+
+    fn set(&self, _: &StoreId, _: &KeychainKey) -> Result<(), Error> {
+        Ok(())
+    }
+
+    fn delete(&self, _: &StoreId) -> Result<(), Error> {
+        Ok(())
+    }
+}
+
+/// A store laid out as a first run leaves it, under the data key of 32 random `fill` bytes, which
+/// the crash child's record operations use too.
+fn first_run_store() -> (tempfile::TempDir, u8, OneKey) {
+    let dir = tempfile::tempdir().unwrap();
+    let fill: u8 = rand::random();
+    let data_key = DataKey::from_bytes([fill; 32]);
+    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &support::clock()).unwrap();
+    let store_id = store.header().unwrap().store_id;
+    drop(store);
+    let keychain: [u8; 32] = rand::random();
+    slots::create(
+        dir.path(),
+        &store_id,
+        &data_key,
+        &KeychainKey::from_bytes(keychain),
+        &RecoveryKey::from_bytes(rand::random()),
+        &support::clock(),
+    )
+    .unwrap();
+    (
+        dir,
+        fill,
+        OneKey {
+            store_id,
+            key: keychain,
+        },
+    )
+}
+
+fn start(dir: &Path, keys: &OneKey) -> OpenStore {
+    match startup::start(dir, keys, Recovery::NotGiven, &support::clock()).unwrap() {
+        Started::Opened(open) => open,
+        _ => panic!("a later run opens with the key on this computer"),
+    }
+}
+
+fn saves(open: OpenStore) -> Result<usize, Error> {
+    let records = open.into_records(Arc::new(support::clock())).unwrap();
+    records.register_address(Address::parse(NOTES).unwrap())?;
+    let before = records.list(None).len();
+    records.save(
+        NOTES,
+        b"after the restart".to_vec(),
+        Provenance::Entered,
+        vec![],
+    )?;
+    Ok(before)
+}
+
+/// FR-034, SC-013: killed inside a save, the next start needs nothing cleared and opens normally;
+/// the unfinished save left nothing.
+#[test]
+fn a_start_after_a_kill_inside_a_save_opens_normally() {
+    let (dir, fill, keys) = first_run_store();
+    assert_eq!(
+        support::run_child("save", dir.path(), fill, "save.after_log=terminate"),
+        child_exit::TERMINATED
+    );
+    let open = start(dir.path(), &keys);
+    assert!(open.warnings().is_empty());
+    assert_eq!(saves(open), Ok(0));
+}
+
+/// FR-034, FOUND-04: killed with the store open after a save committed, the next start opens
+/// normally and the committed record is there.
+#[test]
+fn a_start_after_a_kill_after_a_commit_opens_normally() {
+    let (dir, fill, keys) = first_run_store();
+    assert_eq!(
+        support::run_child("save", dir.path(), fill, ""),
+        child_exit::OK
+    );
+    assert_eq!(
+        support::run_child("save", dir.path(), fill, "save.after_log=terminate"),
+        child_exit::TERMINATED
+    );
+    let open = start(dir.path(), &keys);
+    assert!(open.warnings().is_empty());
+    assert_eq!(saves(open), Ok(1));
+}
+
+/// T076, D72-A: when the history was edited outside Meep before the restart, the damaged path
+/// applies: read-only, with the history warning.
+#[test]
+fn a_start_after_a_kill_with_an_edited_history_opens_read_only() {
+    let (dir, fill, keys) = first_run_store();
+    assert_eq!(
+        support::run_child("save", dir.path(), fill, ""),
+        child_exit::OK
+    );
+    assert_eq!(
+        support::run_child("save", dir.path(), fill, "save.after_log=terminate"),
+        child_exit::TERMINATED
+    );
+    let raw = support::keyed(dir.path(), &[fill; 32]);
+    raw.execute_batch("DROP TRIGGER change_log_no_update;")
+        .unwrap();
+    raw.execute("UPDATE change_log SET ts = ts || ' ' WHERE seq = 1", [])
+        .unwrap();
+    drop(raw);
+    let open = start(dir.path(), &keys);
+    let ids: Vec<MessageId> = open.warnings().iter().map(|m| m.id).collect();
+    assert_eq!(
+        ids,
+        [MessageId::HistoryDoesNotVerify, MessageId::StoreReadOnly]
+    );
+    assert_eq!(saves(open), Err(Error::StoreReadOnly));
+}
diff --git a/crates/meep-storage/tests/startup_check.rs b/crates/meep-storage/tests/startup_check.rs
new file mode 100644
index 0000000..9129e14
--- /dev/null
+++ b/crates/meep-storage/tests/startup_check.rs
@@ -0,0 +1,275 @@
+//! The start-up check (spec 002 T079, T080; FR-013, FR-028, FR-033, FR-034, FOUND-03, FOUND-04,
+//! owner decision D72-A). A later run checks the store's pages and then its history before handing
+//! it over. A sound store opens read-write with no warning. A history that does not verify opens
+//! read-only and names its first broken entry; unreadable data opens read-only with its own,
+//! different message. The tampering is done outside Meep, through a raw connection keyed as the
+//! test's synthetic store is.
+#![cfg(feature = "in-memory-key-store")]
+#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
+
+mod support;
+
+use meep_core::address::Address;
+use meep_core::errors::Error;
+use meep_core::messages::{MessageId, OwnerMessage};
+use meep_core::ports::{Provenance, RecordStore};
+use meep_storage::records::Records;
+use meep_storage::recovery::RecoveryKey;
+use meep_storage::startup::{OpenStore, Recovery, Started};
+use sha2::{Digest, Sha256};
+use std::path::Path;
+use std::sync::Arc;
+use support::startup_kit::*;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+
+/// A store as a first run leaves it, holding `n` saved records.
+fn store_with(dir: &Path, keys: &Keys, n: usize) {
+    made_store(dir, keys);
+    let records = records(open_store(start(dir, keys, Recovery::NotGiven).unwrap()));
+    for i in 0..n {
+        let content = format!("synthetic record {i} {}", "x".repeat(900)).into_bytes();
+        records
+            .save(NOTES, content, Provenance::Entered, vec![])
+            .unwrap();
+    }
+}
+
+fn records(open: OpenStore) -> Records {
+    let records = open.into_records(Arc::new(support::clock())).unwrap();
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    records
+}
+
+fn try_save(records: &Records) -> Result<(), Error> {
+    records
+        .save(
+            NOTES,
+            b"after the start".to_vec(),
+            Provenance::Entered,
+            vec![],
+        )
+        .map(|_| ())
+}
+
+/// Change one stored log entry outside Meep, as a hand edit would: the append-only triggers go
+/// first.
+fn edit_history(dir: &Path, seq: i64) {
+    let raw = support::keyed(dir, &DATA_KEY);
+    raw.execute_batch("DROP TRIGGER change_log_no_update; DROP TRIGGER change_log_no_delete;")
+        .unwrap();
+    raw.execute(
+        "UPDATE change_log SET kind = 'record_updated' WHERE seq = ?1",
+        [seq],
+    )
+    .unwrap();
+}
+
+/// Flip one byte in the store file's last page, with every pending log folded in first.
+fn damage_last_page(dir: &Path) {
+    let raw = support::keyed(dir, &DATA_KEY);
+    raw.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
+        .unwrap();
+    drop(raw);
+    let path = dir.join("store.db");
+    let mut bytes = std::fs::read(&path).unwrap();
+    let at = bytes.len() - 4096 + 200;
+    bytes[at] ^= 0xff;
+    std::fs::write(&path, bytes).unwrap();
+}
+
+/// The store folder as D77-A compares it: every file but SQLite's shared-memory index
+/// (`store.db-shm`) by name, length and SHA-256, so a changed file is named; and that index's
+/// length alone, because it holds no data and SQLite rewrites it in place.
+type Unchanged = (Vec<(String, usize, String)>, Option<usize>);
+
+fn unchanged(dir: &Path) -> Unchanged {
+    let mut data = Vec::new();
+    let mut shm = None;
+    for (path, bytes) in files(dir) {
+        let name = path.file_name().unwrap().to_string_lossy().into_owned();
+        if name == "store.db-shm" {
+            shm = Some(bytes.len());
+        } else {
+            let digest = data_encoding::HEXLOWER.encode(&Sha256::digest(&bytes));
+            data.push((name, bytes.len(), digest));
+        }
+    }
+    (data, shm)
+}
+
+fn read_only(open: OpenStore) {
+    assert_eq!(try_save(&records(open)), Err(Error::StoreReadOnly));
+}
+
+fn history_broken(seq: u64) -> Vec<OwnerMessage> {
+    vec![
+        OwnerMessage {
+            id: MessageId::HistoryDoesNotVerify,
+            args: vec![("seq", seq.to_string())],
+        },
+        OwnerMessage {
+            id: MessageId::StoreReadOnly,
+            args: Vec::new(),
+        },
+    ]
+}
+
+/// FR-034, T079: a sound store opens read-write with no warning.
+#[test]
+fn a_sound_store_opens_read_write_with_no_warning() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    store_with(dir.path(), &keys, 3);
+    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
+    assert!(matches!(started, Started::Opened(_)));
+    let open = open_store(started);
+    assert!(open.warnings().is_empty());
+    assert_eq!(try_save(&records(open)), Ok(()));
+}
+
+/// T080, FR-033, D72-A: an edited entry opens the store read-only and names that entry.
+#[test]
+fn an_edited_history_opens_read_only_naming_the_first_broken_entry() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    store_with(dir.path(), &keys, 3);
+    edit_history(dir.path(), 2);
+    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
+    assert_eq!(open.warnings(), history_broken(2));
+    read_only(open);
+}
+
+/// T080, FR-028, FR-033, D72-A: a page that does not read opens the store read-only with the
+/// unreadable-data message, which differs from the history message.
+#[test]
+fn a_damaged_page_opens_read_only_as_unreadable_data() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    store_with(dir.path(), &keys, 30);
+    damage_last_page(dir.path());
+    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
+    let warnings = open.warnings();
+    assert_eq!(
+        warnings,
+        vec![OwnerMessage {
+            id: MessageId::StoreDamagedReadonlyInterim,
+            args: Vec::new(),
+        }]
+    );
+    assert!(
+        warnings
+            .iter()
+            .all(|m| m.id != MessageId::HistoryDoesNotVerify)
+    );
+    read_only(open);
+}
+
+/// T079, D78-A, D89-A: a store opened with the recovery key is checked too. When it fails the
+/// check, no fresh keychain key is stored, its key slots in `store.keys` stay as they were (FR-029
+/// takes precedence over FR-004), and the owner is told so with the approved message.
+#[test]
+fn a_store_opened_with_the_recovery_key_is_checked_too() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    store_with(dir.path(), &keys, 2);
+    edit_history(dir.path(), 1);
+    let slots_before = std::fs::read(dir.path().join("store.keys")).unwrap();
+    let lost = Keys::new();
+    let recovery_key = RecoveryKey::from_bytes(RECOVERY_KEY);
+    let started = start(dir.path(), &lost, Recovery::Key(&recovery_key)).unwrap();
+    assert!(matches!(
+        started,
+        Started::Recovered {
+            keychain_key_stored: false,
+            ..
+        }
+    ));
+    assert_eq!(lost.sets.get(), 0);
+    assert_eq!(
+        std::fs::read(dir.path().join("store.keys")).unwrap(),
+        slots_before
+    );
+    // D89-A: the approved `store-recovered-key-not-stored` text, unchanged, with no new ID.
+    assert_eq!(
+        started.message().map(|m| m.id),
+        Some(MessageId::StoreRecoveredKeyNotStored)
+    );
+    let open = open_store(started);
+    assert_eq!(open.warnings(), history_broken(1));
+    read_only(open);
+}
+
+/// SC-003, D66-A: a history cut short at its end is caught at start-up too.
+#[test]
+fn a_history_cut_short_opens_read_only() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    store_with(dir.path(), &keys, 2);
+    let raw = support::keyed(dir.path(), &DATA_KEY);
+    raw.execute_batch("DROP TRIGGER change_log_no_delete;")
+        .unwrap();
+    raw.execute("DELETE FROM change_log WHERE seq = 2", [])
+        .unwrap();
+    drop(raw);
+    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
+    assert_eq!(open.warnings(), history_broken(2));
+    read_only(open);
+}
+
+/// FR-029, D76-B, D77-A: a store that fails the check is opened on a read-only connection only, so
+/// its files are byte for byte the same after the start, its reads and its close.
+#[test]
+fn a_store_that_fails_the_check_is_left_byte_for_byte_as_it_was() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    store_with(dir.path(), &keys, 3);
+    edit_history(dir.path(), 2);
+    let before = unchanged(dir.path());
+    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
+    assert_eq!(open.warnings(), history_broken(2));
+    let records = records(open);
+    assert_eq!(records.list(None).len(), 3);
+    drop(records);
+    assert_eq!(unchanged(dir.path()), before);
+}
+
+/// T079, D71-A, D76-B, D77-A: the check runs before anything can write, so a store whose log was
+/// cut short, with a log still pending in its write-ahead file, is not folded in or changed: it
+/// opens read-only, and the store file, its write-ahead file, its key slots and its lock stay byte
+/// for byte as they were.
+#[test]
+fn a_cut_log_with_a_pending_write_ahead_file_is_checked_before_anything_writes() {
+    let made = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    store_with(made.path(), &keys, 3);
+    // A reader keeps the log from being folded in while the history is cut outside Meep.
+    let reader = support::keyed(made.path(), &DATA_KEY);
+    reader
+        .execute_batch("BEGIN; SELECT count(*) FROM change_log;")
+        .unwrap();
+    let raw = support::keyed(made.path(), &DATA_KEY);
+    raw.execute_batch("DROP TRIGGER change_log_no_delete;")
+        .unwrap();
+    raw.execute("DELETE FROM change_log WHERE seq = 3", [])
+        .unwrap();
+    // The folder as a hard stop would leave it: the store, its pending log and its index.
+    let dir = tempfile::tempdir().unwrap();
+    for (path, bytes) in files(made.path()) {
+        std::fs::write(dir.path().join(path.file_name().unwrap()), bytes).unwrap();
+    }
+    drop(raw);
+    drop(reader);
+    assert!(dir.path().join("store.db-wal").exists());
+    let before = unchanged(dir.path());
+    assert!(before.1.is_some());
+    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
+    assert_eq!(open.warnings(), history_broken(3));
+    read_only(open);
+    // Fact (this test, 2026-12-06): a read-only connection reads a pending write-ahead file
+    // without folding it in or changing it, but rewrites SQLite's index of it, `store.db-shm`, in
+    // place (same length). That file holds no data; SQLite rebuilds it from the log (D77-A).
+    assert_eq!(unchanged(dir.path()), before);
+}
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Start-up: check tests first (002:T076, T079, T080; D72-A, D75-A, D76-B)`. No trailers.
- **S1.3** First side. Use `cargo test --no-fail-fast` so every target runs. Report each result line.
  - `-p meep-storage --features in-memory-key-store --test startup_check`: 1 passed, 6 failed. Only `a_sound_store_opens_read_write_with_no_warning` passes. `a_store_opened_with_the_recovery_key_is_checked_too` fails at its `keychain_key_stored: false` match, because the stub stores a fresh key; each other test fails at its warnings assertion, which finds no warning.
  - `-p meep-storage --features failpoints --test crash`: 17 passed, 1 failed (`unexpected_stop::a_start_after_a_kill_with_an_edited_history_opens_read_only`).
  - `-p meep-core --test messages`: 7 passed, 3 failed (`the_catalog_has_exactly_the_ids_in_the_code`, `history_and_damage_are_different_messages`, `the_interim_damage_message_is_the_approved_text_without_the_rescue_offer`). The catalogue has no interim text yet.
  - `-p meep-web --test i18n`: 0 passed, 2 failed (`every_foundation_message_renders_as_its_catalog_text`, `rendered_text_is_exact_and_values_are_isolated`), for the same reason.

## S2. The check (T079, T080; FR-028, FR-029, FR-033, FR-034, D72-A, D75-A, D76-B)

- **S2.1** Apply this patch. It adds:
  - `Store::open_read_only` and its side-file cleanup;
  - the start-up check on the read-only connection before any read-write open;
  - the health an `OpenStore` carries, and `warnings()`;
  - the read-only record store for a store that did not pass;
  - the interim text in `foundation.ftl`;
  - its row in `contracts/owner-messages.md`.

````diff
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index 2dd1a85..d6bb46e 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -14,14 +14,23 @@
 //! owner saw the recovery key, so it removes what that run made, keychain entry included, and
 //! starts again (owner decision D26). Nothing here logs, prints or formats text; owner messages
 //! are message IDs (PLAN-26).
+//!
+//! Every later run checks the store before handing it over (T079, FR-034, FOUND-04): SQLite's page
+//! and structure checks, then the history chain (`verify`, FR-013). A store that passes both opens
+//! read-write. One whose history does not verify, or whose data cannot be read, opens read-only
+//! with the matching warning (T080, FR-033, owner decision D72-A); the rescue backup of User
+//! Story 5 is offered there later. Nothing is left to clear after a hard stop: the lock is the
+//! operating system's and goes with the process (FR-034).
 
 use crate::keychain::{KeyStore, KeychainKey};
 use crate::keys::{DataKey, Subkey};
 use crate::lock::{self, LockOutcome, StoreLock};
+use crate::log_store;
 use crate::records::{Access, Records};
 use crate::recovery::RecoveryKey;
 use crate::slots::{self, Method};
-use crate::store::{self, Store};
+use crate::sql;
+use crate::store::{self, DbKey, Store};
 use meep_core::clock::Clock;
 use meep_core::errors::{Cause, Error};
 use meep_core::ids::StoreId;
@@ -60,6 +69,18 @@ pub struct OpenStore {
     store: Store,
     record_wrap: Subkey,
     lock: StoreLock,
+    health: Health,
+}
+
+/// What the start-up check found (T079, T080).
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+enum Health {
+    /// Every page reads and the history verifies: the store opens read-write.
+    Sound,
+    /// The history does not verify from entry `first_seq` (FR-033, D67-A).
+    HistoryBroken { first_seq: u64 },
+    /// Some data cannot be read (FR-028, FR-033).
+    Unreadable,
 }
 
 impl OpenStore {
@@ -68,27 +89,45 @@ impl OpenStore {
             store,
             record_wrap: data_key.record_wrap_subkey()?,
             lock,
+            health: Health::Sound,
         })
     }
 
-    /// The owner's warnings from the start-up check (T080). Not yet: wave 6c's S2 adds the check.
+    /// The owner's warnings from the start-up check, empty for a sound store (T080, FR-033). A
+    /// history that does not verify names its first broken entry and says the store is read-only;
+    /// unreadable data has its own message, which says so itself (D72-A, PLAN-26).
     pub fn warnings(&self) -> Vec<OwnerMessage> {
-        Vec::new()
+        let message = |id| OwnerMessage {
+            id,
+            args: Vec::new(),
+        };
+        match self.health {
+            Health::Sound => Vec::new(),
+            Health::HistoryBroken { first_seq } => vec![
+                OwnerMessage {
+                    id: MessageId::HistoryDoesNotVerify,
+                    args: vec![("seq", first_seq.to_string())],
+                },
+                message(MessageId::StoreReadOnly),
+            ],
+            // D75-A: the rescue backup is not there yet, so the message does not offer it.
+            Health::Unreadable => vec![message(MessageId::StoreDamagedReadonlyInterim)],
+        }
     }
 
     pub fn store(&self) -> &Store {
         &self.store
     }
 
-    /// The record store over this store (T062). It keeps the lock for as long as it lives.
+    /// The record store over this store (T062). It keeps the lock for as long as it lives. A store
+    /// that did not pass the start-up check is read-only: every change is refused with
+    /// `StoreReadOnly` (D72-A).
     pub fn into_records(self, clock: Arc<dyn Clock>) -> Result<Records, Error> {
-        Records::with_lock(
-            self.store,
-            self.record_wrap,
-            clock,
-            Access::ReadWrite,
-            Some(self.lock),
-        )
+        let access = match self.health {
+            Health::Sound => Access::ReadWrite,
+            Health::HistoryBroken { .. } | Health::Unreadable => Access::ReadOnly,
+        };
+        Records::with_lock(self.store, self.record_wrap, clock, access, Some(self.lock))
     }
 }
 
@@ -328,8 +367,7 @@ fn open(
         }
     };
     if let Some(data_key) = from_keychain {
-        let store = open_checked(dir, &data_key, &store_id)?;
-        let open = OpenStore::new(store, &data_key, lock).map_err(Refusal::Failed)?;
+        let open = checked_open(dir, &data_key, &store_id, lock)?;
         return Ok(Started::Opened(open));
     }
     let recovery_key = match recovery {
@@ -342,8 +380,15 @@ fn open(
         Err(Error::StoreKeyRejected) => return Err(Refusal::WrongKey),
         Err(e) => return Err(Refusal::Failed(e)),
     };
-    let store = open_checked(dir, &data_key, &store_id)?;
-    let open = OpenStore::new(store, &data_key, lock).map_err(Refusal::Failed)?;
+    let open = checked_open(dir, &data_key, &store_id, lock)?;
+    // D78-A: a store that failed the check is left as it was, key slots included (FR-029 takes
+    // precedence over FR-004), so no fresh key is stored and the owner is asked again next time.
+    if open.health != Health::Sound {
+        return Ok(Started::Recovered {
+            open,
+            keychain_key_stored: false,
+        });
+    }
     // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
     // already open; if this fails the owner keeps working and is asked again next time. The key
     // is stored first and the slot rewrapped only after that, so a keychain that cannot take the
@@ -368,11 +413,37 @@ fn open(
     })
 }
 
-/// Open the database with the key the slot gave, then check it is the store the slot file belongs
-/// to and that this Meep can read its format.
-fn open_checked(dir: &Path, data_key: &DataKey, store_id: &StoreId) -> Result<Store, Refusal> {
+/// The start-up check runs on a read-only connection before anything can write to the store (T079,
+/// FR-029, owner decision D76-B). A store that passes is opened again read-write, and only then may
+/// a checkpoint run (D71-A); one that does not stays on the read-only connection, so its files are
+/// left as they were.
+fn checked_open(
+    dir: &Path,
+    data_key: &DataKey,
+    store_id: &StoreId,
+    lock: StoreLock,
+) -> Result<OpenStore, Refusal> {
+    let mut store = open_checked(dir, data_key, store_id, Store::open_read_only)?;
+    let health = health(&mut store);
+    if health == Health::Sound {
+        drop(store);
+        store = open_checked(dir, data_key, store_id, Store::open)?;
+    }
+    let mut open = OpenStore::new(store, data_key, lock).map_err(Refusal::Failed)?;
+    open.health = health;
+    Ok(open)
+}
+
+/// Open the database with the key the slot gave, through `opener`, then check it is the store the
+/// slot file belongs to and that this Meep can read its format.
+fn open_checked(
+    dir: &Path,
+    data_key: &DataKey,
+    store_id: &StoreId,
+    opener: fn(&Path, &DbKey) -> Result<Store, Error>,
+) -> Result<Store, Refusal> {
     let db_key = data_key.db_key().map_err(Refusal::Failed)?;
-    let store = Store::open(dir, &db_key).map_err(|e| match e {
+    let store = opener(dir, &db_key).map_err(|e| match e {
         // The slot opened, so the key is right for the slot file: this database is not its store.
         Error::StoreKeyRejected => Refusal::Failed(Error::StoreOpenFailed { cause: Cause::None }),
         other => Refusal::Failed(other),
@@ -389,6 +460,29 @@ fn open_checked(dir: &Path, data_key: &DataKey, store_id: &StoreId) -> Result<St
     Ok(store)
 }
 
+/// SQLite's checks first, so unreadable data is never reported as a broken history (FR-033), then
+/// the history chain (FR-013). Any query that fails counts as unreadable data.
+fn health(store: &mut Store) -> Health {
+    let conn = store.conn_mut();
+    if !pages_read(conn) {
+        return Health::Unreadable;
+    }
+    match log_store::verify(conn) {
+        Ok(_) => Health::Sound,
+        Err(Error::ChainBroken { first_seq }) => Health::HistoryBroken { first_seq },
+        Err(_) => Health::Unreadable,
+    }
+}
+
+/// `cipher_integrity_check` names every page whose authentication fails and is silent on a sound
+/// store (research.md, T028); `quick_check` reports `ok` when the structure holds.
+fn pages_read(conn: &rusqlite::Connection) -> bool {
+    let text = |r: &rusqlite::Row<'_>| r.get::<_, String>(0);
+    let cipher = sql::query_rows(conn, "PRAGMA cipher_integrity_check", [], text);
+    let quick = sql::query_rows(conn, "PRAGMA quick_check", [], text);
+    matches!(cipher, Ok(rows) if rows.is_empty()) && matches!(quick, Ok(rows) if rows == ["ok"])
+}
+
 fn make_dir(dir: &Path) -> Result<(), Error> {
     let mut builder = std::fs::DirBuilder::new();
     builder.recursive(true);
diff --git a/crates/meep-storage/src/store.rs b/crates/meep-storage/src/store.rs
index 8426fd4..b8a8a8b 100644
--- a/crates/meep-storage/src/store.rs
+++ b/crates/meep-storage/src/store.rs
@@ -13,7 +13,7 @@ use meep_core::errors::{Cause, Error};
 use meep_core::ids::{AccountId, StoreId};
 use rusqlite::{Connection, OpenFlags, params};
 use std::fmt;
-use std::path::Path;
+use std::path::{Path, PathBuf};
 use std::time::Duration;
 use zeroize::Zeroizing;
 
@@ -86,9 +86,23 @@ pub struct StoreSettings {
     pub cipher_log_level: String,
 }
 
-/// An open store: the SQLCipher connection.
+/// An open store: the SQLCipher connection, and the side files a read-only open made, which go
+/// once the connection has closed (fields drop in order).
 pub struct Store {
     conn: Connection,
+    _made: SideFiles,
+}
+
+/// Log or shared-memory files a read-only connection created, removed when the store closes so the
+/// store folder is left as it was found (FR-029, D76-B).
+struct SideFiles(Vec<PathBuf>);
+
+impl Drop for SideFiles {
+    fn drop(&mut self) {
+        for path in &self.0 {
+            let _ = std::fs::remove_file(path);
+        }
+    }
 }
 
 impl Store {
@@ -191,7 +205,10 @@ impl Store {
         }
         // This call made the file, so on failure it removes what it made and nothing else (1155 S6.2).
         match initialize(&path, key, clock) {
-            Ok(conn) => Ok(Store { conn }),
+            Ok(conn) => Ok(Store {
+                conn,
+                _made: SideFiles(Vec::new()),
+            }),
             Err(e) => {
                 for name in [STORE_FILE, STORE_WAL_FILE, STORE_SHM_FILE] {
                     let _ = std::fs::remove_file(dir.join(name));
@@ -256,12 +273,42 @@ impl Store {
         if !has_store_header(&conn).map_err(|e| open_failed(&e))? {
             return Err(Error::StoreKeyRejected);
         }
-        Ok(Store { conn })
+        Ok(Store {
+            conn,
+            _made: SideFiles(Vec::new()),
+        })
+    }
+
+    /// Open the existing encrypted store in `dir` on a read-only connection only (FR-029, owner
+    /// decision D76-B). The key is proven as `open` proves it, but no read-write connection is
+    /// made: the store file and an existing log stay as they were, and nothing is folded in when
+    /// the store closes. A side file this connection makes is removed when the store closes.
+    pub fn open_read_only(dir: &Path, key: &DbKey) -> Result<Store, Error> {
+        crate::test_features::check(&crate::test_features::BuildProfile::current())?;
+        require_absolute(dir)?;
+        let path = dir.join(STORE_FILE);
+        if !exists(&path)? {
+            return Err(Error::StoreMissing);
+        }
+        let mut made = Vec::new();
+        for side in [dir.join(STORE_WAL_FILE), dir.join(STORE_SHM_FILE)] {
+            if !exists(&side)? {
+                made.push(side);
+            }
+        }
+        let made = SideFiles(made);
+        let conn = read_only_connection(&path, Some(key))?;
+        Ok(Store { conn, _made: made })
     }
 }
 
 /// Prove the key on a read-only connection, which closes before this returns.
 fn prove_read_only(path: &Path, key: Option<&DbKey>) -> Result<(), Error> {
+    read_only_connection(path, key).map(drop)
+}
+
+/// A read-only connection with the key proven, the header present and the format readable.
+fn read_only_connection(path: &Path, key: Option<&DbKey>) -> Result<Connection, Error> {
     let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
     let conn = Connection::open_with_flags(path, flags).map_err(|e| open_failed(&e))?;
     prove(&conn, key).map_err(|e| match e {
@@ -283,7 +330,7 @@ fn prove_read_only(path: &Path, key: Option<&DbKey>) -> Result<(), Error> {
     if version > i64::from(FORMAT_VERSION) {
         return Err(Error::StoreTooNew);
     }
-    Ok(())
+    Ok(conn)
 }
 
 /// Whether the opened database has the `store_header` table.
diff --git a/crates/meep-web/locales/en/foundation.ftl b/crates/meep-web/locales/en/foundation.ftl
index a1d5c20..6730b2d 100644
--- a/crates/meep-web/locales/en/foundation.ftl
+++ b/crates/meep-web/locales/en/foundation.ftl
@@ -7,6 +7,7 @@ store-needs-recovery-key = Meep cannot find the key it keeps on this computer. E
 store-lost-both-keys = Your data cannot be opened without a key, and there is no way around this. If you have an owner backup, you can restore it into a new store.
 store-wrong-key = That key does not open this store. Check it and try again.
 store-damaged-readonly = Some of your data could not be read. Meep has opened what it can, and you cannot make changes. You can make a rescue backup of what can be read.
+store-damaged-readonly-interim = Some of your data could not be read. Meep has opened what it can, and you cannot make changes.
 store-unreadable = Meep cannot read your data file. It has not been changed. Restore your latest owner backup into a new store.
 store-version-too-new = This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed.
 history-does-not-verify = Your history does not verify. The first entry that does not match is number { $seq }. The most likely causes are a software fault or the store being edited outside Meep.
diff --git a/specs/002-foundation/contracts/owner-messages.md b/specs/002-foundation/contracts/owner-messages.md
index eb1da59..2fce356 100644
--- a/specs/002-foundation/contracts/owner-messages.md
+++ b/specs/002-foundation/contracts/owner-messages.md
@@ -10,6 +10,7 @@ Every message the foundation shows or returns, with its Fluent message ID (R10,
 | `store-lost-both-keys` | Neither key works (FR-004) | "Your data cannot be opened without a key, and there is no way around this. If you have an owner backup, you can restore it into a new store." |
 | `store-wrong-key` | Wrong key or no key (FR-003) | "That key does not open this store. Check it and try again." |
 | `store-damaged-readonly` | Partly damaged store opened read-only (FR-028, FOUND-03) | "Some of your data could not be read. Meep has opened what it can, and you cannot make changes. You can make a rescue backup of what can be read." |
+| `store-damaged-readonly-interim` | The same, until the rescue backup exists (User Story 5): owner decision D75-A. Its text is `store-damaged-readonly` without its last sentence; User Story 5 goes back to `store-damaged-readonly` and removes this ID | "Some of your data could not be read. Meep has opened what it can, and you cannot make changes." |
 | `store-unreadable` | Nothing can be read (FR-028) | "Meep cannot read your data file. It has not been changed. Restore your latest owner backup into a new store." |
 | `store-version-too-new` | The store or its key-slot file was made by a newer version of Meep (T051, D24) | "This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed." |
 | `history-does-not-verify` | Chain check fails (FR-033) | "Your history does not verify. The first entry that does not match is number {seq}. The most likely causes are a software fault or the store being edited outside Meep." |
@@ -56,7 +57,7 @@ history-from-newer-version = Some history was written by a newer version of Meep
 
 - The two fixed owner-specified texts are `store-already-open` and `backup-changes-after` (with `{time}`); tests assert them exactly.
 - Messages never contain a key, a recovery key (except the one-time display messages, which show it in a separate element), record content, or an implication of an intruder (FR-033).
-- `history-does-not-verify` and `store-damaged-readonly` are different messages: one is about history, the other about unreadable data (FR-033).
+- `history-does-not-verify` and `store-damaged-readonly` are different messages: one is about history, the other about unreadable data (FR-033). The same holds for `store-damaged-readonly-interim` (D75-A).
 - A lint test fails the build if any foundation code path produces owner-visible text that is not one of these IDs (R10).
 
 Any new tray notice adds a NoticeId variant in the same PR; a notice without a variant cannot be dismissed (notice_dismissed logs the NoticeId).
````

- **S2.2** Commit S2.1 as one commit with the subject `Start-up: check on a read-only connection first; open read-only when the check fails (002:T079, T080; D72-A, D75-A, D76-B)`. No trailers.
- **S2.3** Second side: the commands of S1.3 now pass with no failures: `startup_check` 7, `crash` 18, `messages` 10, `i18n` 2.

## S3. Tasks and spec (T076, T079 and T080 ticked and noted; D77-A, D78-A and D89-A recorded)

- **S3.1** Apply this patch. It ticks and notes the tasks, and adds a Clarifications session to `specs/002-foundation/spec.md` recording D77-A, D78-A and D89-A.

````diff
diff --git a/specs/002-foundation/spec.md b/specs/002-foundation/spec.md
index 2ada6a3..2ab1fe3 100644
--- a/specs/002-foundation/spec.md
+++ b/specs/002-foundation/spec.md
@@ -39,6 +39,12 @@
 
 - Q: FR-010 and SC-002 say no copy of a deleted record remains, but D56-A and FR-041 let the post-delete checkpoint wait behind a reader and retry it. Which governs? → A: D56-A. No copy remains once the post-delete checkpoint completes; until then the old pages hold the record's sealed content and wrapped key, and the owner's page says so (`docs/deletion.md`). FR-010 and SC-002 are worded to match (owner, D69-A).
 
+### Session 2026-12-06
+
+- Q: FR-029 says a damaged store is not modified in any way. A read-only connection leaves the store file and its pending write-ahead file unchanged, but SQLite rewrites its index of that file, `store.db-shm`, in place. Does "not modified" cover that index? → A: No. `store.db-shm` holds no data and SQLite rebuilds it from the log; it may change but keeps its length. The store file, its write-ahead file and the key files stay byte-identical (owner, D77-A).
+- Q: When the recovery key opens a store that fails the start-up check, does Meep still store a fresh normal key in the key slots (FR-004)? → A: No. FR-029 takes precedence: the key slots in `store.keys` stay as they were, no fresh key is stored, and the owner is asked for the recovery key again next time (owner, D78-A).
+- Q: What does the owner see when the recovery key opens a store that fails the start-up check and no fresh key is stored (D78-A)? → A: The approved `store-recovered-key-not-stored` text, unchanged, together with the damaged-store warning; no new message ID (owner, D89-A).
+
 ## User Scenarios & Testing *(mandatory)*
 
 ### User Story 1 - My information is kept in an encrypted store only I can open (Priority: P1)
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index df6aea7..a4be55e 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -185,15 +185,18 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_order.rs` (directive `Meep-Directive-ORC_2026-12-05_2349-CT`), in the shape Meep has: one running program (FR-024) and one record store whose connection sits behind a mutex, so two threads saving at once are serialized and give one gap-free chain; and a reader on its own connection, as a backup is (FR-041), always finds a whole chain. The reader test found that `verify` read the rows and the head in two statements, so a save between them made a whole chain look broken; `verify` now reads both in one snapshot (a savepoint).
 - [x] T075 [P] [US4] Write failing tests in `crates/meep-storage/tests/log_clock.rs`: when the clock goes backwards between entries the chain still verifies and entries stay ordered by `seq`, with `ts` informational only; cite data-model.md change_log.ts, change_log.seq (FR-013, spec edge cases)
   - **Note 2026-12-05 (orchestrator, reversible):** done in `crates/meep-storage/tests/log_clock.rs` (directive `Meep-Directive-ORC_2026-12-05_2156-CT`): with times that go backwards and forwards again, the chain verifies and the entries read back in `seq` order with their own times.
-- [ ] T076 [US4] Write failing crash-and-restart tests in `crates/meep-storage/tests/crash/unexpected_stop.rs`: a process killed while the store is open leaves no marker to clear, and the next start checks that the store is intact and the chain verifies before opening normally; if either fails the damaged path in User Story 5 applies (FR-034, SC-013, FOUND-04) **[needs log verification]**
+- [x] T076 [US4] Write failing crash-and-restart tests in `crates/meep-storage/tests/crash/unexpected_stop.rs`: a process killed while the store is open leaves no marker to clear, and the next start checks that the store is intact and the chain verifies before opening normally; if either fails the damaged path in User Story 5 applies (FR-034, SC-013, FOUND-04) **[needs log verification]**
+  - **Note 2026-12-06 (orchestrator, reversible):** done in `crates/meep-storage/tests/crash/unexpected_stop.rs` (directive `Meep-Directive-ORC_2026-12-05_2348-CT`): a child killed inside a save, or after a save committed, leaves nothing to clear; the next start checks the store and opens it normally. With the history edited outside Meep before the restart, it opens read-only with the history warning (D72-A).
 - [x] T077 [US4] Implement `ChangeLog::verify` and `read` in `crates/meep-storage/src/log_store.rs`, returning the count or `ChainBroken{first_seq}`; cite data-model.md change_log.seq, change_log.prev_hash, change_log.hash (FR-013, PLAN-17) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
   - **Note 2026-12-05 (orchestrator, reversible):** the read half is done, ahead of the rest of User Story 4 (D63-A, directive `Meep-Directive-ORC_2026-12-05_2028-CT`): `log_store::read(conn, range)` gives the entries whose `seq` lies in the range, in `seq` order, with `None` in place of a row that is not what `append` writes; `Records::read_log` leaves those out and counts them in `left_out` (D51-C, D54-A). An entry with a detail key or NoticeId this version does not know (newer data, LOG-02 item B) is one of them. `verify` and the `ChangeLog` port on `Records` remain.
   - **Note 2026-12-05 (orchestrator, reversible):** `verify` is done (directive `Meep-Directive-ORC_2026-12-05_2156-CT`; D66-A, D67-A): `log_store::verify` recomputes the chain from its genesis entry over the members as stored, through the same builder `append` seals with (`change_log::stored_body_bytes`), so the two cannot drift; it checks `seq`, the link, each hash, and that the chain ends at the one-row `change_log_head` that every append moves in the same transaction, so a chain cut short is caught. It names the first position where the chain deviates. Integrity only: kinds, detail keys and notices are never checked against the registry (T080). `Records` implements the `ChangeLog` port with `verify` and `read_log`.
 - [x] T078 [US4] Implement the kind registry and detail validation in `crates/meep-core/src/change_log.rs` with the v1.0 foundation kinds from contracts/change-log-entry.md; cite data-model.md change_log.kind, change_log.details (FR-014, FOUND-01) **[UNBLOCKS 001]**; the same validation is applied to events passed through the record operations (FOUND-08)
   - **Note 2026-12-04 (orchestrator, reversible):** the registry the record store needs is `meep_core::change_log::Registry` (D47-A, directive `Meep-Directive-ORC_2026-12-04_1923-CT`): the foundation kinds, `register_kind`, `register_address` and the detail checks, shared by the fakes and the real store. Registration is per process and not stored. The rest of T078 stays here.
   - **Note 2026-12-05 (orchestrator, reversible):** done (directive `Meep-Directive-ORC_2026-12-05_2349-CT`): `Registry::kinds` lists the registered kinds, so a test pins the foundation kinds to the contract; `check_details` refuses a repeated detail key before anything is written, so the fakes refuse it as the real store's chain does (FOUND-08, D47-A). Known limit (technical decision, reversible): `EventKind` accepts any text, empty included, because kinds come only from feature code through `register_kind`, never from data; revisit only if a kind ever comes from data.
-- [ ] T079 [US4] Implement the start-up sequence in `crates/meep-storage/src/startup.rs`: take the lock, open, run the integrity check and chain verification, then open normally or hand over to damaged-store handling (FR-034, FR-024, FOUND-04, FOUND-03)
-- [ ] T080 [US4] Map `ChainBroken` to `history-does-not-verify` (naming the first broken entry and the likely causes without implying an intruder) and unreadable data to `store-damaged-readonly` in `crates/meep-storage/src/startup.rs` (FR-033, FOUND-03, PLAN-26) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
+- [x] T079 [US4] Implement the start-up sequence in `crates/meep-storage/src/startup.rs`: take the lock, open, run the integrity check and chain verification, then open normally or hand over to damaged-store handling (FR-034, FR-024, FOUND-04, FOUND-03)
+  - **Note 2026-12-06 (orchestrator, reversible):** done in `startup.rs` (directive `Meep-Directive-ORC_2026-12-05_2348-CT`). After the lock, every later run opens the store on a read-only connection (`Store::open_read_only`) and runs `cipher_integrity_check` and `quick_check`, then `log_store::verify`, before anything can write or checkpoint. A store that passes is opened again read-write, and only then does D71-A's checkpoint retry run. One that does not stays on the read-only connection (FR-029, owner decision D76-B) and opens read-only with its warning (D72-A); the rescue backup of User Story 5 is offered there later. Its store file, write-ahead file, key slots and lock stay byte for byte as they were; SQLite rewrites only its index of the write-ahead file, `store.db-shm`, which holds no data and keeps its length, so it is left out of that comparison (owner decision D77-A). Opened with the recovery key, such a store keeps its key slots as they were and no fresh keychain key is stored (owner decision D78-A; FR-029 takes precedence over FR-004). A first run has nothing to check. The lock is the operating system's, so a hard stop leaves nothing to clear (FR-034).
+- [x] T080 [US4] Map `ChainBroken` to `history-does-not-verify` (naming the first broken entry and the likely causes without implying an intruder) and unreadable data to `store-damaged-readonly` in `crates/meep-storage/src/startup.rs` (FR-033, FOUND-03, PLAN-26) Chain verification checks integrity only (seq continuity, prev_hash, hash over the canonical bytes); it must not fail because an event kind, detail key or NoticeId is unknown.
+  - **Note 2026-12-06 (orchestrator, reversible):** done (directive `Meep-Directive-ORC_2026-12-05_2348-CT`): `OpenStore::warnings` gives `history-does-not-verify` with the first broken `seq`, then `store-read-only`, for a history that does not verify, and `store-damaged-readonly-interim` for data that cannot be read. SQLite's checks run first, so unreadable data is never reported as a broken history (FR-033). **Amendment (owner decision D75-A), reverted by User Story 5:** until the rescue backup exists, unreadable data shows `store-damaged-readonly-interim`, the approved text (D29) without its last sentence, which offers that backup; User Story 5 shows `store-damaged-readonly` again and removes the interim ID (contracts/owner-messages.md).
 - [ ] T081 [US4] Run the acceptance feature `tests/acceptance/features/change_log.feature` (Story 4 scenarios 1 to 8) and quickstart scenarios 10, 11, 20, 24 and 28; fix until green (ENG-02)
 
 ---
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: start-up check tasks and spec clarifications (002:T076, T079, T080; D77-A, D78-A, D89-A)`. No trailers.

## S4. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed. Absence is asserted with `if ...; then exit 1; fi`, never with `!` (PL-65).

```bash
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
scenarios() { # $1 = expected scenarios, all passed
  local out; out="$(mktemp)"
  MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
  grep -x "$1 scenarios ($1 passed)" "$out"
}
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/messages.rs crates/meep-core/tests/messages.rs crates/meep-storage/src/startup.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/crash/main.rs crates/meep-storage/tests/crash/unexpected_stop.rs crates/meep-storage/tests/startup_check.rs crates/meep-web/locales/en/foundation.ftl docs/directives/Meep-Directive-ORC_2026-12-05_2348-CT.md specs/002-foundation/contracts/owner-messages.md specs/002-foundation/spec.md specs/002-foundation/tasks.md " ]
if [ -n "$(git diff --name-only origin/main...HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if grep -qF 'pub fn open_read_only(dir: &Path, key: &DbKey) -> Result<Store, Error> {' crates/meep-storage/src/store.rs; then :; else echo 'read-only open missing'; exit 1; fi
if grep -qxF 'store-damaged-readonly = Some of your data could not be read. Meep has opened what it can, and you cannot make changes. You can make a rescue backup of what can be read.' crates/meep-web/locales/en/foundation.ftl; then :; else echo 'approved D29 text changed'; exit 1; fi
if grep -qxF 'store-damaged-readonly-interim = Some of your data could not be read. Meep has opened what it can, and you cannot make changes.' crates/meep-web/locales/en/foundation.ftl; then :; else echo 'interim text missing'; exit 1; fi
if grep -qF '(owner, D77-A)' specs/002-foundation/spec.md && grep -qF '(owner, D78-A)' specs/002-foundation/spec.md && grep -qF '(owner, D89-A)' specs/002-foundation/spec.md; then :; else echo 'D77-A, D78-A or D89-A not recorded in the spec'; exit 1; fi
if grep -qF 'if open.health != Health::Sound {' crates/meep-storage/src/startup.rs; then :; else echo 'D78-A guard missing'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 333 --workspace
run 169 -p meep-storage --features plaintext-test-store
run 190 -p meep-storage --features in-memory-key-store
run 157 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The four test runs must print `passed=333`, `passed=169`, `passed=190` and `passed=157`, each with `failed=0`. On the base they are 325, 169, 183 and 154. The acceptance run stays at 19 scenarios, because this wave adds none. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the first-side and second-side lines;
   - the accept-block output;
   - the owner decisions this directive cites;
   - the tasks ticked;
   - these two lines, as written:
     - "Until User Story 5, a store that fails the start-up check opens read-only with its warning, and unreadable data shows `store-damaged-readonly-interim`; the rescue backup is offered there later (D72-A, D75-A)."
     - "The check runs on a read-only connection before anything can write; a store that fails it keeps that connection, so its files stay as they were (D76-B, FR-029). `store.db-shm`, SQLite's index of the write-ahead file, may change in place and keeps its length (D77-A). Opened with the recovery key, such a store keeps its key slots and stores no fresh keychain key (D78-A), and the owner sees the approved `store-recovered-key-not-stored` text unchanged (D89-A)."
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
