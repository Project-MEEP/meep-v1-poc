//! Proof that the raw-byte scan helper works (spec 002 T032; SC-002, FR-010, PLAN-16, FOUND-07):
//! it finds planted content where it is and misses it where it is not. Built only with the
//! test-only `plaintext-test-store` feature.
#![cfg(feature = "plaintext-test-store")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_storage::store::Store;
use support::clock;
use support::scan::{FAKE_KEY, SENTINEL, plant, scan, unplant};

fn plaintext_store() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    drop(Store::create_plaintext(dir.path(), &clock()).unwrap());
    dir
}

/// SC-002: a planted sentinel and fake key are found in the store file once the log is folded in.
#[test]
fn the_scan_finds_a_planted_sentinel_and_key() {
    let dir = plaintext_store();
    let conn = plant(dir.path(), 64);
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
        .unwrap();
    drop(conn);
    assert!(scan(dir.path(), SENTINEL).store_file);
    assert!(scan(dir.path(), &FAKE_KEY).store_file);
}

/// SC-002: the scan reports nothing in a store where nothing was planted.
#[test]
fn the_scan_finds_nothing_that_was_never_planted() {
    let dir = plaintext_store();
    assert!(!scan(dir.path(), SENTINEL).anywhere());
    assert!(!scan(dir.path(), &FAKE_KEY).anywhere());
}

/// PLAN-16: the scan reads the write-ahead log before it is folded into the store file.
#[test]
fn the_scan_reads_the_write_ahead_log() {
    let dir = plaintext_store();
    let conn = plant(dir.path(), 64);
    let found = scan(dir.path(), SENTINEL);
    drop(conn);
    assert!(found.wal);
}

/// PLAN-16: a write-ahead log that exists but cannot be read fails the scan instead of counting
/// as empty (here a directory stands in for an unreadable log).
#[test]
#[should_panic(expected = "read the write-ahead log")]
fn the_scan_fails_when_the_write_ahead_log_cannot_be_read() {
    let dir = plaintext_store();
    let wal = dir.path().join(support::WAL_FILE);
    let _ = std::fs::remove_file(&wal);
    std::fs::create_dir(&wal).unwrap();
    let _ = scan(dir.path(), SENTINEL);
}

/// PLAN-16: with `secure_delete` off, deleted content stays on the free pages, and the scan sees
/// it there. This is the control that proves the free-page scan can find a leftover.
#[test]
fn the_scan_sees_deleted_content_on_free_pages_when_secure_delete_is_off() {
    let dir = plaintext_store();
    let conn = plant(dir.path(), 20_000);
    conn.execute_batch("PRAGMA secure_delete = OFF; PRAGMA wal_checkpoint(TRUNCATE);")
        .unwrap();
    unplant(&conn);
    drop(conn);
    let found = scan(dir.path(), SENTINEL);
    assert!(found.free_pages, "{found:?}");
    assert!(scan(dir.path(), &FAKE_KEY).free_pages);
}

/// PLAN-16, FR-010: with `secure_delete` on, the deleted content is gone from the store file, its
/// log and its free pages.
#[test]
fn deleted_content_is_gone_everywhere_when_secure_delete_is_on() {
    let dir = plaintext_store();
    let conn = plant(dir.path(), 20_000);
    conn.execute_batch("PRAGMA secure_delete = ON; PRAGMA wal_checkpoint(TRUNCATE);")
        .unwrap();
    unplant(&conn);
    drop(conn);
    assert_eq!(scan(dir.path(), SENTINEL), support::scan::Found::default());
    assert_eq!(scan(dir.path(), &FAKE_KEY), support::scan::Found::default());
}
