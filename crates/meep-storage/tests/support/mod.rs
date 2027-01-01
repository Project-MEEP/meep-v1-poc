//! Shared test harness for the storage tests (spec 002 T031; PLAN-27, FR-015, FR-024).
//! Each test target includes it with `mod support;`; not every target uses every helper.
#![allow(dead_code)]

use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
use meep_storage::keychain::KeyStore;
use meep_storage::startup::{self, Recovery, Refusal, Started};
use meep_storage::store::{DbKey, Store};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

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

/// Runs the test `name` of this program again in a process of its own, where this gives `true`, and ends that
/// process after 60 seconds. Opening a named pipe can wait for ever, and SQLite may then hold a lock of the
/// whole process, so a thread left behind could hold up the other tests.
pub fn in_own_process(name: &str) -> bool {
    const ALONE: &str = "MEEP_TEST_ALONE";
    if std::env::var_os(ALONE).is_some() {
        return true;
    }
    let child = Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", name])
        .env(ALONE, "1")
        .stdout(Stdio::piped())
        .spawn()
        .expect("start this program again");
    let output = ended_in_time(child);
    let told = String::from_utf8_lossy(&output.stdout);
    // A name that is no test runs nothing, and that is no pass.
    assert!(told.contains("1 passed"), "{name}: {told}");
    false
}

/// What `child` wrote to its pipes and how it ended: by itself, or by force after 60 seconds.
pub fn ended_in_time(mut child: Child) -> Output {
    let end = Instant::now() + Duration::from_secs(60);
    while child.try_wait().expect("its state").is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    child.wait_with_output().expect("its output")
}

/// A named pipe at `at` that nobody writes to. Its owner may read and write it (mode `600`), or only read it
/// (`400`): then SQLite opens it for reading, which waits for ever.
#[cfg(unix)]
pub fn make_pipe(at: &std::path::Path, mode: &str) {
    let made = Command::new("mkfifo").args(["-m", mode]).arg(at).status();
    assert!(made.is_ok_and(|status| status.success()), "mkfifo");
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
    meep_storage::store::set_up_once().expect("set up the engine");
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

/// Held while this test binary launches a process, and while it starts a store.
static LAUNCH_OR_START: Mutex<()> = Mutex::new(());

/// Run `f` while no other test of this binary launches a process or starts a store. On Linux a process
/// being launched holds a copy of every open file until its exec closes them, the store's lock included,
/// so a store just closed here can look open ("already open") to the next start. `lock.rs` waits for the
/// same effect.
pub fn alone<T>(f: impl FnOnce() -> T) -> T {
    // A test that failed while it held this has nothing half-done in it.
    let _held = LAUNCH_OR_START
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    f()
}

/// Launch `command`. It has its own program, and no copy of this one's files, when this returns:
/// `crash_child` writes `running` before anything else, and the mutex is held until that line has
/// been read (#223). On Linux the child can hold copies of our open files, the store's lock among
/// them, for about 1 ms after `spawn` returns. Children still run in parallel: only the start is
/// serialized. The child's stdin and stdout are piped; the line is read byte by byte, so whatever the
/// child writes after it is still there for the caller to read.
pub fn launch(command: &mut Command) -> Child {
    use std::io::Read;
    /// The longest a child may take to write its first line. It is held while the mutex is.
    const FIRST_LINE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let name = format!("{command:?}");
    alone(|| {
        let mut child = command.spawn().expect("start the child process");
        let mut out = child.stdout.take().expect("the child's stdout");
        // The line is read on its own thread, byte by byte, so whatever the child writes after it is
        // still in the pipe; the pipe comes back with the line.
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut line = Vec::new();
            let mut byte = [0u8; 1];
            while line.last() != Some(&b'\n') {
                match out.read(&mut byte) {
                    Ok(1) => line.push(byte[0]),
                    _ => break,
                }
            }
            let _ = sender.send((out, line));
        });
        let got = receiver.recv_timeout(FIRST_LINE_DEADLINE).ok();
        let first_line_ok = got.as_ref().is_some_and(|(_, line)| line == b"running\n");
        if !first_line_ok {
            // No line, or a wrong one: end the child (which ends the reader) and reap it before any
            // assertion, so nothing is left running.
            let _ = child.kill();
            let _ = child.wait();
        }
        assert!(
            got.is_some(),
            "the child did not write `running` within {FIRST_LINE_DEADLINE:?}: {name}"
        );
        let (out, line) = got.expect("checked above");
        assert!(
            first_line_ok,
            "the first line of the child (it ended or wrote something else): {line:?}: {name}"
        );
        child.stdout = Some(out);
        child
    })
}

/// Launch `command`, wait for it to end, and return its exit code. Its stdout (a line or two) is
/// read to the end, so the child never waits on a full pipe.
pub fn exit_code(command: &mut Command) -> i32 {
    launch(command)
        .wait_with_output()
        .expect("wait for the child process")
        .status
        .code()
        .expect("the child process exited with a code")
}

/// Start the store in `dir` with the key this computer keeps, as every later run does. For a test binary
/// that also launches processes.
pub fn start(
    dir: &std::path::Path,
    keys: &dyn KeyStore,
    at: &dyn Clock,
) -> Result<Started, Refusal> {
    alone(|| startup::start(dir, keys, Recovery::NotGiven, at))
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
    exit_code(
        Command::new(env!("CARGO_BIN_EXE_crash_child"))
            .arg(op)
            .arg(dir)
            .arg(fill.to_string())
            .env(meep_core::failpoint::FAILPOINTS_ENV, spec),
    )
}

/// A second process holding the store open (the two-process helper for the lock tests).
#[cfg(feature = "failpoints")]
pub struct HeldStore {
    child: Child,
}

#[cfg(feature = "failpoints")]
impl HeldStore {
    /// Start a child that opens the store at `dir` with `key(fill)` and wait until it has.
    pub fn start(dir: &std::path::Path, fill: u8) -> HeldStore {
        use std::io::BufRead;
        let mut child = launch(
            Command::new(env!("CARGO_BIN_EXE_crash_child"))
                .arg("hold")
                .arg(dir)
                .arg(fill.to_string())
                .env(meep_core::failpoint::FAILPOINTS_ENV, "")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped()),
        );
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
