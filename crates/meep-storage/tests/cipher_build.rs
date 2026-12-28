//! The SQLCipher build each platform gets (spec 002 T038; PLAN-14, research.md open item 1).
//! A raw keyed connection on a synthetic store reports its SQLCipher version and crypto provider.
//! The build script of `libsqlite3-sys` 0.41.0 picks the provider: the vendored OpenSSL on
//! Windows, the system OpenSSL on Linux, and Apple CommonCrypto on macOS.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use tempfile::TempDir;

/// A keyed store with one synthetic row, so the cipher is in use. The connection comes first
/// so it closes before the folder is removed.
fn keyed_store() -> (Connection, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    meep_storage::store::set_up_once().expect("set up the engine");
    let conn = Connection::open(dir.path().join("store.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "5a".repeat(32)))
        .unwrap();
    conn.execute_batch("PRAGMA cipher_compatibility = 4;")
        .unwrap();
    conn.execute_batch("CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('synthetic');")
        .unwrap();
    (conn, dir)
}

fn pragma(conn: &Connection, name: &str) -> String {
    conn.query_row(&format!("PRAGMA {name};"), [], |row| row.get(0))
        .unwrap()
}

#[test]
fn the_build_is_sqlcipher_4_21() {
    let (conn, _dir) = keyed_store();
    let version = pragma(&conn, "cipher_version");
    assert!(version.starts_with("4.21."), "cipher_version was {version}");
}

#[test]
fn the_crypto_provider_is_the_one_this_platform_expects() {
    let (conn, _dir) = keyed_store();
    let expected = if cfg!(target_os = "macos") {
        "commoncrypto"
    } else {
        "openssl"
    };
    assert_eq!(pragma(&conn, "cipher_provider"), expected);
}
