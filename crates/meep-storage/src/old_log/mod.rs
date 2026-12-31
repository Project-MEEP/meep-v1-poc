//! The old, unverified change logs a store keeps from rescue restores (spec 002 T105; FR-031, FOUND-03;
//! data-model.md `unverified_log_import` and `unverified_log_archive`). They are data, never history: nothing
//! here checks, corrects or interprets an entry, and the live chain never links to one.
//!
//! Exactly the stores of `store::FORMAT_VERSION_WITH_OLD_LOG` have the two tables. Every later owner backup
//! carries them along, so a table that does not read is an error, never an empty archive. An import that is gone is
//! told as unknown (owner, 2026-12-31).

use crate::log_store::store_failed;
use crate::sql;
use data_encoding::HEXLOWER;
use meep_core::errors::Error;
use meep_core::rescue::{KeptArchive, OldArchive, OldEntry, OldImport};
use rusqlite::{Connection, Row, types::ValueRef};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Writing them is only for the restore of a rescue backup, which does not exist yet (T105). Until then no
/// program but a test has it.
#[cfg(feature = "failpoints")]
pub(crate) mod write;

pub(crate) const IMPORTS: &str =
    "SELECT id, source_as_of, imported_at, read_to_end, too_large, entry_count
    FROM unverified_log_import NOT INDEXED ORDER BY id";

pub(crate) const ENTRIES: &str =
    "SELECT id, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash,
    source_as_of, imported_at, actor, outcome, import_id
    FROM unverified_log_archive NOT INDEXED ORDER BY id";

/// One row of `unverified_log_archive`: the import it came with, when that reads, and the entry.
pub(crate) type ArchivedRow = (Option<i64>, OldEntry);

/// Everything both tables hold, in one read; `BackupTooLarge` once it passes `limit` bytes as JSON, and it is
/// not read past that.
pub(crate) fn read(conn: &Connection, limit: u64) -> Result<KeptArchive, Error> {
    let mut room = Room { left: limit };
    let imports = rows(conn, IMPORTS, import_in, &mut room)?;
    let entries = rows(conn, ENTRIES, archived_in, &mut room)?;
    let Gathered { mut archive, sound } = gather(
        imports.into_iter().collect(),
        entries.into_iter().map(|(_, row)| row),
    );
    if archive.imports.is_empty() {
        // There was at least one, and a store cannot be restored to keep none.
        archive.imports.push(OldImport::unknown(0));
    }
    Ok(KeptArchive {
        archive,
        read_to_end: sound,
    })
}

/// Each row `statement` gives, with its id.
fn rows<T: Json>(
    conn: &Connection,
    statement: &'static str,
    read: fn(&Row<'_>) -> rusqlite::Result<T>,
    room: &mut Room,
) -> Result<Vec<(i64, T)>, Error> {
    let mut out_of_room = false;
    let rows = sql::query_rows(conn, statement, [], |row| {
        let found = read(row)?;
        if !room.take(&found) {
            out_of_room = true;
            // Any error ends the read; this one is never read.
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok((row.get(0)?, found))
    });
    if out_of_room {
        return Err(Error::BackupTooLarge { records_fit: false });
    }
    rows.map_err(|e| store_failed(&e))
}

/// The rows of both tables, put together.
pub(crate) struct Gathered {
    pub(crate) archive: OldArchive,
    /// `false` when an import is not there, or says what cannot be. One of which nothing is known then stands in
    /// its place, with its entries; imports that are gone side by side and that no entry names have one together.
    /// A lost last import that no entry names is not noticed.
    pub(crate) sound: bool,
}

/// Put each entry under its import, oldest import first; entries keep their order.
pub(crate) fn gather(
    imports: BTreeMap<i64, OldImport>,
    rows: impl IntoIterator<Item = ArchivedRow>,
) -> Gathered {
    let mut by_import: BTreeMap<Option<i64>, (Option<OldImport>, Vec<OldEntry>)> = imports
        .into_iter()
        .map(|(id, import)| (Some(id), (Some(import), Vec::new())))
        .collect();
    for (import_id, entry) in rows {
        by_import.entry(import_id).or_default().1.push(entry);
    }
    let mut archive = OldArchive::default();
    // `write` numbers at least one import, from 1 on.
    let mut sound = !by_import.is_empty();
    let mut next = Some(1);
    for (id, (import, entries)) in by_import {
        if id.is_some() && id != next {
            sound = false;
            archive.imports.push(OldImport::unknown(0));
        }
        next = id.map_or(next, |id| id.checked_add(1));
        let held = u64::try_from(entries.len()).unwrap_or(u64::MAX);
        let known = import
            .map(|import| OldImport { held, ..import })
            .filter(OldImport::is_sound);
        sound &= known.is_some();
        let import = known.unwrap_or_else(|| OldImport::unknown(held));
        archive.imports.push(import);
        archive.entries.extend(entries);
    }
    Gathered { archive, sound }
}

/// A row of `IMPORTS`. How many entries it holds is counted by `gather`.
pub(crate) fn import_in(row: &Row<'_>) -> rusqlite::Result<OldImport> {
    let count: Option<i64> = row.get(5)?;
    let entry_count = count
        .map(|n| u64::try_from(n).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(5, n)))
        .transpose()?;
    Ok(OldImport {
        source_as_of: row.get(1)?,
        imported_at: row.get(2)?,
        read_to_end: flag(row, 3)?,
        too_large: flag(row, 4)?,
        entry_count,
        held: 0,
    })
}

fn flag(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<bool>> {
    match row.get::<_, Option<i64>>(column)? {
        None => Ok(None),
        Some(0) => Ok(Some(false)),
        Some(1) => Ok(Some(true)),
        Some(n) => Err(rusqlite::Error::IntegralValueOutOfRange(column, n)),
    }
}

/// A row of `ENTRIES`.
pub(crate) fn archived_in(row: &Row<'_>) -> rusqlite::Result<ArchivedRow> {
    let import_id = row.get_ref(12)?.as_i64().ok();
    let entry = OldEntry {
        source_as_of: Some(found(row, 8)?),
        imported_at: Some(found(row, 9)?),
        actor: Some(found(row, 10)?),
        outcome: Some(found(row, 11)?),
        ..common(row)?
    };
    Ok((import_id, entry))
}

/// The seven values every old entry has, from columns 1 to 7.
pub(crate) fn common(row: &Row<'_>) -> rusqlite::Result<OldEntry> {
    Ok(OldEntry {
        seq: found(row, 1)?,
        ts: found(row, 2)?,
        record_id: found(row, 3)?,
        kind: found(row, 4)?,
        details: found(row, 5)?,
        stored_prev_hash: found(row, 6)?,
        stored_hash: found(row, 7)?,
        actor: None,
        outcome: None,
        source_as_of: None,
        imported_at: None,
    })
}

/// A stored value as JSON, with nothing lost: bytes that are no text are given in hexadecimal, and an infinite
/// number, which JSON lacks, by its name. SQLite itself gives a real number that is none as null.
pub(crate) fn found(row: &Row<'_>, column: usize) -> rusqlite::Result<Value> {
    Ok(match row.get_ref(column)? {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => Value::from(n),
        ValueRef::Real(n) if n.is_infinite() => json!({ "real": n.to_string() }),
        ValueRef::Real(n) => Value::from(n),
        ValueRef::Text(bytes) => {
            std::str::from_utf8(bytes).map_or_else(|_| hex(bytes), Value::from)
        }
        ValueRef::Blob(bytes) => hex(bytes),
    })
}

fn hex(bytes: &[u8]) -> Value {
    json!({ "hex": HEXLOWER.encode(bytes) })
}

/// A row that takes room in a backup.
pub(crate) trait Json {
    fn json(&self) -> serde_json::Result<Vec<u8>>;
}

impl Json for OldEntry {
    fn json(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(self)
    }
}

impl Json for ArchivedRow {
    fn json(&self) -> serde_json::Result<Vec<u8>> {
        self.1.json()
    }
}

impl Json for OldImport {
    fn json(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(self)
    }
}

/// How many bytes of JSON may still be read.
pub(crate) struct Room {
    pub(crate) left: u64,
}

impl Room {
    /// Take the room `row` needs; `false` when there is not enough.
    pub(crate) fn take(&mut self, row: &impl Json) -> bool {
        let size = row
            .json()
            .ok()
            .and_then(|json| u64::try_from(json.len()).ok());
        let left = size.and_then(|size| self.left.checked_sub(size));
        self.left = left.unwrap_or(0);
        left.is_some()
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    const EVERY_TYPE: &str =
        "SELECT NULL, -7, 'text', x'00ff', CAST(x'41ff' AS TEXT), 1.5, 9e999, -9e999";

    /// Breaks: text that is no UTF-8 or a blob turned into an empty or a replaced text; an infinite number turned
    /// into null.
    #[test]
    fn a_stored_value_of_any_type_is_kept() {
        let db = Connection::open_in_memory().unwrap();
        let values = sql::query_row(&db, EVERY_TYPE, [], |r| {
            (0..8).map(|column| found(r, column)).collect()
        });
        let values: Vec<Value> = values.unwrap();
        assert_eq!(
            json!(values),
            json!([null, -7, "text", {"hex": "00ff"}, {"hex": "41ff"}, 1.5, {"real": "inf"}, {"real": "-inf"}])
        );
    }
}
