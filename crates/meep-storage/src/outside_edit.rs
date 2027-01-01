//! Editing a store outside Meep, for the acceptance tests only (spec 002 T081; owner decisions
//! D74-B, D80-A). It stands in for someone who has the key and opens the encrypted store with
//! another program, so Story 4's tampering scenarios run end to end on the real encrypted store
//! (D64-A). It offers named edits only, each a fixed statement through `sql`, so no SQL is built at
//! run time and no connection or key leaves the crate (SEC-05, PL-57). It is compiled only with the
//! test-only `in-memory-key-store` feature and opens through `Store::open`, so the start-up guard
//! refuses it in any other build or without the test variable (FOUND-07). It takes no lock: a test
//! uses it only after Meep has stopped (FR-024).

use crate::keychain::KeyStore;
use crate::log_store::store_failed;
use crate::slots;
use crate::sql;
use crate::store::{STORE_FILE, Store};
use meep_core::errors::{Cause, Error};
use std::path::{Path, PathBuf};

/// Embedded so the release check finds it if this module ever reaches a build (FOUND-07).
#[used]
static OUTSIDE_EDIT_MARKER: &str = "MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE";

/// A hand edit removes the append-only triggers first, as anyone with the key could.
const DROP_TRIGGERS: &str = "DROP TRIGGER IF EXISTS change_log_no_update;
    DROP TRIGGER IF EXISTS change_log_no_delete;";
const CHANGE_ENTRY: &str = "UPDATE change_log SET kind = 'record_updated' WHERE seq = ?1";
const REMOVE_ENTRY: &str = "DELETE FROM change_log WHERE seq = ?1";
const ERASE_HISTORY: &str = "DELETE FROM change_log; DELETE FROM change_log_head;";
/// Swapping an entry with the one after it, in three steps through a free position past the end.
const MOVE_PAST_END: &str =
    "UPDATE change_log SET seq = (SELECT max(seq) FROM change_log) + 1 WHERE seq = ?1";
const MOVE_NEXT_DOWN: &str = "UPDATE change_log SET seq = ?1 WHERE seq = ?1 + 1";
const MOVE_BACK_UP: &str =
    "UPDATE change_log SET seq = ?1 + 1 WHERE seq = (SELECT max(seq) FROM change_log)";
/// Zeroes the sealed content of one record, so it no longer decrypts; its envelope and the history stay.
const DAMAGE_RECORD: &str =
    "UPDATE records SET content_ct = zeroblob(length(content_ct)) WHERE id = ?1";
/// Folds the write-ahead log into the store file, so the file holds every page.
const FOLD_IN: &str = "PRAGMA wal_checkpoint(TRUNCATE)";
/// One SQLCipher page (PLAN-14), and where in the last page a byte is flipped: inside its
/// encrypted payload, before its authentication tag.
const PAGE_BYTES: usize = 4096;
const DAMAGE_AT_IN_PAGE: usize = 200;

/// An encrypted store opened as another program with the right key would open it.
pub struct OutsideEdit {
    dir: PathBuf,
    store: Store,
}

impl OutsideEdit {
    /// Open the store in `dir` with the key this computer's keychain holds for it, through
    /// `Store::open` (so the start-up guard applies), with no lock and none of Meep's rules.
    pub fn open(dir: &Path, key_store: &dyn KeyStore) -> Result<OutsideEdit, Error> {
        let data_key =
            slots::unwrap_with_keychain(dir, key_store)?.ok_or(Error::StoreKeyRejected)?;
        let store = Store::open(dir, &data_key.db_key()?)?;
        Ok(OutsideEdit {
            dir: dir.to_path_buf(),
            store,
        })
    }

    /// Change entry `seq` with the store's rules in place. The store refuses it (FR-014).
    pub fn try_change_entry(&mut self, seq: u64) -> Result<(), Error> {
        let seq = param(seq)?;
        one_row(sql::execute(self.store.conn_mut(), CHANGE_ENTRY, [seq]))
    }

    /// Remove entry `seq` with the store's rules in place. The store refuses it (FR-014).
    pub fn try_remove_entry(&mut self, seq: u64) -> Result<(), Error> {
        let seq = param(seq)?;
        one_row(sql::execute(self.store.conn_mut(), REMOVE_ENTRY, [seq]))
    }

    /// Change one member of entry `seq`, as a hand edit would.
    pub fn edit_entry(&mut self, seq: u64) -> Result<(), Error> {
        self.drop_triggers()?;
        self.try_change_entry(seq)
    }

    /// Remove entry `seq`, as a hand edit would.
    pub fn remove_entry(&mut self, seq: u64) -> Result<(), Error> {
        self.drop_triggers()?;
        self.try_remove_entry(seq)
    }

    /// Remove every entry and the head, as a hand edit erasing the whole history would.
    pub fn erase_history(&mut self) -> Result<(), Error> {
        self.drop_triggers()?;
        sql::execute_batch(self.store.conn_mut(), ERASE_HISTORY).map_err(|_| Error::StoreFailed {
            cause: meep_core::errors::Cause::None,
        })
    }

    /// Swap entry `seq` with the entry after it, as a hand edit would.
    pub fn move_entry(&mut self, seq: u64) -> Result<(), Error> {
        self.drop_triggers()?;
        let seq = param(seq)?;
        let conn = self.store.conn_mut();
        one_row(sql::execute(conn, MOVE_PAST_END, [seq]))?;
        one_row(sql::execute(conn, MOVE_NEXT_DOWN, [seq]))?;
        one_row(sql::execute(conn, MOVE_BACK_UP, [seq]))
    }

    /// Damage the sealed content of record `id` (its text form), as damage on disk to that record would.
    pub fn damage_record(&mut self, id: &str) -> Result<(), Error> {
        one_row(sql::execute(self.store.conn_mut(), DAMAGE_RECORD, [id]))
    }

    /// Fold every pending change into the store file, close it, then flip one byte in its last
    /// page, as damage on disk would.
    pub fn damage_last_page(mut self) -> Result<(), Error> {
        sql::query_row(self.store.conn_mut(), FOLD_IN, [], |_| Ok(()))
            .map_err(|e| store_failed(&e))?;
        let path = self.dir.join(STORE_FILE);
        drop(self.store);
        let mut bytes = std::fs::read(&path).map_err(|_| damage_failed())?;
        let at = bytes
            .len()
            .checked_sub(PAGE_BYTES - DAMAGE_AT_IN_PAGE)
            .ok_or_else(damage_failed)?;
        let byte = bytes.get_mut(at).ok_or_else(damage_failed)?;
        *byte ^= 0xff;
        std::fs::write(&path, bytes).map_err(|_| damage_failed())
    }

    fn drop_triggers(&mut self) -> Result<(), Error> {
        sql::execute_batch(self.store.conn_mut(), DROP_TRIGGERS).map_err(|e| store_failed(&e))
    }
}

/// A log position as SQLite takes it.
fn param(seq: u64) -> Result<i64, Error> {
    i64::try_from(seq).map_err(|_| damage_failed())
}

/// Anything but exactly one changed row is an error, so an edit that missed its entry is never
/// taken for one that landed.
fn one_row(changed: rusqlite::Result<usize>) -> Result<(), Error> {
    match changed {
        Ok(1) => Ok(()),
        Ok(_) => Err(damage_failed()),
        Err(e) => Err(store_failed(&e)),
    }
}

fn damage_failed() -> Error {
    Error::StoreFailed { cause: Cause::None }
}
