//! Crash-test child process (spec 002 T031; PLAN-18, PLAN-27, FR-015). Built only with the
//! test-only `failpoints` feature, so a release build never contains it (FOUND-07).
//!
//! Usage: `crash_child <create|open|hold|save> <absolute store dir> <key fill byte>`,
//! `crash_child delete <absolute store dir> <key fill byte> <record id>`, or
//! `crash_child apply <absolute store dir> <key fill byte> <record id to update> <record id to
//! delete>`, or `crash_child backup <absolute store dir> <key fill byte> <target dir> <as_of RFC
//! 3339> [save]` (T086, D102-A): an owner backup of the two sample fragments into the target folder
//! at a fixed `as_of`; with `save`, one record is saved after the snapshot and `saved` is printed
//! as soon as that save returns, before the backup is written. Failpoints come from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after`
//! wrap the operation; the store's own failpoints fire inside it. `hold` opens the store, writes
//! `ready` on stdout and keeps it open until stdin closes (the two-process helper). `delete`, `save`
//! and `apply` open the store under the data key of 32 fill bytes with the record store, where the
//! `delete.*` (T067), `save.*` (T058), `update.*` and `apply.*` (T057) failpoints fire. `save`
//! saves one record at the fixture address; `apply` runs one batch that updates the first record,
//! deletes the second and saves a new one. `restore` (7c2b2's kill rows) is described at `fn restore`;
//! `rescue` (T101) at `fn rescue`;
//! `restore-commit` and `restore-start` (7c2b3's) at `fn restore` and `fn restore_start`.

#![forbid(unsafe_code)]

use meep_core::address::Address;
use meep_core::clock::SystemClock;
use meep_core::detail::NoticeId;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{ApplyError, Change, Provenance, RecordStore};
use meep_core::ui::notices;
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::{DbKey, Store};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

/// The operation finished.
const EXIT_OK: u8 = 0;
/// The arguments or the failpoint spec could not be read.
const EXIT_USAGE: u8 = 2;
/// A failpoint returned an injected I/O error.
const EXIT_INJECTED: u8 = 3;
/// The store refused or failed the operation; for `save` and `apply`, the store failed it
/// (`StoreFailed`, shown as `save-failed`), and for `apply` the failure names no change.
const EXIT_STORE_ERROR: u8 = 4;
/// `save` or `apply` was refused for another reason than a store failure, or `apply` reported a
/// store failure as one change's.
const EXIT_REFUSED: u8 = 5;

/// The fixture address `save` and `apply` write at (a synthetic address).
const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

fn main() -> ExitCode {
    // First, before anything can fail or end the process: the test launcher waits for this line,
    // because until the child has run this far it can still hold copies of its parent's open files
    // (#223).
    let mut out = std::io::stdout();
    let _ = out.write_all(b"running\n").and_then(|()| out.flush());
    let args: Vec<String> = std::env::args().collect();
    let (Some(op), Some(dir), Some(fill)) = (args.get(1), args.get(2), args.get(3)) else {
        return ExitCode::from(EXIT_USAGE);
    };
    let Ok(fill) = fill.parse::<u8>() else {
        return ExitCode::from(EXIT_USAGE);
    };
    if meep_core::failpoint::configure_from_env().is_err() {
        return ExitCode::from(EXIT_USAGE);
    }
    let dir = Path::new(dir);
    let id = |n: usize| args.get(n).and_then(|id| id.parse::<RecordId>().ok());
    match op.as_str() {
        "delete" => {
            let Some(id) = id(4) else {
                return ExitCode::from(EXIT_USAGE);
            };
            return match records(dir, fill).and_then(|r| r.delete(id, Vec::new())) {
                Ok(()) => ExitCode::from(EXIT_OK),
                Err(_) => ExitCode::from(EXIT_STORE_ERROR),
            };
        }
        "first-run" | "first-undo" => return first_run(dir, op == "first-undo"),
        "save" => return exit(save(dir, fill)),
        "restore" | "restore-commit" => {
            let (Some(archive), Some(keychain)) = (args.get(4), args.get(5)) else {
                return ExitCode::from(EXIT_USAGE);
            };
            let commit = op == "restore-commit";
            return restore(dir, Path::new(archive), Path::new(keychain), commit);
        }
        "restore-start" => {
            let Some(keychain) = args.get(5) else {
                return ExitCode::from(EXIT_USAGE);
            };
            return restore_start(dir, Path::new(keychain));
        }
        "backup" => {
            let (Some(target), Some(as_of)) = (args.get(4), args.get(5)) else {
                return ExitCode::from(EXIT_USAGE);
            };
            let Ok(as_of) = meep_core::clock::parse_rfc3339(as_of) else {
                return ExitCode::from(EXIT_USAGE);
            };
            let with_save = args.get(6).is_some_and(|a| a == "save");
            return backup(dir, fill, Path::new(target), as_of, with_save);
        }
        "rescue" => {
            let (Some(target), Some(as_of), Some(keychain)) =
                (args.get(4), args.get(5), args.get(6))
            else {
                return ExitCode::from(EXIT_USAGE);
            };
            let Ok(as_of) = meep_core::clock::parse_rfc3339(as_of) else {
                return ExitCode::from(EXIT_USAGE);
            };
            return rescue(dir, Path::new(target), as_of, Path::new(keychain));
        }
        "notice-raise" => {
            let Some(update) = id(4) else {
                return ExitCode::from(EXIT_USAGE);
            };
            return match notice_raise(dir, fill, update) {
                Ok(()) => ExitCode::from(EXIT_OK),
                Err(ApplyError {
                    index: None,
                    error: Error::StoreFailed { .. },
                }) => ExitCode::from(EXIT_STORE_ERROR),
                Err(_) => ExitCode::from(EXIT_REFUSED),
            };
        }
        "notice-dismiss" => {
            let Some(notice) = id(4) else {
                return ExitCode::from(EXIT_USAGE);
            };
            let done = notice_records(dir, fill).and_then(|r| notices::dismiss(&r, notice));
            return exit(done);
        }
        "apply" => {
            let (Some(update), Some(delete)) = (id(4), id(5)) else {
                return ExitCode::from(EXIT_USAGE);
            };
            return match apply(dir, fill, update, delete) {
                Ok(()) => ExitCode::from(EXIT_OK),
                Err(ApplyError {
                    index: None,
                    error: Error::StoreFailed { .. },
                }) => ExitCode::from(EXIT_STORE_ERROR),
                Err(_) => ExitCode::from(EXIT_REFUSED),
            };
        }
        _ => {}
    }
    let key = DbKey::from_bytes([fill; 32]);
    if meep_core::failpoint!("crash_child.before").is_err() {
        return ExitCode::from(EXIT_INJECTED);
    }
    let opened = match op.as_str() {
        "create" => Store::create(dir, &key, &SystemClock),
        "open" | "hold" => Store::open(dir, &key),
        _ => return ExitCode::from(EXIT_USAGE),
    };
    let Ok(store) = opened else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    // The store is still open here, so a `terminate` failpoint ends the process with it open.
    if meep_core::failpoint!("crash_child.after").is_err() {
        return ExitCode::from(EXIT_INJECTED);
    }
    if op == "hold" {
        hold();
    }
    drop(store);
    ExitCode::from(EXIT_OK)
}

/// The record store over the store in `dir` under the data key of 32 `fill` bytes, with the
/// fixture address registered.
fn records(dir: &Path, fill: u8) -> Result<Records, Error> {
    let data_key = DataKey::from_bytes([fill; 32]);
    let store = Store::open(dir, &data_key.db_key()?)?;
    let records = Records::new(
        store,
        data_key.record_wrap_subkey()?,
        Arc::new(SystemClock),
        Access::ReadWrite,
    )?;
    records.register_address(Address::parse(NOTES)?)?;
    Ok(records)
}

/// Save one record at the fixture address (T058).
fn save(dir: &Path, fill: u8) -> Result<(), Error> {
    let content = b"Synthetic content saved by the crash child.".to_vec();
    records(dir, fill)?
        .save(NOTES, content, Provenance::Entered, Vec::new())
        .map(|_| ())
}

/// T086 (D102-A): an owner backup of the two sample fragments into `target` at a fixed `as_of`.
/// It writes only inside `target`, which the test made (L11). Exit codes: OK; INJECTED for an
/// injected I/O error (`BackupFailed { cause: Io }`); REFUSED for `BackupRecordsLeftOut`;
/// STORE_ERROR for anything else. A `terminate` failpoint ends the process with its own code.
fn backup(
    dir: &Path,
    fill: u8,
    target: &Path,
    as_of: time::OffsetDateTime,
    with_save: bool,
) -> ExitCode {
    use meep_backup::write_backup;
    use meep_core::errors::Cause;
    use meep_core::testing::SampleFragment;
    let clock = Arc::new(meep_core::clock::FixedClock::new(as_of));
    let records = match sample_records(dir, fill, clock.clone()) {
        Ok(records) => records,
        Err(_) => return ExitCode::from(EXIT_STORE_ERROR),
    };
    let Ok(snapshot) = records.snapshot() else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    if with_save {
        let saved = records.save(
            SAMPLE_NOTES,
            b"Synthetic record saved during the backup.".to_vec(),
            Provenance::Entered,
            Vec::new(),
        );
        if saved.is_err() {
            return ExitCode::from(EXIT_STORE_ERROR);
        }
        let mut out = std::io::stdout();
        if out
            .write_all(b"saved\n")
            .and_then(|()| out.flush())
            .is_err()
        {
            return ExitCode::from(EXIT_STORE_ERROR);
        }
    }
    let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
    match write_backup(
        &snapshot,
        &[&notes, &tasks],
        &records,
        clock.as_ref(),
        target,
    ) {
        Ok(_) => ExitCode::from(EXIT_OK),
        // Any I/O cause counts as injected: in these tests the only I/O failures are the
        // failpoints' (review N3 on #138). A real disk error would read the same here.
        Err(Error::BackupFailed {
            cause: Cause::Io(_),
        }) => ExitCode::from(EXIT_INJECTED),
        Err(Error::BackupRecordsLeftOut { .. }) => ExitCode::from(EXIT_REFUSED),
        Err(_) => ExitCode::from(EXIT_STORE_ERROR),
    }
}

/// T101: a rescue backup of the damaged store in `dir` into `target` at a fixed `as_of`, with the keychain kept
/// in `keychain`. Usage: `crash_child rescue <absolute store dir> <key fill byte, not used> <target dir> <as_of
/// RFC 3339> <keychain file>`. Exit codes: OK for a new file; REFUSED when one was already there; INJECTED for
/// an injected I/O error; STORE_ERROR for anything else.
fn rescue(dir: &Path, target: &Path, as_of: time::OffsetDateTime, keychain: &Path) -> ExitCode {
    use meep_backup::{RescueOutcome, write_rescue};
    use meep_core::errors::Cause;
    use meep_core::testing::SampleFragment;
    use meep_storage::damaged::{Unlock, View, view_fixture};
    use meep_storage::keychain::FileKeyStore;
    use meep_storage::startup::{self, FolderOutcome};
    let keys = FileKeyStore::at(keychain);
    let Ok(FolderOutcome::Locked(folder)) = startup::try_lock(dir) else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    let Ok(View::Damaged(session)) = view_fixture(folder, Unlock::Keychain(&keys), |_| vec![])
    else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    let clock = meep_core::clock::FixedClock::new(as_of);
    let Ok(source) = session.rescue_source(&clock) else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
    match write_rescue(&source, &[&notes, &tasks], &clock, target) {
        Ok(RescueOutcome::Made(_)) => ExitCode::from(EXIT_OK),
        Ok(RescueOutcome::AlreadyThere(_)) => ExitCode::from(EXIT_REFUSED),
        Err(Error::BackupFailed {
            cause: Cause::Io(_),
        }) => ExitCode::from(EXIT_INJECTED),
        Err(_) => ExitCode::from(EXIT_STORE_ERROR),
    }
}

/// The sample fragments' note address and its task twin (meep-core's synthetic fragments).
const SAMPLE_NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
const SAMPLE_TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";

/// The record store with a snapshot source and the sample addresses registered, on `clock`.
fn sample_records(
    dir: &Path,
    fill: u8,
    clock: Arc<meep_core::clock::FixedClock>,
) -> Result<Records, Error> {
    let data_key = DataKey::from_bytes([fill; 32]);
    let store = Store::open(dir, &data_key.db_key()?)?;
    let records = Records::new(
        store,
        data_key.record_wrap_subkey()?,
        clock,
        Access::ReadWrite,
    )?
    .with_snapshot_source(dir, data_key.db_key()?);
    records.register_address(Address::parse(SAMPLE_NOTES)?)?;
    records.register_address(Address::parse(SAMPLE_TASKS)?)?;
    Ok(records)
}

/// A volume with far more room than the tests need (D168's probe is the composer's).
struct Plenty;

impl meep_storage::restore::space::FreeSpace for Plenty {
    fn free_bytes(&self, _: &Path) -> std::io::Result<u64> {
        Ok(1 << 40)
    }
}

/// The restore's kill rows (directive 7c2b, 7c2b2 and 7c2b3). Usage: `crash_child restore <absolute
/// store dir> <key fill byte> <archive file> <keychain file>`, or `restore-commit` with the same
/// arguments. Start the store with the keychain kept in `keychain` (test-only `FileKeyStore`), preview
/// `archive`, and prepare restoring it, where the `restore.*` failpoints fire. `restore` then drops the
/// `Prepared`, which rolls it back; `restore-commit` types the new key back as shown (D165) and commits.
/// Exit codes: OK when prepare reached Staged (and, with `restore-commit`, the commit returned with the
/// new store open); REFUSED when the restore refused; STORE_ERROR when the store, the preview or the
/// archive could not be read. A `terminate` failpoint ends the process with its own code.
fn restore(dir: &Path, archive: &Path, keychain: &Path, commit: bool) -> ExitCode {
    use meep_backup::restore_check::restore_preview;
    use meep_backup::restore_import::StreamingImport;
    use meep_core::fragment::BackupFragment;
    use meep_core::restore::{REPLACE_EVERYTHING, ReplaceConfirmation};
    use meep_core::testing::SampleFragment;
    use meep_storage::keychain::FileKeyStore;
    use meep_storage::startup::{self, Recovery, Started};
    let keys = FileKeyStore::at(keychain);
    let clock: Arc<dyn meep_core::clock::Clock> = Arc::new(SystemClock);
    let Ok(Started::Opened(open)) = startup::start(dir, &keys, Recovery::NotGiven, &SystemClock)
    else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    let Ok(records) = open.into_records(clock.clone()) else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    for address in [SAMPLE_NOTES, SAMPLE_TASKS] {
        let registered = Address::parse(address).and_then(|a| records.register_address(a));
        if registered.is_err() {
            return ExitCode::from(EXIT_STORE_ERROR);
        }
    }
    let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let pin = std::fs::File::open(archive).ok().and_then(|mut file| {
        // D197: a live store that cannot be read is previewed as that, never as an empty one.
        records
            .read_live(|live| restore_preview(live, &mut file, &fragments))
            .ok()?
            .pin
    });
    let (Some(pin), Ok(mut file)) = (pin, std::fs::File::open(archive)) else {
        return ExitCode::from(EXIT_STORE_ERROR);
    };
    let mut import = StreamingImport::new(&mut file, &fragments);
    let confirm = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    match meep_storage::restore::restore_prepare(
        records,
        &keys,
        &mut import,
        &pin,
        confirm,
        clock,
        &Plenty,
    ) {
        Ok(prepared) if commit => {
            let shown = prepared.recovery_key().printed();
            let Ok(confirmed) = prepared.confirm_recovery_key(&shown) else {
                return ExitCode::from(EXIT_REFUSED);
            };
            match meep_storage::restore::restore_commit(prepared, confirmed) {
                Ok(restored) if restored.open.is_ok() => ExitCode::from(EXIT_OK),
                _ => ExitCode::from(EXIT_REFUSED),
            }
        }
        Ok(prepared) => {
            drop(prepared);
            ExitCode::from(EXIT_OK)
        }
        Err(_) => ExitCode::from(EXIT_REFUSED),
    }
}

/// 7c2b3's kill rows inside recovery. Usage: `crash_child restore-start <absolute store dir> <key fill
/// byte> - <keychain file>`: a start with the keychain kept in `keychain`, where the recovery's
/// `restore.*` failpoints fire. OK when the store opened; REFUSED when the start refused.
fn restore_start(dir: &Path, keychain: &Path) -> ExitCode {
    use meep_storage::keychain::FileKeyStore;
    use meep_storage::startup::{self, Recovery};
    let keys = FileKeyStore::at(keychain);
    match startup::start(dir, &keys, Recovery::NotGiven, &SystemClock) {
        Ok(_) => ExitCode::from(EXIT_OK),
        Err(_) => ExitCode::from(EXIT_REFUSED),
    }
}

/// One batch: update `update`, delete `delete`, save a new record (T057).
fn apply(dir: &Path, fill: u8, update: RecordId, delete: RecordId) -> Result<(), ApplyError> {
    let whole = |error| ApplyError { index: None, error };
    let records = records(dir, fill).map_err(whole)?;
    let expected_updated_at = records.read(update).map_err(whole)?.envelope.updated_at;
    records
        .apply(vec![
            Change::Update {
                id: update,
                expected_updated_at,
                content: b"Synthetic content updated in a batch.".to_vec(),
                events: Vec::new(),
            },
            Change::Delete {
                id: delete,
                events: Vec::new(),
            },
            Change::Save {
                address: NOTES.to_string(),
                content: b"Synthetic content saved in a batch.".to_vec(),
                provenance: Provenance::Entered,
                events: Vec::new(),
            },
        ])
        .map(|_| ())
}

/// `crash_child notice-raise <dir> <fill> <record id to update>` runs one batch that updates that record and
/// raises a notice with it; `crash_child notice-dismiss <dir> <fill> <notice record id>` dismisses a notice.
/// The record store with the fixture address and the notices address registered (spec 010 T037).
fn notice_records(dir: &Path, fill: u8) -> Result<Records, Error> {
    let records = records(dir, fill)?;
    records.register_address(Address::parse(notices::ADDRESS)?)?;
    Ok(records)
}

/// One batch: update `update`, and raise a notice in the same transaction (spec 010 T037).
fn notice_raise(dir: &Path, fill: u8, update: RecordId) -> Result<(), ApplyError> {
    let whole = |error| ApplyError { index: None, error };
    let records = notice_records(dir, fill).map_err(whole)?;
    let expected_updated_at = records.read(update).map_err(whole)?.envelope.updated_at;
    let Ok(notice) = notices::Notice::new(NoticeId::SaveFailed, Vec::new()) else {
        return Err(whole(Error::NotFound));
    };
    let change = Change::Update {
        id: update,
        expected_updated_at,
        content: b"Synthetic content updated with a notice.".to_vec(),
        events: Vec::new(),
    };
    notices::raise_with(&records, &SystemClock, vec![change], &notice).map(|_| ())
}

/// The exit code for `save`: a store failure is told apart from a refusal.
fn exit(result: Result<(), Error>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::from(EXIT_OK),
        Err(Error::StoreFailed { .. }) => ExitCode::from(EXIT_STORE_ERROR),
        Err(_) => ExitCode::from(EXIT_REFUSED),
    }
}

/// Tell the parent the store is open, then wait until the parent closes stdin.
fn hold() {
    let mut out = std::io::stdout();
    if out.write_all(b"ready\n").and_then(|()| out.flush()).is_ok() {
        let mut sink = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut sink);
    }
}

/// FR-002. Never use the platform keychain. The undo case deliberately adds
/// a staged file that real slot creation does not need, then fails the set.
fn first_run(dir: &Path, undo: bool) -> ExitCode {
    use meep_core::ids::StoreId;
    use meep_storage::keychain::{KeyStore, KeychainKey};
    use meep_storage::startup::{self, Recovery, Started};

    struct SetupKeys<'a>(Option<&'a Path>);
    impl KeyStore for SetupKeys<'_> {
        fn get(&self, _: &StoreId) -> Result<Option<KeychainKey>, Error> {
            Ok(None)
        }
        fn set(&self, _: &StoreId, _: &KeychainKey) -> Result<(), Error> {
            if let Some(dir) = self.0 {
                std::fs::write(dir.join("store.keys.new"), b"synthetic")
                    .map_err(|_| Error::StoreMissing)?;
                return Err(Error::StoreReadOnly);
            }
            Ok(())
        }
        fn delete(&self, _: &StoreId) -> Result<(), Error> {
            Ok(())
        }
    }

    let keys = SetupKeys(undo.then_some(dir));
    let Ok(Started::Created { mut setup }) =
        startup::start(dir, &keys, Recovery::NotGiven, &SystemClock)
    else {
        return ExitCode::from(EXIT_REFUSED);
    };
    let Some(key) = setup.show_once() else {
        return ExitCode::from(EXIT_REFUSED);
    };
    let typed = key.printed();
    if meep_core::failpoint!("first.shown").is_err() || setup.confirm_first_run(&typed).is_err() {
        return ExitCode::from(EXIT_REFUSED);
    }
    let _ = meep_core::failpoint!("first.released");
    ExitCode::SUCCESS
}
