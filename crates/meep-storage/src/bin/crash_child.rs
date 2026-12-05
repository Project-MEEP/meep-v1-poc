//! Crash-test child process (spec 002 T031; PLAN-18, PLAN-27, FR-015). Built only with the
//! test-only `failpoints` feature, so a release build never contains it (FOUND-07).
//!
//! Usage: `crash_child <create|open|hold> <absolute store dir> <key fill byte>`, or
//! `crash_child delete <absolute store dir> <key fill byte> <record id>`. Failpoints come from
//! `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after` wrap the operation; the store's
//! own failpoints fire inside it. `hold` opens the store, writes `ready` on stdout and keeps it open
//! until stdin closes (the two-process helper). `delete` opens the store under the data key of 32
//! fill bytes and deletes the record with the record store, where the `delete.*` failpoints fire
//! (T067).

#![forbid(unsafe_code)]

use meep_core::clock::SystemClock;
use meep_core::ids::RecordId;
use meep_core::ports::RecordStore;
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
/// The store refused or failed the operation.
const EXIT_STORE_ERROR: u8 = 4;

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
    if op == "delete" {
        let Some(Ok(id)) = args.get(4).map(|id| id.parse::<RecordId>()) else {
            return ExitCode::from(EXIT_USAGE);
        };
        return match delete(dir, fill, id) {
            Ok(()) => ExitCode::from(EXIT_OK),
            Err(_) => ExitCode::from(EXIT_STORE_ERROR),
        };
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

/// Delete record `id` with the record store over the store in `dir` (T067).
fn delete(dir: &Path, fill: u8, id: RecordId) -> Result<(), meep_core::errors::Error> {
    let data_key = DataKey::from_bytes([fill; 32]);
    let store = Store::open(dir, &data_key.db_key()?)?;
    let records = Records::new(
        store,
        data_key.record_wrap_subkey()?,
        Arc::new(SystemClock),
        Access::ReadWrite,
    )?;
    records.delete(id, Vec::new())
}

/// Tell the parent the store is open, then wait until the parent closes stdin.
fn hold() {
    let mut out = std::io::stdout();
    if out.write_all(b"ready\n").and_then(|()| out.flush()).is_ok() {
        let mut sink = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut sink);
    }
}
