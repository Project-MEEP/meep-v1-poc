//! The store snapshot (spec 002 T092; FR-041, FOUND-10): one consistent, read-only view of the
//! store at one moment, which the owner backup reads (WDP-7b, 7b2a addendum and revision 1).
//!
//! `Records::snapshot` opens it on its own read-only connection with no lock held, then fixes its
//! moment under the record store's write mutex: the read transaction begins and its first read is
//! the log head, so the head and `as_of` belong to one moment and no commit falls between them.
//! Every read uses that connection and that transaction until the snapshot is dropped. Reads use
//! the record store's own read functions (`list_in`, `read_in`), so a row reads the same way in
//! both. Rows the snapshot cannot read are left out of `list`; `left_out` is their number, counted
//! once when the snapshot is taken, so it is the same on every call (D51-C, D54-A). What a
//! non-zero count means for a backup is the writer's decision (D145). On drop the read
//! transaction ends, the connection closes, and the record store retries an owed checkpoint
//! (D56-A, D101-A). Nothing here logs.

use crate::keys::Subkey;
use crate::log_store::{self, Reading, store_failed};
use crate::old_log;
use crate::records::{Records, list_in, read_in};
use crate::sql;
use crate::store::{FORMAT_VERSION_WITH_OLD_LOG, Store};
use meep_core::change_log::ChainHash;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{LogHead, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::log::Entry;
use meep_core::ports::{Envelope, LogEntryView, Record};
use meep_core::rescue::KeptArchive;
use rusqlite::OptionalExtension;
use std::sync::atomic::AtomicU64;
use time::OffsetDateTime;

/// The hash of one change-log entry, in the snapshot's own read transaction (R5).
const SELECT_HASH_AT: &str = "SELECT hash FROM change_log WHERE seq = ?1";

/// What `Records::snapshot` reads at the snapshot's moment, in its transaction.
pub(crate) struct Fixed {
    pub(crate) as_of: OffsetDateTime,
    pub(crate) head: Option<LogHead>,
    pub(crate) left_out: u64,
    pub(crate) key_destroyed: Vec<RecordId>,
}

/// A read transaction on a read-only connection, held open until the snapshot is dropped.
pub struct StoreSnapshot<'a> {
    records: &'a Records,
    wrap_subkey: &'a Subkey,
    account_id: AccountId,
    /// `None` only while the snapshot is being dropped.
    store: Option<Store>,
    as_of: OffsetDateTime,
    head: Option<LogHead>,
    left_out: u64,
    key_destroyed: Vec<RecordId>,
}

impl<'a> StoreSnapshot<'a> {
    /// A snapshot over `store`, whose read transaction has already begun, with what was read at
    /// its moment (`Records::snapshot`).
    pub(crate) fn new(
        records: &'a Records,
        wrap_subkey: &'a Subkey,
        account_id: AccountId,
        store: Store,
        fixed: Fixed,
    ) -> StoreSnapshot<'a> {
        StoreSnapshot {
            records,
            wrap_subkey,
            account_id,
            store: Some(store),
            as_of: fixed.as_of,
            head: fixed.head,
            left_out: fixed.left_out,
            key_destroyed: fixed.key_destroyed,
        }
    }

    fn store(&self) -> Result<&Store, Error> {
        self.store
            .as_ref()
            .ok_or(Error::StoreFailed { cause: Cause::None })
    }
}

impl Snapshot for StoreSnapshot<'_> {
    fn as_of(&self) -> OffsetDateTime {
        self.as_of
    }

    /// The snapshot's readable envelopes. Its own count is fixed when it is taken, so this call
    /// counts into a throwaway counter.
    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        let Ok(store) = self.store() else {
            return Vec::new();
        };
        list_in(
            self.account_id,
            store.conn(),
            address_prefix,
            &AtomicU64::new(0),
        )
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        read_in(self.wrap_subkey, self.account_id, self.store()?.conn(), id)
    }

    fn account_id(&self) -> AccountId {
        self.account_id
    }

    fn log_head(&self) -> Option<LogHead> {
        self.head
    }

    /// The stored hash at `seq`, read on the snapshot's connection, so a later save is not seen
    /// (WDP-7c R5). A seq past `i64::MAX` is past every entry. A failed query, or a stored hash that
    /// is not what the store writes, is `StoreFailed`, never "no entry" (D152; 7c2a Q4). The stored
    /// hash is trusted here: the chain is verified when the store opens and at every write's head
    /// check, and an emptied log no longer verifies (DL35; 7c2a Q5). Nothing here logs.
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        let Ok(seq) = i64::try_from(seq) else {
            return Ok(None);
        };
        let hash: Option<String> =
            sql::query_row(self.store()?.conn(), SELECT_HASH_AT, [seq], |r| r.get(0))
                .optional()
                .map_err(|e| store_failed(&e))?;
        hash.map(|text| ChainHash::from_hex(&text).ok_or(Error::StoreFailed { cause: Cause::None }))
            .transpose()
    }

    fn left_out(&self) -> u64 {
        self.left_out
    }

    /// Entries `1` to the head, read on the snapshot's connection, so a later save is not seen. Each must be a
    /// row this version shows: a newer Meep's row, a damaged one, a failed read or a count that is not the head's
    /// is `None`, never a shorter list (spec 010 FR-042). Nothing here logs or counts a row as left out.
    fn log_entries_after_first(&self) -> Option<Vec<LogEntryView>> {
        let head = self.head?;
        let rows =
            log_store::read_rows(self.store().ok()?.conn(), 1..head.seq.checked_add(1)?).ok()?;
        rows.into_iter()
            .map(|row| match row {
                Reading::Entry(entry) => Some(entry),
                Reading::Newer | Reading::Damaged => None,
            })
            .collect()
    }

    fn opened_read_only_for_damage(&self) -> bool {
        self.records.failed_check()
    }

    fn key_destroyed(&self) -> &[RecordId] {
        &self.key_destroyed
    }

    /// Read in the snapshot's own transaction. The header says whether there is one, so a store that lost its
    /// tables gives an error, not "none".
    fn old_archive(&self, limit: u64) -> Result<Option<KeptArchive>, Error> {
        let store = self.store()?;
        if store.header()?.format_version < FORMAT_VERSION_WITH_OLD_LOG {
            return Ok(None);
        }
        old_log::read(store.conn(), limit).map(Some)
    }

    fn note(&self, entry: Entry) {
        self.records.diagnostics().append(entry);
    }
}

impl Drop for StoreSnapshot<'_> {
    /// Ends the read transaction and closes the connection, then lets the record store retry an
    /// owed checkpoint (D101-A). Closing the connection ends the transaction too, so a failed
    /// `ROLLBACK` changes nothing and is not reported (ERR-01: read-only, nothing to lose).
    fn drop(&mut self) {
        if let Some(store) = self.store.take() {
            let _ = sql::execute_batch(store.conn(), "ROLLBACK");
            drop(store);
        }
        self.records.snapshot_closed();
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use crate::keys::DataKey;
    use crate::records::{Access, Records};
    use crate::sql;
    use crate::store::Store;
    use crate::store::open_hook;
    use meep_core::address::Address;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::ports::{Provenance, RecordStore};
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::Duration;

    const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

    fn records_in(dir: &std::path::Path) -> Records {
        let clock = Arc::new(FixedClock::new(
            parse_rfc3339("2026-12-07T15:00:00Z").unwrap(),
        ));
        let data_key = DataKey::from_bytes(rand::random());
        let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
        let records = Records::new(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock,
            Access::ReadWrite,
        )
        .unwrap()
        .with_snapshot_source(dir, data_key.db_key().unwrap());
        records
            .register_address(Address::parse(NOTES).unwrap())
            .unwrap();
        records
    }

    /// Revision 1 item 1 (review S1, round 2): opening the snapshot's connection holds no lock.
    /// The open is paused inside `Store::open_read_only`, with the open itself in progress, and a
    /// save on another thread must complete inside that window. Were the open moved inside the
    /// write mutex, the save would wait for the pause to end and the 5-second window would fail
    /// the test.
    #[test]
    fn a_save_completes_while_the_snapshot_open_is_in_progress() {
        let dir = tempfile::tempdir().unwrap();
        let records = records_in(dir.path());
        let records = &records;
        let (opened_tx, opened_rx) = mpsc::channel();
        let (go_tx, go_rx) = mpsc::channel::<()>();
        std::thread::scope(|s| {
            let snapshot = s.spawn(move || {
                open_hook::set_during_open(move || {
                    opened_tx.send(()).unwrap();
                    go_rx.recv().unwrap();
                });
                records.snapshot().map(|_| ())
            });
            opened_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            let (done_tx, done_rx) = mpsc::channel();
            s.spawn(move || {
                let saved = records.save(
                    NOTES,
                    b"Saved in the window.".to_vec(),
                    Provenance::Entered,
                    vec![],
                );
                // The receiver is gone only when the test already failed on its timeout.
                let _ = done_tx.send(saved.is_ok());
            });
            let saved = done_rx.recv_timeout(Duration::from_secs(5));
            go_tx.send(()).unwrap();
            assert_eq!(
                saved,
                Ok(true),
                "the save completed while the open was in progress"
            );
            assert!(snapshot.join().unwrap().is_ok());
        });
    }

    /// The snapshot's own connection, opened by `Store::open_read_only`, refuses every write (T092;
    /// 7b2a test 6, revision 1 item 10). The public API has no write at all.
    #[test]
    fn the_snapshot_connection_cannot_write() {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FixedClock::new(
            parse_rfc3339("2026-12-07T15:00:00Z").unwrap(),
        ));
        let data_key = DataKey::from_bytes(rand::random());
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
        let records = Records::new(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock,
            Access::ReadWrite,
        )
        .unwrap()
        .with_snapshot_source(dir.path(), data_key.db_key().unwrap());
        let snapshot = records.snapshot().unwrap();
        let conn = snapshot.store.as_ref().unwrap().conn();
        assert!(sql::execute_batch(conn, "DELETE FROM records").is_err());
        assert!(sql::execute_batch(conn, "DELETE FROM change_log").is_err());
        assert!(sql::execute_batch(conn, "CREATE TABLE planted (x INTEGER)").is_err());
    }
}
