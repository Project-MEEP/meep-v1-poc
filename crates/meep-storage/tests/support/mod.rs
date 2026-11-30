//! Shared test harness for the storage tests (spec 002 T031; PLAN-27, FR-015, FR-024).
//! Each test target includes it with `mod support;`; not every target uses every helper.
#![allow(dead_code)]

use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_storage::store::{DbKey, Store};

pub mod scan;
#[cfg(feature = "in-memory-key-store")]
pub mod startup_kit;

/// The store file name inside a store directory (data-model.md file names).
pub const STORE_FILE: &str = "store.db";
/// The write-ahead log beside it.
pub const WAL_FILE: &str = "store.db-wal";
/// The fixed creation time the harness clock reports.
pub const CREATED_AT: &str = "2026-11-29T16:00:00Z";

/// A synthetic database key: 32 copies of `fill`.
pub fn key(fill: u8) -> DbKey {
    DbKey::from_bytes([fill; 32])
}

/// A clock fixed at `CREATED_AT`.
pub fn clock() -> FixedClock {
    FixedClock::new(parse_rfc3339(CREATED_AT).expect("CREATED_AT is RFC 3339"))
}

/// A temporary directory holding a closed store keyed with `key(fill)`. The directory and the
/// store are removed when the returned value is dropped.
pub fn temp_store(fill: u8) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temporary directory");
    drop(Store::create(dir.path(), &key(fill), &clock()).expect("create the store"));
    dir
}

/// True when `needle` occurs anywhere in `haystack`.
pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// Exit codes of `crash_child` (see `src/bin/crash_child.rs`).
pub mod child_exit {
    pub const OK: i32 = 0;
    pub const USAGE: i32 = 2;
    pub const INJECTED: i32 = 3;
    pub const STORE_ERROR: i32 = 4;
    /// A `terminate` failpoint (meep-core `FAILPOINT_EXIT_CODE`).
    pub const TERMINATED: i32 = meep_core::failpoint::FAILPOINT_EXIT_CODE;
}

/// Run one `crash_child` operation on `dir` with `key(fill)` and the failpoints in `spec`
/// (`name=action;…`, empty for none), and return its exit code.
#[cfg(feature = "failpoints")]
pub fn run_child(op: &str, dir: &std::path::Path, fill: u8, spec: &str) -> i32 {
    std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
        .arg(op)
        .arg(dir)
        .arg(fill.to_string())
        .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
        .status()
        .expect("start crash_child")
        .code()
        .expect("crash_child exited with a code")
}

/// A second process holding the store open (the two-process helper for the lock tests).
#[cfg(feature = "failpoints")]
pub struct HeldStore {
    child: std::process::Child,
}

#[cfg(feature = "failpoints")]
impl HeldStore {
    /// Start a child that opens the store at `dir` with `key(fill)` and wait until it has.
    pub fn start(dir: &std::path::Path, fill: u8) -> HeldStore {
        use std::io::BufRead;
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
            .arg("hold")
            .arg(dir)
            .arg(fill.to_string())
            .env(meep_core::failpoint::FAILPOINTS_ENV, "")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("start crash_child hold");
        let stdout = child.stdout.take().expect("child stdout");
        let mut line = String::new();
        std::io::BufReader::new(stdout)
            .read_line(&mut line)
            .expect("read from crash_child");
        assert_eq!(line, "ready\n", "the holding child opened the store");
        HeldStore { child }
    }

    /// Close the child's stdin so it closes the store and exits; return its exit code.
    pub fn release(mut self) -> i32 {
        drop(self.child.stdin.take());
        self.child
            .wait()
            .expect("wait for crash_child hold")
            .code()
            .expect("crash_child exited with a code")
    }
}
