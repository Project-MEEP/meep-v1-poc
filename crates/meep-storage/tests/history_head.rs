//! The present head of the change log for the History view (spec 002 T158, FOUND-10): the last entry's number and
//! the first 12 hex characters of its hash, also on a view-only store; an empty log is broken. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::detail::DetailValue;
use meep_core::errors::Error;
use meep_core::ports::{EventKind, FoundationLog};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use std::path::Path;
use std::sync::Arc;

/// A new, closed store and its data key. The folder is returned so it outlives the test.
fn made() -> (tempfile::TempDir, [u8; 32]) {
    let dir = tempfile::tempdir().unwrap();
    let raw: [u8; 32] = rand::random();
    let db_key = DataKey::from_bytes(raw).db_key().unwrap();
    drop(Store::create(dir.path(), &db_key, &support::clock()).unwrap());
    (dir, raw)
}

fn opened(dir: &Path, raw: &[u8; 32], access: Access) -> Records {
    let data_key = DataKey::from_bytes(*raw);
    let store = Store::open(dir, &data_key.db_key().unwrap()).unwrap();
    let wrap = data_key.record_wrap_subkey().unwrap();
    Records::new(store, wrap, Arc::new(support::clock()), access).unwrap()
}

/// One more entry in the log, whichever.
fn add_entry(records: &Records) {
    let details = vec![DetailValue::EntrySeq(0)];
    records
        .append(EventKind::new("notice_dismissed"), None, details)
        .unwrap();
}

/// A change made outside Meep to the closed store.
fn edited(dir: &Path, raw: &[u8; 32], sql: &str) {
    support::keyed(dir, raw).execute_batch(sql).unwrap();
}

/// The number and the whole stored hash of every entry, in order.
fn stored(dir: &Path, raw: &[u8; 32]) -> Vec<(u64, String)> {
    let conn = support::keyed(dir, raw);
    let mut rows = conn
        .prepare("SELECT seq, hash FROM change_log ORDER BY seq")
        .unwrap();
    rows.query_map([], |r| {
        Ok((u64::try_from(r.get::<_, i64>(0)?).unwrap(), r.get(1)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// What the head shows: its number and its hash's text.
fn shown(records: &Records) -> (u64, String) {
    let head = records.history_head().unwrap();
    (head.seq, head.hash.to_string())
}

/// The first 12 characters of the last entry's hash, with its number.
fn expected(rows: &[(u64, String)]) -> (u64, String) {
    let (seq, hash) = rows.last().unwrap();
    (*seq, hash.chars().take(12).collect())
}

/// (Break: the first entry instead of the last; the count of entries instead of the last number; the end of the hash
/// instead of its start.)
#[test]
fn the_head_is_the_last_entry_and_moves_with_the_log() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    let at_first = shown(&records);
    add_entry(&records);
    add_entry(&records);
    let later = shown(&records);
    drop(records);
    let rows = stored(dir.path(), &raw);
    assert_eq!(rows.len(), 3);
    assert_eq!(at_first, expected(&rows[..1]));
    assert_eq!(later, expected(&rows));
}

/// FR-028: a view-only store shows its history, also one whose history does not verify, and the read changes nothing
/// in the log. (Break: the read asks whether the store takes writes.)
#[test]
fn a_view_only_store_shows_its_head() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    add_entry(&records);
    drop(records);
    edited(
        dir.path(),
        &raw,
        "DROP TRIGGER change_log_no_update; UPDATE change_log SET actor = 'owner' WHERE seq = 0;",
    );
    let before = stored(dir.path(), &raw);
    let records = opened(dir.path(), &raw, Access::ReadOnly);
    assert_eq!(records.verify(), Err(Error::ChainBroken { first_seq: 0 }));
    assert_eq!(shown(&records), expected(&before));
    drop(records);
    assert_eq!(stored(dir.path(), &raw), before);
}

/// D152: a store's log with no entries has lost its whole history, so the head gives the same break as `verify`.
/// (Break: entry 0 with a hash of zeros.)
#[test]
fn an_empty_log_is_broken_and_has_no_head() {
    let (dir, raw) = made();
    edited(
        dir.path(),
        &raw,
        "DROP TRIGGER change_log_no_delete; DELETE FROM change_log; DELETE FROM change_log_head;",
    );
    for access in [Access::ReadWrite, Access::ReadOnly] {
        let records = opened(dir.path(), &raw, access);
        let broken = Error::ChainBroken { first_seq: 0 };
        assert_eq!(records.history_head(), Err(broken.clone()), "{access:?}");
        assert_eq!(records.verify(), Err(broken), "{access:?}");
    }
}

/// D66-A: a log cut short gives the break and no head, so the entry that is now last is never shown as the newest.
/// (Break: the head is the last row, unchecked.)
#[test]
fn a_log_cut_short_gives_the_break_and_no_head() {
    let (dir, raw) = made();
    let records = opened(dir.path(), &raw, Access::ReadWrite);
    add_entry(&records);
    drop(records);
    edited(
        dir.path(),
        &raw,
        "DROP TRIGGER change_log_no_delete; DELETE FROM change_log WHERE seq = 1;",
    );
    let records = opened(dir.path(), &raw, Access::ReadOnly);
    assert_eq!(
        records.history_head(),
        Err(Error::ChainBroken { first_seq: 1 })
    );
}
