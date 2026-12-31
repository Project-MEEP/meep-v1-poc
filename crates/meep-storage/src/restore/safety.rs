//! The safety copy's verify (directive 7c2b section 4.4; M13 as amended by owner decision D197; D160,
//! D161 S2; Q3 as Executive Coordination ruled it). Before the Committed record, Meep checks whether the
//! earlier store, set aside in `restore.old/`, opens with its own keys: the keychain entry it had before
//! the restore (kept while the copy is kept, D161) unwraps its slot, the database key opens it, and its
//! header names the old store. Then SQLite's page checks and the history check run over it. It is opened
//! with `immutable=1` (`Store::open_immutable`), so the verify writes nothing in the folder: no `-wal`, no
//! `-shm`, no recovery (V7; test `the_safety_copy_verify_writes_nothing`, break M15). It is the one exception to
//! "no store opened below Committed or Done" (Revision 5 section 2): *the safety copy's verify, opened
//! immutable=1, proven byte-identical before and after (V7)*.
//!
//! The answer is `verified`, true or false, and never a refusal (D197): a copy that does not open with
//! its own keys, has a page that fails, does not answer `ok` to `quick_check`, or whose history does not
//! verify, is kept byte for byte and marked as not verified. What a restore does need is the proof that
//! the copy is exact, by hash, which commit takes through the file-system port.
//!
//! The earlier store's Diagnostic log goes into the copy too (the owner, 2026-12-30), and `log_is_whole`
//! says whether it can: it must open with that store's own key, and be sound and in one file.
//!
//! The checks are a port (`SafetyVerify`), so the model check runs commit over a double.

use crate::diagnostic;
use crate::keychain::KeyStore;
use crate::keys::DataKey;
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
    /// pass. Writes nothing. Any failure is `false`.
    fn verify(&self, folder: &Path, old_store_id: &StoreId, keys: &dyn KeyStore) -> bool;

    /// Whether the Diagnostic log in `dir` is that of the store `old_store_id`, whose `store.keys` is in
    /// `slots_in`, and can be moved whole (`diagnostic::is_whole`). The restored store has another data
    /// key, so its own log is never taken for the earlier one. Writes nothing. Any failure is `false`, and so is
    /// anything but a plain file, which is not opened: ask this before the log is hashed.
    fn log_is_whole(
        &self,
        dir: &Path,
        slots_in: &Path,
        old_store_id: &StoreId,
        keys: &dyn KeyStore,
    ) -> bool;
}

/// The product adapter: SQLite, opened `immutable=1`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SqliteSafety;

impl SafetyVerify for SqliteSafety {
    fn verify(&self, folder: &Path, old_store_id: &StoreId, keys: &dyn KeyStore) -> bool {
        verify_safety_copy_with(folder, old_store_id, keys, &mut || {})
    }

    fn log_is_whole(
        &self,
        dir: &Path,
        slots_in: &Path,
        old_store_id: &StoreId,
        keys: &dyn KeyStore,
    ) -> bool {
        diagnostic::is_whole(dir, || {
            let data_key = data_key_of(slots_in, old_store_id, keys).ok()??;
            data_key.diagnostic_key().ok()
        })
    }
}

/// The data key of the store `store_id` whose slot file is in `folder`, from its keychain entry; `None`
/// when the file is another store's or the keychain has no entry.
fn data_key_of(
    folder: &Path,
    store_id: &StoreId,
    keys: &dyn KeyStore,
) -> Result<Option<DataKey>, Error> {
    if slots::read(folder)?.store_id != *store_id {
        return Ok(None);
    }
    slots::unwrap_with_keychain(folder, keys)
}

/// The verify, with `during` called while the copy is open, so a test can look at the folder then
/// (break M15: an open that is not immutable makes its side files there while it is open, and removes
/// them as it closes).
pub fn verify_safety_copy_with(
    folder: &Path,
    old_store_id: &StoreId,
    keys: &dyn KeyStore,
    during: &mut dyn FnMut(),
) -> bool {
    checked(folder, old_store_id, keys, during).unwrap_or(false)
}

/// The same answer, with a step that failed as its error.
fn checked(
    folder: &Path,
    old_store_id: &StoreId,
    keys: &dyn KeyStore,
    during: &mut dyn FnMut(),
) -> Result<bool, Error> {
    let Some(data_key) = data_key_of(folder, old_store_id, keys)? else {
        return Ok(false);
    };
    let store = Store::open_immutable(folder, &data_key.db_key()?)?;
    if store.header()?.store_id != *old_store_id {
        return Ok(false);
    }
    during();
    Ok(checks_pass(&store))
}

/// Whether the store in the folder `dir` is `store_id`'s, opens with `data_key`, and passes M13's checks
/// (#227). On a read-only connection, so the store and a pending log stay as they are, and the log is part
/// of what is checked. A store the key does not open is `false`, and so is one whose checks fail, whatever the
/// reason; one that could not be opened at all is an error, which says nothing about the key or the store.
pub(crate) fn store_opens_and_passes(
    dir: &Path,
    store_id: &StoreId,
    data_key: &DataKey,
) -> Result<bool, Error> {
    let store = match Store::open_read_only(dir, &data_key.db_key()?) {
        Err(Error::StoreKeyRejected) => return Ok(false),
        opened => opened?,
    };
    Ok(store.header()?.store_id == *store_id && checks_pass(&store))
}

/// M13's checks (directive 7c2b section 4.4): SQLCipher's page check finds no page that fails,
/// `quick_check` answers `ok`, and the history verifies from its genesis entry (DL35).
fn checks_pass(store: &Store) -> bool {
    let conn = store.conn();
    let text = |r: &rusqlite::Row<'_>| r.get::<_, String>(0);
    let pages = sql::query_rows(conn, "PRAGMA cipher_integrity_check", [], text);
    let quick = sql::query_rows(conn, "PRAGMA quick_check", [], text);
    matches!(pages, Ok(rows) if rows.is_empty())
        && matches!(quick, Ok(rows) if rows == ["ok"])
        && log_store::verify_store(conn).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{DataKey, Error, Store, StoreId, store_opens_and_passes};
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use std::collections::BTreeMap;
    use std::path::Path;

    /// #227, the independent review of #215, F9 (break SO1: a store that could not be opened called another
    /// key's): only a key that does not open the store, or another store's id, is an answer. A store that could
    /// not be opened at all, here a folder where the file must be, is an error.
    #[test]
    fn a_store_that_could_not_be_opened_is_no_answer_about_the_key() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let dir = folder.path();
        let clock = FixedClock::new(parse_rfc3339("2026-12-09T10:11:12Z").expect("time"));
        let key = DataKey::from_bytes([0x5A; 32]);
        let store = Store::create(dir, &key.db_key().expect("key"), &clock).expect("store");
        let id = store.header().expect("header").store_id;
        drop(store);
        let other = DataKey::from_bytes([0xA5; 32]);
        assert_eq!(store_opens_and_passes(dir, &id, &key), Ok(true));
        assert_eq!(store_opens_and_passes(dir, &id, &other), Ok(false));
        assert_eq!(
            store_opens_and_passes(dir, &StoreId::new(), &key),
            Ok(false)
        );
        std::fs::remove_file(dir.join("store.db")).expect("removed");
        std::fs::create_dir(dir.join("store.db")).expect("folder");
        let unopened = store_opens_and_passes(dir, &id, &key);
        assert!(
            matches!(unopened, Err(Error::StoreOpenFailed { .. })),
            "{unopened:?}"
        );
    }

    /// Every file in `dir`, by name, with its bytes.
    fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(dir)
            .expect("folder")
            .map(|e| {
                let e = e.expect("entry");
                let bytes = std::fs::read(e.path()).expect("file");
                (e.file_name().to_string_lossy().into_owned(), bytes)
            })
            .collect()
    }

    /// #234 (WDP-7c Y4, I33; break SF1: the side files kept): proof 2 opens the restored store read-only,
    /// which may make its side files while it is open, and removes them as it closes. A crash while it is
    /// open leaves the folder as it is then: that state is checked here. Only `store.db-wal` and
    /// `store.db-shm` are added, the log empty and the shared-memory file SQLite's own index, which it
    /// rebuilds; every file already there is byte for byte as it was. The store then opens as before.
    #[test]
    fn a_crash_during_proof_two_leaves_only_side_files() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let dir = folder.path().to_path_buf();
        let clock = FixedClock::new(parse_rfc3339("2026-12-09T10:11:12Z").expect("time"));
        let key = DataKey::from_bytes([0x5A; 32]);
        let store = Store::create(&dir, &key.db_key().expect("key"), &clock).expect("store");
        let id = store.header().expect("header").store_id;
        drop(store);
        let before = files(&dir);
        let seen = std::rc::Rc::new(std::cell::RefCell::new(BTreeMap::new()));
        let (inside, at) = (seen.clone(), dir.clone());
        crate::store::open_hook::set_during_open(move || *inside.borrow_mut() = files(&at));
        assert_eq!(store_opens_and_passes(&dir, &id, &key), Ok(true));
        crate::store::open_hook::set_during_open(|| {});
        let crashed = seen.borrow().clone();
        assert!(
            !crashed.is_empty(),
            "the folder was seen while the store was open"
        );
        for (name, bytes) in &before {
            assert_eq!(crashed.get(name), Some(bytes), "{name} unchanged");
        }
        let added: Vec<(&String, usize)> = crashed
            .iter()
            .filter(|(name, _)| !before.contains_key(*name))
            .map(|(name, bytes)| (name, bytes.len()))
            .collect();
        for (name, len) in &added {
            assert!(
                ["store.db-wal", "store.db-shm"].contains(&name.as_str()),
                "{name}"
            );
            if name.as_str() == "store.db-wal" {
                assert_eq!(*len, 0, "the log holds nothing");
            }
        }
        assert_eq!(files(&dir), before, "the close removed what the open made");
        for (name, bytes) in &crashed {
            std::fs::write(dir.join(name), bytes).expect("crash state");
        }
        assert_eq!(
            store_opens_and_passes(&dir, &id, &key),
            Ok(true),
            "opens after"
        );
    }
}
