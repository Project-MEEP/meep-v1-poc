//! FOUND-16, #262. Real synthetic SQLCipher frames, independently written by the old store.
#![allow(clippy::unwrap_used)]
use super::suspect;
use crate::store::STORE_WAL_FILE;
use std::{fs, path::Path};

const HEADER: usize = 32;
const FRAME: usize = 24 + 4096;

pub(super) fn fixture() -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sqlcipher-4.20/pending-log")
            .join(STORE_WAL_FILE),
    )
    .unwrap()
}
fn check(bytes: &[u8]) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(STORE_WAL_FILE);
    fs::write(&path, bytes).unwrap();
    let answer = suspect(dir.path()).unwrap();
    assert!(fs::read(path).unwrap() == bytes);
    answer
}
#[test]
fn damaged_commits_and_damage_before_a_commit_are_suspect() {
    let wal = fixture();
    let last = wal.len() - FRAME;
    assert_ne!(&wal[last + 4..last + 8], &[0; 4]);
    for at in [0, 24, HEADER + 24, last + 8, last + 16, wal.len() - 1] {
        let mut bad = wal.clone();
        bad[at] ^= 1;
        assert!(check(&bad), "damage at {at}");
    }
}
#[test]
fn absent_empty_healthy_and_uncommitted_are_quiet() {
    assert!(!suspect(tempfile::tempdir().unwrap().path()).unwrap());
    assert!(!check(&[]));
    let wal = fixture();
    assert!(!check(&wal));
    let noncommit = wal[HEADER..]
        .as_chunks::<FRAME>()
        .0
        .iter()
        .position(|f| f[4..8] == [0; 4])
        .unwrap();
    let end = HEADER + (noncommit + 1) * FRAME;
    assert!(!check(&wal[..end]));
    assert!(!check(&wal[..end - 1]));
}

#[test]
fn simulated_checkpoint_tail_and_unfinished_new_save_stay_quiet() {
    let wal = fixture();
    let end = HEADER + 7 * FRAME;
    assert!(!check(&wal[..end]));
    let mut reused = wal.clone();
    let prior = u32::from_be_bytes(wal[16..20].try_into().unwrap()).wrapping_sub(1);
    for frame in reused[end..].as_chunks_mut::<FRAME>().0 {
        frame[8..12].copy_from_slice(&prior.to_be_bytes());
        frame[12] ^= 1;
    }
    assert!(!check(&reused));
    // Even after stale bytes, an apparent current commit still matters.
    reused.extend_from_slice(&wal[wal.len() - FRAME..]);
    assert!(check(&reused));
}

#[test]
fn one_wrong_salt_is_not_a_reset() {
    let mut wal = fixture();
    let last = wal.len() - FRAME;
    wal[last + 12] ^= 1;
    assert!(check(&wal));
}

#[test]
fn a_cut_commit_uses_the_torn_frame_policy() {
    let wal = fixture();
    let last = wal.len() - FRAME;
    assert!(!check(&wal[..last + 7]));
    for cut in [last + 8, last + 24, wal.len() - 1] {
        assert!(check(&wal[..cut]));
    }
}

#[test]
fn a_foreign_log_alone_cannot_establish_identity() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("store.db"), b"another file").unwrap();
    fs::write(dir.path().join(STORE_WAL_FILE), fixture()).unwrap();
    assert!(!suspect(dir.path()).unwrap());
}

#[test]
fn unreadable_input_is_not_a_clean_log() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(STORE_WAL_FILE)).unwrap();
    assert!(suspect(dir.path()).is_err());
}

#[test]
fn sqlite_reuse_after_a_real_checkpoint_is_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(dir.path().join("store.db")).unwrap();
    crate::sql::execute_batch(&db,
        "PRAGMA journal_mode=WAL; CREATE TABLE example(n INTEGER); INSERT INTO example VALUES(1); INSERT INTO example VALUES(2);"
    ).unwrap();
    let path = dir.path().join(STORE_WAL_FILE);
    let old = fs::read(&path).unwrap();
    crate::sql::execute_batch(
        &db,
        "PRAGMA wal_checkpoint(RESTART); INSERT INTO example VALUES(3);",
    )
    .unwrap();
    let new = fs::read(&path).unwrap();
    assert_ne!(&old[16..20], &new[16..20]);
    assert!(old[HEADER + FRAME..] == new[HEADER + FRAME..]);
    assert!(!suspect(dir.path()).unwrap());
}

#[test]
fn corrupt_header_or_zero_page_before_a_commit_is_not_a_clean_tail() {
    let mut bytes = fixture();
    bytes[HEADER..HEADER + 4].fill(0);
    assert!(check(&bytes));
    let mut bytes = fixture();
    bytes[8..12].fill(255);
    assert!(check(&bytes));
}

#[test]
fn a_torn_recycled_commit_is_quiet_but_a_newer_salt_warns() {
    let mut wal = fixture();
    let offset = wal.len() - FRAME;
    let salt = u32::from_be_bytes(wal[16..20].try_into().unwrap());
    wal[offset + 12] ^= 1;
    wal[offset + 8..offset + 12].copy_from_slice(&salt.wrapping_sub(1).to_be_bytes());
    assert!(!check(&wal[..offset + 16]));
    wal[offset + 8..offset + 12].copy_from_slice(&salt.wrapping_add(1).to_be_bytes());
    assert!(check(&wal));
}
#[cfg(unix)]
#[test]
fn linked_log_refused() {
    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("elsewhere");
    fs::write(&other, fixture()).unwrap();
    std::os::unix::fs::symlink(other, dir.path().join(STORE_WAL_FILE)).unwrap();
    assert!(suspect(dir.path()).is_err());
}

// Fixed big-endian vectors from an independent reference calculation.
// Each 56-byte prefix covers the indicated number of zero page bytes.
#[test]
fn big_endian_checksums_do_not_excuse_bad_page_numbers_or_sizes() {
    let mut wal = vec![
        55, 127, 6, 131, 0, 45, 226, 24, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 42, 22, 4,
        202, 222, 188, 221, 164, 193, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 42, 188, 112,
        104, 138, 212, 13, 120, 164,
    ];
    wal.resize(56 + 512, 0);
    assert!(!check(&wal));
    let mut wal = vec![
        55, 127, 6, 131, 0, 45, 226, 24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 42, 22, 4,
        198, 222, 188, 221, 158, 193, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 42, 210, 226,
        101, 160, 143, 192, 4, 98,
    ];
    wal.resize(56, 0);
    assert!(check(&wal));
    let mut wal = vec![
        55, 127, 6, 131, 0, 45, 226, 24, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 42, 22, 8,
        198, 222, 188, 227, 158, 193, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 42, 158, 82,
        124, 138, 254, 111, 126, 164,
    ];
    wal.resize(56 + 131072, 0);
    assert!(check(&wal));
    let mut wal = vec![
        55, 127, 6, 131, 0, 45, 226, 24, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 42, 22, 4,
        202, 222, 188, 221, 164, 193, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 42, 113, 196,
        157, 168, 218, 130, 130, 253,
    ];
    wal.resize(56 + 512, 0);
    assert!(check(&wal));
}

#[test]
fn growth_since_the_metadata_look_refuses_the_read() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(STORE_WAL_FILE);
    fs::write(&path, fixture()).unwrap();
    let file = fs::File::open(path).unwrap();
    assert_eq!(
        super::stable_read(file, 32).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
}
