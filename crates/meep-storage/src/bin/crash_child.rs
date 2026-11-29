//! Crash-test child process (spec 002 T031; PLAN-18, PLAN-27, FR-015). Built only with the
//! test-only `failpoints` feature, so a release build never contains it (FOUND-07).
//!
//! Usage: `crash_child <create|open|hold> <absolute store dir> <key fill byte>`. Failpoints come
//! from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after` wrap the operation; the
//! store core's own failpoints fire inside it as they are added. `hold` opens the store, writes
//! `ready` on stdout and keeps it open until stdin closes (the two-process helper).

#![forbid(unsafe_code)]

use meep_core::clock::SystemClock;
use meep_storage::store::{DbKey, Store};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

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

/// Tell the parent the store is open, then wait until the parent closes stdin.
fn hold() {
    let mut out = std::io::stdout();
    if out.write_all(b"ready\n").and_then(|()| out.flush()).is_ok() {
        let mut sink = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut sink);
    }
}
