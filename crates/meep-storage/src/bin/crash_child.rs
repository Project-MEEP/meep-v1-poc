//! Crash-test child process (spec 002 T031; PLAN-18, PLAN-27, FR-015). Built only with the
//! test-only `failpoints` feature, so a release build never contains it (FOUND-07).
//!
//! Usage: `crash_child <create|open|hold|save> <absolute store dir> <key fill byte>`,
//! `crash_child delete <absolute store dir> <key fill byte> <record id>`, or
//! `crash_child apply <absolute store dir> <key fill byte> <record id to update> <record id to
//! delete>`. Failpoints come from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after`
//! wrap the operation; the store's own failpoints fire inside it. `hold` opens the store, writes
//! `ready` on stdout and keeps it open until stdin closes (the two-process helper). `delete`, `save`
//! and `apply` open the store under the data key of 32 fill bytes with the record store, where the
//! `delete.*` (T067), `save.*` (T058), `update.*` and `apply.*` (T057) failpoints fire. `save`
//! saves one record at the fixture address; `apply` runs one batch that updates the first record,
//! deletes the second and saves a new one.

#![forbid(unsafe_code)]

use meep_core::address::Address;
use meep_core::clock::SystemClock;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{ApplyError, Change, Provenance, RecordStore};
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
        "save" => return exit(save(dir, fill)),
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
