//! Making the two tables of the old log in a restore's staged store, once, in the restore's own transaction.

use crate::log_store::store_failed;
use crate::sql;
use data_encoding::HEXLOWER;
use meep_core::errors::Error;
use meep_core::rescue::{OldArchive, OldEntry, OldImport};
use rusqlite::types::Value as Stored;
use rusqlite::{Transaction, params};
use serde_json::Value;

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

/// Make both tables in `tx`, fill them with `archive` and close them to every later change. An archive of no
/// import, or one that contradicts itself, or a value that is no stored value, is `BackupDamaged`; nothing is kept unless the caller
/// commits.
pub(crate) fn write(tx: &Transaction<'_>, archive: &OldArchive) -> Result<(), Error> {
    if archive.imports.is_empty() || !archive.is_sound() {
        return Err(Error::BackupDamaged);
    }
    sql::execute_batch(tx, CREATE_TABLES).map_err(|e| store_failed(&e))?;
    let mut entries = archive.entries.iter();
    for (import_id, import) in (1i64..).zip(&archive.imports) {
        write_import(tx, import_id, import)?;
        for _ in 0..import.held {
            let entry = entries.next().ok_or(Error::BackupDamaged)?;
            write_entry(tx, import_id, entry)?;
        }
    }
    sql::execute_batch(tx, CLOSE_TABLES).map_err(|e| store_failed(&e))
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
    let absent = Value::Null;
    let or_null = |value: &'_ Option<Value>| stored(value.as_ref().unwrap_or(&absent));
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
            or_null(&entry.actor)?,
            or_null(&entry.outcome)?,
            or_null(&entry.source_as_of)?,
            or_null(&entry.imported_at)?
        ],
    )
    .map_err(|e| store_failed(&e))?;
    Ok(())
}

/// The value `old_log::found` gave as `value`. Text that is no UTF-8 comes back as bytes, because both are given
/// in hexadecimal.
fn stored(value: &Value) -> Result<Stored, Error> {
    let stored = match value {
        Value::Null => Some(Stored::Null),
        Value::String(text) => Some(Stored::Text(text.clone())),
        Value::Number(n) if n.is_f64() => n.as_f64().map(Stored::Real),
        Value::Number(n) => n.as_i64().map(Stored::Integer),
        Value::Object(members) if members.len() == 1 => {
            let member = |name: &str| members.get(name).and_then(Value::as_str);
            match (member("hex"), member("real")) {
                (Some(hex), _) => HEXLOWER.decode(hex.as_bytes()).ok().map(Stored::Blob),
                (_, Some("inf")) => Some(Stored::Real(f64::INFINITY)),
                (_, Some("-inf")) => Some(Stored::Real(f64::NEG_INFINITY)),
                _ => None,
            }
        }
        Value::Object(_) | Value::Array(_) | Value::Bool(_) => None,
    };
    stored.ok_or(Error::BackupDamaged)
}
