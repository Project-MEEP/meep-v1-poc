//! The encrypted store core (spec 002 T023; FR-001, FR-003, FR-007, PLAN-14, PLAN-16, FOUND-07).
//! A SQLCipher database opened with a raw 256-bit key, one `store_header` row, and strict
//! settings that are read back after they are set. Errors are mapped to `meep_core::errors::Error`
//! with a content-free `Cause`; no error text from rusqlite or std is kept (ERR-01 item 3).
//! There are no `From` impls and no logging here.

use crate::log_store;
use crate::plain_file;
use crate::records;
use crate::sql;
use data_encoding::HEXLOWER;
use meep_core::clock::{Clock, to_rfc3339};
use meep_core::errors::{Cause, Error, OpenStep};
use meep_core::ids::{AccountId, StoreId};
use meep_core::restore::RestoredFrom;
use rusqlite::{Connection, OpenFlags, params};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use zeroize::Zeroizing;

/// File names (data-model.md).
pub(crate) const STORE_FILE: &str = "store.db";
pub(crate) const STORE_WAL_FILE: &str = "store.db-wal";
pub(crate) const STORE_SHM_FILE: &str = "store.db-shm";

/// D9: the layout version of a new store. Its one source is meep-core, which the test fake reads too (WDP-7c
/// N2).
pub use meep_core::change_log::STORE_FORMAT_VERSION as FORMAT_VERSION;
/// The layout version of a store that keeps an old, unverified history from a rescue restore (T105): version 1
/// with the two tables of `old_log`. A Meep that knows only version 1 would leave them out of its backups, so it
/// has to refuse such a store (owner, 2026-12-31). No store is changed from one version to the other.
pub const FORMAT_VERSION_WITH_OLD_LOG: u32 = 2;
/// The newest layout version this Meep opens (T051).
pub const NEWEST_FORMAT_VERSION: u32 = FORMAT_VERSION_WITH_OLD_LOG;
/// D9 item d: how long a busy database is waited for. A checkpoint never waits (T069, FR-041).
pub(crate) const BUSY_TIMEOUT_MS: u64 = 5000;
/// One SQLCipher page (PLAN-14): the smallest file that can be a store.
pub(crate) const MIN_STORE_FILE_BYTES: u64 = 4096;
/// The pages `create` writes: one for the schema, one for each of the five tables and one for each of the three
/// indexes that SQLite makes for their keys. All of them are in its one transaction.
const NEW_STORE_PAGES: u64 = 1 + 5 + 3;
/// The database file as `create` leaves it once its log is folded in; it is never larger before.
pub(crate) const NEW_STORE_BYTES: u64 = NEW_STORE_PAGES * MIN_STORE_FILE_BYTES;
/// The log `create` leaves until then: SQLite's 32-byte header, then each page once, after 24 bytes of its own.
pub(crate) const NEW_STORE_WAL_BYTES: u64 = 32 + NEW_STORE_PAGES * (24 + MIN_STORE_FILE_BYTES);

/// What SQLite puts after the store file's name for the files it opens by itself.
const SIDE_FILE_ENDS: [&str; 3] = ["-wal", "-shm", "-journal"];

const KEY_PREFIX: &str = "PRAGMA key = \"x'";
/// A raw 256-bit key is 64 lowercase hex characters.
const KEY_HEX_LEN: usize = 64;

const CREATE_STORE_HEADER: &str = "CREATE TABLE store_header (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    store_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    format_version INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    last_successful_backup_at TEXT
) STRICT";

const INSERT_STORE_HEADER: &str = "INSERT INTO store_header
    (id, store_id, account_id, format_version, created_at)
    VALUES (1, ?1, ?2, ?3, ?4)";

/// A raw 256-bit database key. It is wiped when dropped, cannot be copied, cloned, printed or
/// serialized, and its `Debug` output never shows the bytes (FR-003).
pub struct DbKey(Zeroizing<[u8; 32]>);

impl DbKey {
    pub fn from_bytes(bytes: [u8; 32]) -> DbKey {
        DbKey(Zeroizing::new(bytes))
    }
}

impl fmt::Debug for DbKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DbKey(<redacted>)")
    }
}

/// The one `store_header` row (data-model.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreHeader {
    pub store_id: StoreId,
    pub account_id: AccountId,
    pub format_version: u32,
    /// UTC, RFC 3339.
    pub created_at: String,
    /// NULL until the first verified backup (FR-044).
    pub last_successful_backup_at: Option<String>,
}

/// What the header of a store about to be created says of it.
struct NewStore {
    store_id: StoreId,
    account_id: AccountId,
    format_version: u32,
}

impl NewStore {
    /// A store of its own, with no old history.
    fn plain() -> NewStore {
        NewStore {
            store_id: StoreId::new(),
            account_id: AccountId::new(),
            format_version: FORMAT_VERSION,
        }
    }
}

/// The settings that are in effect on an open connection, as the database reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreSettings {
    pub journal_mode: String,
    pub synchronous: i64,
    pub secure_delete: bool,
    pub foreign_keys: bool,
    pub busy_timeout_ms: u64,
    pub cipher_memory_security: bool,
    pub cipher_log_level: String,
}

/// An open store: the SQLCipher connection, and the side files a read-only open made, which go
/// once the connection has closed (fields drop in order).
pub struct Store {
    conn: Connection,
    _made: SideFiles,
}

/// Log or shared-memory files a read-only connection created, removed when the store closes so the
/// store folder is left as it was found (FR-029, D76-B).
struct SideFiles(Vec<PathBuf>);

impl Drop for SideFiles {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Store {
    /// Create a new encrypted store in `dir` and write its header. Refuses, writing nothing, where
    /// a store already exists.
    pub fn create(dir: &Path, key: &DbKey, clock: &dyn Clock) -> Result<Store, Error> {
        Store::create_with(dir, Some(key), clock, &NewStore::plain())
    }

    /// Create a restore's staged store in `dir` (directive 7c2b P4): as `create`, but with the store
    /// id the restore chose first (WDP-7c N5) and the backup's account id (R9, FR-032), so its
    /// records carry the account they were exported with. `from` decides the format version (FR-031), which is
    /// written with the header, before `Records::restore_backup` makes the tables of the old history.
    pub fn create_for_restore(
        dir: &Path,
        key: &DbKey,
        clock: &dyn Clock,
        store_id: StoreId,
        account_id: AccountId,
        from: RestoredFrom,
    ) -> Result<Store, Error> {
        let new = NewStore {
            store_id,
            account_id,
            format_version: if from.brings_old_history() {
                FORMAT_VERSION_WITH_OLD_LOG
            } else {
                FORMAT_VERSION
            },
        };
        Store::create_with(dir, Some(key), clock, &new)
    }

    /// Open the existing encrypted store in `dir`. No key, a wrong key and a file that is not a
    /// store are one refusal (`StoreKeyRejected`): SQLCipher cannot tell them apart (FR-003).
    ///
    /// A file shorter than one page is refused before any connection is made. The key is then
    /// proven on a read-only connection, which never changes `store.db` or its write-ahead log; a
    /// side file that connection created is removed again. Only a proven key opens the read-write
    /// connection, so a refused open leaves the store and its log as they were (D15-A, T028). An
    /// in-place read-write open does change a store that has a pending log (T028), so damaged
    /// stores are still copied before they are opened (PLAN-20).
    pub fn open(dir: &Path, key: &DbKey) -> Result<Store, Error> {
        Store::open_with(dir, Some(key))
    }

    /// Create a store without encryption, for tests only (FOUND-07).
    #[cfg(feature = "plaintext-test-store")]
    pub fn create_plaintext(dir: &Path, clock: &dyn Clock) -> Result<Store, Error> {
        Store::create_with(dir, None, clock, &NewStore::plain())
    }

    /// Open a store made by `create_plaintext`, for tests only (FOUND-07).
    #[cfg(feature = "plaintext-test-store")]
    pub fn open_plaintext(dir: &Path) -> Result<Store, Error> {
        Store::open_with(dir, None)
    }

    /// The connection, for the record store's transactions (T062).
    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// The connection, for reads only (the snapshot, T092).
    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// The store header row.
    pub fn header(&self) -> Result<StoreHeader, Error> {
        let (store_id, account_id, version, created_at, backup) = sql::query_row(
            &self.conn,
            "SELECT store_id, account_id, format_version, created_at, last_successful_backup_at
                 FROM store_header WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .map_err(|e| store_failed(&e))?;
        let unreadable = Error::StoreFailed { cause: Cause::None };
        Ok(StoreHeader {
            store_id: store_id.parse().map_err(|_| unreadable.clone())?,
            account_id: account_id.parse().map_err(|_| unreadable.clone())?,
            format_version: u32::try_from(version).map_err(|_| unreadable)?,
            created_at,
            last_successful_backup_at: backup,
        })
    }

    /// The settings in effect on this connection, read from the database.
    pub fn settings(&self) -> Result<StoreSettings, Error> {
        read_settings(&self.conn).map_err(|e| store_failed(&e))
    }

    fn create_with(
        dir: &Path,
        key: Option<&DbKey>,
        clock: &dyn Clock,
        new: &NewStore,
    ) -> Result<Store, Error> {
        // FOUND-07 item 3, D13a: a build with a test-only feature opens nothing outside tests.
        crate::test_features::check(&crate::test_features::BuildProfile::current())?;
        require_absolute(dir)?;
        let path = dir.join(STORE_FILE);
        if exists(&dir.join(STORE_WAL_FILE))? || exists(&dir.join(STORE_SHM_FILE))? {
            return Err(Error::StoreExists);
        }
        // The file is made here, owner-only from its first byte, so SQLite gives its `-wal` and
        // `-shm` files the same mode (1155 S2.2, FR-003). `create_new` is also the existence check.
        match meep_durable::create_owner_only(&path) {
            Ok(file) => drop(file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(Error::StoreExists);
            }
            Err(e) => {
                return Err(Error::StoreOpenFailed {
                    cause: Cause::Io(e.kind()),
                });
            }
        }
        // This call made the file, so on failure it removes what it made and nothing else (1155 S6.2).
        match initialize(&path, key, clock, new) {
            Ok(conn) => Ok(Store {
                conn,
                _made: SideFiles(Vec::new()),
            }),
            Err(e) => {
                for name in [STORE_FILE, STORE_WAL_FILE, STORE_SHM_FILE] {
                    let _ = std::fs::remove_file(dir.join(name));
                }
                Err(e)
            }
        }
    }

    fn open_with(dir: &Path, key: Option<&DbKey>) -> Result<Store, Error> {
        // FOUND-07 item 3, D13a: a build with a test-only feature opens nothing outside tests.
        crate::test_features::check(&crate::test_features::BuildProfile::current())?;
        require_absolute(dir)?;
        let path = dir.join(STORE_FILE);
        require_page(&path)?;
        require_plain_side_files(&path)?;
        // Prove the key on a read-only connection first: it never changes `store.db` or an existing
        // log, so a refused open leaves both as they were (D15-A, T028).
        let wal_path = dir.join(STORE_WAL_FILE);
        let shm_path = dir.join(STORE_SHM_FILE);
        let wal_existed = exists(&wal_path)?;
        let shm_existed = exists(&shm_path)?;
        #[cfg(test)]
        trace("read-only-open");
        let proof = prove_read_only(&path, key);
        // The probe may leave a side file that was not there before; a later create would refuse
        // on it (F4). Remove only what this probe made.
        for (side, existed) in [(&wal_path, wal_existed), (&shm_path, shm_existed)] {
            if !existed {
                match std::fs::remove_file(side) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => {
                        return Err(Error::StoreOpenFailed {
                            cause: Cause::Io(e.kind()),
                        });
                    }
                }
            }
        }
        proof?;
        #[cfg(test)]
        trace("read-write-open");
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = connect(&path, flags)?;
        start(&conn, key).map_err(|e| match e {
            Start::NotADatabase(_) => Error::StoreKeyRejected,
            Start::Failed(c) => Error::StoreOpenFailed { cause: c },
        })?;
        // A database the key opens but that has no header is not a Meep store.
        if !has_store_header(&conn).map_err(|e| open_failed(&e))? {
            return Err(Error::StoreKeyRejected);
        }
        Ok(Store {
            conn,
            _made: SideFiles(Vec::new()),
        })
    }

    /// Open the existing encrypted store in `dir` on a read-only connection only (FR-029, owner
    /// decision D76-B). The key is proven as `open` proves it, but no read-write connection is
    /// made: the store file and an existing log stay as they were, and nothing is folded in when
    /// the store closes. A side file this connection makes is removed when the store closes.
    pub fn open_read_only(dir: &Path, key: &DbKey) -> Result<Store, Error> {
        Self::read_only_with(dir, key, read_only_connection)
    }

    /// A damaged copy needs a distinct content error for an absent or
    /// undecodable format row. Ordinary opens retain their error contract.
    pub(crate) fn inspect_copy(dir: &Path, key: &DbKey) -> Result<Store, Error> {
        Self::read_only_with(dir, key, |path, key| {
            let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            checked_header(connect(path, flags)?, key, true)
        })
    }

    fn read_only_with(
        dir: &Path,
        key: &DbKey,
        open: impl FnOnce(&Path, Option<&DbKey>) -> Result<Connection, Error>,
    ) -> Result<Store, Error> {
        crate::test_features::check(&crate::test_features::BuildProfile::current())?;
        require_absolute(dir)?;
        let path = dir.join(STORE_FILE);
        require_page(&path)?;
        require_plain_side_files(&path)?;
        let mut made = Vec::new();
        for side in [dir.join(STORE_WAL_FILE), dir.join(STORE_SHM_FILE)] {
            if !exists(&side)? {
                made.push(side);
            }
        }
        let made = SideFiles(made);
        let conn = open(&path, Some(key))?;
        #[cfg(test)]
        open_hook::during_open();
        Ok(Store { conn, _made: made })
    }
}

impl Store {
    /// Open the existing encrypted store in `dir` with SQLite's `immutable=1` URI parameter (7c2b3,
    /// directive 7c2b Q3 as Executive Coordination ruled it): SQLite then treats the file as unable to
    /// change, so it takes no lock, runs no recovery, and creates no `-wal` or `-shm` file
    /// (sqlite.org/uri.html, "immutable"). The safety copy's verify is the one store opened below
    /// Committed, and this is why it may be: nothing in its folder is written (V7; test
    /// `the_safety_copy_verify_writes_nothing`, break M15). The key, the header and the format are proven
    /// as `open_read_only` proves them.
    pub(crate) fn open_immutable(dir: &Path, key: &DbKey) -> Result<Store, Error> {
        crate::test_features::check(&crate::test_features::BuildProfile::current())?;
        require_absolute(dir)?;
        let path = dir.join(STORE_FILE);
        if !exists(&path)? {
            return Err(Error::StoreMissing);
        }
        let conn = read_only_checked(connect_immutable(&path)?, Some(key))?;
        Ok(Store {
            conn,
            _made: SideFiles(Vec::new()),
        })
    }
}

/// A read-only connection to the file at `path`, which SQLite takes as unable to change: it takes no
/// lock, runs no recovery and makes no file beside it.
fn connect_immutable(path: &Path) -> Result<Connection, Error> {
    let uri = immutable_uri(path).ok_or(Error::StoreOpenFailed { cause: Cause::None })?;
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_URI;
    connect(Path::new(&uri), flags)
}

/// The `file:` URI of `path` with `immutable=1` (sqlite.org/uri.html): the path with `/` separators,
/// every byte outside the unreserved set and `/` and `:` percent-encoded, so `?`, `#` and `%` in a
/// folder name are never read as URI syntax. A drive path (`C:/...`) gets the empty authority, as
/// SQLite's Windows example does. Only on Windows is a backslash a separator; elsewhere it is part of a
/// name, encoded like any other byte (#229). `None` for a path that is not valid Unicode on Windows.
fn immutable_uri(path: &Path) -> Option<String> {
    immutable_uri_of(path_bytes(path)?, cfg!(windows))
}

/// `immutable_uri` for the path's bytes, where a backslash separates folders or does not.
fn immutable_uri_of(bytes: &[u8], backslash_separates: bool) -> Option<String> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let separator = |b: u8| b == b'/' || (backslash_separates && b == b'\\');
    let mut out: Vec<u8> = b"file://".to_vec();
    if !bytes.first().is_some_and(|b| separator(*b)) {
        out.push(b'/');
    }
    for &b in bytes {
        match b {
            b if separator(b) => out.push(b'/'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b':' => {
                out.push(b);
            }
            _ => {
                out.push(b'%');
                out.push(HEX[usize::from(b >> 4)]);
                out.push(HEX[usize::from(b & 0x0f)]);
            }
        }
    }
    out.extend_from_slice(b"?immutable=1");
    String::from_utf8(out).ok()
}

/// The path as SQLite takes it: its bytes on Unix, where a name may be any bytes but `/` and 0; UTF-8 on
/// Windows.
#[cfg(unix)]
fn path_bytes(path: &Path) -> Option<&[u8]> {
    use std::os::unix::ffi::OsStrExt;
    Some(path.as_os_str().as_bytes())
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> Option<&[u8]> {
    path.to_str().map(str::as_bytes)
}

/// Prove the key on a read-only connection, which closes before this returns.
fn prove_read_only(path: &Path, key: Option<&DbKey>) -> Result<(), Error> {
    read_only_connection(path, key).map(drop)
}

/// A read-only connection with the key proven, the header present and the format readable.
fn read_only_connection(path: &Path, key: Option<&DbKey>) -> Result<Connection, Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    read_only_checked(connect(path, flags)?, key)
}

/// `conn`, a read-only connection, with the key proven, the header present and the format readable.
fn read_only_checked(conn: Connection, key: Option<&DbKey>) -> Result<Connection, Error> {
    checked_header(conn, key, false)
}

fn checked_header(
    conn: Connection,
    key: Option<&DbKey>,
    inspection: bool,
) -> Result<Connection, Error> {
    prove(&conn, key).map_err(|e| match e {
        Start::NotADatabase(_) => Error::StoreKeyRejected,
        Start::Failed(c) => Error::StoreOpenFailed { cause: c },
    })?;
    if !has_store_header(&conn).map_err(|e| open_failed(&e))? {
        return Err(Error::StoreKeyRejected);
    }
    if inspection {
        let count: i64 = sql::query_row(
            &conn,
            "SELECT count(*) FROM store_header NOT INDEXED",
            [],
            |r| r.get(0),
        )
        .map_err(|e| store_failed(&e))?;
        if count != 1 || !has_columns(&conn, "store_header", &["format_version"])? {
            return Err(Error::StoreFailed { cause: Cause::None });
        }
    }
    let failed: fn(&rusqlite::Error) -> Error = if inspection {
        store_failed
    } else {
        open_failed
    };
    // D24: a store made by a newer Meep is refused here, on the read-only connection, so a pending
    // log is neither applied nor removed (T051). The version comes before the rest of the header: a
    // later format need not have our id or other header fields.
    let version: i64 = sql::query_row(
        &conn,
        "SELECT format_version FROM store_header NOT INDEXED",
        [],
        |r| r.get(0),
    )
    .map_err(|e| failed(&e))?;
    if version > i64::from(NEWEST_FORMAT_VERSION) {
        return Err(Error::StoreTooNew);
    }
    if inspection
        && !has_columns(
            &conn,
            "store_header",
            &[
                "id",
                "store_id",
                "account_id",
                "created_at",
                "format_version",
                "last_successful_backup_at",
            ],
        )?
    {
        return Err(Error::StoreFailed { cause: Cause::None });
    }
    if !inspection {
        // In a format this Meep knows, the header is the row with id 1.
        sql::query_row(&conn, "SELECT id FROM store_header WHERE id = 1", [], |r| {
            r.get::<_, i64>(0)
        })
        .map_err(|e| open_failed(&e))?;
    }
    Ok(conn)
}

/// Whether the opened database has the `store_header` table.
fn has_store_header(conn: &Connection) -> Result<bool, rusqlite::Error> {
    let has_header: i64 = sql::query_row(
        conn,
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'store_header'",
        [],
        |r| r.get(0),
    )?;
    Ok(has_header != 0)
}

/// Why the opening sequence stopped.
enum Start {
    /// SQLCipher read the file and it did not decrypt (`SQLITE_NOTADB`).
    NotADatabase(Cause),
    Failed(Cause),
}

/// The opening order, shared by create and open (directive S4.2 as changed by the orchestrator,
/// and 1155 S4.1): the log level first, then memory security, then the key (keyed path only), then
/// the first read, the remaining pragmas and the read-back.
fn start(conn: &Connection, key: Option<&DbKey>) -> Result<(), Start> {
    prove(conn, key)?;
    run(OpenStep::JournalMode, || {
        sql::execute_batch(conn, "PRAGMA journal_mode = WAL;")
    })?;
    run(OpenStep::Synchronous, || {
        sql::execute_batch(conn, "PRAGMA synchronous = FULL;")
    })?;
    run(OpenStep::SecureDelete, || {
        sql::execute_batch(conn, "PRAGMA secure_delete = ON;")
    })?;
    run(OpenStep::ForeignKeys, || {
        sql::execute_batch(conn, "PRAGMA foreign_keys = ON;")
    })?;
    run(OpenStep::BusyTimeout, || {
        conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
    })?;
    let in_effect = run(OpenStep::ReadSettings, || read_settings(conn))?;
    if in_effect != expected_settings() {
        return Err(Start::Failed(Cause::None));
    }
    Ok(())
}

/// The first part of the opening order: the log level, memory security, the key (keyed path only),
/// the compatibility setting and the first read, which is where SQLCipher finds out whether the
/// key fits the file. It changes nothing on disk, so it also runs on a read-only connection.
fn prove(conn: &Connection, key: Option<&DbKey>) -> Result<(), Start> {
    // SQLCipher writes a log line to standard error when a key is rejected; nothing may be written
    // outside the typed log API (LOG-01), so its log level is the first statement (1155 S4.1).
    #[cfg(test)]
    trace("cipher-log-level");
    run(OpenStep::CipherLogLevel, || {
        sql::execute_batch(conn, "PRAGMA cipher_log_level = NONE;")
    })?;
    // SQLCipher's memory wipe is a process-wide switch that only turns on. It is set before the key
    // statement so that every allocation made for that statement is wiped when it is freed.
    #[cfg(test)]
    trace("memory-security");
    run(OpenStep::MemorySecurity, || {
        sql::execute_batch(conn, "PRAGMA cipher_memory_security = ON;")
    })?;
    if let Some(key) = key {
        #[cfg(test)]
        trace("key");
        run(OpenStep::Key, || apply_key(conn, key))?;
    }
    #[cfg(test)]
    trace("cipher-compatibility");
    run(OpenStep::CipherCompatibility, || {
        sql::execute_batch(conn, "PRAGMA cipher_compatibility = 4;")
    })?;
    // The first read: this is where SQLCipher finds out whether the key fits the file.
    #[cfg(test)]
    trace("first-read");
    step(OpenStep::FirstRead, || {
        sql::query_row(conn, "SELECT count(*) FROM sqlite_master", [], |r| {
            r.get::<_, i64>(0)
        })
    })
    .map_err(|e| {
        if is_not_a_database(&e) {
            Start::NotADatabase(sql::cause_of(&e))
        } else {
            Start::Failed(cause_at(OpenStep::FirstRead, &e))
        }
    })?;
    Ok(())
}

fn expected_settings() -> StoreSettings {
    StoreSettings {
        journal_mode: "wal".to_string(),
        synchronous: 2, // FULL
        secure_delete: true,
        foreign_keys: true,
        busy_timeout_ms: BUSY_TIMEOUT_MS,
        cipher_memory_security: true,
        cipher_log_level: "NONE".to_string(),
    }
}

fn read_settings(conn: &Connection) -> Result<StoreSettings, rusqlite::Error> {
    let journal_mode: String = sql::query_row(conn, "PRAGMA journal_mode", [], |r| r.get(0))?;
    let synchronous: i64 = sql::query_row(conn, "PRAGMA synchronous", [], |r| r.get(0))?;
    let secure_delete: i64 = sql::query_row(conn, "PRAGMA secure_delete", [], |r| r.get(0))?;
    let foreign_keys: i64 = sql::query_row(conn, "PRAGMA foreign_keys", [], |r| r.get(0))?;
    let busy_timeout: i64 = sql::query_row(conn, "PRAGMA busy_timeout", [], |r| r.get(0))?;
    // SQLCipher reports this one as text: "1" once memory security is on and has run.
    let memory_security: String =
        sql::query_row(conn, "PRAGMA cipher_memory_security", [], |r| r.get(0))?;
    let cipher_log_level: String =
        sql::query_row(conn, "PRAGMA cipher_log_level", [], |r| r.get(0))?;
    Ok(StoreSettings {
        journal_mode,
        synchronous,
        secure_delete: secure_delete == 1,
        foreign_keys: foreign_keys == 1,
        busy_timeout_ms: u64::try_from(busy_timeout)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, busy_timeout))?,
        cipher_memory_security: memory_security == "1",
        cipher_log_level,
    })
}

/// The one place SQL is built at run time (SEC-05 item 1, owner decision D11-A): SQLCipher cannot
/// take its key as a bound parameter. The statement holds only the key's 64 lowercase hex
/// characters, in one buffer that is wiped when this function returns.
///
/// What else holds the text, and what covers it (D11; 1215 S1). While the statement is prepared,
/// SQLite makes three copies of it: its own copy of the SQL, the prepared statement's copy, and the
/// pragma's value. Small allocations normally come from SQLite's lookaside slots, which are put
/// back on a free list without being wiped. `SQLITE_PREPARE_PERSISTENT` turns lookaside off for
/// this one prepare, so all three copies come from the heap, and the heap is wiped on free because
/// `start` has turned SQLCipher's memory security on (bundled sqlcipher.c, around lines
/// 32374-32400 and 155192-155195 of 4.20.0, from the orchestrator's research F1 to F3). SQLite
/// documents the flag as a hint, so re-check this on every SQLCipher upgrade. Re-checked 2026-12-28
/// for 4.20.0 to 4.21.0 (rusqlite 0.43.0 to 0.44.0): `diff` of the two `sqlcipher.c` has no hunk
/// in these places. In 4.21.0 the flag still turns lookaside off (line 155337), the free hook still
/// overwrites the block when memory security is on (`sqlcipher_mem_free`, lines 111782 to 111792)
/// and the pragma still sets it (line 114267). `prepare_with_flags` of rusqlite 0.44.0 passes the
/// flag on as before. `PRAGMA key` returns a row, so the
/// statement is stepped through its rows. Not covered: rusqlite copies the text into the error
/// value if a prepare fails with a syntax error (unwiped; the key statement has a fixed form, so
/// this should not occur), and the caller's own `[u8; 32]` passed to `DbKey::from_bytes`.
fn apply_key(conn: &Connection, key: &DbKey) -> Result<(), rusqlite::Error> {
    let mut stmt = Zeroizing::new(String::from(KEY_PREFIX));
    // Make all the room first, so the key characters are never copied to a new allocation.
    stmt.reserve_exact(KEY_HEX_LEN + 2);
    HEXLOWER.encode_append(key.0.as_ref(), &mut stmt);
    stmt.push('\'');
    stmt.push('"');
    let mut prepared = conn.prepare_with_flags(
        &stmt, // SEC-05 exception (D11)
        rusqlite::PrepFlags::SQLITE_PREPARE_PERSISTENT,
    )?;
    let mut rows = prepared.query([])?;
    while rows.next()?.is_some() {}
    // Finalize the statement (and so free its copies) before the key text is wiped.
    drop(rows);
    drop(prepared);
    Ok(())
}

/// Create the header table and its one row, the change log with its genesis entry, and the empty
/// `records` and `record_keys` tables, in one transaction (data-model.md store_header, change_log,
/// records and record_keys; PLAN-17, T034, T062).
fn write_header(conn: &mut Connection, clock: &dyn Clock, new: &NewStore) -> Result<(), Error> {
    let now = clock.now();
    let created_at = to_rfc3339(now).map_err(|_| Error::StoreOpenFailed { cause: Cause::None })?;
    let tx = create_step(OpenStep::HeaderBegin, || conn.transaction())?;
    create_step(OpenStep::HeaderTable, || {
        sql::execute_batch(&tx, CREATE_STORE_HEADER)
    })?;
    create_step(OpenStep::HeaderRow, || {
        sql::execute(
            &tx,
            INSERT_STORE_HEADER,
            params![
                new.store_id.to_string(),
                new.account_id.to_string(),
                new.format_version,
                created_at
            ],
        )
    })?;
    store_step(OpenStep::ChangeLog, || log_store::create(&tx))?;
    store_step(OpenStep::RecordTables, || records::create(&tx))?;
    store_step(OpenStep::Genesis, || {
        log_store::append(&tx, log_store::genesis(now, new.format_version))
    })?;
    create_step(OpenStep::HeaderCommit, || tx.commit())
}

/// A store failure while the store is being created is reported as a failed create.
fn during_create(e: Error) -> Error {
    match e {
        Error::StoreFailed { cause } => Error::StoreOpenFailed { cause },
        other => other,
    }
}

// Check before even a read-only probe. SQLite can discard an existing WAL
// beside an empty database on its first read (pagerOpenWalIfPresent, #262).
fn require_page(path: &Path) -> Result<(), Error> {
    if !exists(path)? {
        return Err(Error::StoreMissing);
    }
    let found = std::fs::metadata(path).map_err(|e| Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    })?;
    // A folder has a length too, on some systems below a page: no answer about the key (#227).
    if !found.is_file() {
        return Err(Error::StoreOpenFailed { cause: Cause::None });
    }
    if found.len() < MIN_STORE_FILE_BYTES {
        return Err(Error::StoreKeyRejected);
    }
    Ok(())
}

/// Refuse a store beside which a name that SQLite opens by itself has something else than a plain file
/// (`plain_file`). SQLite opens them by name after this look, and again later while the store is open, so only
/// what is there now is seen.
fn require_plain_side_files(path: &Path) -> Result<(), Error> {
    look_beside(path).map_err(|e| Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    })
}

fn look_beside(path: &Path) -> std::io::Result<()> {
    // On Unix, SQLite follows a link at the store file's name before it names the files beside it.
    let store = if cfg!(unix) {
        path.canonicalize()?
    } else {
        path.to_path_buf()
    };
    for end in SIDE_FILE_ENDS {
        let mut side = store.clone().into_os_string();
        side.push(end);
        // A name that cannot be looked at, such as a link that leads back to itself, stays SQLite's to judge.
        if let Err(e) = plain_file::require(Path::new(&side))
            && e.kind() == std::io::ErrorKind::InvalidData
        {
            return Err(e);
        }
    }
    Ok(())
}

/// A store directory must be absolute, so a path is never read as a `file:` URI and never depends on
/// the working directory (1155 S3.2, FR-003). Checked before anything touches the file system.
fn require_absolute(dir: &Path) -> Result<(), Error> {
    if dir.is_absolute() {
        Ok(())
    } else {
        Err(Error::StoreOpenFailed { cause: Cause::None })
    }
}

/// Open the store file `create_with` just made, start it, and write the header.
fn initialize(
    path: &Path,
    key: Option<&DbKey>,
    clock: &dyn Clock,
    new: &NewStore,
) -> Result<Connection, Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut conn = connect(path, flags)?;
    start(&conn, key).map_err(|e| match e {
        Start::NotADatabase(c) | Start::Failed(c) => Error::StoreOpenFailed { cause: c },
    })?;
    write_header(&mut conn, clock, new)?;
    Ok(conn)
}

/// The engine's one-time set-up, remembered as done only after it succeeded. A failure is returned and
/// no connection is opened after it; the next call runs the set-up again.
///
/// What a retry can and cannot do: SQLite sets its "initialized" flag BEFORE SQLCipher's own part
/// (`sqlcipher_extra_init`) runs. If that part fails, the flag stays set, so the next call succeeds
/// WITHOUT SQLCipher's set-up and is remembered as done here; a connection then opens, but it still
/// fails closed, because the key step errors while SQLCipher's own flag (`sqlcipher_init`) is 0, until
/// the process restarts. The unit test `a_failed_set_up_opens_nothing_and_is_tried_again` uses an
/// injected failure; it shows this guard's bookkeeping, not the engine's behaviour just described.
/// A panic inside leaves the flag unset and the lock's poison mark is ignored, because the flag is the
/// whole state and is only ever set after success; the same limit applies, and this code has no panic
/// path of its own.
struct SetUp(Mutex<bool>);

impl SetUp {
    const fn new() -> Self {
        SetUp(Mutex::new(false))
    }

    /// Run `init` unless an earlier call finished it. The lock is held while it runs, so every other
    /// first open waits for the whole set-up.
    fn run(&self, init: impl FnOnce() -> rusqlite::Result<()>) -> Result<(), Error> {
        let mut done = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !*done {
            create_step(OpenStep::Connect, init)?;
            *done = true;
        }
        Ok(())
    }
}

static SET_UP: SetUp = SetUp::new();

/// Opening and closing one in-memory connection runs `sqlite3_initialize` to its end.
fn initialize_engine() -> rusqlite::Result<()> {
    Connection::open_in_memory().map(drop)
}

/// Finish the engine's set-up before any connection is opened (#162). In SQLCipher 4.20 and 4.21
/// `sqlite3_initialize` marks itself done and lets go of its mutex before it runs SQLCipher's own
/// set-up, so a second thread that opens a store in between reaches the key step while that set-up is
/// unfinished and gets SQLITE_ERROR. Under one lock, every first open waits for the whole set-up.
/// Every connection of this crate is opened by `connect`. A failure is returned (`StoreOpenFailed`,
/// step Connect) and tried again by the next call.
///
/// Note for the start-up work (STORE-EXIT-01, tested on Linux): threads that open or use stores MUST be
/// joined (`JoinHandle::join`) before `main` returns. A thread still ending its thread-local clean-up
/// while `main` runs the exit handlers corrupted the heap (5 of 100,000 test processes with
/// `thread::scope`'s wait, 0 of 100,000 with a join by hand).
///
/// # Errors
/// `StoreOpenFailed` when the engine cannot be set up.
pub fn set_up_once() -> Result<(), Error> {
    SET_UP.run(initialize_engine)
}

/// Open a connection to the store file: the sequence's first step.
fn connect(path: &Path, flags: OpenFlags) -> Result<Connection, Error> {
    connect_after(&SET_UP, initialize_engine, path, flags)
}

/// A read-write connection to `path`, an encrypted database beside the store with a key of its own
/// (the Diagnostic log, T133), with the key proven. It waits for no lock, not even at the first
/// read. The settings after that read are the caller's. `StoreKeyRejected` when the file does not
/// decrypt with `key`.
pub(crate) fn connect_keyed(path: &Path, key: &DbKey) -> Result<Connection, Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = connect(path, flags)?;
    // The driver's own default is five seconds.
    create_step(OpenStep::BusyTimeout, || conn.busy_timeout(Duration::ZERO))?;
    prove_keyed(conn, key)
}

/// As `connect_keyed`, to look only: nothing at or beside `path` is written, made or locked. It sees
/// what the file alone holds, so the caller makes sure that no write-ahead log stands beside it.
pub(crate) fn connect_keyed_immutable(path: &Path, key: &DbKey) -> Result<Connection, Error> {
    // A relative path has no `file:` URI.
    require_absolute(path)?;
    prove_keyed(connect_immutable(path)?, key)
}

fn prove_keyed(conn: Connection, key: &DbKey) -> Result<Connection, Error> {
    prove(&conn, Some(key)).map_err(|e| match e {
        Start::NotADatabase(_) => Error::StoreKeyRejected,
        Start::Failed(cause) => Error::StoreOpenFailed { cause },
    })?;
    Ok(conn)
}

/// `connect` with its set-up given, so a test can make the set-up fail: no file is opened or made
/// unless the set-up succeeded.
fn connect_after(
    set_up: &SetUp,
    init: impl FnOnce() -> rusqlite::Result<()>,
    path: &Path,
    flags: OpenFlags,
) -> Result<Connection, Error> {
    set_up.run(init)?;
    create_step(OpenStep::Connect, || {
        Connection::open_with_flags(path, flags)
    })
}

/// Run one step of the opening or creating sequence. A test build can make a chosen step fail with
/// SQLITE_ERROR (`fail_at`), so each step's name is proven by a test; no other build has that seam.
fn step<T>(at: OpenStep, f: impl FnOnce() -> rusqlite::Result<T>) -> rusqlite::Result<T> {
    // Outside tests the step is named only by the caller's error mapping.
    #[cfg(not(test))]
    let _ = at;
    #[cfg(test)]
    crate::startup::lock_test::observe(crate::startup::lock_test::Point::Sql(at));
    #[cfg(test)]
    if fail_at::get() == Some(at) {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(1),
            None,
        ));
    }
    f()
}

/// A step of `start` or `prove`: its failure names the step (STORE-CREATE-01).
fn run<T>(at: OpenStep, f: impl FnOnce() -> rusqlite::Result<T>) -> Result<T, Start> {
    step(at, f).map_err(|e| Start::Failed(cause_at(at, &e)))
}

/// A step of the connection or the header: a failed open or create that names the step.
fn create_step<T>(at: OpenStep, f: impl FnOnce() -> rusqlite::Result<T>) -> Result<T, Error> {
    step(at, f).map_err(|e| Error::StoreOpenFailed {
        cause: cause_at(at, &e),
    })
}

/// A header step done by another module, which reports a store failure: reported as a failed
/// create that names the step.
fn store_step<T>(at: OpenStep, f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    #[cfg(test)]
    let result = if fail_at::get() == Some(at) {
        Err(Error::StoreFailed {
            cause: Cause::Sqlite(1),
        })
    } else {
        f()
    };
    #[cfg(not(test))]
    let result = f();
    result.map_err(|e| match during_create(e) {
        Error::StoreOpenFailed {
            cause: Cause::Sqlite(code),
        } => Error::StoreOpenFailed {
            cause: Cause::SqliteAt { step: at, code },
        },
        other => other,
    })
}

/// A SQLite failure at `at`, as the content-free cause the diagnostic log gets (STORE-CREATE-01).
fn cause_at(at: OpenStep, e: &rusqlite::Error) -> Cause {
    match sql::cause_of(e) {
        Cause::Sqlite(code) => Cause::SqliteAt { step: at, code },
        other => other,
    }
}

fn exists(path: &Path) -> Result<bool, Error> {
    path.try_exists().map_err(|e| Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    })
}

fn is_not_a_database(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(err, _)
        if err.code == rusqlite::ErrorCode::NotADatabase)
}

fn open_failed(e: &rusqlite::Error) -> Error {
    Error::StoreOpenFailed {
        cause: sql::cause_of(e),
    }
}

fn store_failed(e: &rusqlite::Error) -> Error {
    Error::StoreFailed {
        cause: sql::cause_of(e),
    }
}

/// Test-only marker the release check looks for (FOUND-07, S4.6). Present only with the feature.
#[cfg(feature = "plaintext-test-store")]
#[used]
static PLAINTEXT_TEST_STORE_MARKER: &str = "MEEP_TEST_FEATURE_PLAINTEXT_STORE";

// Test-only record of the statement kinds `start` issues, in order, per test thread. It is the
// seam the order test reads; it is not compiled into any other build, and holds no key material.
#[cfg(test)]
thread_local! {
    static TRACE: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

// Test-only seam: the step of the opening sequence that fails next on this thread (STORE-CREATE-01).
#[cfg(test)]
pub(crate) mod fail_at {
    use meep_core::errors::OpenStep;
    use std::cell::Cell;

    thread_local! {
        static AT: Cell<Option<OpenStep>> = const { Cell::new(None) };
    }

    pub(crate) fn set(step: Option<OpenStep>) {
        AT.with(|a| a.set(step));
    }

    pub(crate) fn get() -> Option<OpenStep> {
        AT.with(Cell::get)
    }
}

#[cfg(test)]
fn trace(step: &'static str) {
    TRACE.with(|t| t.borrow_mut().push(step));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use meep_core::clock::{FixedClock, parse_rfc3339};

    /// The look beside the store refuses what it saw to be no file. What it cannot look at is SQLite's to judge.
    #[cfg(unix)]
    #[test]
    fn a_name_beside_the_store_that_cannot_be_looked_at_is_left_to_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.db");
        std::fs::write(&path, b"").unwrap();
        for end in SIDE_FILE_ENDS {
            let mut side = path.clone().into_os_string();
            side.push(end);
            let side = std::path::PathBuf::from(side);
            std::os::unix::fs::symlink(&side, &side).unwrap();
            assert!(std::fs::metadata(&side).is_err(), "the scene: {end}");
            assert!(look_beside(&path).is_ok(), "{end}");
            std::fs::remove_file(&side).unwrap();
            std::fs::create_dir(&side).unwrap();
            let refused = look_beside(&path).unwrap_err().kind();
            assert_eq!(refused, std::io::ErrorKind::InvalidData, "{end}");
            std::fs::remove_dir(&side).unwrap();
        }
    }

    /// FIRST-01 (break: a table or an index more, and the limits stay): the limits are exactly what a new store
    /// takes, so that one page more is never taken for a new store.
    #[test]
    fn a_new_store_takes_exactly_its_limits() {
        let dir = tempfile::tempdir().unwrap();
        let size = |name: &str| std::fs::metadata(dir.path().join(name)).unwrap().len();
        let key = DbKey::from_bytes(rand::random());
        let store = Store::create(dir.path(), &key, &clock()).unwrap();
        assert!(size(STORE_FILE) <= NEW_STORE_BYTES);
        assert_eq!(size(STORE_WAL_FILE), NEW_STORE_WAL_BYTES);
        crate::shred::checkpoint(store.conn()).unwrap();
        assert_eq!(size(STORE_FILE), NEW_STORE_BYTES);
        assert_eq!(size(STORE_WAL_FILE), 0);
    }

    /// #162 (mend review): a failed set-up is never remembered as done. No file is opened or made after
    /// it, the error is returned, and a later good set-up works.
    #[test]
    fn a_failed_set_up_opens_nothing_and_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("store.db");
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
        let set_up = SetUp::new();
        let failure = || {
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(1),
                None,
            ))
        };
        let refused = connect_after(&set_up, failure, &path, flags).err();
        assert_eq!(
            refused,
            Some(Error::StoreOpenFailed {
                cause: Cause::SqliteAt {
                    step: OpenStep::Connect,
                    code: 1
                }
            })
        );
        assert!(!path.exists(), "a file was made after a failed set-up");
        // Still not remembered as done: the next call runs the set-up again, and fails again.
        assert!(connect_after(&set_up, failure, &path, flags).is_err());
        assert!(!path.exists());
        assert!(connect_after(&set_up, || Ok(()), &path, flags).is_ok());
        assert!(path.exists());
        // Done now: a later call does not run the set-up.
        assert!(connect_after(&set_up, failure, &path, flags).is_ok());
    }

    /// #229 (breaks URI1: a backslash always a separator; URI2: never one): on Windows a backslash separates
    /// folders; elsewhere it is part of a name, and is encoded like every other byte outside the unreserved
    /// set, valid UTF-8 or not. The expected strings are sqlite.org/uri.html's rules applied by hand.
    #[test]
    fn a_backslash_separates_folders_on_windows_only() {
        for (path, separates, uri) in [
            (&br"C:\a b\store.db"[..], true, "file:///C:/a%20b/store.db"),
            (br"/a\b/store.db", false, "file:///a%5Cb/store.db"),
            (b"/a?b#c%41/s.db", false, "file:///a%3Fb%23c%2541/s.db"),
            (b"/n\xff/s.db", false, "file:///n%FF/s.db"),
        ] {
            assert_eq!(
                super::immutable_uri_of(path, separates),
                Some([uri, "?immutable=1"].concat())
            );
        }
    }

    fn clock() -> FixedClock {
        FixedClock::new(parse_rfc3339("2026-11-28T07:30:00Z").unwrap())
    }

    fn take_trace() -> Vec<&'static str> {
        TRACE.with(|t| t.take())
    }

    #[test]
    fn a_short_file_is_refused_before_the_read_only_opener_runs() {
        let dir = tempfile::tempdir().unwrap();
        let key = DbKey::from_bytes([0x11; 32]);
        let file = std::fs::File::create(dir.path().join(super::STORE_FILE)).unwrap();
        for size in [0, super::MIN_STORE_FILE_BYTES - 1] {
            file.set_len(size).unwrap();
            let result = Store::read_only_with(dir.path(), &key, |_, _| unreachable!());
            assert!(matches!(result, Err(super::Error::StoreKeyRejected)));
        }
    }

    /// D15-A: an open proves the key on a read-only connection, then runs the same list again on
    /// the read-write connection.
    fn proven_then_opened(list: &[&'static str]) -> Vec<&'static str> {
        let mut steps = vec!["read-only-open"];
        steps.extend_from_slice(list);
        steps.push("read-write-open");
        steps.extend_from_slice(list);
        steps
    }

    /// FR-005, PLAN-14 (D11, S4.4 finding): SQLCipher's memory wipe is a process-wide switch, so it must
    /// be on before the key statement is built and run, or the first open leaves the statement's
    /// copies unwiped. Create and open, keyed and plaintext, all issue it first.
    #[test]
    fn memory_security_is_on_before_the_key_is_applied() {
        let keyed = [
            "cipher-log-level",
            "memory-security",
            "key",
            "cipher-compatibility",
            "first-read",
        ];

        let dir = tempfile::tempdir().unwrap();
        let key = DbKey::from_bytes([0x11; 32]);
        take_trace();
        drop(Store::create(dir.path(), &key, &clock()).unwrap());
        assert_eq!(take_trace(), keyed, "create");
        drop(Store::open(dir.path(), &key).unwrap());
        assert_eq!(take_trace(), proven_then_opened(&keyed), "open");

        #[cfg(feature = "plaintext-test-store")]
        {
            let plain = [
                "cipher-log-level",
                "memory-security",
                "cipher-compatibility",
                "first-read",
            ];
            let dir = tempfile::tempdir().unwrap();
            drop(Store::create_plaintext(dir.path(), &clock()).unwrap());
            assert_eq!(take_trace(), plain, "create_plaintext");
            drop(Store::open_plaintext(dir.path()).unwrap());
            assert_eq!(take_trace(), proven_then_opened(&plain), "open_plaintext");
        }
    }

    /// The step's injected failure, cleared again even if the call panics.
    fn failing_at<T>(step: OpenStep, f: impl FnOnce() -> T) -> T {
        struct Clear;
        impl Drop for Clear {
            fn drop(&mut self) {
                fail_at::set(None);
            }
        }
        let _clear = Clear;
        fail_at::set(Some(step));
        f()
    }

    /// STORE-CREATE-01 (the desk's ruling, 2026-12-09; break ST1): a SQLite failure while a store is
    /// created names the step it came from, so a failure seen once can be traced. Diagnostic only:
    /// the error is still `StoreOpenFailed`, and the create removes what it made.
    #[test]
    fn a_failed_create_names_the_step_that_failed() {
        let key = DbKey::from_bytes([0x11; 32]);
        for step in OpenStep::ALL {
            let dir = tempfile::tempdir().unwrap();
            let result = failing_at(step, || Store::create(dir.path(), &key, &clock()));
            match result {
                Err(e) => assert_eq!(
                    e,
                    Error::StoreOpenFailed {
                        cause: Cause::SqliteAt { step, code: 1 }
                    },
                    "{step:?}"
                ),
                Ok(_) => panic!("{step:?}: the create did not fail"),
            }
            assert_eq!(
                std::fs::read_dir(dir.path()).unwrap().count(),
                0,
                "{step:?}: the create left a file"
            );
        }
    }

    /// STORE-CREATE-01 (break ST2): an open that fails after the key is proven names its step too,
    /// and a key that does not fit is still the key's refusal, not a failed step.
    #[test]
    fn a_failed_open_names_the_step_that_failed() {
        let key = DbKey::from_bytes([0x11; 32]);
        let dir = tempfile::tempdir().unwrap();
        drop(Store::create(dir.path(), &key, &clock()).unwrap());
        for step in [OpenStep::Synchronous, OpenStep::FirstRead] {
            let result = failing_at(step, || Store::open(dir.path(), &key));
            match result {
                Err(e) => assert_eq!(
                    e,
                    Error::StoreOpenFailed {
                        cause: Cause::SqliteAt { step, code: 1 }
                    },
                    "{step:?}"
                ),
                Ok(_) => panic!("{step:?}: the open did not fail"),
            }
        }
        let wrong = DbKey::from_bytes([0x22; 32]);
        assert!(matches!(
            Store::open(dir.path(), &wrong),
            Err(Error::StoreKeyRejected)
        ));
    }
}

/// A pause point inside `Store::open_read_only`, after its connection is keyed and proved and
/// before it returns, so a test can hold an open in progress (T092; Revision 1 item 1, review S1).
/// Test builds only, set per thread.
#[cfg(test)]
pub(crate) mod open_hook {
    use std::cell::RefCell;

    thread_local! {
        static DURING_OPEN: RefCell<Option<Box<dyn FnMut()>>> = RefCell::new(None);
    }

    /// Run `f` on this thread inside the next read-only open.
    pub(crate) fn set_during_open(f: impl FnMut() + 'static) {
        DURING_OPEN.with(|h| *h.borrow_mut() = Some(Box::new(f)));
    }

    pub(super) fn during_open() {
        DURING_OPEN.with(|h| {
            if let Some(f) = h.borrow_mut().as_mut() {
                f();
            }
        });
    }
}

/// Inspect column names before preparing a query that requires them.
pub(crate) fn has_columns(
    conn: &Connection,
    table: &str,
    required: &[&str],
) -> Result<bool, Error> {
    let names = sql::query_rows(
        conn,
        "SELECT name FROM pragma_table_info(?1)",
        [table],
        |r| r.get::<_, String>(0),
    )
    .map_err(|e| store_failed(&e))?;
    Ok(required
        .iter()
        .all(|name| names.iter().any(|found| found == name)))
}
