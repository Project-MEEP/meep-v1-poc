//! These tests prove engine claims the plan relies on (spec 002 T028; PLAN-14, PLAN-16, PLAN-20),
//! with raw `rusqlite` connections where the claim is about the engine itself. Synthetic bytes only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_storage::store::{DbKey, Store};
use rusqlite::Connection;
use std::path::Path;

const STORE_FILE: &str = "store.db";
const WAL_FILE: &str = "store.db-wal";
const SHM_FILE: &str = "store.db-shm";
const CREATED_AT: &str = "2026-11-28T20:30:00Z";

fn key(fill: u8) -> DbKey {
    DbKey::from_bytes([fill; 32])
}

fn clock() -> FixedClock {
    FixedClock::new(parse_rfc3339(CREATED_AT).unwrap())
}

/// A raw connection keyed the way the store keys its own (test-local helper).
fn raw_keyed(dir: &Path, fill: u8) -> Connection {
    let conn = Connection::open(dir.join(STORE_FILE)).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", hex(fill)))
        .unwrap();
    conn.execute_batch("PRAGMA cipher_compatibility = 4;")
        .unwrap();
    conn
}

fn hex(fill: u8) -> String {
    format!("{fill:02x}").repeat(32)
}

#[cfg(feature = "plaintext-test-store")]
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// FR-029, PLAN-20: an in-place open of a store with a pending log changes the files, so damaged
/// stores are copied before they are opened. Passes when first written: it describes the engine.
#[test]
fn an_in_place_open_changes_a_store_with_a_pending_log() {
    let dir = tempfile::tempdir().unwrap();
    drop(Store::create(dir.path(), &key(0x11), &clock()).unwrap());

    let raw = raw_keyed(dir.path(), 0x11);
    raw.execute_batch(
        "CREATE TABLE test_rows (n INTEGER NOT NULL);
         INSERT INTO test_rows VALUES (1), (2), (3);",
    )
    .unwrap();
    // The crash-state copy: files copied while the connection is still open.
    let crashed = tempfile::tempdir().unwrap();
    for name in [STORE_FILE, WAL_FILE, SHM_FILE] {
        if let Ok(bytes) = std::fs::read(dir.path().join(name)) {
            std::fs::write(crashed.path().join(name), bytes).unwrap();
        }
    }
    drop(raw);

    let db_before = std::fs::read(crashed.path().join(STORE_FILE)).unwrap();
    let wal_before = std::fs::read(crashed.path().join(WAL_FILE)).unwrap();
    assert!(!wal_before.is_empty(), "the copy has a pending log");

    {
        let conn = raw_keyed(crashed.path(), 0x11);
        let _: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
            .unwrap();
    }

    let db_after = std::fs::read(crashed.path().join(STORE_FILE)).unwrap();
    let wal_after = std::fs::read(crashed.path().join(WAL_FILE)).ok();
    assert!(
        db_after != db_before || wal_after.as_deref() != Some(wal_before.as_slice()),
        "an in-place open changed store.db or its log"
    );

    let check = raw_keyed(crashed.path(), 0x11);
    let sum: i64 = check
        .query_row("SELECT sum(n) FROM test_rows", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sum, 6);
}

/// FR-010, PLAN-14: `cipher_integrity_check` is silent on a clean store and names the page whose
/// HMAC fails after one byte changes.
#[test]
fn cipher_integrity_check_flags_a_corrupted_page() {
    let dir = tempfile::tempdir().unwrap();
    drop(Store::create(dir.path(), &key(0x11), &clock()).unwrap());
    {
        let raw = raw_keyed(dir.path(), 0x11);
        raw.execute_batch("CREATE TABLE test_rows (b BLOB NOT NULL);")
            .unwrap();
        for _ in 0..20 {
            raw.execute_batch("INSERT INTO test_rows VALUES (randomblob(1000));")
                .unwrap();
        }
        raw.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
    }

    let check = |dir: &Path| -> Vec<String> {
        let conn = raw_keyed(dir, 0x11);
        let mut stmt = conn.prepare("PRAGMA cipher_integrity_check").unwrap();
        stmt.query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    };
    assert!(
        check(dir.path()).is_empty(),
        "a clean store reports nothing"
    );

    let path = dir.path().join(STORE_FILE);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[2 * 4096 + 100] ^= 0xff;
    std::fs::write(&path, bytes).unwrap();

    let rows = check(dir.path());
    assert!(!rows.is_empty());
    assert!(rows.iter().any(|r| r.contains("page 3")), "{rows:?}");
}

#[cfg(feature = "plaintext-test-store")]
const SENTINEL: &[u8] = b"MEEP-T028-SENTINEL-7F3A9C";

/// Plant the sentinel, checkpoint, delete it, checkpoint again. Returns (in `store.db` after the
/// first checkpoint, `store.db` after the delete, `store.db-wal` after the delete).
#[cfg(feature = "plaintext-test-store")]
fn plant_and_delete(secure_delete: &str) -> (bool, bool, bool) {
    let dir = tempfile::tempdir().unwrap();
    drop(Store::create_plaintext(dir.path(), &clock()).unwrap());
    let conn = Connection::open(dir.path().join(STORE_FILE)).unwrap();
    conn.execute_batch(&format!("PRAGMA secure_delete = {secure_delete};"))
        .unwrap();
    conn.execute_batch(
        "CREATE TABLE test_rows (id INTEGER PRIMARY KEY, v TEXT NOT NULL);
         INSERT INTO test_rows (id, v) VALUES (1, 'MEEP-T028-SENTINEL-7F3A9C');
         INSERT INTO test_rows (id, v) VALUES (2, 'other');",
    )
    .unwrap();
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    let planted = contains(
        &std::fs::read(dir.path().join(STORE_FILE)).unwrap(),
        SENTINEL,
    );
    conn.execute_batch("DELETE FROM test_rows WHERE id = 1;")
        .unwrap();
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    let in_db = contains(
        &std::fs::read(dir.path().join(STORE_FILE)).unwrap(),
        SENTINEL,
    );
    let in_wal = std::fs::read(dir.path().join(WAL_FILE))
        .map(|b| contains(&b, SENTINEL))
        .unwrap_or(false);
    (planted, in_db, in_wal)
}

/// PLAN-16, FR-015: with `secure_delete` on, freed content is zeroed in `store.db` and the log.
#[cfg(feature = "plaintext-test-store")]
#[test]
fn secure_delete_zeroes_freed_content() {
    let (planted, in_db, in_wal) = plant_and_delete("ON");
    assert!(planted, "the sentinel reached store.db");
    assert!(!in_db, "the sentinel is gone from store.db");
    assert!(!in_wal, "the sentinel is gone from the log");
}

/// PLAN-16, FR-015: the control. With `secure_delete` off the scan sees the leftover.
#[cfg(feature = "plaintext-test-store")]
#[test]
fn secure_delete_off_leaves_freed_content() {
    let (planted, in_db, _) = plant_and_delete("OFF");
    assert!(planted, "the sentinel reached store.db");
    assert!(
        in_db,
        "the sentinel stays in store.db with secure_delete off"
    );
}
