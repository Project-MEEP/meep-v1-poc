# Meep-Directive-ORC_2026-12-07_1205-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-backup-ledger` from `origin/main`. Wave 7b1 of spec 002 (Story 5): the backup ledger, the last-backup reader and the local-time clock. Design: `Meep-WDP-7b_2026-12-07_1200-CT`, revisions 1 to 3 (Executive Coordination reviewed it independently; closed as ready) |
| Expected base | `origin/main` at `630b814` or later. Check F1 to F3 first |
| Owner gate | "7b go" (owner, 2026-12-07). D96-A to D104-A (2026-12-06). On-screen time per D144 option A, still open with the owner; a B or C answer changes only `time_text::on_screen` and its test |
| Not in this directive | The snapshot (T092) and the writer (T091): both move to 7b2, the snapshot's only consumer. The D98-A spec Clarification and `E-BACKUP-RECORD-FAILED` come with the writer (7b2). The CI guard against `--cfg unsound_local_offset` comes with 7b2 (it edits `.github/`) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**What it builds (WDP-7b findings):**
- **F6:** `BackupLedger::record_backup` returns its own entry's seq; `changed_after(snapshot_seq, own)` excludes only that entry; with `own` none, every later entry counts.
- **F7:** `last_successful_backup()` and `meep_backup::last_backup_message`.
- **F14 and S4:** a required `Clock::offset_at`, taken at the instant shown; `resolve` reports `E-CLOCK-NO-LOCAL-OFFSET` once per process.
- **S6:** the `failpoint::armed` guard and the failpoint `ledger.record_backup.before_commit`.

**Fact the design did not have:** the `time` feature `local-offset` adds one crate, `num_threads` 0.1.8, plus `libc` edges on `time` (`Cargo.lock` +11 lines). CI's `deps` job (cargo-deny) checks its licence and advisories.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.lock` changes only by the `num_threads` package and its two `libc`/`num_threads` lines under `time`.

## Stop-if facts

- F1. `crates/meep-core/src/ports.rs` has no `BackupLedger`.
- F2. `crates/meep-core/src/clock.rs` has no `offset_at`, and `FixedClock` is the tuple struct `FixedClock(Mutex<OffsetDateTime>)`.
- F3. `crates/meep-core/Cargo.toml` has `time = { version = "0.3", features = ["formatting", "parsing"] }` once.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-07_1205-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/crates/meep-backup/tests/last_backup.rs b/crates/meep-backup/tests/last_backup.rs
new file mode 100644
index 0000000..54f7301
--- /dev/null
+++ b/crates/meep-backup/tests/last_backup.rs
@@ -0,0 +1,96 @@
+//! The last-backup message and the as-of time text (spec 002 FR-044, T144's 7b half; owner
+//! decision D99-A; WDP-7b findings F7 and F14, revisions 1 to 3). Synthetic values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_backup::last_backup_message;
+use meep_backup::time_text::{on_screen, read_me};
+use meep_core::clock::{FixedClock, parse_rfc3339};
+use meep_core::messages::{MessageId, OwnerMessage};
+use meep_core::ports::BackupLedger;
+use meep_core::testing::FakeStore;
+use std::sync::Arc;
+use time::{Month, OffsetDateTime, UtcOffset};
+
+fn at(s: &str) -> OffsetDateTime {
+    parse_rfc3339(s).unwrap()
+}
+
+fn hours(h: i8) -> UtcOffset {
+    UtcOffset::from_hms(h, 0, 0).unwrap()
+}
+
+/// -05:00 from April to October and -06:00 otherwise.
+fn two_seasons(t: OffsetDateTime) -> UtcOffset {
+    if matches!(
+        t.month(),
+        Month::April
+            | Month::May
+            | Month::June
+            | Month::July
+            | Month::August
+            | Month::September
+            | Month::October
+    ) {
+        hours(-5)
+    } else {
+        hours(-6)
+    }
+}
+
+#[test]
+fn on_screen_is_local_time_only() {
+    assert_eq!(
+        on_screen(at("2026-12-06T14:30:00Z"), hours(-6)),
+        "6 December 2026, 08:30"
+    );
+}
+
+#[test]
+fn the_read_me_adds_the_offset_and_the_utc_time() {
+    assert_eq!(
+        read_me(at("2026-12-06T14:30:00Z"), hours(-6)),
+        "6 December 2026, 08:30 (UTC-06:00); 14:30 UTC"
+    );
+}
+
+#[test]
+fn a_utc_fallback_is_written_plainly() {
+    assert_eq!(
+        read_me(at("2026-12-06T14:30:00Z"), UtcOffset::UTC),
+        "6 December 2026, 14:30 (UTC); 14:30 UTC"
+    );
+}
+
+#[test]
+fn before_the_first_backup_the_message_is_none() {
+    let clock = Arc::new(FixedClock::new(at("2026-12-07T14:00:00Z")));
+    let store = FakeStore::new(clock.clone());
+    assert_eq!(
+        last_backup_message(&store, clock.as_ref()).unwrap(),
+        OwnerMessage {
+            id: MessageId::LastSuccessfulBackupNone,
+            args: vec![]
+        }
+    );
+}
+
+/// A July backup shown while the clock reads December keeps July's offset (S4): the offset is
+/// taken at `as_of`, not now.
+#[test]
+fn after_a_backup_the_message_carries_its_local_time_at_that_instant() {
+    let clock = Arc::new(FixedClock::with_zone(
+        at("2026-12-07T15:00:00Z"),
+        two_seasons,
+    ));
+    let store = FakeStore::new(clock.clone());
+    store.record_backup(at("2026-07-06T14:30:00Z"), 0).unwrap();
+    assert_eq!(
+        last_backup_message(&store, clock.as_ref()).unwrap(),
+        OwnerMessage {
+            id: MessageId::LastSuccessfulBackup,
+            args: vec![("time", "6 July 2026, 09:30".to_string())]
+        }
+    );
+}
diff --git a/crates/meep-core/tests/backup_ledger_fake.rs b/crates/meep-core/tests/backup_ledger_fake.rs
new file mode 100644
index 0000000..cc3bde7
--- /dev/null
+++ b/crates/meep-core/tests/backup_ledger_fake.rs
@@ -0,0 +1,81 @@
+//! The fake store's backup ledger follows the store's seq rules (spec 002 T091, FR-042; WDP-7b
+//! finding F6 and revision 1, N6): `backup_made` is a real log entry with the next dense seq,
+//! and "changed after" leaves only the ledger's own entry out, so core tests see the same three
+//! cases as the storage test. Synthetic values only.
+
+#![cfg(feature = "testing")]
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_core::address::Address;
+use meep_core::clock::FixedClock;
+use meep_core::errors::Error;
+use meep_core::ports::{BackupLedger, ChangeLog, Provenance, RecordStore};
+use meep_core::testing::FakeStore;
+use std::sync::Arc;
+use time::macros::datetime;
+
+const ADDR: &str = "Alpha.Meep.Personal.Notes.Sample";
+
+fn store() -> FakeStore {
+    let s = FakeStore::new(Arc::new(FixedClock::new(datetime!(2026-12-07 14:00 UTC))));
+    s.register_address(Address::parse(ADDR).unwrap()).unwrap();
+    s.save(ADDR, b"first".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    s
+}
+
+fn head(s: &FakeStore) -> u64 {
+    s.read_log(0..u64::MAX).last().unwrap().seq
+}
+
+#[test]
+fn a_backup_with_no_later_change_is_not_changed_after() {
+    let s = store();
+    let snapshot = head(&s);
+    let own = s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
+    assert_eq!(own, snapshot + 1);
+    assert!(!s.changed_after(snapshot, Some(own)).unwrap());
+}
+
+#[test]
+fn a_save_before_or_after_the_record_is_changed_after() {
+    let s = store();
+    let snapshot = head(&s);
+    s.save(ADDR, b"second".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    let own = s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
+    assert!(s.changed_after(snapshot, Some(own)).unwrap());
+
+    let s = store();
+    let snapshot = head(&s);
+    let own = s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
+    s.save(ADDR, b"third".to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+    assert!(s.changed_after(snapshot, Some(own)).unwrap());
+}
+
+#[test]
+fn with_no_own_entry_every_later_entry_counts() {
+    let s = store();
+    let snapshot = head(&s);
+    assert!(!s.changed_after(snapshot, None).unwrap());
+    s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
+    assert!(s.changed_after(snapshot, None).unwrap());
+}
+
+#[test]
+fn the_last_backup_time_is_kept_and_a_read_only_store_refuses() {
+    let s = store();
+    assert_eq!(s.last_successful_backup().unwrap(), None);
+    s.record_backup(datetime!(2026-12-07 14:30 UTC), 1).unwrap();
+    assert_eq!(
+        s.last_successful_backup().unwrap(),
+        Some(datetime!(2026-12-07 14:30 UTC))
+    );
+    s.set_read_only(true);
+    assert_eq!(
+        s.record_backup(datetime!(2026-12-07 15:00 UTC), 1),
+        Err(Error::StoreReadOnly)
+    );
+}
diff --git a/crates/meep-storage/tests/backup_ledger.rs b/crates/meep-storage/tests/backup_ledger.rs
new file mode 100644
index 0000000..1e82d7f
--- /dev/null
+++ b/crates/meep-storage/tests/backup_ledger.rs
@@ -0,0 +1,185 @@
+//! The backup ledger on a real store (spec 002 T091, FR-042, FR-044, SC-016; owner decisions
+//! D97-A, D98-A; WDP-7b finding F6 and revision 1, S1). "Changed after" is decided by `seq` and
+//! leaves only the ledger's own `backup_made` out, so a backup with no later change never shows
+//! `backup-changes-after`. Synthetic values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_core::address::Address;
+use meep_core::clock::{FixedClock, parse_rfc3339};
+use meep_core::errors::{Cause, Error};
+use meep_core::ports::{BackupLedger, Provenance, RecordStore};
+use meep_storage::keys::DataKey;
+use meep_storage::records::{Access, Records};
+use meep_storage::store::Store;
+use std::path::Path;
+use std::sync::Arc;
+
+const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
+const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
+const AS_OF: &str = "2026-12-07T14:30:00Z";
+
+fn records_in(dir: &Path) -> Records {
+    let clock = Arc::new(support::clock());
+    let data_key = DataKey::from_bytes(rand::random());
+    let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock as Arc<FixedClock>,
+        Access::ReadWrite,
+    )
+    .unwrap();
+    records
+        .register_address(Address::parse(NOTES).unwrap())
+        .unwrap();
+    records
+}
+
+/// The `seq` of the newest change-log entry: the snapshot's view of the head.
+fn head(records: &Records) -> u64 {
+    records.read_log(0..u64::MAX).last().unwrap().seq
+}
+
+fn save(records: &Records) {
+    records
+        .save(NOTES, CONTENT.to_vec(), Provenance::Entered, vec![])
+        .unwrap();
+}
+
+#[test]
+fn a_backup_with_no_later_change_is_not_changed_after() {
+    let dir = tempfile::tempdir().unwrap();
+    let records = records_in(dir.path());
+    let snapshot = head(&records);
+    let own = records
+        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
+        .unwrap();
+    assert_eq!(
+        own,
+        snapshot + 1,
+        "the ledger's entry takes the next dense seq"
+    );
+    assert!(!records.changed_after(snapshot, Some(own)).unwrap());
+}
+
+#[test]
+fn a_save_between_the_snapshot_and_the_record_is_changed_after() {
+    let dir = tempfile::tempdir().unwrap();
+    let records = records_in(dir.path());
+    let snapshot = head(&records);
+    save(&records);
+    let own = records
+        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
+        .unwrap();
+    assert!(records.changed_after(snapshot, Some(own)).unwrap());
+}
+
+#[test]
+fn a_save_after_the_record_is_changed_after() {
+    let dir = tempfile::tempdir().unwrap();
+    let records = records_in(dir.path());
+    let snapshot = head(&records);
+    let own = records
+        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
+        .unwrap();
+    save(&records);
+    assert!(records.changed_after(snapshot, Some(own)).unwrap());
+}
+
+/// D98-A: when recording failed there is no own entry, so every later entry counts, including
+/// one that is a `backup_made` (S1, case 4).
+#[test]
+fn with_no_own_entry_any_later_entry_is_changed_after() {
+    let dir = tempfile::tempdir().unwrap();
+    let records = records_in(dir.path());
+    let snapshot = head(&records);
+    records
+        .record_backup(parse_rfc3339(AS_OF).unwrap(), 0)
+        .unwrap();
+    assert!(records.changed_after(snapshot, None).unwrap());
+}
+
+/// S1, case 5: with no own entry and nothing after the snapshot, nothing changed.
+#[test]
+fn with_no_own_entry_and_nothing_later_is_not_changed_after() {
+    let dir = tempfile::tempdir().unwrap();
+    let records = records_in(dir.path());
+    let snapshot = head(&records);
+    assert!(!records.changed_after(snapshot, None).unwrap());
+}
+
+#[test]
+fn the_last_backup_time_is_none_until_a_backup_is_recorded() {
+    let dir = tempfile::tempdir().unwrap();
+    let records = records_in(dir.path());
+    assert_eq!(records.last_successful_backup().unwrap(), None);
+    let as_of = parse_rfc3339(AS_OF).unwrap();
+    records.record_backup(as_of, 3).unwrap();
+    assert_eq!(records.last_successful_backup().unwrap(), Some(as_of));
+}
+
+#[test]
+fn recording_a_backup_appends_backup_made_and_the_chain_still_verifies() {
+    let dir = tempfile::tempdir().unwrap();
+    let records = records_in(dir.path());
+    let own = records
+        .record_backup(parse_rfc3339(AS_OF).unwrap(), 2)
+        .unwrap();
+    let entry = records.read_log(own..own + 1).pop().unwrap();
+    assert_eq!(entry.kind.as_str(), "backup_made");
+    assert_eq!(entry.record_alias, None);
+    records.verify().unwrap();
+}
+
+#[test]
+fn a_read_only_store_refuses_to_record_a_backup() {
+    let dir = tempfile::tempdir().unwrap();
+    let data_key = DataKey::from_bytes(rand::random());
+    let clock = Arc::new(support::clock());
+    drop(Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap());
+    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock,
+        Access::ReadOnly,
+    )
+    .unwrap();
+    assert_eq!(
+        records.record_backup(parse_rfc3339(AS_OF).unwrap(), 0),
+        Err(Error::StoreReadOnly)
+    );
+}
+
+/// An unreadable stored time is an error, never a silent "no backup yet" (WDP-7b revision 2).
+#[test]
+fn an_unreadable_last_backup_time_is_an_error() {
+    let dir = tempfile::tempdir().unwrap();
+    let raw: [u8; 32] = rand::random();
+    let data_key = DataKey::from_bytes(raw);
+    let clock = Arc::new(support::clock());
+    drop(Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap());
+    let conn = support::keyed(dir.path(), &raw);
+    conn.execute(
+        "UPDATE store_header SET last_successful_backup_at = 'not a time' WHERE id = 1",
+        [],
+    )
+    .unwrap();
+    drop(conn);
+    let store = Store::open(dir.path(), &data_key.db_key().unwrap()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock,
+        Access::ReadWrite,
+    )
+    .unwrap();
+    assert_eq!(
+        records.last_successful_backup(),
+        Err(Error::StoreFailed { cause: Cause::None })
+    );
+}
diff --git a/crates/meep-storage/tests/backup_ledger_failpoint.rs b/crates/meep-storage/tests/backup_ledger_failpoint.rs
new file mode 100644
index 0000000..1daa289
--- /dev/null
+++ b/crates/meep-storage/tests/backup_ledger_failpoint.rs
@@ -0,0 +1,60 @@
+//! Recording a backup fails as one unit (spec 002 T091, FR-044; owner decisions D97-A, D98-A;
+//! WDP-7b revision 1, S6, and revision 3): with the failpoint inside the transaction, after the
+//! header update and the `backup_made` append and before the commit, both writes roll back, the
+//! chain still verifies, and the next record takes the next dense seq. This test arms a
+//! failpoint in-process, so it lives alone in its own file (its own process) and runs only with
+//! the test-only `failpoints` feature (CI: `cargo test -p meep-storage --features failpoints`).
+//! Synthetic values only.
+
+#![cfg(feature = "failpoints")]
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_core::clock::parse_rfc3339;
+use meep_core::errors::{Cause, Error};
+use meep_core::failpoint::{self, Action};
+use meep_core::ports::BackupLedger;
+use meep_storage::keys::DataKey;
+use meep_storage::records::{Access, Records};
+use meep_storage::store::Store;
+use std::sync::Arc;
+
+#[test]
+fn a_failed_record_rolls_back_both_writes_and_leaves_no_gap() {
+    let dir = tempfile::tempdir().unwrap();
+    let clock = Arc::new(support::clock());
+    let data_key = DataKey::from_bytes(rand::random());
+    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
+    let records = Records::new(
+        store,
+        data_key.record_wrap_subkey().unwrap(),
+        clock,
+        Access::ReadWrite,
+    )
+    .unwrap();
+    let head = records.read_log(0..u64::MAX).last().unwrap().seq;
+    let as_of = parse_rfc3339("2026-12-07T14:30:00Z").unwrap();
+
+    {
+        let _armed = failpoint::armed(
+            "ledger.record_backup.before_commit",
+            Action::Error(std::io::ErrorKind::Other),
+        );
+        assert_eq!(
+            records.record_backup(as_of, 1),
+            Err(Error::StoreFailed { cause: Cause::None })
+        );
+    }
+
+    assert_eq!(records.last_successful_backup().unwrap(), None);
+    let log = records.read_log(0..u64::MAX);
+    assert_eq!(log.last().unwrap().seq, head, "the head seq is unchanged");
+    assert!(log.iter().all(|e| e.kind.as_str() != "backup_made"));
+    records.verify().unwrap();
+
+    let own = records.record_backup(as_of, 1).unwrap();
+    assert_eq!(own, head + 1, "the next record takes the next dense seq");
+    assert_eq!(records.last_successful_backup().unwrap(), Some(as_of));
+}
````

- **S1.2** Commit S0.1 and S1.1 with the subject `Backup: ledger, last-backup and local-time tests first (002:T091, T144; D97-A, D98-A, D99-A)`.
- **S1.3** First side: `cargo test -p meep-storage --test backup_ledger` does not compile. The errors name only the missing API: `unresolved import meep_core::ports::BackupLedger`, and no method `record_backup`, `changed_after` or `last_successful_backup` on `Records`.

## S2. The ledger, the reader and the clock

- **S2.1** Apply:

````diff
diff --git a/Cargo.lock b/Cargo.lock
index 83d1f39..33da677 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -1940,6 +1940,15 @@ dependencies = [
  "autocfg",
 ]
 
+[[package]]
+name = "num_threads"
+version = "0.1.8"
+source = "registry+https://github.com/rust-lang/crates.io-index"
+checksum = "cabcc654086861f9e1bc5115258de62ef92c79b20f4615a1b0cc57c4e82027d4"
+dependencies = [
+ "libc",
+]
+
 [[package]]
 name = "once_cell"
 version = "1.21.4"
@@ -2855,7 +2864,9 @@ source = "registry+https://github.com/rust-lang/crates.io-index"
 checksum = "cdb87b95ec50ddfa440816d227a17b2ccbdda963a316a727fda0fc4334f7d134"
 dependencies = [
  "deranged",
+ "libc",
  "num-conv",
+ "num_threads",
  "powerfmt",
  "serde_core",
  "time-core",
diff --git a/crates/meep-backup/src/ledger.rs b/crates/meep-backup/src/ledger.rs
new file mode 100644
index 0000000..10c19e7
--- /dev/null
+++ b/crates/meep-backup/src/ledger.rs
@@ -0,0 +1,27 @@
+//! What the owner is told about the last backup (FR-044 "make it available to be shown"; WDP-7b
+//! finding F7 and revision 1, S2). Settings shows this message (spec 010); 7b proves it at
+//! library level (D85-A).
+
+use crate::time_text;
+use meep_core::clock::Clock;
+use meep_core::errors::Error;
+use meep_core::messages::{MessageId, OwnerMessage};
+use meep_core::ports::BackupLedger;
+
+/// `last-successful-backup` with the on-screen time, or `last-successful-backup-none` before the
+/// first backup. A stored time that does not read is an error, never a silent "none".
+pub fn last_backup_message(
+    ledger: &dyn BackupLedger,
+    clock: &dyn Clock,
+) -> Result<OwnerMessage, Error> {
+    Ok(match ledger.last_successful_backup()? {
+        Some(as_of) => OwnerMessage {
+            id: MessageId::LastSuccessfulBackup,
+            args: vec![("time", time_text::on_screen(as_of, clock.offset_at(as_of)))],
+        },
+        None => OwnerMessage {
+            id: MessageId::LastSuccessfulBackupNone,
+            args: vec![],
+        },
+    })
+}
diff --git a/crates/meep-backup/src/lib.rs b/crates/meep-backup/src/lib.rs
index 728d259..fd15c9e 100644
--- a/crates/meep-backup/src/lib.rs
+++ b/crates/meep-backup/src/lib.rs
@@ -3,11 +3,15 @@
 //! Wave 7a builds the archive in memory and reads its manifest (contracts/backup-archive-format.md;
 //! FR-016, FR-036, FR-039, FR-041, FOUND-05, FOUND-10). It depends only on `meep-core`: the store
 //! reaches it through the `Snapshot` port, and each feature through `BackupFragment` (FOUND-01).
+//! Wave 7b1 adds the last-backup message and the as-of time text (FR-044, D99-A).
 #![forbid(unsafe_code)]
 
 mod archive;
 mod fragment;
+mod ledger;
 pub mod manifest;
+pub mod time_text;
 
 pub use archive::build_archive;
+pub use ledger::last_backup_message;
 pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
diff --git a/crates/meep-backup/src/time_text.rs b/crates/meep-backup/src/time_text.rs
new file mode 100644
index 0000000..986c796
--- /dev/null
+++ b/crates/meep-backup/src/time_text.rs
@@ -0,0 +1,65 @@
+//! How a backup's as-of moment is written (owner decision D99-A; WDP-7b revision 2, S5).
+//!
+//! On screen the owner sees local time only, `6 December 2026, 08:30`, because that is how the
+//! owner thinks about it (D99's own reasoning). READ-ME-FIRST.txt is read later, perhaps on
+//! another computer, so it adds the offset and the UTC time: `6 December 2026, 08:30
+//! (UTC-06:00); 14:30 UTC`. The offset is the one in force at `as_of`, never today's. If the owner
+//! answers D144 with B or C, only `on_screen` and its tests change.
+
+use time::{Month, OffsetDateTime, UtcOffset};
+
+/// `{day} {Month} {year}, {HH}:{MM}` in local time: day without a leading zero, the English month
+/// name, a four-digit year and a 24-hour time.
+pub fn on_screen(as_of: OffsetDateTime, offset: UtcOffset) -> String {
+    let local = as_of.to_offset(offset);
+    format!(
+        "{} {} {}, {:02}:{:02}",
+        local.day(),
+        month_name(local.month()),
+        local.year(),
+        local.hour(),
+        local.minute()
+    )
+}
+
+/// The on-screen form, then the offset and the UTC time: `… (UTC-06:00); 14:30 UTC`. A zero offset
+/// is written `(UTC)`.
+pub fn read_me(as_of: OffsetDateTime, offset: UtcOffset) -> String {
+    let utc = as_of.to_offset(UtcOffset::UTC);
+    format!(
+        "{} ({}); {:02}:{:02} UTC",
+        on_screen(as_of, offset),
+        offset_text(offset),
+        utc.hour(),
+        utc.minute()
+    )
+}
+
+fn offset_text(offset: UtcOffset) -> String {
+    if offset.is_utc() {
+        return "UTC".to_string();
+    }
+    let sign = if offset.is_negative() { '-' } else { '+' };
+    format!(
+        "UTC{sign}{:02}:{:02}",
+        offset.whole_hours().unsigned_abs(),
+        offset.minutes_past_hour().unsigned_abs()
+    )
+}
+
+fn month_name(month: Month) -> &'static str {
+    match month {
+        Month::January => "January",
+        Month::February => "February",
+        Month::March => "March",
+        Month::April => "April",
+        Month::May => "May",
+        Month::June => "June",
+        Month::July => "July",
+        Month::August => "August",
+        Month::September => "September",
+        Month::October => "October",
+        Month::November => "November",
+        Month::December => "December",
+    }
+}
diff --git a/crates/meep-core/Cargo.toml b/crates/meep-core/Cargo.toml
index ed199f8..cc5e527 100644
--- a/crates/meep-core/Cargo.toml
+++ b/crates/meep-core/Cargo.toml
@@ -18,7 +18,7 @@ sha2 = "0.11.1"
 thiserror = "2"
 uuid = { version = "1", features = ["v4"] }
 rand = "0.10.4"
-time = { version = "0.3", features = ["formatting", "parsing"] }
+time = { version = "0.3", features = ["formatting", "parsing", "local-offset"] }
 zeroize = "1"
 
 [dev-dependencies]
diff --git a/crates/meep-core/src/clock.rs b/crates/meep-core/src/clock.rs
index dbfbd13..d54c2fa 100644
--- a/crates/meep-core/src/clock.rs
+++ b/crates/meep-core/src/clock.rs
@@ -1,13 +1,52 @@
 //! Injectable clock (PLAN-24): UTC time, RFC 3339 text, and a fixed clock for tests.
 //! Used for store_header.created_at, records.created_at, records.updated_at and change_log.ts.
 
-use std::sync::{Mutex, PoisonError};
+use std::sync::{Mutex, OnceLock, PoisonError};
+use time::error::IndeterminateOffset;
 use time::format_description::well_known::Rfc3339;
 use time::{OffsetDateTime, UtcOffset};
 
 /// A source of the current time. Production code takes a `&dyn Clock` so tests can control it.
 pub trait Clock: Send + Sync {
     fn now(&self) -> OffsetDateTime;
+
+    /// The local offset in force at `t` (owner decision D99-A; WDP-7b revisions 1 to 3). It is
+    /// taken at the instant shown, never today's, so a summer time shown in winter keeps its
+    /// summer offset. Required, so no clock can fall silently to UTC.
+    fn offset_at(&self, t: OffsetDateTime) -> UtcOffset;
+}
+
+/// The diagnostic code when the local offset cannot be determined (contracts/diagnostic-codes.md).
+pub const CLOCK_NO_LOCAL_OFFSET: &str = "E-CLOCK-NO-LOCAL-OFFSET";
+
+static OFFSET_ONCE: OnceLock<()> = OnceLock::new();
+static OFFSET_SINK: OnceLock<fn(&'static str)> = OnceLock::new();
+
+/// Where `SystemClock` reports a local offset it could not determine, once per process. Set at
+/// start-up; the first call wins. Until the diagnostic log exists (the LOG wave), no sink is set
+/// and the code is dropped silently; the UTC fallback applies either way (LOG-01: code only).
+pub fn set_diagnostic_sink(f: fn(&'static str)) {
+    // A second call is ignored by design: the first sink set stays.
+    let _ = OFFSET_SINK.set(f);
+}
+
+/// The offset to use: the platform's, or UTC when it cannot tell. The `time` crate refuses the
+/// local offset in a multi-threaded Unix process, so the fallback is normal there. The failure
+/// goes to `sink` only the first time `once` is set.
+pub(crate) fn resolve(
+    res: Result<UtcOffset, IndeterminateOffset>,
+    once: &OnceLock<()>,
+    sink: &mut dyn FnMut(&'static str),
+) -> UtcOffset {
+    match res {
+        Ok(offset) => offset,
+        Err(_) => {
+            if once.set(()).is_ok() {
+                sink(CLOCK_NO_LOCAL_OFFSET);
+            }
+            UtcOffset::UTC
+        }
+    }
 }
 
 /// RFC 3339 text in UTC with a `Z` suffix, whatever offset the value carries.
@@ -26,26 +65,51 @@ impl Clock for SystemClock {
     fn now(&self) -> OffsetDateTime {
         OffsetDateTime::now_utc()
     }
+
+    fn offset_at(&self, t: OffsetDateTime) -> UtcOffset {
+        resolve(UtcOffset::local_offset_at(t), &OFFSET_ONCE, &mut |code| {
+            if let Some(sink) = OFFSET_SINK.get() {
+                sink(code)
+            }
+        })
+    }
 }
 
-/// A clock that holds one time until told otherwise, including backwards (quickstart 28).
-pub struct FixedClock(Mutex<OffsetDateTime>);
+/// A clock that holds one time until told otherwise, including backwards (quickstart 28), with a
+/// zone rule that gives the offset in force at any instant (UTC unless set).
+pub struct FixedClock {
+    now: Mutex<OffsetDateTime>,
+    zone: fn(OffsetDateTime) -> UtcOffset,
+}
 
 impl FixedClock {
     pub fn new(t: OffsetDateTime) -> Self {
-        Self(Mutex::new(t))
+        Self::with_zone(t, |_| UtcOffset::UTC)
+    }
+
+    /// A fixed clock whose local offset at each instant comes from `zone`, for example a rule
+    /// with one offset in summer and another in winter (WDP-7b revision 2, S4).
+    pub fn with_zone(t: OffsetDateTime, zone: fn(OffsetDateTime) -> UtcOffset) -> Self {
+        Self {
+            now: Mutex::new(t),
+            zone,
+        }
     }
 
     pub fn set(&self, t: OffsetDateTime) {
         // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
-        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = t;
+        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = t;
     }
 }
 
 impl Clock for FixedClock {
     fn now(&self) -> OffsetDateTime {
         // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
-        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
+        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
+    }
+
+    fn offset_at(&self, t: OffsetDateTime) -> UtcOffset {
+        (self.zone)(t)
     }
 }
 
@@ -108,4 +172,61 @@ mod tests {
         let dynamic: &dyn Clock = &fixed;
         assert_eq!(dynamic.now(), at("2026-11-21T04:07:03Z"));
     }
+
+    /// -05:00 from April to October and -06:00 otherwise, a summer and a winter offset.
+    fn two_seasons(t: OffsetDateTime) -> UtcOffset {
+        use time::Month;
+        use time::macros::offset;
+        if matches!(
+            t.month(),
+            Month::April
+                | Month::May
+                | Month::June
+                | Month::July
+                | Month::August
+                | Month::September
+                | Month::October
+        ) {
+            offset!(-5)
+        } else {
+            offset!(-6)
+        }
+    }
+
+    #[test]
+    fn a_fixed_clock_is_utc_unless_given_a_zone() {
+        let clock = FixedClock::new(at("2026-07-01T12:00:00Z"));
+        assert_eq!(clock.offset_at(clock.now()), UtcOffset::UTC);
+    }
+
+    /// The offset is the one in force at the instant shown, not today's (WDP-7b revision 1, S4).
+    #[test]
+    fn a_summer_time_shown_in_winter_keeps_its_summer_offset() {
+        let clock = FixedClock::with_zone(at("2026-12-07T15:00:00Z"), two_seasons);
+        let july = at("2026-07-06T14:30:00Z");
+        assert_eq!(clock.offset_at(july), time::macros::offset!(-5));
+        assert_eq!(clock.offset_at(clock.now()), time::macros::offset!(-6));
+    }
+
+    #[test]
+    fn a_known_offset_is_used_and_nothing_is_reported() {
+        let once = OnceLock::new();
+        let mut calls = 0;
+        let offset = resolve(Ok(time::macros::offset!(-6)), &once, &mut |_| calls += 1);
+        assert_eq!(offset, time::macros::offset!(-6));
+        assert_eq!(calls, 0);
+    }
+
+    /// An unknown local offset falls back to UTC and is reported once per process, not on every
+    /// call (WDP-7b revision 2, item 2).
+    #[test]
+    fn an_unknown_offset_falls_back_to_utc_and_is_reported_once() {
+        let once = OnceLock::new();
+        let mut codes = Vec::new();
+        for _ in 0..2 {
+            let offset = resolve(Err(IndeterminateOffset), &once, &mut |c| codes.push(c));
+            assert_eq!(offset, UtcOffset::UTC);
+        }
+        assert_eq!(codes, vec![CLOCK_NO_LOCAL_OFFSET]);
+    }
 }
diff --git a/crates/meep-core/src/failpoint.rs b/crates/meep-core/src/failpoint.rs
index fb8dff3..894d593 100644
--- a/crates/meep-core/src/failpoint.rs
+++ b/crates/meep-core/src/failpoint.rs
@@ -70,6 +70,33 @@ mod active {
             .remove(name);
     }
 
+    /// A failpoint armed for one in-process test, removed when this is dropped (WDP-7b revision
+    /// 3). It holds a process-wide lock, so in-process failpoint tests run one at a time. Take one
+    /// guard per test: the lock is not re-entrant, and a second `armed` call on the same thread
+    /// deadlocks. A test that arms a failpoint lives in its own test file, so no other test in
+    /// its binary can hit the armed name.
+    pub struct Armed {
+        name: String,
+        _serial: std::sync::MutexGuard<'static, ()>,
+    }
+
+    impl Drop for Armed {
+        fn drop(&mut self) {
+            remove(&self.name);
+        }
+    }
+
+    pub fn armed(name: &str, action: Action) -> Armed {
+        static ARM_LOCK: Mutex<()> = Mutex::new(());
+        // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
+        let serial = ARM_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
+        set(name, action);
+        Armed {
+            name: name.to_string(),
+            _serial: serial,
+        }
+    }
+
     /// Arm the failpoints named in `MEEP_FAILPOINTS` (used by crash-test child processes).
     pub fn configure_from_env() -> Result<(), String> {
         if let Ok(spec) = std::env::var(FAILPOINTS_ENV) {
@@ -99,7 +126,7 @@ mod active {
 }
 
 #[cfg(any(test, feature = "failpoints"))]
-pub use active::{configure_from_env, hit, remove, set};
+pub use active::{Armed, armed, configure_from_env, hit, remove, set};
 
 /// Without the `failpoints` feature a failpoint does nothing and the call is optimized away.
 #[cfg(not(any(test, feature = "failpoints")))]
diff --git a/crates/meep-core/src/ports.rs b/crates/meep-core/src/ports.rs
index 0e390e4..830c607 100644
--- a/crates/meep-core/src/ports.rs
+++ b/crates/meep-core/src/ports.rs
@@ -186,3 +186,21 @@ pub trait KeyCustody {
     /// Destroy the record's key. Only `delete` and restore call it (FR-010).
     fn destroy_record_key(&self, record: RecordId) -> Result<(), Error>;
 }
+
+/// The record of owner backups (T091, FR-042, FR-044; owner decisions D97-A, D98-A). The
+/// foundation's own port: features do not call it. `meep-backup` reaches the store only through
+/// it, so the backup crate never depends on storage (clean code A1).
+pub trait BackupLedger {
+    /// In one transaction, set the store's last successful backup time to `as_of` and append
+    /// `backup_made` with `AsOf` and `RecordCount` (D97-A). Returns the `seq` of that entry, so
+    /// "changed after" can leave the ledger's own entry out (FR-042).
+    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error>;
+
+    /// Whether the change log holds an entry after `snapshot_seq` other than `own` (FR-042,
+    /// SC-016). `own` is the seq `record_backup` returned, or `None` when recording failed
+    /// (D98-A): then every later entry counts.
+    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error>;
+
+    /// The last successful backup time, or `None` before the first one (FR-044).
+    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error>;
+}
diff --git a/crates/meep-core/src/testing.rs b/crates/meep-core/src/testing.rs
index a432b15..5812965 100644
--- a/crates/meep-core/src/testing.rs
+++ b/crates/meep-core/src/testing.rs
@@ -16,8 +16,8 @@ use crate::errors::Error;
 use crate::fragment::{BackupFragment, FormatVersion, LogHead, Problem, Snapshot};
 use crate::ids::{AccountId, RecordId};
 use crate::ports::{
-    Actor, ApplyError, Change, ChangeLog, Envelope, Event, EventKind, FoundationLog, KeyCustody,
-    LogEntryView, Outcome, Provenance, Record, RecordStore,
+    Actor, ApplyError, BackupLedger, Change, ChangeLog, Envelope, Event, EventKind, FoundationLog,
+    KeyCustody, LogEntryView, Outcome, Provenance, Record, RecordStore,
 };
 use serde_json::{Value, json};
 use sha2::{Digest, Sha256};
@@ -42,6 +42,7 @@ struct State {
     registry: Registry,
     log: Vec<LogEntryView>,
     read_only: bool,
+    last_backup: Option<OffsetDateTime>,
 }
 
 /// One in-memory store implementing `RecordStore`, `ChangeLog`, `FoundationLog` and
@@ -62,6 +63,7 @@ impl FakeStore {
                 registry: Registry::new(),
                 log: Vec::new(),
                 read_only: false,
+                last_backup: None,
             }),
         }
     }
@@ -357,6 +359,39 @@ impl ChangeLog for FakeStore {
     }
 }
 
+/// The same seq rules as the store (WDP-7b revision 1, N6): `backup_made` is a real log entry
+/// with the next dense seq, and "changed after" leaves only the ledger's own entry out.
+impl BackupLedger for FakeStore {
+    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error> {
+        let mut state = self.lock();
+        if state.read_only {
+            return Err(Error::StoreReadOnly);
+        }
+        let kind = EventKind::new("backup_made");
+        let details = vec![
+            DetailValue::AsOf(as_of),
+            DetailValue::RecordCount(record_count),
+        ];
+        state.registry.check_details(&kind, &details)?;
+        let now = self.clock.now().to_offset(UtcOffset::UTC);
+        state.push(now, None, kind.as_str(), details);
+        state.last_backup = Some(as_of);
+        Ok(state.log.len() as u64 - 1)
+    }
+
+    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error> {
+        Ok(self
+            .lock()
+            .log
+            .iter()
+            .any(|e| e.seq > snapshot_seq && Some(e.seq) != own))
+    }
+
+    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
+        Ok(self.lock().last_backup)
+    }
+}
+
 impl FoundationLog for FakeStore {
     fn append(
         &self,
diff --git a/crates/meep-storage/src/records.rs b/crates/meep-storage/src/records.rs
index 84ab7bf..fc449c9 100644
--- a/crates/meep-storage/src/records.rs
+++ b/crates/meep-storage/src/records.rs
@@ -38,8 +38,8 @@ use meep_core::envelope::AUTHORITY;
 use meep_core::errors::{Cause, Error};
 use meep_core::ids::{AccountId, RecordId};
 use meep_core::ports::{
-    Actor, ApplyError, Change, ChangeLog, Envelope, Event, EventKind, KeyCustody, LogEntryView,
-    Outcome, Provenance, Record, RecordStore,
+    Actor, ApplyError, BackupLedger, Change, ChangeLog, Envelope, Event, EventKind, KeyCustody,
+    LogEntryView, Outcome, Provenance, Record, RecordStore,
 };
 use rusqlite::{Connection, OptionalExtension, Transaction, params};
 use std::fmt;
@@ -872,6 +872,75 @@ impl RecordStore for Records {
     }
 }
 
+const SET_LAST_BACKUP: &str = "UPDATE store_header SET last_successful_backup_at = ?1 WHERE id = 1";
+/// An entry after the snapshot other than the ledger's own; with `?2` NULL every later entry
+/// counts, because `seq IS NOT NULL` is true for every row (D98-A).
+const CHANGED_AFTER: &str =
+    "SELECT EXISTS (SELECT 1 FROM change_log WHERE seq > ?1 AND seq IS NOT ?2)";
+
+impl BackupLedger for Records {
+    /// The header time and `backup_made` in one transaction (D97-A). The failpoint sits after
+    /// both writes and before the commit, so the crash and failure tests can prove that both
+    /// roll back together (D98-A, T086).
+    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error> {
+        self.writable()?;
+        let kind = EventKind::new("backup_made");
+        let details = vec![
+            DetailValue::AsOf(as_of),
+            DetailValue::RecordCount(record_count),
+        ];
+        self.registry()?.check_details(&kind, &details)?;
+        let now = self.now();
+        self.transact(false, |tx| {
+            sql::execute(
+                tx,
+                SET_LAST_BACKUP,
+                [stamp(as_of.to_offset(UtcOffset::UTC))?],
+            )
+            .map_err(|e| store_failed(&e))?;
+            let entry = log_store::append(
+                tx,
+                NewEntry {
+                    ts: now,
+                    record_alias: None,
+                    actor: Actor::Owner,
+                    outcome: Outcome::Ok,
+                    kind,
+                    details,
+                },
+            )?;
+            meep_core::failpoint!("ledger.record_backup.before_commit")
+                .map_err(|_| Error::StoreFailed { cause: Cause::None })?;
+            Ok(entry.entry().seq)
+        })
+    }
+
+    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error> {
+        let after = seq_param(snapshot_seq)?;
+        let own = own.map(seq_param).transpose()?;
+        let mut store = self.store()?;
+        sql::query_row(store.conn_mut(), CHANGED_AFTER, params![after, own], |r| {
+            r.get(0)
+        })
+        .map_err(|e| store_failed(&e))
+    }
+
+    /// The header's stored time. Text that does not read as RFC 3339 is `StoreFailed`, never a
+    /// silent "no backup yet" (WDP-7b revision 2, S2).
+    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
+        let header = self.store()?.header()?;
+        header
+            .last_successful_backup_at
+            .map(|text| parse_rfc3339(&text).map_err(|_| Error::StoreFailed { cause: Cause::None }))
+            .transpose()
+    }
+}
+
+/// A log `seq` as SQLite's signed integer, never by `as` (WDP-7b revision 1, N6).
+fn seq_param(seq: u64) -> Result<i64, Error> {
+    i64::try_from(seq).map_err(|_| Error::StoreFailed { cause: Cause::None })
+}
+
 impl KeyCustody for Records {
     /// HMAC-SHA-256 under the record key's purpose subkey (`keys::purpose_value`, T068).
     /// `RecordKeyDestroyed` once the key alone was destroyed; `NotFound` after a delete (D55-A).
diff --git a/specs/002-foundation/contracts/diagnostic-codes.md b/specs/002-foundation/contracts/diagnostic-codes.md
index 9661f9a..1265551 100644
--- a/specs/002-foundation/contracts/diagnostic-codes.md
+++ b/specs/002-foundation/contracts/diagnostic-codes.md
@@ -35,4 +35,6 @@ The registry of every diagnostic code the foundation can produce (ERR-01, NAMING
 | `E-BACKUP-DAMAGED` | `BackupDamaged` | A backup file is damaged or incomplete: no readable manifest, or a manifest member that does not read as this version writes it (D91-B) | `restore-backup-damaged` |
 | `E-BACKUP-BUILD-REFUSED` | `BackupBuildRefused` | A backup could not be assembled: a duplicate, reserved or malformed fragment ID, data a fragment's own count cannot read, or a snapshot with no change log (programmer error) | `internal-error` |
 
+Not an `Error` variant: `E-CLOCK-NO-LOCAL-OFFSET` is reported once per process when the local offset cannot be determined and times are shown in UTC (D99-A; `meep_core::clock`). It is code only; until the diagnostic log exists, it is dropped.
+
 Not an `Error` variant: `E-PANIC` is the fixed code the panic hook writes (ERR-01 item 1), followed by a repository path and line, or `<dep>` for a panic outside the repository.
diff --git a/specs/002-foundation/contracts/ports.md b/specs/002-foundation/contracts/ports.md
index 6da762a..012983c 100644
--- a/specs/002-foundation/contracts/ports.md
+++ b/specs/002-foundation/contracts/ports.md
@@ -40,6 +40,18 @@ Features add entries only by passing `events` to `save`, `update` and `delete` (
 
 Features never receive a record key, the store key or the recovery key. There is no operation that returns key material (FR-025, principle 15). Unlock methods and their wrapped copies of the data key (FOUND-12) are foundation-internal; no port exposes them, and v1.0 offers no way to add or replace one.
 
+## BackupLedger (foundation-internal)
+
+The record of owner backups. `meep-backup` reaches the store only through it, so the backup crate never depends on storage. Features do not call it (FOUND-08).
+
+| Operation | Behavior | Fails with |
+|---|---|---|
+| `record_backup(as_of, record_count)` | In one transaction, sets the store's last successful backup time to `as_of` and appends `backup_made` with `AsOf` and `RecordCount` (owner decision D97-A). Returns the `seq` of that entry | `StoreReadOnly`; `StoreFailed` (both writes roll back) |
+| `changed_after(snapshot_seq, own)` | Whether the change log holds an entry after `snapshot_seq` other than `own`, the seq `record_backup` returned. With `own` none, because recording failed (D98-A), every later entry counts (FR-042, SC-016) | `StoreFailed` |
+| `last_successful_backup()` | The last successful backup time, or none before the first one (FR-044). Stored text that does not read is an error, never none | `StoreFailed` |
+
+"Changed after" is decided by `seq`, never by clock time, so a clock that steps back cannot hide a later change.
+
 ## BackupFragment (contributed by each feature)
 
 | Member | Behavior |
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 0d8de37..8d7f92f 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -295,6 +295,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [ ] T143 [P] Write failing tests then implement in `crates/meep-storage/src/restore.rs` (it destroys keys, so it lives with storage, T097 and T105): "empty" means no records and no log entries other than the first; the problem list shows up to 100 grouped by feature with a count of the rest; "Replace everything" requires the NAMES-07 confirmation (typed confirmation, an explicit irreversible-loss warning, an offer to back up first) and leaves nothing recoverable (FR-017, CHK033, CHK034, CHK035)
 - [ ] T144 [P] Write failing tests then implement in `crates/meep-backup/src/manifest.rs`: a per-fragment format version, a newer major refused and an older read; the last-successful-backup time ignores restores and backups made elsewhere and reads "none" until the first new backup (FR-039, FR-044, CHK041, CHK042)
   - **Note 2026-12-06 (owner, D127-A):** the per-fragment version half is done in `crates/meep-backup/src/manifest.rs` (`check_fragment_versions`) and `tests/version.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): a greater major is refused, an older version and a greater minor are read. The last-successful-backup half (FR-044, CHK041) is open: it lands with the writer (7b) and restore (7c).
+  - **Note 2026-12-07 (orchestrator, reversible):** the reader is done in 7b1: `BackupLedger::last_successful_backup` (`crates/meep-storage/src/records.rs`, the fake in `meep-core`) and `meep_backup::last_backup_message`, which gives `last-successful-backup` with the local time at that instant or `last-successful-backup-none` (`crates/meep-backup/tests/last_backup.rs`, `crates/meep-storage/tests/backup_ledger.rs`). Recording it after a backup lands with the writer (7b2); a restore not setting it, with 7c.
 - [ ] T145 [P] Write failing tests then implement in `crates/meep-storage/src/lock.rs` and the start-up path: a running program means any program that opened the store through the lock; a refusal is also written to standard error and the process exits non-zero (FR-024, FR-035, CHK044, CHK045)
   - **Note 2026-11-30 (orchestrator, reversible):** lock part done: `crates/meep-storage/tests/startup_lock.rs` shows a start refused with `store-already-open` while another program holds the store through the lock, changing nothing, not even that program's unfinished first run (CHK044, D26). The standard-error line and the non-zero exit wait on owner decisions D30 and D31.
   - **Note 2026-11-30 (orchestrator, reversible):** standard-error part built as tested functions (owner decisions D30-A, D31-A, D34-A): `crates/meep-web/tests/refusal.rs` shows each refusal written as one line of its owner text with exit code 1, and `crates/meep-web/tests/store_dir.rs` shows the D32 store folder. T145 stays open until T161 has `main` call them, because until then no process exits on a refusal.
````

- **S2.2** Commit with the subject `Backup: the backup ledger, the last-backup reader and the local-time clock (002:T091, T144; D97-A, D98-A, D99-A)`.
- **S2.3** Second side: `backup_ledger` 9 passed, `backup_ledger_failpoint` 1 passed (with `--features failpoints`), `backup_ledger_fake` 4 passed (with `--features testing`), `last_backup` 5 passed.

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-backup/src/ledger.rs crates/meep-backup/src/lib.rs crates/meep-backup/src/time_text.rs crates/meep-backup/tests/last_backup.rs crates/meep-core/Cargo.toml crates/meep-core/src/clock.rs crates/meep-core/src/failpoint.rs crates/meep-core/src/ports.rs crates/meep-core/src/testing.rs crates/meep-core/tests/backup_ledger_fake.rs crates/meep-storage/src/records.rs crates/meep-storage/tests/backup_ledger.rs crates/meep-storage/tests/backup_ledger_failpoint.rs docs/directives/Meep-Directive-ORC_2026-12-07_1205-CT.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/contracts/ports.md specs/002-foundation/tasks.md " ]
if [ "$(git diff origin/main...HEAD -- Cargo.lock | grep -E '^[+-][^+-]' | grep -vE 'num_threads|libc|^\+\[\[package\]\]|^\+name|^\+version|^\+source|^\+checksum|^\+dependencies|^\+\]' | tr -d ' ')" != "" ]; then echo 'Cargo.lock changed beyond num_threads'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 399 --workspace
run 28 -p meep-backup
run 178 -p meep-storage --features plaintext-test-store
run 204 -p meep-storage --features in-memory-key-store
run 167 -p meep-storage --features failpoints
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

## S4. Finish

Push; open a draft PR titled `Backup: the backup ledger, the last-backup reader and the local-time clock (002:T091, T144; D97-A, D98-A, D99-A)`. The body lists both sides, the accept output, the findings it closes (F6, F7, F9 via seq, F14, S1 to S6, N6), the `num_threads` fact, and what moved to 7b2. Wait for CI. Don't mark it ready or merge.
