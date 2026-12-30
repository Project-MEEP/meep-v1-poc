//! The Diagnostic log (spec 002 T133; LOG-01, PLAN-28, FR-027, FR-046, FR-047): a second encrypted
//! database beside `store.db`, under an HKDF subkey of the store key with its own label. One row
//! per entry of the typed log API (`meep_core::log`), fixed columns, the oldest rows dropped at a
//! size cap. It is kept on this computer only: no backup, restore or safety copy holds it.
//!
//! **It never fails the owner's action.** `append` gives nothing back and waits for nothing: no
//! busy timeout, no flush for an ordinary entry, and after a failure no new try until a pause is
//! over. A failure is still not hidden: `lost` counts it, and `E-LOG-ENTRIES-LOST` stands in the log
//! where entries are missing, before the next entry or as the log closes. When not even that can be
//! written, the code goes to standard error.
//!
//! **A log this key cannot read, or a damaged one, is replaced by a new one**, whichever step finds
//! it. The key comes from a data key that has just opened the store, so such a file belongs to an
//! earlier store (a restore makes a new data key) or is broken. The new log says that entries are
//! missing before it takes the old one's name, so no stop can hide the loss. A log with a newer
//! layout is left as it is and nothing is written to it (LOG-02 item B).
//!
//! **The boot log moves in after unlock** (`take_boot_log`; LOG-01 item 3): its lines are written in
//! one flushed transaction, marked as moving; then the boot log is cleared; then the mark is
//! settled. A stop in between leaves moving rows, and the next start adds only the lines that have
//! no moving row with the same time and code, one for one. So no entry is lost or doubled, also when
//! the boot log grew or was trimmed since. One case is not told apart: after a stop between the
//! last two steps, a new failure with the very time (to the second) and code of a moving row.

use crate::boot_log::{BootLine, BootLines, BootLog};
use crate::sql;
use crate::store::{self, DbKey};
use meep_core::clock::{Clock, to_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::log::{self, DiagnosticCode, Entry, StoredEntry};
use rusqlite::{Connection, Row, params};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use time::{Duration, OffsetDateTime};

/// The log's file name in the store folder.
pub const DIAGNOSTIC_FILE: &str = "diagnostic.db";
/// The log that is to replace an unreadable one, until it takes the name.
const STAGED_FILE: &str = "diagnostic.db.new";

/// The layout this Meep writes, in `user_version`. 0 is a file with no table yet.
const LAYOUT: i64 = 1;

/// `at` is UTC in whole seconds; `boot` is a `Boot`. Moving rows are few and brief, so their index
/// spares every start a look through the whole log.
const CREATE_TABLE: &str = "CREATE TABLE diagnostic_log (
    seq INTEGER PRIMARY KEY,
    at TEXT NOT NULL,
    boot INTEGER NOT NULL,
    level TEXT NOT NULL,
    code TEXT NOT NULL,
    cause TEXT NOT NULL,
    detail_key TEXT,
    field TEXT,
    record_alias TEXT,
    rule TEXT,
    grapheme_count INTEGER,
    byte_count INTEGER,
    script TEXT,
    nfc_changed INTEGER,
    count INTEGER
) STRICT;
CREATE INDEX diagnostic_log_moving ON diagnostic_log (seq) WHERE boot = 1;
PRAGMA user_version = 1;";

const INSERT: &str = "INSERT INTO diagnostic_log (at, boot, level, code, cause, detail_key, field,
    record_alias, rule, grapheme_count, byte_count, script, nfc_changed, count)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)";

const SELECT: &str = "SELECT at, boot, level, code, cause, detail_key, field, record_alias, rule,
    grapheme_count, byte_count, script, nfc_changed, count FROM diagnostic_log ORDER BY seq";

/// A few rows at a time, so an ordinary entry at the cap costs about what it adds.
const DROP_OLDEST: &str = "DELETE FROM diagnostic_log WHERE seq IN
    (SELECT seq FROM diagnostic_log ORDER BY seq LIMIT 16)";

/// 1 is `Boot::Moving`; 2 is a line the boot log no longer holds.
const SELECT_MOVING: &str = "SELECT at, code FROM diagnostic_log WHERE boot = 1 ORDER BY seq";
const SETTLE_MOVING: &str = "UPDATE diagnostic_log SET boot = 2 WHERE boot = 1";

const PAGE_BYTES: u64 = 4096;
/// The part of the cap left for the side files: 32 pages of write-ahead log before it is folded
/// in, a transaction on top of them, and the 32 KiB of shared memory.
const SIDE_BYTES: u64 = 256 * 1024;

/// The most bytes the log may take on disk, side files included (PLAN-28: a setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeCap(u64);

impl SizeCap {
    /// The smallest cap: under it the side files would leave no room for entries.
    pub const MIN_BYTES: u64 = 2 * SIDE_BYTES;

    /// A cap of `bytes`, or `MIN_BYTES` when that is more.
    pub fn new(bytes: u64) -> SizeCap {
        SizeCap(bytes.max(SizeCap::MIN_BYTES))
    }

    fn pages(self) -> i64 {
        i64::try_from((self.0 - SIDE_BYTES) / PAGE_BYTES).unwrap_or(i64::MAX)
    }
}

impl Default for SizeCap {
    fn default() -> SizeCap {
        SizeCap(5 * 1024 * 1024)
    }
}

/// One entry as the log holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedEntry {
    /// UTC, RFC 3339, whole seconds. Informational: the order of entries is their order in the log.
    pub at: String,
    /// It was written before the store was unlocked, so only its code and time are known.
    pub from_boot_log: bool,
    pub entry: Entry,
}

/// What `read` found, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub entries: Vec<LoggedEntry>,
    /// Rows this version cannot read, such as a newer Meep's (LOG-02 item B).
    pub left_out: u64,
}

/// The Diagnostic log of an open store.
pub struct DiagnosticLog {
    /// `None` for a store whose diagnostics are not kept.
    file: Option<Mutex<LogFile>>,
    clock: Arc<dyn Clock>,
    lost: AtomicU64,
}

impl DiagnosticLog {
    /// The log in the store folder `dir`. No file is made until there is an entry to keep. It
    /// never fails: a log that cannot be opened now is tried again later, at an entry.
    pub fn open(dir: &Path, key: DbKey, cap: SizeCap, clock: Arc<dyn Clock>) -> DiagnosticLog {
        let mut file = LogFile {
            dir: dir.to_path_buf(),
            key,
            cap,
            clock: clock.clone(),
            conn: None,
            gap: false,
            pause: None,
        };
        if file.exists() {
            // A failure here loses nothing yet; the first entry that fails is counted.
            let _ = file.attempt(LogFile::check);
        }
        DiagnosticLog {
            file: Some(Mutex::new(file)),
            clock,
            lost: AtomicU64::new(0),
        }
    }

    /// A log that keeps nothing and counts every entry as lost: for a record store that start-up
    /// did not give out, such as the one a restore stages.
    pub fn not_kept(clock: Arc<dyn Clock>) -> DiagnosticLog {
        DiagnosticLog {
            file: None,
            clock,
            lost: AtomicU64::new(0),
        }
    }

    /// The sink for `meep_core::log::write`, `write_code` and `write_count`.
    pub fn append(&self, entry: Entry) {
        self.keep(entry);
    }

    /// As `append`, saying whether the entry was kept.
    pub(crate) fn keep(&self, entry: Entry) -> bool {
        let kept = stamp(self.clock.now()).is_some_and(|at| {
            let row = NewRow {
                at,
                entry: entry.to_stored(),
            };
            self.with_file(|file| file.append(&row)).is_some()
        });
        if !kept {
            self.count_lost(1);
        }
        kept
    }

    /// Move what `boot` holds into this log, then empty it. When that cannot be done now, the boot
    /// log stays for the next start and nothing is lost.
    pub fn take_boot_log(&self, boot: &BootLog) {
        let Ok(found) = boot.read() else {
            return self.count_lost(1);
        };
        let taken = self.with_file(|file| {
            if file.is_paused() {
                return Err(Unusable::Now);
            }
            file.attempt(|file| file.take_boot_lines(&found, boot))
        });
        if taken.is_some() {
            self.count_lost(found.left_out);
        }
    }

    /// How many entries could not be kept since this store was opened. A count only.
    pub fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }

    /// Every entry, oldest first; `None` when the log cannot be read now.
    pub fn read(&self) -> Option<Reading> {
        self.with_file(|file| file.repaired(LogFile::read))
    }

    fn count_lost(&self, entries: u64) {
        self.lost.fetch_add(entries, Ordering::Relaxed);
    }

    fn with_file<T>(&self, f: impl FnOnce(&mut LogFile) -> Result<T, Unusable>) -> Option<T> {
        // ERR-01: a poisoned lock is not entered; the entry counts as lost.
        let mut file = self.file.as_ref()?.lock().ok()?;
        f(&mut file).ok()
    }
}

/// UTC in whole seconds: a time says when, and need not say more.
pub(crate) fn stamp(at: OffsetDateTime) -> Option<String> {
    to_rfc3339(at.replace_nanosecond(0).ok()?).ok()
}

/// Where a row came from, as the `boot` column holds it.
#[derive(Clone, Copy)]
enum Boot {
    No = 0,
    /// Copied from the boot log, which may still hold the line. `SETTLE_MOVING` makes it 2.
    Moving = 1,
}

struct NewRow {
    at: String,
    entry: StoredEntry,
}

/// Why the log could not be used.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unusable {
    /// It will never read with this key: another store's log, or a damaged one.
    Unreadable,
    /// Anything that may pass, such as a full disk, or a newer layout.
    Now,
}

/// The time after a failure in which the log is not tried again, so that a log that stays away does
/// not cost every entry a try. It doubles with each failure in a row.
#[derive(Clone, Copy)]
struct Pause {
    since: OffsetDateTime,
    length: Duration,
}

impl Pause {
    const FIRST: Duration = Duration::seconds(1);
    const LONGEST: Duration = Duration::seconds(60);

    fn after(earlier: Option<Pause>, since: OffsetDateTime) -> Pause {
        let length = earlier.map_or(Pause::FIRST, |pause| (pause.length * 2).min(Pause::LONGEST));
        Pause { since, length }
    }

    /// A clock that was set back ends the pause.
    fn is_over(self, now: OffsetDateTime) -> bool {
        now < self.since || now - self.since >= self.length
    }
}

/// The file and, while it can be opened, its connection.
struct LogFile {
    dir: PathBuf,
    key: DbKey,
    cap: SizeCap,
    clock: Arc<dyn Clock>,
    conn: Option<Connection>,
    /// Entries are missing since the last one written.
    gap: bool,
    pause: Option<Pause>,
}

impl LogFile {
    fn is_paused(&self) -> bool {
        self.pause
            .is_some_and(|pause| !pause.is_over(self.clock.now()))
    }

    /// `repaired`, starting a pause when it fails and ending one when it does not.
    fn attempt<T>(
        &mut self,
        f: impl Fn(&mut LogFile) -> Result<T, Unusable>,
    ) -> Result<T, Unusable> {
        let done = self.repaired(f);
        self.pause = match done {
            Ok(_) => None,
            Err(_) => Some(Pause::after(self.pause, self.clock.now())),
        };
        done
    }

    /// Run `f`; when it finds the log unreadable, put a new log in its place and run all of `f`
    /// again, once.
    fn repaired<T>(
        &mut self,
        f: impl Fn(&mut LogFile) -> Result<T, Unusable>,
    ) -> Result<T, Unusable> {
        match f(self) {
            Err(Unusable::Unreadable) => {
                self.renew()?;
                f(self)
            }
            done => done,
        }
    }

    fn append(&mut self, row: &NewRow) -> Result<(), Unusable> {
        let done = if self.is_paused() {
            Err(Unusable::Now)
        } else {
            self.attempt(|file| file.write(std::slice::from_ref(row), Boot::No, false))
        };
        self.gap |= done.is_err();
        done
    }

    /// Write `rows` in one transaction, after a mark when entries are missing before them: from
    /// this log (`gap`) or from where the rows come from (`missing`).
    fn write(&mut self, rows: &[NewRow], from: Boot, missing: bool) -> Result<(), Unusable> {
        let marked = self.gap || missing;
        if rows.is_empty() && !marked {
            return Ok(());
        }
        let (now, pages) = (self.now()?, self.cap.pages());
        let conn = self.connection()?;
        // The boot log is cleared next, so its lines must be on the disk, not only written.
        match from {
            Boot::Moving => sql::execute_batch(conn, FLUSHED),
            Boot::No => sql::execute_batch(conn, UNFLUSHED),
        }
        .map_err(|e| unusable(&e))?;
        let tx = conn.transaction().map_err(|e| unusable(&e))?;
        if marked {
            insert_mark(&tx, &now)?;
        }
        for row in rows {
            insert(&tx, &row.at, from, &row.entry)?;
        }
        drop_rows_over(&tx, pages).map_err(|e| unusable(&e))?;
        crate::shred::failpoint("diagnostic.append").map_err(|_| Unusable::Now)?;
        tx.commit().map_err(|e| unusable(&e))?;
        self.gap = false;
        Ok(())
    }

    fn take_boot_lines(&mut self, found: &BootLines, boot: &BootLog) -> Result<(), Unusable> {
        if !self.exists() && *found == BootLines::default() {
            return Ok(());
        }
        let mut moving = self.moving()?;
        let rows: Vec<NewRow> = found
            .lines
            .iter()
            .filter(|line| !take_one(&mut moving, line))
            .map(|line| NewRow {
                at: line.at.clone(),
                entry: log::write_code(|entry| entry.to_stored(), line.code),
            })
            .collect();
        self.write(&rows, Boot::Moving, found.left_out > 0)?;
        crate::shred::failpoint("boot.moved").map_err(|_| Unusable::Now)?;
        boot.clear().map_err(|_| Unusable::Now)?;
        crate::shred::failpoint("boot.cleared").map_err(|_| Unusable::Now)?;
        sql::execute(self.connection()?, SETTLE_MOVING, [])
            .map(drop)
            .map_err(|e| unusable(&e))
    }

    /// The time and code of each row whose boot line may still be there.
    fn moving(&mut self) -> Result<Vec<(String, String)>, Unusable> {
        sql::query_rows(self.connection()?, SELECT_MOVING, [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(|e| unusable(&e))
    }

    /// Read every page once, so that damage no entry would meet is found at a start and not only
    /// when someone needs the log. A lowered cap takes effect here too.
    fn check(&mut self) -> Result<(), Unusable> {
        let found: String = sql::query_row(self.connection()?, "PRAGMA quick_check(1)", [], |r| {
            r.get(0)
        })
        .map_err(|e| unusable(&e))?;
        if found == "ok" {
            Ok(())
        } else {
            Err(Unusable::Unreadable)
        }
    }

    /// Whether there is a log to open. When that cannot be told, opening it says why.
    fn exists(&self) -> bool {
        self.dir.join(DIAGNOSTIC_FILE).try_exists().unwrap_or(true)
    }

    fn read(&mut self) -> Result<Reading, Unusable> {
        if !self.exists() {
            return Ok(Reading::default());
        }
        let rows = sql::query_rows(self.connection()?, SELECT, [], stored_row)
            .map_err(|e| unusable(&e))?;
        let mut reading = Reading::default();
        for (at, boot, stored) in rows {
            match Entry::from_stored(&stored) {
                Some(entry) => reading.entries.push(LoggedEntry {
                    at,
                    from_boot_log: boot,
                    entry,
                }),
                None => reading.left_out += 1,
            }
        }
        Ok(reading)
    }

    fn now(&self) -> Result<String, Unusable> {
        stamp(self.clock.now()).ok_or(Unusable::Now)
    }

    fn connection(&mut self) -> Result<&mut Connection, Unusable> {
        let conn = match self.conn.take() {
            Some(conn) => conn,
            None => self.connect(DIAGNOSTIC_FILE)?,
        };
        Ok(self.conn.insert(conn))
    }

    /// Open the log called `name`, made when there is none.
    fn connect(&self, name: &str) -> Result<Connection, Unusable> {
        let path = self.dir.join(name);
        if !path.try_exists().map_err(|_| Unusable::Now)? {
            self.remove_side_files(name)?;
            // Owner-only from its first byte, as the store is (FR-003).
            meep_durable::create_owner_only(&path).map_err(|_| Unusable::Now)?;
        }
        let conn = store::connect_keyed(&path, &self.key).map_err(|e| match e {
            Error::StoreKeyRejected => Unusable::Unreadable,
            other => unusable_cause(other.cause()),
        })?;
        // Before any setting: some of them already write to the file.
        if layout(&conn).map_err(|e| unusable(&e))? > LAYOUT {
            return Err(Unusable::Now);
        }
        prepare(&conn, self.cap.pages()).map_err(|e| unusable(&e))?;
        Ok(conn)
    }

    /// Put a new log in the place of one nobody can read here again. The new one is finished first,
    /// with the mark that entries are missing, so a stop at any point leaves either the unreadable
    /// log, found again at the next start, or the mark.
    fn renew(&mut self) -> Result<(), Unusable> {
        self.conn = None;
        self.remove(STAGED_FILE)?;
        self.remove_side_files(STAGED_FILE)?;
        let staged = self.connect(STAGED_FILE)?;
        sql::execute_batch(&staged, FLUSHED).map_err(|e| unusable(&e))?;
        insert_mark(&staged, &self.now()?)?;
        fold_in(&staged)?;
        drop(staged);
        crate::shred::failpoint("diagnostic.staged").map_err(|_| Unusable::Now)?;
        std::fs::rename(self.dir.join(STAGED_FILE), self.dir.join(DIAGNOSTIC_FILE))
            .map_err(|_| Unusable::Now)?;
        // The old log's side files go last: left beside the new log, they make it unreadable, which
        // is found and said again; removed first, they could take entries with them unsaid.
        self.remove_side_files(DIAGNOSTIC_FILE)?;
        self.remove_side_files(STAGED_FILE)?;
        meep_durable::sync_dir(&self.dir).map_err(|_| Unusable::Now)?;
        self.gap = false;
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), Unusable> {
        meep_durable::remove_if_present(&self.dir.join(name)).map_err(|_| Unusable::Now)
    }

    fn remove_side_files(&self, name: &str) -> Result<(), Unusable> {
        for side in ["-wal", "-shm"] {
            self.remove(&[name, side].concat())?;
        }
        Ok(())
    }
}

/// A gap that no later entry stands behind is marked as the log closes.
impl Drop for LogFile {
    fn drop(&mut self) {
        if self.gap
            && self
                .repaired(|file| file.write(&[], Boot::No, false))
                .is_err()
        {
            log::last_resort(DiagnosticCode::LOG_ENTRIES_LOST);
        }
    }
}

/// Take one row with `line`'s time and code out of `moving`; `false` when there is none.
fn take_one(moving: &mut Vec<(String, String)>, line: &BootLine) -> bool {
    let same = |(at, code): &(String, String)| *at == line.at && code == line.code.as_str();
    match moving.iter().position(same) {
        Some(found) => {
            moving.remove(found);
            true
        }
        None => false,
    }
}

const FLUSHED: &str = "PRAGMA synchronous = FULL;";
/// An entry may be lost with the power; the log stays whole (sqlite.org/pragma.html, WAL).
const UNFLUSHED: &str = "PRAGMA synchronous = NORMAL;";

fn layout(conn: &Connection) -> rusqlite::Result<i64> {
    sql::query_row(conn, "PRAGMA user_version", [], |r| r.get(0))
}

/// The settings, the table of a new log, and a cap that was lowered since the last start.
fn prepare(conn: &Connection, pages: i64) -> rusqlite::Result<()> {
    sql::execute_batch(conn, UNFLUSHED)?;
    sql::execute_batch(conn, "PRAGMA secure_delete = ON;")?;
    sql::execute_batch(conn, "PRAGMA wal_autocheckpoint = 32;")?;
    match layout(conn)? {
        0 => {
            // The file keeps these two. The first has no effect after the first write.
            sql::execute_batch(conn, "PRAGMA auto_vacuum = INCREMENTAL;")?;
            sql::execute_batch(conn, "PRAGMA journal_mode = WAL;")?;
            let tx = conn.unchecked_transaction()?;
            sql::execute_batch(&tx, CREATE_TABLE)?;
            tx.commit()
        }
        LAYOUT if page_count(conn)? > pages => shrink(conn, pages),
        _ => Ok(()),
    }
}

/// Bring a log over the cap under it and give the space back.
fn shrink(conn: &Connection, pages: i64) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    drop_rows_over(&tx, pages)?;
    tx.commit()?;
    sql::query_rows(conn, "PRAGMA incremental_vacuum", [], |_| Ok(()))?;
    sql::query_row(conn, "PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
}

fn drop_rows_over(conn: &Connection, pages: i64) -> rusqlite::Result<()> {
    while page_count(conn)? - free_pages(conn)? > pages {
        if sql::execute(conn, DROP_OLDEST, [])? == 0 {
            break;
        }
    }
    Ok(())
}

fn page_count(conn: &Connection) -> rusqlite::Result<i64> {
    sql::query_row(conn, "PRAGMA page_count", [], |r| r.get(0))
}

fn free_pages(conn: &Connection) -> rusqlite::Result<i64> {
    sql::query_row(conn, "PRAGMA freelist_count", [], |r| r.get(0))
}

/// Fold the write-ahead log into the file, so that the file alone is the whole log.
fn fold_in(conn: &Connection) -> Result<(), Unusable> {
    let busy: i64 = sql::query_row(conn, "PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
        .map_err(|e| unusable(&e))?;
    if busy == 0 {
        Ok(())
    } else {
        Err(Unusable::Now)
    }
}

fn insert_mark(conn: &Connection, at: &str) -> Result<(), Unusable> {
    let mark = log::write_code(|entry| entry.to_stored(), DiagnosticCode::LOG_ENTRIES_LOST);
    insert(conn, at, Boot::No, &mark)
}

fn insert(conn: &Connection, at: &str, boot: Boot, entry: &StoredEntry) -> Result<(), Unusable> {
    sql::execute(
        conn,
        INSERT,
        params![
            at,
            boot as i64,
            entry.level,
            entry.code,
            entry.cause,
            entry.detail_key,
            entry.field,
            entry.record_alias,
            entry.rule,
            entry.grapheme_count,
            entry.byte_count,
            entry.script,
            entry.nfc_changed,
            entry.count,
        ],
    )
    .map(drop)
    .map_err(|e| unusable(&e))
}

fn stored_row(row: &Row<'_>) -> rusqlite::Result<(String, bool, StoredEntry)> {
    let boot: i64 = row.get(1)?;
    Ok((
        row.get(0)?,
        boot != Boot::No as i64,
        StoredEntry {
            level: row.get(2)?,
            code: row.get(3)?,
            cause: row.get(4)?,
            detail_key: row.get(5)?,
            field: row.get(6)?,
            record_alias: row.get(7)?,
            rule: row.get(8)?,
            grapheme_count: row.get(9)?,
            byte_count: row.get(10)?,
            script: row.get(11)?,
            nfc_changed: row.get(12)?,
            count: row.get(13)?,
        },
    ))
}

fn unusable(e: &rusqlite::Error) -> Unusable {
    unusable_cause(crate::log_store::store_failed(e).cause())
}

/// Damage is told from everything else by SQLite's primary result code (sqlite.org/rescode.html).
/// SQLCipher gives the generic error for a page that does not decrypt, and then for everything on
/// that connection. The statements here are fixed and the layout is known, so nothing else gives it.
fn unusable_cause(cause: Cause) -> Unusable {
    const SQLITE_ERROR: i32 = 1;
    const SQLITE_CORRUPT: i32 = 11;
    const SQLITE_NOTADB: i32 = 26;
    match cause {
        Cause::Sqlite(code) | Cause::SqliteAt { code, .. }
            if [SQLITE_ERROR, SQLITE_CORRUPT, SQLITE_NOTADB].contains(&(code & 0xff)) =>
        {
            Unusable::Unreadable
        }
        _ => Unusable::Now,
    }
}

#[cfg(test)]
mod tests;
