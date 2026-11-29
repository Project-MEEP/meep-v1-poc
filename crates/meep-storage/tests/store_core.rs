//! The encrypted store core (spec 002 T022; FR-001, FR-003, FR-007, SC-001, PLAN-14, PLAN-18,
//! directive 0730 S3). Synthetic keys and ids only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::ids::{AccountId, StoreId};
use meep_storage::store::{DbKey, Store};
use std::path::Path;

const STORE_FILE: &str = "store.db";
const CREATED_AT: &str = "2026-11-28T07:30:00Z";

fn key(fill: u8) -> DbKey {
    DbKey::from_bytes([fill; 32])
}

fn clock() -> FixedClock {
    FixedClock::new(parse_rfc3339(CREATED_AT).unwrap())
}

fn store_path(dir: &Path) -> std::path::PathBuf {
    dir.join(STORE_FILE)
}

/// Create a store, then close it so the write-ahead log is folded into the file.
fn create_closed(dir: &Path, fill: u8) {
    let store = Store::create(dir, &key(fill), &clock()).unwrap();
    drop(store);
}

fn dir_entries(dir: &Path) -> usize {
    std::fs::read_dir(dir).unwrap().count()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// FR-001, PLAN-14: a store is created with a raw key and opens again with the same key.
#[test]
fn a_store_is_created_and_reopened_with_its_key() {
    let dir = tempfile::tempdir().unwrap();
    create_closed(dir.path(), 0x11);
    assert!(Store::open(dir.path(), &key(0x11)).is_ok());
}

/// FR-007, data-model.md store_header: version 1, two different random ids, the clock's time.
#[test]
fn the_header_holds_format_version_one_and_fresh_ids() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::create(dir.path(), &key(0x11), &clock()).unwrap();
    let header = store.header().unwrap();
    assert_eq!(header.format_version, 1);
    // Canonical hyphenated UUID v4 only: FromStr refuses anything else.
    assert!(header.store_id.to_string().parse::<StoreId>().is_ok());
    assert!(header.account_id.to_string().parse::<AccountId>().is_ok());
    assert_ne!(header.store_id.to_string(), header.account_id.to_string());
    assert_eq!(header.created_at, CREATED_AT);
    assert_eq!(header.last_successful_backup_at, None);

    // The header read from a reopened store is the same one.
    drop(store);
    let reopened = Store::open(dir.path(), &key(0x11)).unwrap();
    assert_eq!(reopened.header().unwrap(), header);
}

/// FR-003, D10: a wrong key is refused, and the refusal does not say why.
#[test]
fn opening_with_a_wrong_key_is_refused_as_key_rejected() {
    let dir = tempfile::tempdir().unwrap();
    create_closed(dir.path(), 0x11);
    let refused = Store::open(dir.path(), &key(0x22)).err();
    assert_eq!(refused, Some(Error::StoreKeyRejected));
}

/// FR-003, D10: a file that is not a store looks the same as a wrong key, and is left untouched.
#[test]
fn a_file_that_is_not_a_store_is_refused_as_key_rejected() {
    let dir = tempfile::tempdir().unwrap();
    // Synthetic pseudo-random bytes (a fixed linear congruential sequence, not secret).
    let mut state: u32 = 0x1234_5678;
    let junk: Vec<u8> = (0..8192)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    std::fs::write(store_path(dir.path()), &junk).unwrap();

    let refused = Store::open(dir.path(), &key(0x11)).err();
    assert_eq!(refused, Some(Error::StoreKeyRejected));
    assert_eq!(std::fs::read(store_path(dir.path())).unwrap(), junk);
}

/// FR-003, SC-001: without the key the file cannot be read as a database.
#[test]
fn the_store_cannot_be_read_without_a_key() {
    let dir = tempfile::tempdir().unwrap();
    create_closed(dir.path(), 0x11);
    let plain = rusqlite::Connection::open(store_path(dir.path())).unwrap();
    let read = plain.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    });
    assert!(read.is_err());
}

/// FR-003, D10: opening where no store exists is refused, and opening does not create one.
#[test]
fn opening_a_missing_store_is_refused_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let refused = Store::open(dir.path(), &key(0x11)).err();
    assert_eq!(refused, Some(Error::StoreMissing));
    assert_eq!(dir_entries(dir.path()), 0);
}

/// FR-015, D10: create never overwrites. The refusal changes nothing, and the first key still works.
#[test]
fn create_refuses_an_existing_store_and_leaves_it_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    create_closed(dir.path(), 0x11);
    let before = std::fs::read(store_path(dir.path())).unwrap();

    let refused = Store::create(dir.path(), &key(0x22), &clock()).err();
    assert_eq!(refused, Some(Error::StoreExists));

    assert_eq!(std::fs::read(store_path(dir.path())).unwrap(), before);
    assert!(Store::open(dir.path(), &key(0x11)).is_ok());
}

/// FR-010, FR-015, PLAN-14, D8-A, D9: the pinned settings (secure delete, WAL, full sync) are in effect on the open connection.
#[test]
fn the_settings_are_in_effect_after_open() {
    let dir = tempfile::tempdir().unwrap();
    create_closed(dir.path(), 0x11);
    let store = Store::open(dir.path(), &key(0x11)).unwrap();
    let s = store.settings().unwrap();
    assert_eq!(s.journal_mode, "wal");
    assert_eq!(s.synchronous, 2);
    assert!(s.secure_delete);
    assert!(s.foreign_keys);
    assert_eq!(s.busy_timeout_ms, 5000);
    assert!(s.cipher_memory_security);
    assert_eq!(s.cipher_log_level, "NONE");
}

/// FR-003, SC-001: neither the file nor its log shows plaintext, the ids, or the SQLite magic.
#[test]
fn the_store_file_holds_no_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::create(dir.path(), &key(0x11), &clock()).unwrap();
    let header = store.header().unwrap();
    let account = header.account_id.to_string();
    let store_id = header.store_id.to_string();

    let check = |dir: &Path| {
        let mut files = vec![std::fs::read(store_path(dir)).unwrap()];
        let wal = dir.join("store.db-wal");
        if wal.exists() {
            files.push(std::fs::read(wal).unwrap());
        }
        for bytes in files {
            assert!(!contains(&bytes, account.as_bytes()));
            assert!(!contains(&bytes, store_id.as_bytes()));
            assert!(!contains(&bytes, b"SQLite format 3"));
        }
    };
    // While the store is open (the log may hold the newest pages), and after it is closed.
    check(dir.path());
    drop(store);
    check(dir.path());
}

/// FR-005, PLAN-14: a key never shows in debug output.
#[test]
fn a_database_key_never_shows_in_debug_output() {
    let key = DbKey::from_bytes([0x42; 32]);
    assert_eq!(format!("{key:?}"), "DbKey(<redacted>)");
}

/// FR-001, FOUND-07: the test-only plaintext store is a plain SQLite file anyone can read, which is why it is test-only.
#[cfg(feature = "plaintext-test-store")]
#[test]
fn the_plaintext_test_store_is_readable_without_a_key() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::create_plaintext(dir.path(), &clock()).unwrap();
    drop(store);
    let bytes = std::fs::read(store_path(dir.path())).unwrap();
    assert!(bytes.starts_with(b"SQLite format 3\0"));
    let plain = rusqlite::Connection::open(store_path(dir.path())).unwrap();
    let rows: i64 = plain
        .query_row("SELECT count(*) FROM store_header", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

const WAL_FILE: &str = "store.db-wal";
const SHM_FILE: &str = "store.db-shm";

/// FR-003, FR-015 (H-61): a file too short to hold one encrypted page is refused as a rejected key,
/// and nothing is written: not to the file, and not to a log sitting next to it.
#[test]
fn opening_a_short_file_is_refused_and_changes_nothing() {
    // Synthetic bytes standing in for a leftover write-ahead log.
    let wal_bytes: Vec<u8> = (0..4120u32).map(|i| (i % 251) as u8).collect();
    for len in [0usize, 1, 100, 4095] {
        let dir = tempfile::tempdir().unwrap();
        let short = vec![0x5a_u8; len];
        std::fs::write(store_path(dir.path()), &short).unwrap();
        std::fs::write(dir.path().join(WAL_FILE), &wal_bytes).unwrap();

        let refused = Store::open(dir.path(), &key(0x11)).err();
        assert_eq!(refused, Some(Error::StoreKeyRejected), "length {len}");

        assert!(std::fs::read(store_path(dir.path())).unwrap() == short);
        assert!(std::fs::read(dir.path().join(WAL_FILE)).unwrap() == wal_bytes);
        assert_eq!(dir_entries(dir.path()), 2, "length {len}");
    }
}

/// FR-003, FR-015 (H-61, 1155 S1.2, PLAN-20): a refused open with a wrong key does not lose
/// committed data. The store is in the state a crash leaves, with its header and further rows only
/// in the write-ahead log. Closing a refused read-write connection may checkpoint that log into
/// `store.db` (so the files may change), but the right key still opens the store afterwards, with
/// the header and every committed row intact.
#[test]
fn a_wrong_key_open_keeps_the_committed_data() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::create(dir.path(), &key(0x11), &clock()).unwrap();
    let header = store.header().unwrap();
    drop(store);

    // Further committed rows, written through a second connection that stays open.
    let raw = rusqlite::Connection::open(store_path(dir.path())).unwrap();
    raw.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "11".repeat(32)))
        .unwrap();
    raw.execute_batch("PRAGMA cipher_compatibility = 4;")
        .unwrap();
    raw.execute_batch(
        "CREATE TABLE test_rows (n INTEGER NOT NULL);
         INSERT INTO test_rows VALUES (1), (2), (3);",
    )
    .unwrap();

    // Copy the files while that connection is open: what a crash would leave behind.
    let crashed = tempfile::tempdir().unwrap();
    for name in [STORE_FILE, WAL_FILE, SHM_FILE] {
        if let Ok(bytes) = std::fs::read(dir.path().join(name)) {
            std::fs::write(crashed.path().join(name), bytes).unwrap();
        }
    }
    drop(raw);
    assert!(
        std::fs::metadata(crashed.path().join(WAL_FILE))
            .unwrap()
            .len()
            > 0,
        "the copy has committed data only in its log"
    );

    let refused = Store::open(crashed.path(), &key(0x22)).err();
    assert_eq!(refused, Some(Error::StoreKeyRejected));

    let reopened = Store::open(crashed.path(), &key(0x11)).unwrap();
    assert_eq!(reopened.header().unwrap(), header);
    drop(reopened);
    let check = rusqlite::Connection::open(store_path(crashed.path())).unwrap();
    check
        .execute_batch(&format!("PRAGMA key = \"x'{}'\";", "11".repeat(32)))
        .unwrap();
    check
        .execute_batch("PRAGMA cipher_compatibility = 4;")
        .unwrap();
    let sum: i64 = check
        .query_row("SELECT sum(n) FROM test_rows", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sum, 6);
}

/// A crash-state copy of a store made with `key(0x11)`: extra rows exist only in its `-wal`, copied
/// while a raw keyed connection is still open. Returns the copy and the header the store had.
fn crash_state_copy() -> (tempfile::TempDir, meep_storage::store::StoreHeader) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::create(dir.path(), &key(0x11), &clock()).unwrap();
    let header = store.header().unwrap();
    drop(store);
    let raw = rusqlite::Connection::open(store_path(dir.path())).unwrap();
    raw.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "11".repeat(32)))
        .unwrap();
    raw.execute_batch("PRAGMA cipher_compatibility = 4;")
        .unwrap();
    raw.execute_batch(
        "CREATE TABLE test_rows (n INTEGER NOT NULL);
         INSERT INTO test_rows VALUES (1), (2), (3);",
    )
    .unwrap();
    let crashed = tempfile::tempdir().unwrap();
    for name in [STORE_FILE, WAL_FILE, SHM_FILE] {
        if let Ok(bytes) = std::fs::read(dir.path().join(name)) {
            std::fs::write(crashed.path().join(name), bytes).unwrap();
        }
    }
    drop(raw);
    assert!(
        std::fs::metadata(crashed.path().join(WAL_FILE))
            .unwrap()
            .len()
            > 0,
        "the copy has committed data only in its log"
    );
    (crashed, header)
}

/// FR-003, FR-015, FR-029, PLAN-20 (D15-A): a refused open changes neither `store.db` nor its
/// write-ahead log, and leaves no side file behind that was not there before.
#[test]
fn a_refused_open_leaves_the_store_and_its_log_unchanged() {
    let snapshot = |dir: &Path| {
        (
            std::fs::read(dir.join(STORE_FILE)).unwrap(),
            std::fs::read(dir.join(WAL_FILE)).unwrap(),
        )
    };

    // Case 1: crash-state copy, `-shm` deleted.
    let (copy, header) = crash_state_copy();
    std::fs::remove_file(copy.path().join(SHM_FILE)).ok();
    let before = snapshot(copy.path());
    let entries = dir_entries(copy.path());
    assert_eq!(
        Store::open(copy.path(), &key(0x22)).err(),
        Some(Error::StoreKeyRejected),
        "case 1"
    );
    assert!(snapshot(copy.path()) == before, "case 1 files");
    assert_eq!(dir_entries(copy.path()), entries, "case 1 entries");
    let reopened = Store::open(copy.path(), &key(0x11)).unwrap();
    assert_eq!(reopened.header().unwrap(), header);
    drop(reopened);

    // Case 2: crash-state copy, `-shm` kept.
    let (copy, _) = crash_state_copy();
    let before = snapshot(copy.path());
    assert_eq!(
        Store::open(copy.path(), &key(0x22)).err(),
        Some(Error::StoreKeyRejected),
        "case 2"
    );
    assert!(snapshot(copy.path()) == before, "case 2 files");

    // Case 3: synthetic bytes for the file and the log.
    let dir = tempfile::tempdir().unwrap();
    let db_bytes: Vec<u8> = (0..8192u32).map(|i| (i % 241) as u8).collect();
    let wal_bytes: Vec<u8> = (0..4120u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(store_path(dir.path()), &db_bytes).unwrap();
    std::fs::write(dir.path().join(WAL_FILE), &wal_bytes).unwrap();
    assert_eq!(
        Store::open(dir.path(), &key(0x11)).err(),
        Some(Error::StoreKeyRejected),
        "case 3"
    );
    assert!(std::fs::read(store_path(dir.path())).unwrap() == db_bytes);
    assert!(std::fs::read(dir.path().join(WAL_FILE)).unwrap() == wal_bytes);
    assert_eq!(dir_entries(dir.path()), 2, "case 3 entries");
}

/// FR-003 (Codex P1, F2): while the store is open, the store file and both of SQLite's side files
/// are readable and writable by the owner only.
#[cfg(unix)]
#[test]
fn the_store_files_are_owner_only_on_unix() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let store = Store::create(dir.path(), &key(0x11), &clock()).unwrap();
    // The header write has been committed by now; the side files exist while the store is open.
    for name in [STORE_FILE, WAL_FILE, SHM_FILE] {
        let mode = std::fs::metadata(dir.path().join(name))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
    drop(store);
}

/// FR-003 (F3): a store directory must be absolute, so a path can never be read as a `file:` URI.
/// Both calls refuse before touching the file system.
#[test]
fn a_relative_store_directory_is_refused() {
    let refused = Some(Error::StoreOpenFailed { cause: Cause::None });
    for relative in ["meep-test-no-such-dir", "file:meep-test-no-such-dir"] {
        let dir = Path::new(relative);
        assert_eq!(Store::create(dir, &key(0x11), &clock()).err(), refused);
        assert_eq!(Store::open(dir, &key(0x11)).err(), refused);
        assert!(!dir.exists(), "{relative} was created");
    }
}

/// FR-015 (F6): a create that fails after it has made the store file removes what it made, so the
/// directory is empty and a later create works.
#[test]
fn a_failed_create_leaves_the_directory_empty() {
    let dir = tempfile::tempdir().unwrap();
    // Year -1 cannot be written as RFC 3339, so the header write fails after the store file exists.
    let bad = parse_rfc3339(CREATED_AT).unwrap().replace_year(-1).unwrap();
    let refused = Store::create(dir.path(), &key(0x11), &FixedClock::new(bad)).err();
    assert!(matches!(refused, Some(Error::StoreOpenFailed { .. })));
    assert_eq!(dir_entries(dir.path()), 0);

    assert!(Store::create(dir.path(), &key(0x11), &clock()).is_ok());
}

/// FR-003, LOG-01 (F4): a rejected key writes nothing to standard error. The test runs itself as a
/// child process, because only a child's standard error can be captured.
#[test]
fn a_rejected_key_writes_nothing_to_stderr() {
    const CHILD_DIR: &str = "MEEP_TEST_CHILD_STORE_DIR";
    if let Some(dir) = std::env::var_os(CHILD_DIR) {
        let refused = Store::open(Path::new(&dir), &key(0x22)).err();
        assert_eq!(refused, Some(Error::StoreKeyRejected));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    create_closed(dir.path(), 0x11);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_rejected_key_writes_nothing_to_stderr",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_DIR, dir.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "the child failed");
    assert!(
        stdout.contains("1 passed"),
        "the child did not run the test"
    );
    assert_eq!(out.stderr.len(), 0, "the child wrote to standard error");
}
