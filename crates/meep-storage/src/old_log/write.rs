//! Making the two tables of the old log in a restore's staged store, once, in the restore's own transaction.

use crate::log_store::store_failed;
use crate::old_log::{RowSums, WrittenHistory};
use crate::shred;
use crate::sql;
use data_encoding::HEXLOWER;
use meep_core::errors::Error;
use meep_core::rescue::{OldEntry, OldImport};
use meep_core::restore::OldHistorySink;
use rusqlite::types::Null;
use rusqlite::{ToSql, Transaction, params};
use serde_json::Value;
use std::cell::{RefCell, RefMut};
use time::OffsetDateTime;

/// What was found in an old log can be of any type, so its columns are `ANY`, which converts nothing in a
/// `STRICT` table. The error text is fixed and content-free (LOG-01).
const CREATE_TABLES: &str = "CREATE TABLE unverified_log_import (
    id INTEGER PRIMARY KEY,
    source_as_of TEXT,
    imported_at TEXT,
    read_to_end INTEGER CHECK (read_to_end IN (0, 1)),
    too_large INTEGER CHECK (too_large IN (0, 1)),
    entry_count INTEGER CHECK (entry_count >= 0)
) STRICT;
CREATE TABLE unverified_log_archive (
    id INTEGER PRIMARY KEY,
    import_id INTEGER NOT NULL REFERENCES unverified_log_import (id),
    seq ANY,
    ts ANY,
    record_id ANY,
    kind ANY,
    details ANY,
    stored_prev_hash ANY,
    stored_hash ANY,
    actor ANY,
    outcome ANY,
    source_as_of ANY,
    imported_at ANY
) STRICT;
CREATE TRIGGER unverified_log_import_no_update BEFORE UPDATE ON unverified_log_import
BEGIN
    SELECT RAISE(ABORT, 'unverified_log_import is read-only');
END;
CREATE TRIGGER unverified_log_import_no_delete BEFORE DELETE ON unverified_log_import
BEGIN
    SELECT RAISE(ABORT, 'unverified_log_import is read-only');
END;
CREATE TRIGGER unverified_log_archive_no_update BEFORE UPDATE ON unverified_log_archive
BEGIN
    SELECT RAISE(ABORT, 'unverified_log_archive is read-only');
END;
CREATE TRIGGER unverified_log_archive_no_delete BEFORE DELETE ON unverified_log_archive
BEGIN
    SELECT RAISE(ABORT, 'unverified_log_archive is read-only');
END;";

/// After the last row. `INSERT OR REPLACE` is an insert to a trigger, and runs no delete trigger here.
const CLOSE_TABLES: &str =
    "CREATE TRIGGER unverified_log_import_no_insert BEFORE INSERT ON unverified_log_import
BEGIN
    SELECT RAISE(ABORT, 'unverified_log_import is read-only');
END;
CREATE TRIGGER unverified_log_archive_no_insert BEFORE INSERT ON unverified_log_archive
BEGIN
    SELECT RAISE(ABORT, 'unverified_log_archive is read-only');
END;";

const INSERT_IMPORT: &str = "INSERT INTO unverified_log_import
    (id, source_as_of, imported_at, read_to_end, too_large, entry_count)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6)";

/// The ids follow the order of the inserts, which is the order found.
const INSERT_ENTRY: &str = "INSERT INTO unverified_log_archive
    (import_id, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash, actor, outcome,
    source_as_of, imported_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)";

/// The old history of one restore on its way into the two tables, one row at a time.
pub(crate) struct Writer<'t> {
    tx: &'t Transaction<'t>,
    imported_at: OffsetDateTime,
    /// `None` for a store that has no place for old history.
    written: Option<RefCell<WrittenHistory>>,
}

impl<'t> Writer<'t> {
    /// Make both tables in `tx` when `keeps_old_history`. An import may then come after its own entries: the rows
    /// have to agree only when `tx` commits.
    pub(crate) fn begin(
        tx: &'t Transaction<'t>,
        imported_at: OffsetDateTime,
        keeps_old_history: bool,
    ) -> Result<Writer<'t>, Error> {
        if keeps_old_history {
            sql::execute_batch(tx, "PRAGMA defer_foreign_keys = ON;")
                .map_err(|e| store_failed(&e))?;
            sql::execute_batch(tx, CREATE_TABLES).map_err(|e| store_failed(&e))?;
        }
        let nothing = || WrittenHistory {
            imports: 0,
            sums: RowSums::default(),
        };
        Ok(Writer {
            tx,
            imported_at,
            written: keeps_old_history.then(|| RefCell::new(nothing())),
        })
    }

    /// The preview saw no old history when there is no place for it, so the file is another one.
    fn written(&self) -> Result<RefMut<'_, WrittenHistory>, Error> {
        let written = self.written.as_ref().ok_or(Error::RestoreBackupChanged)?;
        Ok(written.borrow_mut())
    }

    /// Close both tables to every later change. No import at all is `BackupDamaged`: no backup could carry that.
    pub(crate) fn finish(self) -> Result<Option<WrittenHistory>, Error> {
        let Some(written) = self.written.map(RefCell::into_inner) else {
            return Ok(None);
        };
        if written.imports == 0 {
            return Err(Error::BackupDamaged);
        }
        shred::failpoint("restore.staged.history_filled")?;
        sql::execute_batch(self.tx, CLOSE_TABLES).map_err(|e| store_failed(&e))?;
        Ok(Some(written))
    }
}

impl OldHistorySink for Writer<'_> {
    fn imported_at(&self) -> OffsetDateTime {
        self.imported_at
    }

    fn import(&self, import: &OldImport) -> Result<(), Error> {
        let mut written = self.written()?;
        if written.imports == 0 {
            shred::failpoint("restore.staged.records_filled")?;
        }
        written.imports = written.imports.checked_add(1).ok_or(Error::BackupDamaged)?;
        let id = i64::from(written.imports);
        written
            .sums
            .import(id, import)
            .map_err(|_| Error::BackupDamaged)?;
        write_import(self.tx, id, import)
    }

    fn entry(&self, import: u64, entry: OldEntry) -> Result<(), Error> {
        let import = i64::try_from(import).map_err(|_| Error::BackupDamaged)?;
        let null = |value: Option<Value>| Some(value.unwrap_or(Value::Null));
        // As the table gives them back: what an entry never said is null there.
        let entry = OldEntry {
            actor: null(entry.actor),
            outcome: null(entry.outcome),
            source_as_of: null(entry.source_as_of),
            imported_at: null(entry.imported_at),
            ..entry
        };
        let mut written = self.written()?;
        written
            .sums
            .entry(import, &entry)
            .map_err(|_| Error::BackupDamaged)?;
        #[cfg(feature = "failpoints")]
        let entry = tampered(entry);
        write_entry(self.tx, import, &entry)
    }
}

/// The test-only tamper seam of the old history, as `restore.sink.tamper` is the records': the entry is stored
/// other than it was given.
#[cfg(feature = "failpoints")]
fn tampered(mut entry: OldEntry) -> OldEntry {
    if meep_core::failpoint!("restore.old_history.tamper").is_err() {
        entry.kind = Value::from("tampered");
    }
    entry
}

fn write_import(tx: &Transaction<'_>, id: i64, import: &OldImport) -> Result<(), Error> {
    let entry_count = import.entry_count.map(i64::try_from).transpose();
    let entry_count = entry_count.map_err(|_| Error::BackupDamaged)?;
    sql::execute(
        tx,
        INSERT_IMPORT,
        params![
            id,
            import.source_as_of,
            import.imported_at,
            import.read_to_end,
            import.too_large,
            entry_count
        ],
    )
    .map_err(|e| store_failed(&e))?;
    Ok(())
}

fn write_entry(tx: &Transaction<'_>, import_id: i64, entry: &OldEntry) -> Result<(), Error> {
    sql::execute(
        tx,
        INSERT_ENTRY,
        params![
            import_id,
            stored(&entry.seq)?,
            stored(&entry.ts)?,
            stored(&entry.record_id)?,
            stored(&entry.kind)?,
            stored(&entry.details)?,
            stored(&entry.stored_prev_hash)?,
            stored(&entry.stored_hash)?,
            stored_or_null(entry.actor.as_ref())?,
            stored_or_null(entry.outcome.as_ref())?,
            stored_or_null(entry.source_as_of.as_ref())?,
            stored_or_null(entry.imported_at.as_ref())?
        ],
    )
    .map_err(|e| store_failed(&e))?;
    Ok(())
}

/// A value for its column. A text is not copied for it: SQLite makes its own copy.
type Stored<'v> = Box<dyn ToSql + 'v>;

fn boxed<'v>(value: impl ToSql + 'v) -> Stored<'v> {
    Box::new(value)
}

fn stored_or_null(value: Option<&Value>) -> Result<Stored<'_>, Error> {
    value.map_or_else(|| Ok(boxed(Null)), stored)
}

/// The value `old_log::found` gave as `value`. Text that is no UTF-8 comes back as bytes, because both are given
/// in hexadecimal.
fn stored(value: &Value) -> Result<Stored<'_>, Error> {
    let stored = match value {
        Value::Null => Some(boxed(Null)),
        Value::String(text) => Some(boxed(text.as_str())),
        Value::Number(n) if n.is_f64() => n.as_f64().map(boxed),
        Value::Number(n) => n.as_i64().map(boxed),
        Value::Object(members) if members.len() == 1 => {
            let member = |name: &str| members.get(name).and_then(Value::as_str);
            match (member("hex"), member("real")) {
                (Some(hex), _) => HEXLOWER.decode(hex.as_bytes()).ok().map(boxed),
                (_, Some("inf")) => Some(boxed(f64::INFINITY)),
                (_, Some("-inf")) => Some(boxed(f64::NEG_INFINITY)),
                _ => None,
            }
        }
        Value::Object(_) | Value::Array(_) | Value::Bool(_) => None,
    };
    stored.ok_or(Error::BackupDamaged)
}
