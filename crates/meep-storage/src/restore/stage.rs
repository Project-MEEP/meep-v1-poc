//! Prepare's database work, the product adapter of its `PrepareStore` port (directive 7c2b P2, P4, P5):
//! the live record store read and closed, and the staged store made, filled in one transaction, verified,
//! compared (R7) and closed. Everything here is SQLite's; the file operations around it are prepare's,
//! through the file-system port.

use super::prepare::{Fill, NewKeys, PrepareStore};
use crate::diagnostic::DiagnosticLog;
use crate::lock::StoreLock;
use crate::old_log::WrittenHistory;
use crate::records::{Access, Records};
use crate::shred;
use crate::slots;
use crate::store::Store;
use meep_core::change_log::Registry;
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error};
use meep_core::ids::{AccountId, StoreId};
use meep_core::restore::{LiveAccount, LiveHead, RestoreImport, RestoredFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The live store until P2 closes it, then the staged store while prepare builds it.
pub(crate) struct SqlitePrepare {
    live: Option<Records>,
    staged: Option<Records>,
    /// The staged store's old history as it was given, for R7.
    old_history: Option<WrittenHistory>,
    registry: Registry,
    lock: StoreLock,
    dir: PathBuf,
    clock: Arc<dyn Clock>,
}

fn failed() -> Error {
    Error::StoreFailed { cause: Cause::None }
}

impl SqlitePrepare {
    /// Prepare's database work over the live record store `records`, which must hold the store's lock
    /// and know its folder (as every record store `startup::start` gives out).
    pub(crate) fn new(mut records: Records, clock: Arc<dyn Clock>) -> Result<SqlitePrepare, Error> {
        let registry = records.registry_copy()?;
        let dir = records.dir().map(Path::to_path_buf).ok_or_else(failed)?;
        let lock = records.take_lock().ok_or_else(failed)?;
        Ok(SqlitePrepare {
            live: Some(records),
            staged: None,
            old_history: None,
            registry,
            lock,
            dir,
            clock,
        })
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The store's lock, everything else closed: what prepare keeps, or hands to the normal open.
    pub(crate) fn into_lock(self) -> StoreLock {
        self.lock
    }

    fn live(&self) -> Result<&Records, Error> {
        self.live.as_ref().ok_or_else(failed)
    }

    fn staged(&self) -> Result<&Records, Error> {
        self.staged.as_ref().ok_or_else(failed)
    }
}

impl PrepareStore for SqlitePrepare {
    /// Read as the preview read it, by the rule both share (`LiveStore`).
    fn live_account(&self) -> Result<LiveAccount, Error> {
        Ok(self.live()?.read_live(|live| live.account()))
    }

    /// Read as the preview read it, by the rule both share (`LiveStore`).
    fn live_head(&self, compared_at: Option<u64>) -> Result<LiveHead, Error> {
        Ok(self.live()?.read_live(|live| live.head(compared_at)))
    }

    /// The header's id. When damage keeps it from being read, the slot file's: start-up refused any
    /// store whose two ids differ (D197).
    fn live_store_id(&self) -> Result<StoreId, Error> {
        self.live()?
            .store_id()
            .or_else(|_| slots::read(&self.dir).map(|found| found.store_id))
    }

    fn live_failed_check(&self) -> bool {
        self.live.as_ref().is_some_and(Records::failed_check)
    }

    /// V6: `wal_checkpoint(TRUNCATE)`, without waiting, then close. A checkpoint a reader blocks is not
    /// an error here: prepare then finds the log not empty and refuses ("store busy"). A damaged store
    /// is open read-only and is only closed, so its files stay byte for byte as they are (D197).
    fn close_live(&mut self) -> Result<(), Error> {
        let live = self.live.take().ok_or_else(failed)?;
        if live.failed_check() {
            // Before anything is replaced: a copy that stayed would differ from the new store, and be kept and
            // told at every start (#273). This adapter holds the lock.
            return live.close_damaged();
        }
        let store = live.into_store();
        let _ = shred::checkpoint(store.conn());
        drop(store);
        Ok(())
    }

    fn create_staged(
        &mut self,
        folder: &Path,
        store_id: StoreId,
        account: AccountId,
        from: RestoredFrom,
        keys: &NewKeys,
    ) -> Result<(), Error> {
        let clock = self.clock.as_ref();
        let db_key = keys.data_key.db_key()?;
        let store = Store::create_for_restore(folder, &db_key, clock, store_id, account, from)?;
        slots::create(
            folder,
            &store_id,
            &keys.data_key,
            &keys.keychain_key,
            &keys.recovery_key,
            clock,
        )?;
        let records = Records::new(
            store,
            keys.data_key.record_wrap_subkey()?,
            self.clock.clone(),
            Access::ReadWrite,
        )?
        .with_snapshot_source(folder, keys.data_key.db_key()?)
        .with_registry(self.registry.clone())
        .with_diagnostics(DiagnosticLog::told_by_the_restore());
        self.staged = Some(records);
        Ok(())
    }

    fn fill_staged(&mut self, from: RestoredFrom, fill: &mut Fill<'_>) -> Result<(), Error> {
        self.old_history = self
            .staged()?
            .restore_backup(from, |sink, old| fill(sink, old))?;
        Ok(())
    }

    fn verify_staged(&mut self) -> Result<(), Error> {
        self.staged()?.verify().map(|_| ())
    }

    fn compare_staged(&mut self, import: &dyn RestoreImport) -> Result<(), Error> {
        let snapshot = self.staged()?.snapshot()?;
        import.compare(&snapshot)?;
        match &self.old_history {
            Some(written) => self.staged()?.compare_old_history(written),
            None => Ok(()),
        }
    }

    /// The staged store closed: SQLite folds its log into the file and removes it as the last
    /// connection closes (N7).
    fn close_staged(&mut self) -> Result<(), Error> {
        let store = self.staged.take().ok_or_else(failed)?.into_store();
        shred::checkpoint(store.conn())?;
        drop(store);
        Ok(())
    }

    fn discard_staged(&mut self) {
        self.staged = None;
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::keychain::KeychainKey;
    use crate::keys::DataKey;
    use crate::lock::{self, LockOutcome};
    use crate::recovery::RecoveryKey;
    use crate::sql;
    use meep_core::clock::{FixedClock, parse_rfc3339};

    /// D197 item 4 (break SI1: the slot file's id not used): when damage found after the store opened keeps
    /// its header from being read, the restore's old store is the one the slot file names, which start-up
    /// proved is the same. The header is removed here through the open store, since a store whose header
    /// does not read at start is refused there (DMG-01).
    #[test]
    fn a_header_that_cannot_be_read_gives_the_slot_files_id() {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FixedClock::new(
            parse_rfc3339("2026-12-10T09:00:00Z").unwrap(),
        ));
        let data_key = DataKey::from_bytes(rand::random());
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
        let id = store.header().unwrap().store_id;
        slots::create(
            dir.path(),
            &id,
            &data_key,
            &KeychainKey::from_bytes(rand::random()),
            &RecoveryKey::generate(),
            clock.as_ref(),
        )
        .unwrap();
        let LockOutcome::Acquired(lock) = lock::acquire(dir.path()) else {
            panic!("the lock is free");
        };
        let records = Records::with_lock(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock.clone(),
            Access::ReadWrite,
            Some(lock),
        )
        .unwrap()
        .with_snapshot_source(dir.path(), data_key.db_key().unwrap());
        let prepare = SqlitePrepare::new(records, clock).unwrap();
        assert_eq!(prepare.live_store_id(), Ok(id), "the header's own id");
        let live = prepare.live().unwrap();
        sql::execute_batch(live.store().unwrap().conn(), "DROP TABLE store_header").unwrap();
        assert!(live.store_id().is_err());
        assert_eq!(prepare.live_store_id(), Ok(id), "the slot file's id");
    }

    /// The staged store has no log, and what fails in it is told by the restore it fails, so no entry counts as
    /// lost there: the closing log would say `E-LOG-ENTRIES-LOST` for it. (Break: the staged store's log counts.)
    #[test]
    fn a_staged_store_that_fails_its_checks_loses_no_log_entry() {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FixedClock::new(
            parse_rfc3339("2026-12-10T09:00:00Z").unwrap(),
        ));
        let data_key = DataKey::from_bytes(rand::random());
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
        let LockOutcome::Acquired(lock) = lock::acquire(dir.path()) else {
            panic!("the lock is free");
        };
        let records = Records::with_lock(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock.clone(),
            Access::ReadWrite,
            Some(lock),
        )
        .unwrap()
        .with_snapshot_source(dir.path(), data_key.db_key().unwrap());
        let mut prepare = SqlitePrepare::new(records, clock).unwrap();
        let folder = dir.path().join("staged");
        std::fs::create_dir(&folder).unwrap();
        let keys = NewKeys {
            data_key: DataKey::from_bytes(rand::random()),
            keychain_key: KeychainKey::from_bytes(rand::random()),
            recovery_key: RecoveryKey::generate(),
        };
        prepare
            .create_staged(
                &folder,
                StoreId::new(),
                AccountId::new(),
                RestoredFrom::OwnerBackup,
                &keys,
            )
            .unwrap();
        {
            let staged = prepare.staged().unwrap().store().unwrap();
            sql::execute_batch(staged.conn(), "DROP TABLE change_log").unwrap();
        }
        assert!(prepare.verify_staged().is_err());
        let staged = prepare.staged().unwrap();
        assert!(staged.snapshot().is_err());
        assert_eq!(staged.diagnostics().lost(), 0);
    }
}
