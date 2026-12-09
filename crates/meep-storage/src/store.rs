//! The encrypted store core (spec 002 T023; FR-001, FR-003, FR-007, PLAN-14, PLAN-16, FOUND-07).
//! A SQLCipher database opened with a raw 256-bit key, one `store_header` row, and strict
//! settings that are read back after they are set. Errors are mapped to `meep_core::errors::Error`
//! with a content-free `Cause`; no error text from rusqlite or std is kept (ERR-01 item 3).
//! There are no `From` impls and no logging here.

use crate::log_store;
use crate::records;
use crate::sql;
use data_encoding::HEXLOWER;
use meep_core::clock::{Clock, to_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::ids::{AccountId, StoreId};
use rusqlite::{Connection, OpenFlags, params};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zeroize::Zeroizing;

/// File names (data-model.md).
pub(crate) const STORE_FILE: &str = "store.db";
const STORE_WAL_FILE: &str = "store.db-wal";
const STORE_SHM_FILE: &str = "store.db-shm";

/// D9: the layout version a new store starts at, and the newest one this Meep opens (T051). Its one
/// source is meep-core, which the test fake reads too (WDP-7c N2).
pub use meep_core::change_log::STORE_FORMAT_VERSION as FORMAT_VERSION;
/// D9 item d: how long a busy database is waited for. A checkpoint never waits (T069, FR-041).
pub(crate) const BUSY_TIMEOUT_MS: u64 = 5000;
/// One SQLCipher page (PLAN-14): the smallest file that can be a store.
const MIN_STORE_FILE_BYTES: u64 = 4096;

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
        Store::create_with(dir, Some(key), clock, (StoreId::new(), AccountId::new()))
    }

    /// Create a restore's staged store in `dir` (directive 7c2b P4): as `create`, but with the store
    /// id the restore chose first (WDP-7c N5) and the backup's account id (R9, FR-032), so its
    /// records carry the account they were exported with.
    pub(crate) fn create_for_restore(
        dir: &Path,
        key: &DbKey,
        clock: &dyn Clock,
        store_id: StoreId,
        account_id: AccountId,
    ) -> Result<Store, Error> {
        Store::create_with(dir, Some(key), clock, (store_id, account_id))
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
        Store::create_with(dir, None, clock, (StoreId::new(), AccountId::new()))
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
        ids: (StoreId, AccountId),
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
        match initialize(&path, key, clock, ids) {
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
        if !exists(&path)? {
            return Err(Error::StoreMissing);
        }
        // One SQLCipher page. A shorter file cannot hold a store, and opening it would write a page
        // before the key is proven, and let SQLite remove a log sitting next to it (1155 S1.3, H-61).
        let len = std::fs::metadata(&path)
            .map_err(|e| Error::StoreOpenFailed {
                cause: Cause::Io(e.kind()),
            })?
            .len();
        if len < MIN_STORE_FILE_BYTES {
            return Err(Error::StoreKeyRejected);
        }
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
        let conn = Connection::open_with_flags(&path, flags).map_err(|e| open_failed(&e))?;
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
        crate::test_features::check(&crate::test_features::BuildProfile::current())?;
        require_absolute(dir)?;
        let path = dir.join(STORE_FILE);
        if !exists(&path)? {
            return Err(Error::StoreMissing);
        }
        let mut made = Vec::new();
        for side in [dir.join(STORE_WAL_FILE), dir.join(STORE_SHM_FILE)] {
            if !exists(&side)? {
                made.push(side);
            }
        }
        let made = SideFiles(made);
        let conn = read_only_connection(&path, Some(key))?;
        #[cfg(test)]
        open_hook::during_open();
        Ok(Store { conn, _made: made })
    }
}

/// Prove the key on a read-only connection, which closes before this returns.
fn prove_read_only(path: &Path, key: Option<&DbKey>) -> Result<(), Error> {
    read_only_connection(path, key).map(drop)
}

/// A read-only connection with the key proven, the header present and the format readable.
fn read_only_connection(path: &Path, key: Option<&DbKey>) -> Result<Connection, Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags).map_err(|e| open_failed(&e))?;
    prove(&conn, key).map_err(|e| match e {
        Start::NotADatabase(_) => Error::StoreKeyRejected,
        Start::Failed(c) => Error::StoreOpenFailed { cause: c },
    })?;
    if !has_store_header(&conn).map_err(|e| open_failed(&e))? {
        return Err(Error::StoreKeyRejected);
    }
    // D24: a store made by a newer Meep is refused here, on the read-only connection, so a pending
    // log is neither applied nor removed (T051).
    let version: i64 = sql::query_row(
        &conn,
        "SELECT format_version FROM store_header WHERE id = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|e| open_failed(&e))?;
    if version > i64::from(FORMAT_VERSION) {
        return Err(Error::StoreTooNew);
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
    let failed = |e: rusqlite::Error| Start::Failed(sqlite_cause(&e));
    sql::execute_batch(conn, "PRAGMA journal_mode = WAL;").map_err(failed)?;
    sql::execute_batch(conn, "PRAGMA synchronous = FULL;").map_err(failed)?;
    sql::execute_batch(conn, "PRAGMA secure_delete = ON;").map_err(failed)?;
    sql::execute_batch(conn, "PRAGMA foreign_keys = ON;").map_err(failed)?;
    conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
        .map_err(failed)?;
    let in_effect = read_settings(conn).map_err(failed)?;
    if in_effect != expected_settings() {
        return Err(Start::Failed(Cause::None));
    }
    Ok(())
}

/// The first part of the opening order: the log level, memory security, the key (keyed path only),
/// the compatibility setting and the first read, which is where SQLCipher finds out whether the
/// key fits the file. It changes nothing on disk, so it also runs on a read-only connection.
fn prove(conn: &Connection, key: Option<&DbKey>) -> Result<(), Start> {
    let failed = |e: rusqlite::Error| Start::Failed(sqlite_cause(&e));
    // SQLCipher writes a log line to standard error when a key is rejected; nothing may be written
    // outside the typed log API (LOG-01), so its log level is the first statement (1155 S4.1).
    #[cfg(test)]
    trace("cipher-log-level");
    sql::execute_batch(conn, "PRAGMA cipher_log_level = NONE;").map_err(failed)?;
    // SQLCipher's memory wipe is a process-wide switch that only turns on. It is set before the key
    // statement so that every allocation made for that statement is wiped when it is freed.
    #[cfg(test)]
    trace("memory-security");
    sql::execute_batch(conn, "PRAGMA cipher_memory_security = ON;").map_err(failed)?;
    if let Some(key) = key {
        #[cfg(test)]
        trace("key");
        apply_key(conn, key).map_err(failed)?;
    }
    #[cfg(test)]
    trace("cipher-compatibility");
    sql::execute_batch(conn, "PRAGMA cipher_compatibility = 4;").map_err(failed)?;
    // The first read: this is where SQLCipher finds out whether the key fits the file.
    #[cfg(test)]
    trace("first-read");
    sql::query_row(conn, "SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    })
    .map_err(|e| {
        if is_not_a_database(&e) {
            Start::NotADatabase(sqlite_cause(&e))
        } else {
            failed(e)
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
/// 32374-32400 and 155192-155195, from the orchestrator's research F1 to F3, not re-checked here). SQLite documents the flag
/// as a hint, so re-check this on every SQLCipher upgrade. `PRAGMA key` returns a row, so the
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
fn write_header(
    conn: &mut Connection,
    clock: &dyn Clock,
    (store_id, account_id): (StoreId, AccountId),
) -> Result<(), Error> {
    let now = clock.now();
    let created_at = to_rfc3339(now).map_err(|_| Error::StoreOpenFailed { cause: Cause::None })?;
    let tx = conn.transaction().map_err(|e| open_failed(&e))?;
    sql::execute_batch(&tx, CREATE_STORE_HEADER).map_err(|e| open_failed(&e))?;
    sql::execute(
        &tx,
        INSERT_STORE_HEADER,
        params![
            store_id.to_string(),
            account_id.to_string(),
            FORMAT_VERSION,
            created_at
        ],
    )
    .map_err(|e| open_failed(&e))?;
    log_store::create(&tx).map_err(during_create)?;
    records::create(&tx).map_err(during_create)?;
    log_store::append(&tx, log_store::genesis(now, FORMAT_VERSION)).map_err(during_create)?;
    tx.commit().map_err(|e| open_failed(&e))
}

/// A store failure while the store is being created is reported as a failed create.
fn during_create(e: Error) -> Error {
    match e {
        Error::StoreFailed { cause } => Error::StoreOpenFailed { cause },
        other => other,
    }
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
    ids: (StoreId, AccountId),
) -> Result<Connection, Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut conn = Connection::open_with_flags(path, flags).map_err(|e| open_failed(&e))?;
    start(&conn, key).map_err(|e| match e {
        Start::NotADatabase(c) | Start::Failed(c) => Error::StoreOpenFailed { cause: c },
    })?;
    write_header(&mut conn, clock, ids)?;
    Ok(conn)
}

fn exists(path: &Path) -> Result<bool, Error> {
    path.try_exists().map_err(|e| Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    })
}

fn sqlite_cause(e: &rusqlite::Error) -> Cause {
    match e {
        rusqlite::Error::SqliteFailure(err, _) => Cause::Sqlite(err.extended_code),
        rusqlite::Error::SqlInputError { error, .. } => Cause::Sqlite(error.extended_code),
        _ => Cause::None,
    }
}

fn is_not_a_database(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(err, _)
        if err.code == rusqlite::ErrorCode::NotADatabase)
}

fn open_failed(e: &rusqlite::Error) -> Error {
    Error::StoreOpenFailed {
        cause: sqlite_cause(e),
    }
}

fn store_failed(e: &rusqlite::Error) -> Error {
    Error::StoreFailed {
        cause: sqlite_cause(e),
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

#[cfg(test)]
fn trace(step: &'static str) {
    TRACE.with(|t| t.borrow_mut().push(step));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use meep_core::clock::{FixedClock, parse_rfc3339};

    fn clock() -> FixedClock {
        FixedClock::new(parse_rfc3339("2026-11-28T07:30:00Z").unwrap())
    }

    fn take_trace() -> Vec<&'static str> {
        TRACE.with(|t| t.take())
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
