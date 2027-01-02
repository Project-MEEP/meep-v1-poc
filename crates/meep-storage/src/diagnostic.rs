//! The Diagnostic log (spec 002 T133; LOG-01, PLAN-28, FR-027, FR-046, FR-047): a second encrypted
//! database beside `store.db`, under an HKDF subkey of the store key with its own label. One row
//! per entry of the typed log API (`meep_core::log`), fixed columns, the oldest rows dropped at a
//! size cap. It is kept on this computer only, and no backup holds it. When a restore replaces the
//! store, its log goes into the safety copy with it (`restore::commit`), if `is_whole` says it can.
//!
//! **It never fails the owner's action.** `append` gives nothing back. It never waits for SQLite's
//! lock on the file, and after a failure it does not try again until a pause is over. It does wait
//! for another thread that is using the log, and for the disk. A failure is not hidden: `lost`
//! counts it, and `E-LOG-ENTRIES-LOST` stands in the log where entries are missing, before the next
//! entry or as the log closes. When not even that can be written, the code goes to standard error.
//! Only what a power loss or a kill takes, the newest entries and a gap not yet marked, goes unsaid.
//!
//! **A log this key cannot read, or a damaged one, is replaced by a new one**, whichever step finds
//! it. The key comes from a data key that has just opened the store, so such a file is broken or
//! belongs to an earlier store whose log a restore had to leave behind. The new log says that entries are
//! missing before it takes the old one's name, so no stop can hide the loss. A log with no table, such
//! as one cut to zero bytes, counts as damaged too: every new log is finished under another name
//! first, so a stop while one is made leaves no such file, and is not called a loss. A log with a newer
//! layout is left as it is and nothing is written to it (LOG-02 item B).
//!
//! **The boot log moves in after unlock** (`take_boot_log`; LOG-01 item 3): its lines are written in
//! one flushed transaction, marked as moving; then the boot log is cleared; then the mark is
//! settled. A stop in between leaves moving rows, and the next start adds only the lines that have
//! no moving row with the same time and code, one for one. So no entry is lost or doubled, also when
//! the boot log grew or was trimmed since. One case is not told apart: after a stop between the
//! last two steps, a new failure with the very time (to the second) and code of a moving row.
//!
//! **The log page** (`page`; spec 010 FR-045) goes through the whole log once, newest first, one row at a time,
//! and counts as it goes: a row this version cannot read is found only by reading it, so a count by SQL could
//! not tell those apart. It keeps no more than two pages of 50 rows. It lets go of the log after every 500 rows,
//! and then whoever waits comes first (`InTurn`), so an entry waits for a part of the pass and never for all of it.
//! A second connection with a snapshot of its own would let an entry wait for nothing. But while it reads, a long
//! write-ahead log cannot be folded in, and then entries are lost (`fold_in_if_long`).
//!
//! **A file of the log** (`list`; spec 010 FR-047) is made in the same pass, of every entry that the filter keeps.
//! A pass that fails half-way gives nothing, so no file holds a part of the log and looks whole.

mod in_turn;
mod scan;

use self::in_turn::InTurn;
use self::scan::{EveryRow, Keep, PageRows, Scan};
use crate::boot_log::{BootLine, BootLines, BootLog};
use crate::damaged;
use crate::sql;
use crate::store::{self, DbKey};
use meep_core::clock::{Clock, parse_rfc3339, to_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::log::{
    self, DiagnosticCode, DiagnosticEvent, Entry, Filter, LogQuery, LogRow, Place, StoredEntry,
};
use rusqlite::{Connection, Row, params};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use time::{Duration, OffsetDateTime};

/// The log's file name in the store folder.
pub const DIAGNOSTIC_FILE: &str = "diagnostic.db";
/// The log's write-ahead log, beside it while it is open or after a stop.
const WAL_FILE: &str = "diagnostic.db-wal";
/// What SQLite adds to a log's name for the files beside it. It looks for a rollback journal beside any
/// database, and opens one it finds.
const SIDE_FILES: [&str; 3] = ["-wal", "-shm", "-journal"];
/// A new log, until it is whole and takes the name.
const STAGED_FILE: &str = "diagnostic.db.new";

/// The layout this Meep writes, in `user_version`. 0 is a file with no table, and 1 had no `place`.
const LAYOUT: i64 = 2;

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
    count INTEGER,
    place TEXT
) STRICT;
CREATE INDEX diagnostic_log_moving ON diagnostic_log (seq) WHERE boot = 1;
PRAGMA user_version = 2;";

const INSERT: &str = "INSERT INTO diagnostic_log (at, boot, level, code, cause, detail_key, field,
    record_alias, rule, grapheme_count, byte_count, script, nfc_changed, count, place)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)";

/// At most `?2` rows from number `?1` down, newest first. `seq` is the table's own order, so SQLite sorts nothing.
const SELECT: &str = "SELECT at, boot, level, code, cause, detail_key, field, record_alias, rule,
    grapheme_count, byte_count, script, nfc_changed, count, place, seq
    FROM diagnostic_log WHERE seq <= ?1 ORDER BY seq DESC LIMIT ?2";
/// What `SELECT` takes for every row at once.
const WHOLE_LOG: [i64; 2] = [i64::MAX, i64::MAX];
/// How many rows a page of the log reads before it lets others use the log.
const PART_ROWS: i64 = 500;
/// Where `SELECT` has the number of the row.
const NUMBER_COLUMN: usize = 15;

/// A few rows at a time, so an ordinary entry at the cap costs about what it adds.
const DROP_OLDEST: &str = "DELETE FROM diagnostic_log WHERE seq IN
    (SELECT seq FROM diagnostic_log ORDER BY seq LIMIT 16)";

/// 1 is `Boot::Moving`; 2 is a line the boot log no longer holds.
const SELECT_MOVING: &str =
    "SELECT at, code, place FROM diagnostic_log WHERE boot = 1 ORDER BY seq";
const SETTLE_MOVING: &str = "UPDATE diagnostic_log SET boot = 2 WHERE boot = 1";

const PAGE_BYTES: u64 = 4096;
/// The part of the cap left for the side files: `MOST_WAL_BYTES` of write-ahead log, a transaction on top of
/// them, and the 32 KiB of shared memory.
const SIDE_BYTES: u64 = 256 * 1024;
/// A write-ahead log longer than this is folded in before the next entry goes into it. SQLite's own folding, at
/// 32 pages, leaves the file at less than 40, so entries do not get here while it works.
const MOST_WAL_BYTES: u64 = 160 * 1024;

/// The cap when nobody sets another one.
const DEFAULT_CAP: u64 = 5 * 1024 * 1024;
/// A file larger than this is no log of Meep's, so `is_whole` never reads it: the time a restore takes for the
/// log is bounded.
const MOST_WHOLE: u64 = 8 * DEFAULT_CAP;

/// The most bytes the log may take on disk, side files included (PLAN-28: a setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeCap(u64);

impl SizeCap {
    /// The smallest cap: under it the side files would leave no room for entries.
    pub const MIN_BYTES: u64 = 2 * SIDE_BYTES;

    /// A cap of `bytes`, not under `MIN_BYTES` nor over `MOST_WHOLE`, so no log outgrows what a restore moves.
    pub fn new(bytes: u64) -> SizeCap {
        SizeCap(bytes.clamp(SizeCap::MIN_BYTES, MOST_WHOLE))
    }

    fn pages(self) -> i64 {
        i64::try_from((self.0 - SIDE_BYTES) / PAGE_BYTES).unwrap_or(i64::MAX)
    }
}

impl Default for SizeCap {
    fn default() -> SizeCap {
        SizeCap(DEFAULT_CAP)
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

/// How many entries stand on one page of the log page (spec 010 FR-045).
pub const PAGE_ENTRIES: usize = 50;

/// One page of the log for a query, and what the query found in the whole log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogPage {
    /// Newest first, at most `PAGE_ENTRIES`.
    pub rows: Vec<LogRow>,
    /// The filter keeps entries that are older than the last of `rows`.
    pub has_older: bool,
    /// Entries of the whole log that the filter keeps, on this page or not.
    pub matching: u64,
    /// Entries of the whole log.
    pub total: u64,
    /// Rows this version cannot read, such as a newer Meep's (LOG-02 item B). `total` does not count them.
    pub left_out: u64,
    /// Every code that the log holds, whatever the filter keeps.
    pub codes: BTreeSet<DiagnosticCode>,
}

/// Every entry that a filter keeps, and what the filter found in the whole log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WholeList<T> {
    /// What the caller made of the entries, newest first.
    pub rows: T,
    /// How many entries the filter keeps. `rows` is made of all of them, or of fewer if the caller keeps fewer.
    pub matching: u64,
    /// Entries of the whole log.
    pub total: u64,
    /// Rows this version cannot read, as in `LogPage`.
    pub left_out: u64,
}

/// Why there is no page of the log, and no list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoPage {
    /// No log is kept, as for damaged data that is only viewed.
    NotKept,
    /// A newer Meep made it. Nothing in it is changed (LOG-02 item B).
    MadeByNewerMeep,
    /// It cannot be read now, such as while another program holds it.
    NotNow,
}

/// The clock reported a missing local offset, and no log has taken it yet. The sink may be called
/// from any thread, in the middle of anything, so it writes nothing itself: the next log that is
/// kept takes the code, before its next entry or as it closes, as `E-LOG-ENTRIES-LOST` is.
static CLOCK_CODE_WAITING: AtomicBool = AtomicBool::new(false);

/// The sink for `meep_core::clock::set_diagnostic_sink`. Only the clock's own code is taken; any
/// other text is dropped, as the registry accepts no other.
pub fn note_clock_code(text: &'static str) {
    if DiagnosticCode::find(text) == Some(DiagnosticCode::CLOCK_NO_LOCAL_OFFSET) {
        CLOCK_CODE_WAITING.store(true, Ordering::Release);
    }
}

/// Make `note_clock_code` the clock's sink, once per process: the first sink set stays. Every start
/// calls it (`startup::try_lock`), because no other code runs in every process that keeps a log.
pub(crate) fn connect_clock_sink() {
    let _ = meep_core::clock::set_diagnostic_sink(note_clock_code);
}

/// What becomes of the entries of a log that has no file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WithoutFile {
    /// They are lost, and counted.
    Lost,
    /// Their codes go to standard error.
    StandardError,
    /// Nothing: whoever uses the store tells of the same failure itself.
    ToldByTheUser,
}

/// The Diagnostic log of an open store.
pub struct DiagnosticLog {
    /// `None` for a store whose diagnostics are not kept.
    file: Option<InTurn<LogFile>>,
    /// Counts only while `file` is `None`.
    without_file: WithoutFile,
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
            clock,
            conn: None,
            gap: false,
            pause: None,
            renewals: 0,
        };
        if file.exists() {
            // A failure here loses nothing yet; the first entry that fails is counted.
            let _ = file.attempt(LogFile::check);
        }
        DiagnosticLog {
            file: Some(InTurn::new(file)),
            without_file: WithoutFile::Lost,
            lost: AtomicU64::new(0),
        }
    }

    /// A log that keeps nothing and counts every entry as lost: for a record store that start-up
    /// did not give out.
    pub fn not_kept() -> DiagnosticLog {
        DiagnosticLog::without_file(WithoutFile::Lost)
    }

    /// A log that writes each code to standard error and no file: for a store on a drive that fails, which is
    /// only read (DMG-02).
    pub(crate) fn on_standard_error() -> DiagnosticLog {
        DiagnosticLog::without_file(WithoutFile::StandardError)
    }

    /// A log that takes nothing and misses nothing: for the store a restore stages. What fails there fails the
    /// restore, whose one line is in the log of the store that is open afterwards.
    pub(crate) fn told_by_the_restore() -> DiagnosticLog {
        DiagnosticLog::without_file(WithoutFile::ToldByTheUser)
    }

    fn without_file(without_file: WithoutFile) -> DiagnosticLog {
        DiagnosticLog {
            file: None,
            without_file,
            lost: AtomicU64::new(0),
        }
    }

    /// The sink for `meep_core::log::write`, `write_code` and `write_count`.
    pub fn append(&self, entry: Entry) {
        self.keep(entry);
    }

    /// As `append`, saying whether the entry was kept, or has gone where this log's entries go instead.
    pub(crate) fn keep(&self, entry: Entry) -> bool {
        self.keep_waiting_clock_code();
        self.keep_entry(entry)
    }

    /// The clock's code, if one waits and this log can hold or say it. A log that does neither leaves it
    /// for one that does. The flag is cleared before the write, so a write that fails loses the
    /// code for this process, which reports once: the log then holds only the gap mark
    /// (`E-LOG-ENTRIES-LOST`), not the code.
    fn keep_waiting_clock_code(&self) {
        let takes_it = self.file.is_some() || self.without_file == WithoutFile::StandardError;
        if takes_it && CLOCK_CODE_WAITING.swap(false, Ordering::AcqRel) {
            log::write_code(
                |entry| self.keep_entry(entry),
                DiagnosticCode::CLOCK_NO_LOCAL_OFFSET,
            );
        }
    }

    fn keep_entry(&self, entry: Entry) -> bool {
        if self.file.is_none() {
            match self.without_file {
                WithoutFile::Lost => {}
                WithoutFile::StandardError => {
                    let DiagnosticEvent::Error(code) = entry.event();
                    log::last_resort(code);
                    return true;
                }
                WithoutFile::ToldByTheUser => return true,
            }
        }
        let kept = self
            .with_file(|file| file.append(entry.to_stored()))
            .is_some();
        if !kept {
            self.count_lost(1);
        }
        kept
    }

    /// Move what `boot` holds into this log, then empty it. When that cannot be done now, the boot
    /// log stays for the next start and nothing is lost. A boot log that cannot be read stays too, but
    /// nobody knows what it holds, so it is a gap like any other.
    pub fn take_boot_log(&self, boot: &BootLog) {
        let Ok(found) = boot.read() else {
            self.count_lost(1);
            // `None`, no file or a poisoned lock, is said when this log is dropped.
            let _ = self.with_file(|file| {
                file.gap = true;
                Ok(())
            });
            return;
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

    /// The entries that `query` asks for, newest first. It writes no entry. A log that turns out to be
    /// damaged is replaced, as at any other use of it, and the page is of the new one. Entries can be written
    /// while it reads; they are not on the page.
    ///
    /// # Errors
    /// `NoPage` says why there is none.
    pub fn page(&self, query: &LogQuery) -> Result<LogPage, NoPage> {
        let scan = self.pass(query.filter, PageRows::before(query.before))?;
        Ok(scan.into_page())
    }

    /// Every entry that `filter` keeps, newest first, in one pass as for a page. `add` writes each down in what
    /// becomes `WholeList::rows`, which begins empty, and empty again when the log is replaced meanwhile. The log
    /// is held while `add` runs.
    ///
    /// # Errors
    /// `NoPage` says why there is none. What was read until then is dropped.
    pub fn list<T: Default>(
        &self,
        filter: &Filter,
        add: impl FnMut(&mut T, &LogRow),
    ) -> Result<WholeList<T>, NoPage> {
        let scan = self.pass(*filter, EveryRow::<T, _>::with(add))?;
        Ok(scan.into_list())
    }

    /// Goes through the whole log in parts.
    fn pass<K: Keep>(&self, filter: Filter, kept: K) -> Result<Scan<K>, NoPage> {
        let mut scan = self.for_pass(|file| Ok(file.begin(filter, kept)))?;
        while self.for_pass(|file| file.repaired(|file| file.read_on(&mut scan)))? {}
        Ok(scan)
    }

    /// One step of `pass`. The log is free again after it.
    fn for_pass<T>(
        &self,
        step: impl FnOnce(&mut LogFile) -> Result<T, Unusable>,
    ) -> Result<T, NoPage> {
        let file = self.file.as_ref().ok_or(NoPage::NotKept)?;
        let mut file = file.lock().ok_or(NoPage::NotNow)?;
        step(&mut file).map_err(|why| match why {
            Unusable::Newer => NoPage::MadeByNewerMeep,
            Unusable::Unreadable | Unusable::Now => NoPage::NotNow,
        })
    }

    fn count_lost(&self, entries: u64) {
        self.lost.fetch_add(entries, Ordering::Relaxed);
    }

    fn with_file<T>(&self, f: impl FnOnce(&mut LogFile) -> Result<T, Unusable>) -> Option<T> {
        let mut file = self.file.as_ref()?.lock()?;
        f(&mut file).ok()
    }
}

/// `LogFile` says what it could not keep. Entries that never reached it are said here: there is no
/// file, or its lock is poisoned.
impl Drop for DiagnosticLog {
    fn drop(&mut self) {
        self.keep_waiting_clock_code();
        let unsaid = match &self.file {
            None => self.lost() > 0,
            Some(file) => file.is_poisoned(),
        };
        if unsaid {
            log::last_resort(DiagnosticCode::LOG_ENTRIES_LOST);
        }
    }
}

/// Whether the log in `dir` is `key`'s, sound on every page, and all in its one file, so that moving the
/// file moves the log. With a side file beside it, another program has it open or a stop left entries
/// there: then the answer is no. Any failure is no too. Writes nothing. Nothing is opened, and `key` is not
/// asked for, unless the name is a plain file of a log's size: a pipe or a link could block for ever.
pub(crate) fn is_whole(dir: &Path, key: impl FnOnce() -> Option<DbKey>) -> bool {
    let log = dir.join(DIAGNOSTIC_FILE);
    if !is_plain_and_small(&log) {
        return false;
    }
    let alone = SIDE_FILES.iter().all(|side| {
        let beside = dir.join([DIAGNOSTIC_FILE, side].concat());
        matches!(damaged::regular(&beside), Ok(None))
    });
    if !alone {
        return false;
    }
    let Some(key) = key() else {
        return false;
    };
    store::connect_keyed_immutable(&log, &key).is_ok_and(|conn| {
        // The next start replaces a log of an older layout (`open_or_create`); a newer Meep's is whole.
        layout(&conn).is_ok_and(|found| found >= LAYOUT) && every_page_reads(&conn).unwrap_or(false)
    })
}

/// A file itself, no link, at most `MOST_WHOLE` long. On Windows no reparse point of any kind, such as a file
/// that a cloud service keeps as a placeholder.
fn is_plain_and_small(path: &Path) -> bool {
    let Ok(Some(found)) = damaged::regular(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // winnt.h
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    found.len() <= MOST_WHOLE
}

/// A folder, or on Windows a link to one, such as a junction: no file takes its name, and it is not removed as a
/// file is.
fn stands_like_a_folder(found: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if found.file_type().is_symlink_dir() {
            return true;
        }
    }
    found.is_dir()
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
    /// A newer Meep made it: it stays as it is (LOG-02 item B).
    Newer,
    /// Anything that may pass, such as a full disk.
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
        let length = earlier.map_or(Pause::FIRST, |pause| {
            pause.length.saturating_mul(2).min(Pause::LONGEST)
        });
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
    /// How often a new log has taken the place of this one. Its numbers begin again at 1.
    renewals: u64,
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
        mut f: impl FnMut(&mut LogFile) -> Result<T, Unusable>,
    ) -> Result<T, Unusable> {
        match f(self) {
            Err(Unusable::Unreadable) => {
                self.renew()?;
                f(self)
            }
            done => done,
        }
    }

    fn append(&mut self, entry: StoredEntry) -> Result<(), Unusable> {
        let done = self.try_append(entry);
        self.gap |= done.is_err();
        done
    }

    fn try_append(&mut self, entry: StoredEntry) -> Result<(), Unusable> {
        if self.is_paused() {
            return Err(Unusable::Now);
        }
        let row = [NewRow {
            at: self.now()?,
            entry,
        }];
        self.attempt(|file| file.write(&row, Boot::No, false))
    }

    /// Write `rows` in one transaction, after a mark when entries are missing before them: from
    /// this log (`gap`) or from where the rows come from (`missing`).
    fn write(&mut self, rows: &[NewRow], from: Boot, missing: bool) -> Result<(), Unusable> {
        let marked = self.gap || missing;
        if rows.is_empty() && !marked {
            return Ok(());
        }
        let (now, pages) = (self.now()?, self.cap.pages());
        self.fold_in_if_long()?;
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
                entry: line.entry().to_stored(),
            })
            .collect();
        self.write(&rows, Boot::Moving, found.left_out > 0)?;
        crate::shred::failpoint("boot.moved").map_err(|_| Unusable::Now)?;
        boot.clear().map_err(|_| Unusable::Now)?;
        crate::shred::failpoint("boot.cleared").map_err(|_| Unusable::Now)?;
        sql::execute(self.connection()?, SETTLE_MOVING, []).map_err(|e| unusable(&e))?;
        // The lines are in the log, so a failure from here on costs nothing: the next entry meets it.
        let _ = self.back_under_the_cap();
        Ok(())
    }

    /// A full boot log takes more room at once than the cap leaves for one transaction. The pages that the oldest
    /// rows left are given back also when the write-ahead log is not long.
    fn back_under_the_cap(&mut self) -> Result<(), Unusable> {
        self.fold_in_if_long()?;
        let pages = self.cap.pages();
        prepare(self.connection()?, pages).map_err(|e| unusable(&e))
    }

    /// Fold in a write-ahead log that is over its length, without waiting. SQLite says nothing when its own
    /// folding fails, such as while another connection reads, and the file would grow with every entry. What made
    /// it long, such as a boot log's move, may have left free pages in the log too, so they are given back.
    fn fold_in_if_long(&mut self) -> Result<(), Unusable> {
        match self.dir.join(WAL_FILE).symlink_metadata() {
            Ok(found) if found.len() > MOST_WAL_BYTES => {}
            Ok(_) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(Unusable::Now),
        }
        let pages = self.cap.pages();
        let conn = self.connection()?;
        fold_in(conn)?;
        prepare(conn, pages).map_err(|e| unusable(&e))
    }

    /// Each row whose boot line may still be there.
    fn moving(&mut self) -> Result<Vec<MovingRow>, Unusable> {
        sql::query_rows(self.connection()?, SELECT_MOVING, [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|e| unusable(&e))
    }

    /// Read every page once, so that damage no entry would meet is found at a start and not only
    /// when someone needs the log. A lowered cap takes effect here too.
    fn check(&mut self) -> Result<(), Unusable> {
        if every_page_reads(self.connection()?).map_err(|e| unusable(&e))? {
            Ok(())
        } else {
            Err(Unusable::Unreadable)
        }
    }

    /// Whether there is a log to open, or what is left of one. When that cannot be told, opening it
    /// says why.
    fn exists(&self) -> bool {
        [DIAGNOSTIC_FILE, WAL_FILE]
            .iter()
            .any(|name| !matches!(self.is_there(name), Ok(false)))
    }

    /// Whether a plain file stands at `name`, without opening or following it. Anything else is never given
    /// to SQLite, because opening a pipe can wait for ever: it makes the log unreadable, and a new log takes
    /// its place. Only what stands like a folder cannot be replaced, so the log is tried again later.
    fn is_there(&self, name: &str) -> Result<bool, Unusable> {
        match self.dir.join(name).symlink_metadata() {
            Ok(found) if found.is_file() => Ok(true),
            Ok(found) if stands_like_a_folder(&found) => Err(Unusable::Now),
            Ok(_) => Err(Unusable::Unreadable),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(Unusable::Now),
        }
    }

    fn read(&mut self) -> Result<Reading, Unusable> {
        if !self.exists() {
            return Ok(Reading::default());
        }
        let rows = sql::query_rows(self.connection()?, SELECT, WHOLE_LOG, stored_row)
            .map_err(|e| unusable(&e))?;
        let mut reading = Reading::default();
        for (at, boot, stored) in rows.into_iter().rev() {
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

    fn begin<K: Keep>(&self, filter: Filter, kept: K) -> Scan<K> {
        Scan::new(filter, kept, self.renewals, self.clock.now())
    }

    /// Hands `scan` its next part, or the first one again when the log is a new one since. `false` when that was
    /// the last.
    fn read_on<K: Keep>(&mut self, scan: &mut Scan<K>) -> Result<bool, Unusable> {
        if scan.log != self.renewals {
            scan.begin_again(self.renewals, self.clock.now());
        }
        let exists = self.exists();
        if !exists && scan.next != i64::MAX {
            // Rows were still to come, and their log is gone: what was read is not the whole.
            return Err(Unusable::Now);
        }
        let has_more = exists && self.read_part(scan)?;
        // `gap`: entries were lost. `pause`: the last write failed, so lines may still wait in the boot log.
        let is_behind = self.gap || self.pause.is_some();
        if !has_more && is_behind && scan.found_nothing() {
            return Err(Unusable::Now);
        }
        Ok(has_more)
    }

    /// `false` when no row is left after this part.
    fn read_part<K: Keep>(&mut self, scan: &mut Scan<K>) -> Result<bool, Unusable> {
        let part = [scan.next, PART_ROWS];
        let mut rows = 0;
        sql::for_each_row(self.connection()?, SELECT, part, |row| {
            rows += 1;
            scan.take(row)
        })
        .map_err(|e| unusable(&e))?;
        Ok(rows == PART_ROWS)
    }

    fn now(&self) -> Result<String, Unusable> {
        stamp(self.clock.now()).ok_or(Unusable::Now)
    }

    fn connection(&mut self) -> Result<&mut Connection, Unusable> {
        let conn = match self.conn.take() {
            Some(conn) => conn,
            None => self.open_or_create()?,
        };
        Ok(self.conn.insert(conn))
    }

    /// Open the log, made when there is none.
    fn open_or_create(&self) -> Result<Connection, Unusable> {
        let has_log = self.is_there(DIAGNOSTIC_FILE);
        // SQLite opens these by itself, so all are looked at first.
        let beside = SIDE_FILES.map(|side| self.is_there(&[DIAGNOSTIC_FILE, side].concat()));
        // Before any `Unreadable`: while one name cannot be replaced, a new log would only cost the entries.
        if [&has_log]
            .into_iter()
            .chain(&beside)
            .any(|name| matches!(name, Err(Unusable::Now)))
        {
            return Err(Unusable::Now);
        }
        for side in beside {
            side?;
        }
        if !has_log? {
            // Nothing here removes a log and leaves this beside it, so a log was taken away.
            if self.is_there(WAL_FILE)? {
                return Err(Unusable::Unreadable);
            }
            self.put_new(None)?;
        }
        let conn = self.connect(DIAGNOSTIC_FILE)?;
        // Before any setting: some of them already write to the file.
        match layout(&conn).map_err(|e| unusable(&e))? {
            LAYOUT => {}
            newer if newer > LAYOUT => return Err(Unusable::Newer),
            // `put_new` gives the name only to a log with its table, so one of layout 0 lost it. One of
            // layout 1 can't take an entry.
            _ => return Err(Unusable::Unreadable),
        }
        prepare(&conn, self.cap.pages()).map_err(|e| unusable(&e))?;
        Ok(conn)
    }

    fn connect(&self, name: &str) -> Result<Connection, Unusable> {
        store::connect_keyed(&self.dir.join(name), &self.key).map_err(|e| match e {
            Error::StoreKeyRejected => Unusable::Unreadable,
            other => unusable_cause(other.cause()),
        })
    }

    /// Put a new log in the place of one nobody can read here again, with the mark that entries are
    /// missing. A stop at any point leaves either the unreadable log, found again at the next start,
    /// or the mark.
    fn renew(&mut self) -> Result<(), Unusable> {
        self.conn = None;
        self.renewals += 1;
        self.put_new(Some(&self.now()?))?;
        self.gap = false;
        Ok(())
    }

    /// Finish a new log under another name, then give it the log's name. With `gap_at` it holds the
    /// mark of a gap found at that time. A stop before the rename leaves only the staged file, which
    /// proves no loss and is made anew.
    fn put_new(&self, gap_at: Option<&str>) -> Result<(), Unusable> {
        // Whatever has the staged name goes unopened, a pipe or a link too.
        self.remove(STAGED_FILE)?;
        self.remove_side_files(STAGED_FILE)?;
        // Owner-only from its first byte, as the store is (FR-003).
        meep_durable::create_owner_only(&self.dir.join(STAGED_FILE)).map_err(|_| Unusable::Now)?;
        let staged = self.connect(STAGED_FILE)?;
        create_layout(&staged).map_err(|e| unusable(&e))?;
        if let Some(at) = gap_at {
            insert_mark(&staged, at)?;
        }
        fold_in(&staged)?;
        drop(staged);
        crate::shred::failpoint("diagnostic.staged").map_err(|_| Unusable::Now)?;
        std::fs::rename(self.dir.join(STAGED_FILE), self.dir.join(DIAGNOSTIC_FILE))
            .map_err(|_| Unusable::Now)?;
        // The old log's side files go last: left beside the new log, another key's make it unreadable,
        // which is found and said again; removed first, they could take entries with them unsaid. One
        // case stays: a stop right here, when the old log was gone and only its write-ahead log was
        // left. That one is under this key, and the next start may take it over without the mark.
        self.remove_side_files(DIAGNOSTIC_FILE)?;
        self.remove_side_files(STAGED_FILE)?;
        meep_durable::sync_dir(&self.dir).map_err(|_| Unusable::Now)
    }

    fn remove(&self, name: &str) -> Result<(), Unusable> {
        meep_durable::remove_if_present(&self.dir.join(name)).map_err(|_| Unusable::Now)
    }

    fn remove_side_files(&self, name: &str) -> Result<(), Unusable> {
        for side in SIDE_FILES {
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

/// A row's time, code and place: what a line of the boot log holds.
type MovingRow = (String, String, Option<String>);

/// Take one row that holds what `line` does out of `moving`; `false` when there is none.
fn take_one(moving: &mut Vec<MovingRow>, line: &BootLine) -> bool {
    let line_place = line.place.as_ref().map(Place::as_str);
    let same = |(at, code, place): &MovingRow| {
        *at == line.at && code == line.code.as_str() && place.as_deref() == line_place
    };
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

fn every_page_reads(conn: &Connection) -> rusqlite::Result<bool> {
    let found: String = sql::query_row(conn, "PRAGMA quick_check(1)", [], |r| r.get(0))?;
    Ok(found == "ok")
}

/// Give a new, empty file the settings it keeps and its table, on the disk at once.
fn create_layout(conn: &Connection) -> rusqlite::Result<()> {
    sql::execute_batch(conn, FLUSHED)?;
    // This has no effect after the first write.
    sql::execute_batch(conn, "PRAGMA auto_vacuum = INCREMENTAL;")?;
    sql::execute_batch(conn, "PRAGMA journal_mode = WAL;")?;
    let tx = conn.unchecked_transaction()?;
    sql::execute_batch(&tx, CREATE_TABLE)?;
    tx.commit()
}

/// The settings of a connection, and a cap that was lowered since the last start.
fn prepare(conn: &Connection, pages: i64) -> rusqlite::Result<()> {
    sql::execute_batch(conn, UNFLUSHED)?;
    sql::execute_batch(conn, "PRAGMA secure_delete = ON;")?;
    sql::execute_batch(conn, "PRAGMA wal_autocheckpoint = 32;")?;
    if page_count(conn)? > pages {
        shrink(conn, pages)?;
    }
    Ok(())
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
            entry.place,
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
            place: row.get(14)?,
        },
    ))
}

/// An entry with its number, its time and whether it came from the boot log.
type Numbered = (u64, OffsetDateTime, bool, Entry);

/// The entry in a row of `SELECT`. `None` when a member is not what this version writes.
fn numbered_entry(row: &Row<'_>) -> Option<Numbered> {
    let number: i64 = row.get(NUMBER_COLUMN).ok()?;
    let (at, from_boot_log, stored) = stored_row(row).ok()?;
    Some((
        u64::try_from(number).ok()?,
        parse_rfc3339(&at).ok()?,
        from_boot_log,
        Entry::from_stored(&stored)?,
    ))
}

fn unusable(e: &rusqlite::Error) -> Unusable {
    unusable_cause(crate::log_store::store_failed(e).cause())
}

/// Damage is told from everything else by SQLite's primary result code (sqlite.org/rescode.html): a
/// page that does not decrypt is corrupt, and a first page that does not is no database. A generic
/// error is not among them, because this log is deleted for what is.
fn unusable_cause(cause: Cause) -> Unusable {
    const SQLITE_CORRUPT: i32 = 11;
    const SQLITE_NOTADB: i32 = 26;
    match cause {
        Cause::Sqlite(code) | Cause::SqliteAt { code, .. }
            if [SQLITE_CORRUPT, SQLITE_NOTADB].contains(&(code & 0xff)) =>
        {
            Unusable::Unreadable
        }
        _ => Unusable::Now,
    }
}

#[cfg(test)]
mod tests;
