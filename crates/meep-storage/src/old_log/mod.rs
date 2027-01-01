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
use meep_core::detail::{DetailKey, DetailValue};
use meep_core::errors::Error;
use meep_core::rescue::{KeptArchive, OldArchive, OldEntry, OldImport};
use rusqlite::{Connection, OptionalExtension, Row, types::ValueRef};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io;

pub(crate) mod write;

pub(crate) const IMPORTS: &str =
    "SELECT id, source_as_of, imported_at, read_to_end, too_large, entry_count
    FROM unverified_log_import NOT INDEXED ORDER BY id";

pub(crate) const ENTRIES: &str =
    "SELECT id, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash,
    source_as_of, imported_at, actor, outcome, import_id
    FROM unverified_log_archive NOT INDEXED ORDER BY id";

/// The entry of the restore that made the store: `Records::restore_backup` writes it after the genesis entry.
const RESTORE_DETAILS: &str = "SELECT details FROM change_log
    WHERE seq = 1 AND kind IN ('restored_from_backup', 'restored_from_rescue_backup')";

/// How many imports the store's own change log says it was made with; `None` when it does not say.
pub(crate) fn import_count(conn: &Connection) -> Result<Option<u32>, Error> {
    let details: Option<Option<String>> = sql::query_row(conn, RESTORE_DETAILS, [], |row| {
        Ok(row.get_ref(0)?.as_str().ok().map(str::to_owned))
    })
    .optional()
    .map_err(|e| store_failed(&e))?;
    let details: Option<Value> = details
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok());
    let stored = details
        .as_ref()
        .and_then(|details| details.get(DetailKey::ImportCount.as_str())?.as_str());
    match stored.map(|text| DetailValue::from_stored(DetailKey::ImportCount, text)) {
        Some(Ok(DetailValue::ImportCount(count))) => Ok(Some(count)),
        _ => Ok(None),
    }
}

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
        import_count(conn)?,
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
    pub(crate) sound: bool,
}

/// Put each entry under its import, oldest import first; entries keep their order. `count` is how many imports
/// there were; without it, a lost last import that no entry names is not noticed.
pub(crate) fn gather(
    imports: BTreeMap<i64, OldImport>,
    rows: impl IntoIterator<Item = ArchivedRow>,
    count: Option<u32>,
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
    if count.is_some_and(|count| next.is_some_and(|next| next <= i64::from(count))) {
        sound = false;
        archive.imports.push(OldImport::unknown(0));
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
    /// Write it as JSON. It is never held as JSON, because one row can be very large.
    fn write_json(&self, to: &mut dyn io::Write) -> serde_json::Result<()>;
}

impl Json for OldEntry {
    fn write_json(&self, to: &mut dyn io::Write) -> serde_json::Result<()> {
        serde_json::to_writer(to, self)
    }
}

impl Json for ArchivedRow {
    fn write_json(&self, to: &mut dyn io::Write) -> serde_json::Result<()> {
        self.1.write_json(to)
    }
}

impl Json for OldImport {
    fn write_json(&self, to: &mut dyn io::Write) -> serde_json::Result<()> {
        serde_json::to_writer(to, self)
    }
}

/// How many bytes of JSON may still be read.
pub(crate) struct Room {
    pub(crate) left: u64,
}

impl Room {
    /// Take the room `row` needs; `false` when there is not enough.
    pub(crate) fn take(&mut self, row: &impl Json) -> bool {
        row.write_json(self).is_ok()
    }
}

/// What is written takes its room. Once something does not fit, none is left.
impl io::Write for Room {
    fn write(&mut self, json: &[u8]) -> io::Result<usize> {
        let size = u64::try_from(json.len()).ok();
        let left = size.and_then(|size| self.left.checked_sub(size));
        self.left = left.unwrap_or(0);
        left.map(|_| json.len())
            .ok_or_else(|| io::ErrorKind::StorageFull.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The rows of both tables, each table reduced to one SHA-256 over its rows in the order of their ids. Equal
/// sums mean equal rows.
#[derive(Clone, Default)]
pub(crate) struct RowSums {
    imports: Sha256,
    entries: Sha256,
}

impl RowSums {
    /// Of the store as it is, read one row at a time.
    fn read(conn: &Connection) -> Result<RowSums, Error> {
        let mut sums = RowSums::default();
        let json = |_| rusqlite::Error::InvalidQuery;
        let rows = |statement, take: &mut dyn FnMut(&Row<'_>) -> rusqlite::Result<()>| {
            sql::query_rows(conn, statement, [], take).map_err(|e| store_failed(&e))
        };
        rows(IMPORTS, &mut |row| {
            sums.import(row.get(0)?, &import_in(row)?).map_err(json)
        })?;
        rows(ENTRIES, &mut |row| {
            let (import, entry) = archived_in(row)?;
            sums.entry(import.unwrap_or(0), &entry).map_err(json)
        })?;
        Ok(sums)
    }

    fn import(&mut self, id: i64, import: &OldImport) -> serde_json::Result<()> {
        // `held` is no column.
        let stored = OldImport {
            held: 0,
            ..import.clone()
        };
        add(&mut self.imports, id, &stored)
    }

    fn entry(&mut self, import: i64, entry: &OldEntry) -> serde_json::Result<()> {
        add(&mut self.entries, import, entry)
    }
}

/// Adds to a sum what is written.
struct Summed<'s>(&'s mut Sha256);

impl io::Write for Summed<'_> {
    fn write(&mut self, json: &[u8]) -> io::Result<usize> {
        self.0.update(json);
        Ok(json.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn add(sum: &mut Sha256, id: i64, row: &impl Json) -> serde_json::Result<()> {
    sum.update(id.to_be_bytes());
    row.write_json(&mut Summed(sum))?;
    // JSON as written has no line break of its own.
    sum.update(b"\n");
    Ok(())
}

/// The old history a restore wrote, to be found again in its store.
pub struct WrittenHistory {
    imports: u32,
    sums: RowSums,
}

impl WrittenHistory {
    pub(crate) fn imports(&self) -> u32 {
        self.imports
    }

    /// Whether `conn` holds exactly these rows (build criterion R7).
    pub(crate) fn is_in(&self, conn: &Connection) -> Result<bool, Error> {
        let (written, found) = (self.sums.clone(), RowSums::read(conn)?);
        Ok(written.imports.finalize() == found.imports.finalize()
            && written.entries.finalize() == found.entries.finalize())
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use meep_core::rescue::OLD_ROW_LIMIT;

    const LENGTH_OF_ZEROS: &str = "SELECT length(zeroblob(?1))";

    /// A backup's check counts on it (`OLD_ROW_LIMIT`). SQLite only notes the length of such zeros, so this needs no
    /// gigabyte.
    #[test]
    fn a_row_can_be_as_large_as_a_backup_check_allows() {
        let db = Connection::open_in_memory().unwrap();
        let length = |bytes: u64| {
            let bytes = i64::try_from(bytes).unwrap();
            sql::query_row(&db, LENGTH_OF_ZEROS, [bytes], |row| row.get::<_, i64>(0))
        };
        // A header of at most ten bytes a column and the number of the import take less than 1,000.
        assert!(length(OLD_ROW_LIMIT + 1_000).is_ok());
        assert!(length(OLD_ROW_LIMIT + 1_001).is_err());
    }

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
