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

/// A second, raw connection to the encrypted store in `dir` made under the data key `data_key`.
/// The test derives the database key itself (HKDF-SHA-256, label `meep/db-key/v1`), so it checks
/// the stored rows without any crate-only access (T065, T067).
pub fn keyed(dir: &std::path::Path, data_key: &[u8; 32]) -> rusqlite::Connection {
    // Random, then overwritten: no constant ever reaches a key parameter (PL-57).
    let mut db_key: [u8; 32] = rand::random();
    hkdf::Hkdf::<sha2::Sha256>::new(None, data_key)
        .expand(meep_storage::keys::DB_KEY_LABEL, &mut db_key)
        .expect("derive the database key");
    let conn = rusqlite::Connection::open(dir.join(STORE_FILE)).expect("open the store file");
    let hex = data_encoding::HEXLOWER.encode(&db_key);
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{hex}'\"; PRAGMA cipher_compatibility = 4;"
    ))
    .expect("key the raw connection");
    conn
}

/// Record `id`'s own key, unwrapped by the test from its stored `wrapped_key` and `wrap_nonce`
/// under the record-wrapping subkey `wrap` (data-model.md record_keys; D44), so a test can look
/// for the key's bytes (T065) or recompute a purpose value (T066).
pub fn unwrap_record_key(
    wrap: &[u8; 32],
    id: meep_core::ids::RecordId,
    wrapped: &[u8],
    nonce: &[u8],
) -> Vec<u8> {
    use chacha20poly1305::aead::{AeadInOut, KeyInit};
    use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
    let cipher = XChaCha20Poly1305::new_from_slice(wrap).expect("a 32-byte subkey");
    let mut aad = meep_storage::records::RECORD_KEY_AAD_LABEL.to_vec();
    aad.extend_from_slice(id.as_uuid().as_bytes());
    let (body, tag) = wrapped.split_at(32);
    let mut key = body.to_vec();
    let nonce: [u8; 24] = nonce.try_into().expect("a 24-byte nonce");
    cipher
        .decrypt_inout_detached(
            &XNonce::from(nonce),
            &aad,
            key.as_mut_slice().into(),
            &Tag::try_from(tag).expect("a 16-byte tag"),
        )
        .expect("the stored key unwraps");
    key
}

/// Exit codes of `crash_child` (see `src/bin/crash_child.rs`).
pub mod child_exit {
    pub const OK: i32 = 0;
    pub const USAGE: i32 = 2;
    pub const INJECTED: i32 = 3;
    pub const STORE_ERROR: i32 = 4;
    pub const REFUSED: i32 = 5;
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
