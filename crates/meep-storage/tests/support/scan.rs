//! Raw-byte scan helper (spec 002 T032; SC-002, FR-010, PLAN-16, FOUND-07). It works on a store
//! made with the test-only `plaintext-test-store` feature, so page bytes are visible: it plants a
//! sentinel and a known fake key, and scans the store file, its write-ahead log and its free
//! pages. The destruction tests use it to prove that deleted content is gone.

use super::{STORE_FILE, WAL_FILE, contains};
use std::path::Path;

/// Synthetic content the destruction tests look for.
pub const SENTINEL: &[u8] = b"MEEP-T032-SENTINEL-5B1E";
/// A known fake key, never a real one: 32 bytes of 0xA5.
pub const FAKE_KEY: [u8; 32] = [0xA5; 32];
/// The table the plant writes to.
pub const PROBE_TABLE: &str = "scan_probe";

/// Where a needle was found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// Anywhere in `store.db`, free pages included.
    pub store_file: bool,
    /// Anywhere in `store.db-wal`, if it exists.
    pub wal: bool,
    /// In a page on the store file's free list.
    pub free_pages: bool,
}

impl Found {
    /// True when the needle was found anywhere.
    pub fn anywhere(&self) -> bool {
        self.store_file || self.wal || self.free_pages
    }
}

/// Plant `SENTINEL` and `FAKE_KEY` in the plaintext store at `dir`, each in its own row of
/// `PROBE_TABLE`, padded to `pad` bytes so a large `pad` puts them on their own overflow pages.
/// Returns the connection so the caller controls `secure_delete` and checkpoints.
pub fn plant(dir: &Path, pad: usize) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(dir.join(STORE_FILE)).expect("open the plaintext store");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS scan_probe (id INTEGER PRIMARY KEY, body BLOB NOT NULL);",
    )
    .expect("create the probe table");
    for (id, needle) in [(1_i64, SENTINEL), (2_i64, &FAKE_KEY[..])] {
        let mut body = needle.to_vec();
        body.resize(pad.max(needle.len()), 0x20);
        conn.execute(
            "INSERT INTO scan_probe (id, body) VALUES (?1, ?2)",
            rusqlite::params![id, body],
        )
        .expect("plant a probe row");
    }
    conn
}

/// Delete the planted rows and fold the log into the store file.
pub fn unplant(conn: &rusqlite::Connection) {
    conn.execute_batch("DELETE FROM scan_probe; PRAGMA wal_checkpoint(TRUNCATE);")
        .expect("delete the probe rows");
}

/// Scan the store at `dir` for `needle`.
pub fn scan(dir: &Path, needle: &[u8]) -> Found {
    let db = std::fs::read(dir.join(STORE_FILE)).expect("read store.db");
    // Only a missing log counts as empty; any other read error must fail the scan.
    let wal = match std::fs::read(dir.join(WAL_FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        other => other.expect("read the write-ahead log"),
    };
    Found {
        store_file: contains(&db, needle),
        wal: contains(&wal, needle),
        free_pages: free_pages(&db).iter().any(|page| contains(page, needle)),
    }
}

/// The bytes of every page on the free list of the SQLite file `db` (file format: page size at
/// offset 16, first trunk page at 32; a trunk page holds the next trunk, a leaf count and the
/// leaf page numbers). Trunk pages are included: they are free pages too.
pub fn free_pages(db: &[u8]) -> Vec<&[u8]> {
    if db.len() < 100 {
        return Vec::new();
    }
    let page_size = match u16::from_be_bytes([db[16], db[17]]) {
        1 => 65_536,
        n => usize::from(n),
    };
    let page = |n: u32| -> Option<&[u8]> {
        let start = (n as usize).checked_sub(1)?.checked_mul(page_size)?;
        db.get(start..start.checked_add(page_size)?)
    };
    let be = |b: &[u8], at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let mut pages = Vec::new();
    let mut trunk = be(db, 32);
    let mut seen = 0_usize;
    while trunk != 0 && seen <= db.len() / page_size {
        let Some(t) = page(trunk) else { break };
        pages.push(t);
        let leaves = (be(t, 4) as usize).min((page_size - 8) / 4);
        for i in 0..leaves {
            if let Some(leaf) = page(be(t, 8 + 4 * i)) {
                pages.push(leaf);
            }
        }
        trunk = be(t, 0);
        seen += 1;
    }
    pages
}
