//! Damage in a live store, for the tests of a restore over it (owner decision D197). Every store here is
//! made by using the product and holds records saved through it; the damage is then done outside Meep, as
//! a failing drive or another program would: a byte of one page flipped, or one change-log entry edited. A
//! pending write-ahead log is left as a hard stop leaves it: the store's files copied while it is open.
//! Whether a store is damaged is asked of the product's own start-up check. Synthetic values only.
// ERR-01: a test helper may panic when the damage asked for cannot be made.
#![allow(dead_code, clippy::panic)]

use meep_core::clock::Clock;
use meep_core::messages::MessageId;
use meep_storage::keychain::KeyStore;
use meep_storage::records::Records;
use meep_storage::startup::Started;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// One SQLCipher page.
const PAGE: usize = 4096;

pub const DB: &str = "store.db";
pub const KEYS: &str = "store.keys";
pub const LOG: &str = "store.db-wal";

/// The owner's files in `folder`, by name with their bytes: the store, its key slots, and its write-ahead
/// log when it holds anything. What a restore must keep, byte for byte.
pub fn store_bytes(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    [DB, KEYS, LOG]
        .into_iter()
        .filter_map(|name| Some((name.to_string(), std::fs::read(folder.join(name)).ok()?)))
        .filter(|(name, bytes)| name != LOG || !bytes.is_empty())
        .collect()
}

/// Put the store `files` in `dir` in place of the closed store there.
fn put(dir: &Path, files: &BTreeMap<String, Vec<u8>>) {
    for name in [DB, LOG, "store.db-shm"] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).expect("write a store file");
    }
}

/// Start the store in `dir` with `keys` and take its record store, with what the start told the owner.
pub fn records(
    dir: &Path,
    keys: &dyn KeyStore,
    clock: &Arc<dyn Clock>,
) -> Option<(Records, Vec<MessageId>)> {
    match super::support::start(dir, keys, clock.as_ref()) {
        Ok(Started::Opened(open)) => {
            let told = open.warnings().iter().map(|m| m.id).collect();
            Some((open.into_records(clock.clone()).ok()?, told))
        }
        _ => None,
    }
}

/// Leave the closed store in `dir` with a pending write-ahead log, as a hard stop during `work` would:
/// its files are copied while the store is still open, and put back once it has closed.
pub fn leave_log(
    dir: &Path,
    keys: &dyn KeyStore,
    clock: &Arc<dyn Clock>,
    work: impl FnOnce(&Records),
) {
    let (open, _) = records(dir, keys, clock).expect("the store opens");
    work(&open);
    let files = store_bytes(dir);
    drop(open);
    assert!(files.contains_key(LOG), "the work is still in the log");
    put(dir, &files);
}

/// Flip one byte in the middle of the closed file at `path`.
pub fn flip_byte(path: &Path) {
    let mut bytes = std::fs::read(path).expect("read the file");
    let at = bytes.len() / 2;
    bytes[at] ^= 0xff;
    std::fs::write(path, bytes).expect("write the file");
}

/// Flip one byte in one page of the closed store in `dir`: the last page for which the start-up check then
/// finds unreadable data and `wanted` holds of the opened record store. Its log, if any, stays pending.
pub fn damage_page(
    dir: &Path,
    keys: &dyn KeyStore,
    clock: &Arc<dyn Clock>,
    wanted: impl Fn(&Records) -> bool,
) {
    let sound = store_bytes(dir);
    let pages = sound[DB].len() / PAGE;
    // Page 1 holds the header: a store damaged there does not open at all (DMG-01).
    for page in (1..pages).rev() {
        let mut files = sound.clone();
        files.get_mut(DB).expect("store.db")[page * PAGE + 200] ^= 0xff;
        put(dir, &files);
        let hit = records(dir, keys, clock).is_some_and(|(open, told)| {
            told.contains(&MessageId::StoreDamagedReadonlyInterim) && wanted(&open)
        });
        put(dir, &files);
        if hit {
            return;
        }
    }
    panic!("no page of {pages} gives the damage asked for");
}

/// Edit one change-log entry outside Meep, as a hand edit would (the append-only triggers go first), in the
/// closed store made under `data_key`.
pub fn break_history(dir: &Path, data_key: &[u8; 32]) {
    let raw = super::support::keyed(dir, data_key);
    raw.execute_batch(
        "DROP TRIGGER change_log_no_update;
         UPDATE change_log SET kind = 'record_updated' WHERE seq = 2;",
    )
    .expect("edit the history");
}

/// T100. Let SQLite identify the page belonging to a synthetic table or
/// index. As in damage_page, edit one byte only after the fixture is closed.
pub fn damage_root(dir: &Path, data_key: &[u8; 32], name: &str) {
    let db = super::support::keyed(dir, data_key);
    let page: u32 = db
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name=?1",
            [name],
            |r| r.get(0),
        )
        .expect("synthetic root page");
    assert!(page > 1);
    drop(db);
    flip_in_page(dir, page);
}

/// Damage the leaf page of the table `name` that has `before` leaf pages in front of it.
pub fn damage_leaf(dir: &Path, data_key: &[u8; 32], name: &str, before: u32) {
    let db = super::support::keyed(dir, data_key);
    let page: u32 = db
        .query_row(
            "SELECT pageno FROM dbstat WHERE name=?1 AND pagetype='leaf' ORDER BY path LIMIT 1 OFFSET ?2",
            (name, before),
            |r| r.get(0),
        )
        .expect("synthetic leaf page");
    drop(db);
    flip_in_page(dir, page);
}

fn flip_in_page(dir: &Path, page: u32) {
    let path = dir.join(DB);
    let mut bytes = std::fs::read(&path).expect("closed synthetic store");
    bytes[(page as usize - 1) * PAGE + 200] ^= 0xff;
    std::fs::write(path, bytes).expect("damage one synthetic page");
}
