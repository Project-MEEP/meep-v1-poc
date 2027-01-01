//! A restore's prepare half, P1 to P6, on the product's own stack (spec 002 T093, T096, T097, T143;
//! directive 7c2b sections 3 and 5, 7c2b2; owner decisions D154 a, D155 a, D168; R7 for XDL11; DL18,
//! DL20, DL22, DL32, DL34). Each store is made by using the product (`support::prepare_kit`); each
//! backup by the product's builder, previewed by the product's preview, and read by meep-backup's
//! streaming import, as the shell will compose them (Q1). After every refusal the live store must be
//! unchanged, file for file and byte for byte, with nothing of the restore left beside it, and the
//! live store opened again through the normal start path (W4).
//!
//! Needs the test-only `failpoints` feature. Every test takes one lock, so the failpoints a test arms
//! are never hit by another. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A refusal hands back the opened store (W4), so its `Err` is large by design.
#![allow(clippy::result_large_err)]

#[path = "support/prepare_kit.rs"]
mod kit;

use kit::{Kit, Plenty, Scripted};
use meep_backup::restore_import::StreamingImport;
use meep_core::errors::{Cause, Error};
use meep_core::failpoint::{Action, armed};
use meep_core::fragment::BackupFragment;
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::Provenance;
use meep_core::restore::{LiveHead, PreviewPin, ReplaceConfirmation};
use meep_storage::keychain::{ComputerId, KeyStore, KeychainKey};
use meep_storage::records::Records;
use meep_storage::restore::fs::{Moved, RestoreFs, StdFs};
use meep_storage::restore::prepare::restore_prepare_with;
use meep_storage::restore::record::{self, Hashes, Phase, RestoreRecord, file_name};
use meep_storage::restore::rollback::LINK_PROBE_2;
use meep_storage::restore::space::{D168_MARGIN, FreeSpace};
use meep_storage::restore::{Prepared, RestoreRefusal, restore_prepare};
use meep_storage::startup::{self, Recovery, Started};
use std::cell::{Cell, RefCell};
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// One test at a time in this binary, so an armed failpoint is never hit by another test.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Prepare restoring the archive `source` reads, pinned by `pin`, into `records`.
fn prepare<'k>(
    kit: &'k Kit,
    records: Records,
    source: &mut dyn meep_backup::restore_check::ArchiveSource,
    pin: &PreviewPin,
    confirm: ReplaceConfirmation,
    space: &dyn FreeSpace,
) -> Result<Prepared<'k>, RestoreRefusal> {
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut import = StreamingImport::new(source, &fragments);
    restore_prepare(
        records,
        &kit.keys,
        &mut import,
        pin,
        confirm,
        kit.clock.clone(),
        space,
    )
}

/// A kit whose store holds the seeded records, its backup, and then one more note saved after it, so
/// the live store holds data the backup does not. The store is closed and opened again, so its log is
/// folded into its file and the file's bytes stay as they are while nothing writes.
fn kit_with_backup() -> (Kit, Records, Vec<u8>) {
    let kit = Kit::new();
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let bytes = kit::backup(&records);
    kit::save(
        &records,
        kit::NOTES,
        "synthetic later note",
        Provenance::Entered,
    );
    drop(records);
    let records = kit.records();
    (kit, records, bytes)
}

/// The refusal's reason, after checking the live store was opened again and holds `expected`.
fn refused(
    kit: &Kit,
    result: Result<Prepared<'_>, RestoreRefusal>,
    expected: &[meep_core::ports::Record],
) -> Error {
    let refusal = result.expect_err("the restore is refused");
    let open = match refusal.reopened {
        Some(Ok(open)) => open,
        Some(Err(r)) => panic!("not opened again: {r:?}"),
        None => panic!("not opened again: the rollback did not finish"),
    };
    let records = kit.records_of(open);
    assert_eq!(kit::all(&records), expected, "the live store is unchanged");
    refusal.reason
}

/// What every refused or rolled-back prepare must leave: the store folder as `before` but for
/// `restored-keys/` (D198), and the keychain holding only the live store's entry.
fn nothing_left(kit: &Kit, before: &std::collections::BTreeMap<String, [u8; 32]>) {
    assert_eq!(
        &kit.listing_but_restored_keys(),
        before,
        "the store folder is as it was"
    );
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
    assert_eq!(kit.keys.store_ids(), vec![kit.store_id()]);
}

/// DL18, T143, NAMES-07 (break P1: the typed confirmation not checked): a store that holds data is
/// replaced only when "Replace everything" is typed exactly; anything else refuses, touching nothing. An
/// empty store needs no confirmation.
#[test]
fn a_store_with_data_needs_replace_everything_typed() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    assert!(kit::preview(&records, &bytes).needs_replace_everything);
    let live = kit::all(&records);
    let before = kit.listing();
    let mut records = records;
    for confirm in [
        ReplaceConfirmation::NotNeeded,
        ReplaceConfirmation::Typed("replace everything".to_string()),
        ReplaceConfirmation::Typed("Replace everything ".to_string()),
    ] {
        let result = prepare(
            &kit,
            records,
            &mut Cursor::new(bytes.clone()),
            &pin,
            confirm,
            &Plenty,
        );
        assert_eq!(
            refused(&kit, result, &live),
            Error::RestoreNeedsReplaceEverything
        );
        nothing_left(&kit, &before);
        assert_eq!(kit.listing(), before, "refused before anything is made");
        records = kit.records();
    }
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes.clone()),
        &pin,
        kit::replace(),
        &Plenty,
    )
    .unwrap();
    drop(prepared);

    let empty = Kit::new();
    let records = empty.records();
    let pin = kit::pin(&records, &bytes);
    let prepared = prepare(
        &empty,
        records,
        &mut Cursor::new(bytes),
        &pin,
        ReplaceConfirmation::NotNeeded,
        &Plenty,
    );
    assert!(prepared.is_ok(), "an empty store needs no confirmation");
}

/// A kit whose store holds settings and one notice that was raised and one that was dismissed, made by the
/// product's own code, and nothing else (spec 010 FR-042).
fn kit_with_settings_and_notices() -> (Kit, Records) {
    use meep_core::address::Address;
    use meep_core::clock::Clock;
    use meep_core::detail::NoticeId;
    use meep_core::ports::RecordStore;
    use meep_core::ui::notices::{self, ArgValue, Notice, params_of};
    use meep_core::ui::settings::{self, Choice, Theme};
    let kit = Kit::new();
    let records = kit.records();
    for address in [settings::ADDRESS, notices::ADDRESS] {
        records
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    settings::change(&records, Choice::Theme(Theme::Dark)).unwrap();
    let raised = |id: NoticeId| {
        let args = params_of(id)
            .iter()
            .map(|(name, _)| (*name, ArgValue::Time(kit.clock.now())))
            .collect();
        let notice = Notice::new(id, args).unwrap();
        notices::raise_with(&records, kit.clock.as_ref(), Vec::new(), &notice)
            .unwrap()
            .last()
            .unwrap()
            .id
    };
    let gone = raised(NoticeId::BackupMade);
    raised(NoticeId::SaveFailed);
    notices::dismiss(&records, gone).unwrap();
    assert_eq!(records.list(None).len(), 2, "settings and one notice");
    (kit, records)
}

/// FR-042, T021, D208 (break: settings or notices counted as data): a store that holds only settings and notices,
/// one notice dismissed, needs no typed words, and another account's backup needs them only once such a store
/// holds data, which it does not.
#[test]
fn a_store_with_only_settings_and_notices_needs_no_typed_confirmation() {
    let _serial = serial();
    let (kit, records) = kit_with_settings_and_notices();
    let bytes = another_accounts_backup();
    assert!(!kit::preview(&records, &bytes).needs_replace_everything);
    let pin = kit::pin(&records, &bytes);
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        ReplaceConfirmation::NotNeeded,
        &Plenty,
    );
    assert!(prepared.is_ok(), "no words for settings and notices");
}

/// FR-042 (break: anything after settings and notices is let through): each of an ordinary record, a deleted
/// ordinary record, and an entry of a kind nobody here makes puts the words back, and the refusal touches nothing.
#[test]
fn anything_besides_settings_and_notices_needs_the_words_typed() {
    use meep_core::ports::{EventKind, FoundationLog, RecordStore};
    let _serial = serial();
    let bytes = another_accounts_backup();
    for case in ["record", "deleted record", "unknown entry"] {
        let (kit, records) = kit_with_settings_and_notices();
        match case {
            "record" => {
                kit::save(&records, kit::NOTES, "synthetic note", Provenance::Entered);
            }
            "deleted record" => {
                let id = kit::save(&records, kit::NOTES, "synthetic note", Provenance::Entered);
                records.delete(id, Vec::new()).unwrap();
            }
            _ => {
                records
                    .register_kind(EventKind::new("future_kind"), &[])
                    .unwrap();
                records
                    .append(EventKind::new("future_kind"), None, Vec::new())
                    .unwrap();
            }
        }
        assert!(
            kit::preview(&records, &bytes).needs_replace_everything,
            "{case}"
        );
        let pin = kit::pin(&records, &bytes);
        let live = kit::all(&records);
        let result = prepare(
            &kit,
            records,
            &mut Cursor::new(bytes.clone()),
            &pin,
            ReplaceConfirmation::NotNeeded,
            &Plenty,
        );
        assert_eq!(
            refused(&kit, result, &live),
            Error::RestoreNeedsReplaceEverything,
            "{case}"
        );
    }
}

/// A backup of another store, so of another account, made by using the product.
fn another_accounts_backup() -> Vec<u8> {
    let other = Kit::new();
    let records = other.records();
    kit::seed(&records, &other.clock);
    kit::backup(&records)
}

/// D167 C1 b, XDL13 (break 6: the second confirmation not asked): another account's backup replaces a
/// store that holds data only when "Replace everything" is typed twice. Fewer answers refuse at P1, with
/// nothing changed on disk or in the keychain.
#[test]
fn another_accounts_backup_needs_the_words_typed_twice() {
    let _serial = serial();
    let (kit, mut records, _) = kit_with_backup();
    let bytes = another_accounts_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    for (confirm, reason) in [
        (
            ReplaceConfirmation::NotNeeded,
            Error::RestoreNeedsReplaceEverything,
        ),
        (kit::replace(), Error::RestoreOtherAccount),
    ] {
        kit.keys.take_calls();
        let result = prepare(
            &kit,
            records,
            &mut Cursor::new(bytes.clone()),
            &pin,
            confirm,
            &Plenty,
        );
        let calls = kit.keys.take_calls();
        assert_eq!(refused(&kit, result, &live), reason);
        assert!(
            !calls
                .iter()
                .any(|c| c.starts_with("set") || c.starts_with("delete")),
            "{calls:?}"
        );
        nothing_left(&kit, &before);
        assert_eq!(kit.listing(), before, "refused before anything is made");
        records = kit.records();
    }
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace_twice(&pin),
        &Plenty,
    );
    assert!(prepared.is_ok(), "{:?}", prepared.err());
}

/// D167 C1 b (break: an answer typed on one preview taken for another): the words typed twice for one
/// backup confirm no other backup, though both are of another account. Prepare refuses at P1, with nothing
/// changed.
#[test]
fn a_confirmation_typed_for_one_backup_does_not_confirm_another() {
    let _serial = serial();
    let (kit, records, _) = kit_with_backup();
    let shown = kit::pin(&records, &another_accounts_backup());
    let bytes = another_accounts_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace_twice(&shown),
        &Plenty,
    );
    assert_eq!(
        refused(&kit, result, &live),
        Error::RestoreNeedsReplaceEverything
    );
    nothing_left(&kit, &before);
    assert_eq!(kit.listing(), before, "refused before anything is made");
}

/// D167 C1 b, N11 (break 7: the live account not checked again): the store previewed was the backup's own,
/// and the store prepared is another account's with its head at the same seq, so only the account tells
/// them apart. It refuses however often the words were typed, since the owner was never told.
#[test]
fn a_store_of_another_account_than_previewed_refuses() {
    let _serial = serial();
    let (_previewed, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    drop(records);
    let (kit, mut records, _) = kit_with_backup();
    assert_eq!(kit::pin(&records, &bytes).head_seq, pin.head_seq);
    let live = kit::all(&records);
    let before = kit.listing();
    for confirm in [kit::replace(), kit::replace_twice(&pin)] {
        let result = prepare(
            &kit,
            records,
            &mut Cursor::new(bytes.clone()),
            &pin,
            confirm,
            &Plenty,
        );
        assert_eq!(refused(&kit, result, &live), Error::RestoreStoreChanged);
        nothing_left(&kit, &before);
        assert_eq!(kit.listing(), before, "refused before anything is made");
        records = kit.records();
    }
}

/// D167 C1 b, N11, DL22 (break 8: the archive not checked against the pin): the backup previewed was the
/// owner's own, and the file is then exchanged for another account's: the one import pass finds it, and
/// the restore rolls back in the call.
#[test]
fn a_backup_exchanged_for_another_accounts_refuses() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(another_accounts_backup()),
        &pin,
        kit::replace(),
        &Plenty,
    );
    assert_eq!(refused(&kit, result, &live), Error::RestoreBackupChanged);
    nothing_left(&kit, &before);
}

/// A source that serves one archive on its first pass and another on every later one: a file replaced
/// between two reads. A pass starts with `byte_len`.
struct Swapped {
    first: Cursor<Vec<u8>>,
    then: Cursor<Vec<u8>>,
    passes: Cell<u32>,
}

impl Swapped {
    fn current(&mut self) -> &mut Cursor<Vec<u8>> {
        if self.passes.get() <= 1 {
            &mut self.first
        } else {
            &mut self.then
        }
    }
}

impl Read for Swapped {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.current().read(buf)
    }
}

impl Seek for Swapped {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.current().seek(pos)
    }
}

impl meep_backup::restore_check::ArchiveSource for Swapped {
    fn byte_len(&self) -> io::Result<u64> {
        self.passes.set(self.passes.get() + 1);
        let current = if self.passes.get() <= 1 {
            &self.first
        } else {
            &self.then
        };
        Ok(current.get_ref().len() as u64)
    }
}

/// DL22, DL32, R6 as restated, streaming condition a (break S13: the hash taken in one pass and the
/// records in another): a file that changed after the preview refuses with nothing staged; and the
/// records restored are the ones the hashing pass read, even when the file changes after that pass.
#[test]
fn prepare_imports_in_the_same_pass_that_hashes() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let changed = kit::backup(&records);
    assert_ne!(changed, bytes);
    let live = kit::all(&records);
    let before = kit.listing();

    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(changed.clone()),
        &pin,
        kit::replace(),
        &Plenty,
    );
    assert_eq!(refused(&kit, result, &live), Error::RestoreBackupChanged);
    nothing_left(&kit, &before);

    let mut source = Swapped {
        first: Cursor::new(bytes.clone()),
        then: Cursor::new(changed),
        passes: Cell::new(0),
    };
    let records = kit.records();
    let backed_up: Vec<_> = kit::all(&records)
        .into_iter()
        .filter(|r| r.content != b"synthetic later note")
        .collect();
    let prepared = prepare(&kit, records, &mut source, &pin, kit::replace(), &Plenty)
        .expect("the previewed file, read once");
    assert_eq!(source.passes.get(), 1, "one pass over the archive");
    let staged = kit::staged(&kit.dir, &kit.keys, kit.clock.clone());
    assert_eq!(kit::all(&staged), backed_up);
    drop(staged);
    drop(prepared);
}

/// A source that fails its `n`-th read, as an unplugged drive does (D170 B3 a).
struct FailsAt {
    inner: Cursor<Vec<u8>>,
    reads: Vec<(u64, usize)>,
    fail_at: Option<usize>,
}

impl Read for FailsAt {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.fail_at == Some(self.reads.len()) {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "synthetic: the drive is gone",
            ));
        }
        let at = self.inner.position();
        let n = self.inner.read(buf)?;
        self.reads.push((at, n));
        Ok(n)
    }
}

impl Seek for FailsAt {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl meep_backup::restore_check::ArchiveSource for FailsAt {
    fn byte_len(&self) -> io::Result<u64> {
        Ok(self.inner.get_ref().len() as u64)
    }
}

/// Where the local entry named `name` starts in the archive: its local header (30 bytes, then the name).
fn entry_at(bytes: &[u8], name: &str) -> u64 {
    let at = bytes
        .windows(name.len())
        .position(|w| w == name.as_bytes())
        .expect("the entry's local name");
    (at - 30) as u64
}

/// DL34 (iii), streaming condition b (break S14: the staging left behind): a source that fails during
/// the one pass (in the manifest, in a fragment's data, and after the last entry) refuses with
/// `BackupUnreadable` and rolls back in the call: nothing staged, the record gone, the new keychain entry
/// deleted, the live store unchanged.
#[test]
fn a_read_error_mid_stream_rolls_back_with_nothing_staged() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();

    // One pass that succeeds, to see where each read falls.
    let mut watched = FailsAt {
        inner: Cursor::new(bytes.clone()),
        reads: Vec::new(),
        fail_at: None,
    };
    let prepared = prepare(&kit, records, &mut watched, &pin, kit::replace(), &Plenty).unwrap();
    drop(prepared);
    let reads = watched.reads;
    // The first read of an entry's local header, and the first read of its data after it.
    let header = |name: &str| {
        let at = entry_at(&bytes, name);
        reads
            .iter()
            .position(|(from, _)| *from >= at && *from < at + 30 + name.len() as u64)
            .unwrap()
    };
    let data = |name: &str| {
        let start = entry_at(&bytes, name) + 30 + name.len() as u64;
        reads
            .iter()
            .position(|(from, n)| *from >= start && *n > 0 && *from < start + 64)
            .unwrap()
    };
    let points = [
        ("the manifest", header("manifest.json")),
        ("a fragment's data", data("data/sample-notes.json")),
        ("after the last entry", reads.len() - 1),
    ];
    for (place, n) in points {
        let records = kit.records();
        let mut source = FailsAt {
            inner: Cursor::new(bytes.clone()),
            reads: Vec::new(),
            fail_at: Some(n),
        };
        kit.keys.take_calls();
        let result = prepare(&kit, records, &mut source, &pin, kit::replace(), &Plenty);
        assert_eq!(
            refused(&kit, result, &live),
            Error::BackupUnreadable,
            "{place}"
        );
        nothing_left(&kit, &before);
    }
}

/// DL34 (i), M8 (break P2: no rollback in the call): a full disk while the staged store is written
/// rolls back in the call: nothing staged, no record, the new keychain entry deleted. The rollback is
/// prepare's own, through its file-system port, not left for the start that opens the store again.
#[test]
fn a_full_disk_while_staging_rolls_back_in_the_call() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let _full = armed(
        "restore.staging.write",
        Action::ErrorAt(io::ErrorKind::StorageFull, 2),
    );
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    let fs = Watching::default();
    let result = restore_prepare_with(
        &fs,
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &Plenty,
    );
    assert_eq!(
        refused(&kit, result, &live),
        Error::StoreFailed {
            cause: Cause::Io(io::ErrorKind::StorageFull)
        }
    );
    nothing_left(&kit, &before);
    let removed = fs.removed.borrow();
    for name in [
        "restore.staging/store.db",
        "restore.staging/store.keys",
        "store.restore.1",
    ] {
        assert!(removed.iter().any(|r| r == name), "{name}: {removed:?}");
    }
}

/// X4(c), 7c2b1 ruling 6 (break P3: a missing id made up instead of refused): with no computer id to
/// read back, prepare refuses before it writes anything, and never sets a keychain entry.
#[test]
fn no_computer_id_refuses_before_anything_is_written() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    kit.keys.hide_computer_id.set(true);
    kit.keys.take_calls();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    );
    let calls = kit.keys.take_calls();
    assert_eq!(refused(&kit, result, &live), Error::RestoreNoComputerId);
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with("set") || c.starts_with("delete")),
        "{calls:?}"
    );
    nothing_left(&kit, &before);
    assert_eq!(kit.listing(), before, "refused before anything is made");
}

/// D188, D3 (break DN1: another computer's Done record not refused): a Done record left by another
/// computer refuses a restore here with `E-RESTORE-OTHER-COMPUTER`, and it and everything else in the
/// store folder stay exactly as they were, so that computer can still finish its keychain work.
#[test]
fn another_computers_done_record_refuses_and_is_left_untouched() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let other = RestoreRecord {
        generation: 1,
        phase: Phase::Done,
        old_store_id: StoreId::new(),
        new_store_id: kit.store_id(),
        old_files: Hashes {
            db: [0x01; 32],
            keys: [0x02; 32],
            log: None,
        },
        staged_files: Some(Hashes {
            db: [0x03; 32],
            keys: [0x04; 32],
            log: None,
        }),
        computer_id: ComputerId::from_bytes([0x22; 16]),
        adopted_by_recovery_key: false,
        keychain_pending: vec![StoreId::new()],
        safety: None,
    };
    std::fs::write(kit.dir.join(file_name(1)), record::encode(&other).unwrap()).unwrap();
    let before = kit.listing();
    kit.keys.take_calls();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    );
    let calls = kit.keys.take_calls();
    assert_eq!(refused(&kit, result, &live), Error::RestoreOtherComputer);
    assert_eq!(
        kit.listing(),
        before,
        "the store folder and the record are as they were"
    );
    assert_eq!(kit.keys.store_ids(), vec![kit.store_id()]);
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with("set") || c.starts_with("delete")),
        "{calls:?}"
    );
}

/// Codex on #159, test 3 (break T3: a refusal after a partial cleanup not undone): with an earlier
/// restore's Done record whose keychain work only partly succeeds, a restore that is then refused (the
/// data changed after the preview) leaves the rewritten Done record with what is still pending, and
/// the live store opened again, never closed.
#[test]
fn a_refusal_after_a_partial_cleanup_reopens_the_store() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let mut pin = kit::pin(&records, &bytes);
    let LiveHead::At(Some(seq)) = pin.head_seq else {
        panic!("a sound store has a head: {pin:?}");
    };
    pin.head_seq = LiveHead::At(Some(seq + 1));
    let live = kit::all(&records);
    let (gone, stays) = (StoreId::new(), StoreId::new());
    for id in [gone, stays] {
        kit.keys
            .set(&id, &KeychainKey::from_bytes([0x5a; 32]))
            .unwrap();
    }
    let done = RestoreRecord {
        generation: 1,
        phase: Phase::Done,
        old_store_id: StoreId::new(),
        new_store_id: kit.store_id(),
        old_files: Hashes {
            db: [0x01; 32],
            keys: [0x02; 32],
            log: None,
        },
        staged_files: Some(Hashes {
            db: [0x03; 32],
            keys: [0x04; 32],
            log: None,
        }),
        computer_id: kit.keys.computer_id().unwrap().expect("this computer's id"),
        adopted_by_recovery_key: false,
        keychain_pending: vec![gone, stays],
        safety: None,
    };
    std::fs::write(kit.dir.join(file_name(1)), record::encode(&done).unwrap()).unwrap();
    kit.keys.refuse_delete_of.borrow_mut().insert(stays);
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    );
    assert_eq!(refused(&kit, result, &live), Error::RestoreStoreChanged);
    let ids = kit.keys.store_ids();
    assert!(!ids.contains(&gone), "the delete that worked is kept done");
    assert!(ids.contains(&stays), "the refused delete is still pending");
    let names = kit.restore_names();
    assert_eq!(names, vec![file_name(2)], "{names:?}");
}

/// V6, R3 (break P4: the log not checked after the close): a reader holding the live store's log open
/// keeps it from being emptied, so the store cannot be closed cleanly and the restore refuses "store
/// busy", writing nothing.
#[test]
fn a_busy_wal_refuses_store_busy() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    // A second reader of the live store, as another window would hold it, with a read open.
    let data_key = meep_storage::slots::unwrap_with_keychain(&kit.dir, &kit.keys)
        .unwrap()
        .unwrap();
    let reader = Records::new(
        meep_storage::store::Store::open_read_only(&kit.dir, &data_key.db_key().unwrap()).unwrap(),
        data_key.record_wrap_subkey().unwrap(),
        kit.clock.clone(),
        meep_storage::records::Access::ReadOnly,
    )
    .unwrap()
    .with_snapshot_source(&kit.dir, data_key.db_key().unwrap());
    let held = reader.snapshot().unwrap();
    kit::save(
        &records,
        kit::TASKS,
        "synthetic task, held in the log",
        Provenance::Entered,
    );
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    kit.keys.take_calls();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    );
    let calls = kit.keys.take_calls();
    assert_eq!(refused(&kit, result, &live), Error::RestoreStoreBusy);
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
    assert!(!calls.iter().any(|c| c.starts_with("set")), "{calls:?}");
    drop(held);
}

/// The product's file system, except that a hard link to the link probe's second name fails as a
/// volume without hard links fails it (X10).
struct NoProbeLinks;

impl RestoreFs for NoProbeLinks {
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        StdFs.list(dir)
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]> {
        StdFs.sha256(path)
    }
    fn len(&self, path: &Path) -> io::Result<u64> {
        StdFs.len(path)
    }
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        StdFs.write_new(path, bytes)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        StdFs.remove_file(path)
    }
    fn create_dir(&self, path: &Path) -> io::Result<()> {
        StdFs.create_dir(path)
    }
    fn remove_empty_dir(&self, dir: &Path, folder: &Path) -> io::Result<()> {
        StdFs.remove_empty_dir(dir, folder)
    }
    fn flush_dir(&self, dir: &Path) -> io::Result<()> {
        StdFs.flush_dir(dir)
    }
    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<Moved> {
        if to.file_name().is_some_and(|n| n == LINK_PROBE_2) {
            return Err(io::Error::from(io::ErrorKind::Unsupported));
        }
        StdFs.rename_no_replace(from, to)
    }
}

/// X10, I44 (break P5: the link probe skipped): a volume without hard links is found by the probe in
/// staging, before the staged store is made and long before C1; the restore rolls back in the call.
#[test]
fn no_hard_links_refuses_before_c1() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    kit.keys.take_calls();
    let result = restore_prepare_with(
        &NoProbeLinks,
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &Plenty,
    );
    let calls = kit.keys.take_calls();
    assert_eq!(refused(&kit, result, &live), Error::RestoreNoHardLinks);
    assert!(!calls.iter().any(|c| c.starts_with("set")), "{calls:?}");
    nothing_left(&kit, &before);
}

/// X3, X10 (7c2b2 finding; break P5b: a record's link failure reported as a failed write): a record gets
/// its name by a hard link, so on a volume without hard links the first record write fails, before the
/// probe; that is the same refusal, and its temporary file is removed by name.
#[test]
fn a_record_write_without_hard_links_refuses_no_hard_links() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    meep_durable::probe::no_links_next();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    );
    assert_eq!(refused(&kit, result, &live), Error::RestoreNoHardLinks);
    nothing_left(&kit, &before);
}

/// DL20, T093, T096, I6, I9, D154 a (break P6: a restored record given a new id, as a save gives it):
/// the staged store holds exactly the backup's records, each with its id, address, provenance, both
/// times to the nanosecond and its content, under the backup's account, and every one reads.
#[test]
fn a_restore_keeps_ids_times_provenance_and_content() {
    let _serial = serial();
    let source = Kit::new();
    let records = source.records();
    kit::seed(&records, &source.clock);
    let bytes = kit::backup(&records);
    let backed_up = kit::all(&records);
    drop(records);

    let (kit, records, _) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace_twice(&pin),
        &Plenty,
    )
    .unwrap();
    let staged = kit::staged(&kit.dir, &kit.keys, kit.clock.clone());
    let restored = kit::all(&staged);
    assert_eq!(restored.len(), 4);
    assert_eq!(
        restored, backed_up,
        "ids, address, provenance, times, content"
    );
    assert!(
        restored
            .iter()
            .any(|r| r.envelope.created_at != r.envelope.updated_at)
    );
    assert!(
        restored
            .iter()
            .all(|r| r.envelope.account_id == pin.account_id)
    );
    assert_eq!(staged.left_out(), 0, "no row left out (I12, I19)");
    drop(staged);
    drop(prepared);
}

/// I9, T097 (break P7: `restored_from_backup` not appended): the staged store's history starts new:
/// its genesis entry, then one `restored_from_backup` with the date, and no entry per record.
#[test]
fn the_new_log_is_created_then_restored_from_backup() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    )
    .unwrap();
    let staged = kit::staged(&kit.dir, &kit.keys, kit.clock.clone());
    let log = staged.read_log(0..100);
    let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["store_created", "restored_from_backup"]);
    assert_eq!(
        log[1].details,
        vec![
            meep_core::detail::DetailValue::Date(
                meep_core::clock::parse_rfc3339(kit::AT).unwrap().date()
            ),
            meep_core::detail::DetailValue::RecordCount(
                u32::try_from(meep_core::ports::RecordStore::list(&staged, None).len()).unwrap()
            ),
        ]
    );
    assert_eq!(staged.verify(), Ok(2));
    drop(staged);
    drop(prepared);
}

/// N14, W4 (break P8: dropping a `Prepared` keeps what it made): a cancel rolls back and opens the live
/// store again; a `Prepared` dropped unused rolls back too, so the next start opens the live store with
/// nothing of the restore beside it.
#[test]
fn cancel_and_drop_roll_back_and_reopen() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes.clone()),
        &pin,
        kit::replace(),
        &Plenty,
    )
    .unwrap();
    assert!(
        kit.restore_names()
            .contains(&"restore.staging/".to_string())
    );
    assert_eq!(
        kit.keys.store_ids().len(),
        2,
        "the new store's entry is set"
    );
    let cancelled = prepared.cancel();
    let records = kit.records_of(cancelled.reopened.expect("undone").expect("opened again"));
    assert_eq!(kit::all(&records), live);
    nothing_left(&kit, &before);

    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    )
    .unwrap();
    drop(prepared);
    nothing_left(&kit, &before);
    match startup::start(&kit.dir, &kit.keys, Recovery::NotGiven, kit.clock.as_ref()) {
        Ok(Started::Opened(open)) => assert_eq!(kit::all(&kit.records_of(open)), live),
        _ => panic!("the live store opens normally"),
    }
}

/// N19 (break P9: the key not used never named): a restore undone after its new recovery key was shown
/// says so and names the key's ID; one undone before it was shown says nothing about it.
#[test]
fn a_rollback_after_the_key_was_shown_names_the_key_not_used() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes.clone()),
        &pin,
        kit::replace(),
        &Plenty,
    )
    .unwrap();
    let key_id = prepared.recovery_key().key_id();
    let cancelled = prepared.cancel();
    assert_eq!(
        cancelled.key_not_used,
        Some(OwnerMessage {
            id: MessageId::RestoreKeyNotUsed,
            args: vec![("key_id", key_id.to_string())],
        })
    );
    let records = kit.records_of(cancelled.reopened.unwrap().unwrap());
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    )
    .unwrap();
    assert_eq!(prepared.cancel().key_not_used, None);
}

/// D168, EXE review Q8 (break D1: the pre-flight's free-space check skipped): free space below the
/// estimate plus 512 MiB (the floor, here above 10%) refuses at P1, touching nothing, and names the
/// shortfall; exactly enough passes.
#[test]
fn too_little_free_space_refuses_at_p1() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let floor = D168_MARGIN.floor_bytes;
    let needed = pin.known_data_bytes + floor;
    kit.keys.take_calls();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes.clone()),
        &pin,
        kit::replace(),
        &Scripted::new(&[needed - 1]),
    );
    let calls = kit.keys.take_calls();
    assert_eq!(
        refused(&kit, result, &live),
        Error::RestoreNoSpace { needed: 1 }
    );
    assert!(!calls.iter().any(|c| c.starts_with("set")), "{calls:?}");
    nothing_left(&kit, &before);

    let records = kit.records();
    let prepared = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Scripted::new(&[needed, floor]),
    );
    assert!(
        prepared.is_ok(),
        "exactly the estimate and the margin is enough"
    );
}

/// D168, EXE review Q8 (break D2: the check before Staged skipped): free space that drops below the
/// margin while the store is staged refuses at P6, with the staged store's real size, and rolls back.
#[test]
fn free_space_that_drops_while_staging_refuses_at_p6() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let plenty: u64 = 1 << 40;
    let margin = D168_MARGIN.bytes(plenty);
    assert_eq!(
        margin,
        plenty / 10,
        "10% of the free space is above the floor"
    );
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Scripted::new(&[plenty, margin - 1]),
    );
    assert_eq!(
        refused(&kit, result, &live),
        Error::RestoreNoSpace { needed: 1 }
    );
    nothing_left(&kit, &before);
}

/// R7 with I20 and M10 (break R7-P1: the comparison not made): with the test-only tamper seam on, one
/// restored record is stored one second off, so the staged store does not equal the backup; prepare
/// refuses, and the keychain shows the new entry set then deleted and the live entry never written.
#[test]
fn a_mismatch_at_p5_refuses_and_changes_nothing() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let live = kit::all(&records);
    let before = kit.listing();
    let old = kit.store_id().to_string();
    let _tamper = armed(
        "restore.sink.tamper",
        Action::ErrorAt(io::ErrorKind::Other, 1),
    );
    kit.keys.take_calls();
    let result = prepare(
        &kit,
        records,
        &mut Cursor::new(bytes),
        &pin,
        kit::replace(),
        &Plenty,
    );
    let calls = kit.keys.take_calls();
    assert_eq!(
        refused(&kit, result, &live),
        Error::RestoreMismatch { count: 1 }
    );
    nothing_left(&kit, &before);
    let writes: Vec<&String> = calls
        .iter()
        .filter(|c| c.starts_with("set") || c.starts_with("delete"))
        .collect();
    assert_eq!(writes.len(), 2, "{calls:?}");
    let new = writes[0]
        .strip_prefix("set ")
        .expect("the new entry set first");
    assert_eq!(writes[1], &format!("delete {new}"));
    assert_ne!(new, old, "the live store's entry is never written");
}

/// The product's file system, keeping a copy of every file written: each record generation as written.
#[derive(Default)]
struct Watching {
    written: RefCell<Vec<(String, Vec<u8>)>>,
    /// Every file removed, as its folder and name.
    removed: RefCell<Vec<String>>,
}

impl RestoreFs for Watching {
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        StdFs.list(dir)
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        StdFs.read(path)
    }
    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]> {
        StdFs.sha256(path)
    }
    fn len(&self, path: &Path) -> io::Result<u64> {
        StdFs.len(path)
    }
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        self.written.borrow_mut().push((name, bytes.to_vec()));
        StdFs.write_new(path, bytes)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
        let folder = path.parent().map(name).unwrap_or_default();
        let entry = if folder == "restore.staging" {
            format!("{folder}/{}", name(path))
        } else {
            name(path)
        };
        self.removed.borrow_mut().push(entry);
        StdFs.remove_file(path)
    }
    fn create_dir(&self, path: &Path) -> io::Result<()> {
        StdFs.create_dir(path)
    }
    fn remove_empty_dir(&self, dir: &Path, folder: &Path) -> io::Result<()> {
        StdFs.remove_empty_dir(dir, folder)
    }
    fn flush_dir(&self, dir: &Path) -> io::Result<()> {
        StdFs.flush_dir(dir)
    }
    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<Moved> {
        StdFs.rename_no_replace(from, to)
    }
}

/// The phase of each record generation written, in order.
fn phases(fs: &Watching) -> Vec<String> {
    fs.written
        .borrow()
        .iter()
        .filter(|(name, _)| name.starts_with("store.restore."))
        .map(|(_, bytes)| {
            let record: serde_json::Value = serde_json::from_slice(bytes).unwrap();
            record["phase"].as_str().unwrap().to_string()
        })
        .collect()
}

/// R7 "before Staged" (break R7-P2: Staged recorded before the comparison): with the tamper seam on,
/// the record's phase history never holds Staged; without it, Staged follows Prepared.
#[test]
fn the_comparison_runs_before_staged_is_recorded() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let pin = kit::pin(&records, &bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let run = |records: Records, fs: &Watching| {
        let mut source = Cursor::new(bytes.clone());
        let mut import = StreamingImport::new(&mut source, &fragments);
        restore_prepare_with(
            fs,
            records,
            &kit.keys,
            &mut import,
            &pin,
            kit::replace(),
            kit.clock.clone(),
            &Plenty,
        )
        .map(drop)
        .map_err(|r| {
            (
                r.reason,
                r.reopened.map(|o| o.map(|open| kit.records_of(open))),
            )
        })
    };
    let tampered = Watching::default();
    let records = {
        let _tamper = armed(
            "restore.sink.tamper",
            Action::ErrorAt(io::ErrorKind::Other, 1),
        );
        match run(records, &tampered) {
            Err((Error::RestoreMismatch { .. }, Some(Ok(records)))) => records,
            other => panic!(
                "refused as a mismatch, and opened again: {:?}",
                other.err().map(|e| e.0)
            ),
        }
    };
    assert_eq!(phases(&tampered), ["prepared"]);
    let clean = Watching::default();
    assert!(run(records, &clean).is_ok());
    assert_eq!(phases(&clean), ["prepared", "staged"]);
}
