//! The safety copy's verify (directive 7c2b section 4.4; M13; owner decisions D160, D161 S2; Q3 as
//! Executive Coordination ruled it). Before the Committed record, the earlier store, set aside in
//! `restore.old/`, must open with its own keys: the keychain entry it had before the restore (kept while
//! the copy is kept, D161) unwraps its slot, the database key opens it, and its header names the old
//! store. Then SQLite's page checks and the history check run over it. It is opened with `immutable=1`
//! (`Store::open_immutable`), so the verify writes nothing in the folder: no `-wal`, no `-shm`, no
//! recovery (V7; test `the_safety_copy_verify_writes_nothing`, break M15). It is the one exception to
//! "no store opened below Committed or Done" (Revision 5 section 2): *the safety copy's verify, opened
//! immutable=1, proven byte-identical before and after (V7)*.
//!
//! The checks must pass, as the directive states (section 4.4): a copy that does not open with its own
//! keys, has a page that fails, does not answer `ok` to `quick_check`, or whose history does not verify,
//! is no safety copy, and the restore rolls back (`E-RESTORE-NO-SAFETY-COPY`). That rule is held in one
//! function, `checks_run`, because an open owner question may change it. Commit then re-checks both files against the
//! record's hashes through the file-system port.
//!
//! The check is a port (`SafetyVerify`), so the model check runs commit over a double.

use crate::keychain::KeyStore;
use crate::log_store;
use crate::slots;
use crate::sql;
use crate::store::Store;
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use std::path::Path;

/// The verify of a safety copy in `folder` (directive 7c2b section 4.4).
pub trait SafetyVerify {
    /// Whether the store in `folder` opens with the keychain entry of `old_store_id` and its checks
    /// pass. Writes nothing. Any failure is `RestoreNoSafetyCopy`.
    fn verify(
        &self,
        folder: &Path,
        old_store_id: &StoreId,
        keys: &dyn KeyStore,
    ) -> Result<(), Error>;
}

/// The product adapter: SQLite, opened `immutable=1`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SqliteSafety;

impl SafetyVerify for SqliteSafety {
    fn verify(
        &self,
        folder: &Path,
        old_store_id: &StoreId,
        keys: &dyn KeyStore,
    ) -> Result<(), Error> {
        verify_safety_copy_with(folder, old_store_id, keys, &mut || {})
    }
}

/// The verify, with `during` called while the copy is open, so a test can look at the folder then
/// (break M15: an open that is not immutable makes its side files there while it is open, and removes
/// them as it closes).
pub fn verify_safety_copy_with(
    folder: &Path,
    old_store_id: &StoreId,
    keys: &dyn KeyStore,
    during: &mut dyn FnMut(),
) -> Result<(), Error> {
    checked(folder, old_store_id, keys, during).map_err(|_| Error::RestoreNoSafetyCopy)
}

fn checked(
    folder: &Path,
    old_store_id: &StoreId,
    keys: &dyn KeyStore,
    during: &mut dyn FnMut(),
) -> Result<(), Error> {
    let found = slots::read(folder)?;
    if found.store_id != *old_store_id {
        return Err(Error::RestoreNoSafetyCopy);
    }
    let data_key = slots::unwrap_with_keychain(folder, keys)?.ok_or(Error::RestoreNoSafetyCopy)?;
    let store = Store::open_immutable(folder, &data_key.db_key()?)?;
    if store.header()?.store_id != *old_store_id {
        return Err(Error::RestoreNoSafetyCopy);
    }
    during();
    checks_run(&store)
}

/// M13's checks, as the directive states them (section 4.4): SQLCipher's page check finds no page that
/// fails, `quick_check` answers `ok`, and the history verifies from its genesis entry (DL35). Any other
/// answer is no safety copy. This is the one function that holds that rule: an open owner question may
/// change it so a store failing `quick_check` or the chain check is kept byte-identical instead of
/// refused.
fn checks_run(store: &Store) -> Result<(), Error> {
    let conn = store.conn();
    let text = |r: &rusqlite::Row<'_>| r.get::<_, String>(0);
    let failed = |_| Error::RestoreNoSafetyCopy;
    let pages = sql::query_rows(conn, "PRAGMA cipher_integrity_check", [], text).map_err(failed)?;
    let quick = sql::query_rows(conn, "PRAGMA quick_check", [], text).map_err(failed)?;
    if !pages.is_empty() || quick != ["ok"] {
        return Err(Error::RestoreNoSafetyCopy);
    }
    log_store::verify_store(conn).map(|_| ())
}
