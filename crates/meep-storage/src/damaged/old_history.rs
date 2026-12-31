//! T105, FR-031. The old change log of a damaged store, and an archive an earlier rescue restore left, read
//! as found: gaps, duplicates and unreadable details stay as they are, and nothing is checked or repaired.
//! Damage in the history never stops the rescue of the records; what cannot be read is said by
//! `read_to_end`, and a history too large to hold is not held at all.
use super::classify::copy_result;
use crate::{log_store::store_failed, sql, store};
use data_encoding::HEXLOWER;
use meep_core::errors::Error;
use meep_core::rescue::{OldEntries, OldEntry, OldHistory};
use rusqlite::{Connection, Row, types::ValueRef};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const TABLE_EXISTS: &str =
    "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)";

/// Every column, the generated ones too, which `table_info` keeps to itself.
const COLUMNS: &str = "SELECT name FROM pragma_table_xinfo(?1)";

/// One table of old entries, in each shape it may have. The first whose columns are all there is read.
struct Table {
    name: &'static str,
    shapes: &'static [Shape],
}

/// Both statements give the row id, the seven members every entry has, and those only this shape has; the second
/// walks from the other end, for the rows past a damaged page.
struct Shape {
    columns: &'static [&'static str],
    forward: &'static str,
    backward: &'static str,
    entry: fn(&Row<'_>) -> rusqlite::Result<OldEntry>,
}

const LIVE: Table = Table {
    name: "change_log",
    shapes: &[Shape {
        columns: &[
            "seq",
            "ts",
            "record_alias",
            "kind",
            "details",
            "prev_hash",
            "hash",
            "actor",
            "outcome",
        ],
        forward:
            "SELECT rowid, seq, ts, record_alias, kind, details, prev_hash, hash, actor, outcome
            FROM change_log NOT INDEXED ORDER BY rowid",
        backward:
            "SELECT rowid, seq, ts, record_alias, kind, details, prev_hash, hash, actor, outcome
            FROM change_log NOT INDEXED ORDER BY rowid DESC",
        entry: |row| {
            Ok(OldEntry {
                actor: Some(found(row, 8)?),
                outcome: Some(found(row, 9)?),
                ..common(row)?
            })
        },
    }],
};

/// data-model.md `unverified_log_archive`; absent unless a rescue restore happened.
const ARCHIVED: Table = Table {
    name: "unverified_log_archive",
    shapes: &[ARCHIVED_WITH_WHO, ARCHIVED_WITHOUT_WHO],
};

const ARCHIVED_WITH_WHO: Shape = Shape {
    columns: &[
        "seq",
        "ts",
        "record_id",
        "kind",
        "details",
        "stored_prev_hash",
        "stored_hash",
        "source_as_of",
        "imported_at",
        "actor",
        "outcome",
    ],
    forward: "SELECT rowid, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash,
        source_as_of, imported_at, actor, outcome
        FROM unverified_log_archive NOT INDEXED ORDER BY rowid",
    backward: "SELECT rowid, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash,
        source_as_of, imported_at, actor, outcome
        FROM unverified_log_archive NOT INDEXED ORDER BY rowid DESC",
    entry: |row| {
        Ok(OldEntry {
            actor: Some(found(row, 10)?),
            outcome: Some(found(row, 11)?),
            ..(ARCHIVED_WITHOUT_WHO.entry)(row)?
        })
    },
};

/// An archive that keeps neither who nor how it ended: both are left out, never guessed.
const ARCHIVED_WITHOUT_WHO: Shape = Shape {
    columns: &[
        "seq",
        "ts",
        "record_id",
        "kind",
        "details",
        "stored_prev_hash",
        "stored_hash",
        "source_as_of",
        "imported_at",
    ],
    forward: "SELECT rowid, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash,
        source_as_of, imported_at FROM unverified_log_archive NOT INDEXED ORDER BY rowid",
    backward: "SELECT rowid, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash,
        source_as_of, imported_at FROM unverified_log_archive NOT INDEXED ORDER BY rowid DESC",
    entry: |row| {
        Ok(OldEntry {
            source_as_of: Some(found(row, 8)?),
            imported_at: Some(found(row, 9)?),
            ..common(row)?
        })
    },
};

/// Everything readable of both, or `TooLarge` once it passes `limit` bytes as JSON; it is not read past
/// that. `open` gives a fresh connection to the working copy each time, because a failed page can spoil later
/// reads on the same one. A failure of the machine is an error, never a gap.
pub(super) fn read(
    open: impl Fn() -> Result<store::Store, Error>,
    limit: u64,
) -> Result<OldHistory, Error> {
    let mut room = Room { left: limit };
    // A store without its live log has lost it; one without the archive never had one.
    let live = match read_table(&open, &LIVE, &mut room)? {
        Found::Rows { entries, whole } => (entries, whole),
        Found::NoTable => (Vec::new(), false),
        Found::TooLarge => return Ok(OldHistory::TooLarge),
    };
    let archived = match read_table(&open, &ARCHIVED, &mut room)? {
        Found::Rows { entries, whole } => (entries, whole),
        Found::NoTable => (Vec::new(), true),
        Found::TooLarge => return Ok(OldHistory::TooLarge),
    };
    Ok(OldHistory::Read(OldEntries {
        read_to_end: live.1 && archived.1,
        entries: live.0,
        earlier_archive: archived.0,
    }))
}

/// What one table gave.
enum Found {
    Rows { entries: Vec<OldEntry>, whole: bool },
    NoTable,
    TooLarge,
}

impl Found {
    /// The table is there, but nothing of it reads.
    const LOST: Found = Found::Rows {
        entries: Vec::new(),
        whole: false,
    };
}

/// How many bytes of JSON may still be read.
struct Room {
    left: u64,
}

impl Room {
    /// Take the room `entry` needs; `false` when there is not enough.
    fn take(&mut self, entry: &OldEntry) -> bool {
        let json = serde_json::to_vec(entry).ok();
        let size = json.and_then(|json| u64::try_from(json.len()).ok());
        let left = size.and_then(|size| self.left.checked_sub(size));
        self.left = left.unwrap_or(0);
        left.is_some()
    }
}

/// How a walk through a table ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Walk {
    End,
    /// At the end, but a row id came twice, as a corrupt tree gives it, and only its first row is kept.
    Repeated,
    /// At damage; the rows before it are kept.
    Damage,
    OutOfRoom,
}

fn read_table(
    open: &impl Fn() -> Result<store::Store, Error>,
    table: &Table,
    room: &mut Room,
) -> Result<Found, Error> {
    let Some(copy) = copy_result(open())? else {
        return Ok(Found::LOST);
    };
    let exists = sql::query_row(copy.conn(), TABLE_EXISTS, [table.name], |r| {
        r.get::<_, bool>(0)
    });
    match copy_result(exists.map_err(|e| store_failed(&e)))? {
        Some(true) => {}
        Some(false) => return Ok(Found::NoTable),
        None => return Ok(Found::LOST),
    }
    // Asked first, so a changed table is damage and not an SQL error.
    let Some((shape, all_columns)) = shape_of(copy.conn(), table)? else {
        return Ok(Found::LOST);
    };
    let mut rows = BTreeMap::new();
    let mut walked = walk(copy.conn(), shape.forward, shape.entry, &mut rows, room)?;
    let whole = all_columns && walked == Walk::End;
    if walked == Walk::Damage
        && let Some(copy) = copy_result(open())?
    {
        walked = walk(copy.conn(), shape.backward, shape.entry, &mut rows, room)?;
    }
    if walked == Walk::OutOfRoom {
        return Ok(Found::TooLarge);
    }
    Ok(Found::Rows {
        entries: rows.into_values().collect(),
        whole,
    })
}

/// The shape `table` has in the copy, and whether that is all of its columns: one that Meep does not know is not
/// read. `None` when it is no shape that Meep makes, or its columns do not read.
fn shape_of(conn: &Connection, table: &Table) -> Result<Option<(&'static Shape, bool)>, Error> {
    let names = sql::query_rows(conn, COLUMNS, [table.name], |r| r.get::<_, String>(0));
    let Some(names) = copy_result(names.map_err(|e| store_failed(&e)))? else {
        return Ok(None);
    };
    let has_all = |shape: &&Shape| {
        let mut columns = shape.columns.iter();
        columns.all(|column| names.iter().any(|name| name == column))
    };
    let shape = table.shapes.iter().find(has_all);
    Ok(shape.map(|shape| (shape, names.len() == shape.columns.len())))
}

/// Keep each row as it comes, so a page that fails later loses none before it. A row the walk from the other end
/// already gave is passed over: it has taken its room once. In the first walk nothing was given before, so there it
/// is a repeat.
fn walk(
    conn: &Connection,
    statement: &'static str,
    entry: fn(&Row<'_>) -> rusqlite::Result<OldEntry>,
    rows: &mut BTreeMap<i64, OldEntry>,
    room: &mut Room,
) -> Result<Walk, Error> {
    let first_walk = rows.is_empty();
    let (mut out_of_room, mut repeated) = (false, false);
    let walked = sql::query_rows(conn, statement, [], |row| {
        let rowid: i64 = row.get(0)?;
        if rows.contains_key(&rowid) {
            repeated = first_walk;
            return Ok(());
        }
        let found = entry(row)?;
        if !room.take(&found) {
            out_of_room = true;
            // Any error ends the walk; this one is never read.
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        rows.insert(rowid, found);
        Ok(())
    });
    if out_of_room {
        return Ok(Walk::OutOfRoom);
    }
    let end = copy_result(walked.map_err(|e| store_failed(&e)))?;
    Ok(match end {
        None => Walk::Damage,
        Some(_) if repeated => Walk::Repeated,
        Some(_) => Walk::End,
    })
}

fn common(row: &Row<'_>) -> rusqlite::Result<OldEntry> {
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
fn found(row: &Row<'_>, column: usize) -> rusqlite::Result<Value> {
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

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    const EVERY_TYPE: &str =
        "SELECT NULL, -7, 'text', x'00ff', CAST(x'41ff' AS TEXT), 1.5, 9e999, -9e999";

    const NINE_COLUMNS: &str =
        "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details,
            stored_prev_hash, stored_hash, source_as_of, imported_at);
        INSERT INTO unverified_log_archive VALUES (7, 't', 'r', 'k', 'd', 'p', 'h', 's', 'i');";

    const ELEVEN_COLUMNS: &str = "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details,
            stored_prev_hash, stored_hash, source_as_of, imported_at, actor, outcome);
        INSERT INTO unverified_log_archive VALUES (7, 't', 'r', 'k', 'd', 'p', 'h', 's', 'i', 'a', 'o');";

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

    const LIVE_COLUMNS: &str =
        "CREATE TABLE change_log (seq, ts, record_alias, kind, details, prev_hash, hash,
            actor, outcome);
        INSERT INTO change_log VALUES (7, 't', 'r', 'k', 'd', 'p', 'h', 'a', 'o');";

    /// Each column comes back under its own name from both ends, and an archive without who and how it ended gives
    /// neither. (Breaks: a column read as another; the two dropped from one of the walks; a value
    /// made up for them.)
    #[test]
    fn each_shape_gives_every_column_from_both_ends() {
        let live = json!({
            "seq": 7, "ts": "t", "record_id": "r", "kind": "k", "details": "d", "stored_prev_hash": "p",
            "stored_hash": "h", "actor": "a", "outcome": "o"
        });
        let nine = json!({
            "seq": 7, "ts": "t", "record_id": "r", "kind": "k", "details": "d", "stored_prev_hash": "p",
            "stored_hash": "h", "source_as_of": "s", "imported_at": "i"
        });
        let mut eleven = nine.clone();
        eleven["actor"] = json!("a");
        eleven["outcome"] = json!("o");
        let log = Connection::open_in_memory().unwrap();
        sql::execute_batch(&log, LIVE_COLUMNS).unwrap();
        let old = Connection::open_in_memory().unwrap();
        sql::execute_batch(&old, NINE_COLUMNS).unwrap();
        let new = Connection::open_in_memory().unwrap();
        sql::execute_batch(&new, ELEVEN_COLUMNS).unwrap();
        for (db, table, expected) in [
            (log, LIVE, live),
            (old, ARCHIVED, nine),
            (new, ARCHIVED, eleven),
        ] {
            let (shape, all_columns) = shape_of(&db, &table).unwrap().unwrap();
            assert!(all_columns);
            for statement in [shape.forward, shape.backward] {
                let (mut rows, mut room) = (BTreeMap::new(), Room { left: 10_000 });
                let walked = walk(&db, statement, shape.entry, &mut rows, &mut room);
                assert_eq!(walked, Ok(Walk::End));
                assert_eq!(json!(rows[&1]), expected);
            }
        }
    }

    /// A corrupt tree can give a row id twice. The row passed over is not told as read. (Break: skipped in silence.)
    #[test]
    fn a_row_id_that_comes_twice_is_not_the_end() {
        let db = Connection::open_in_memory().unwrap();
        sql::execute_batch(
            &db,
            "CREATE TABLE sample (v); INSERT INTO sample VALUES (1), (2), (3);",
        )
        .unwrap();
        let twice = "SELECT max(rowid, 2), v, v, v, v, v, v, v FROM sample ORDER BY rowid";
        let (mut rows, mut room) = (BTreeMap::new(), Room { left: 10_000 });
        let walked = walk(&db, twice, common, &mut rows, &mut room);
        assert_eq!(walked, Ok(Walk::Repeated));
        assert_eq!(rows.keys().copied().collect::<Vec<_>>(), [2, 3]);
        assert_eq!(rows[&2].seq, json!(1));
    }

    /// A walk that stops part way keeps what came before and says it did not finish; the walk from the other
    /// end adds the rest.
    #[test]
    fn rows_on_both_sides_of_a_damaged_one_are_kept() {
        let db = Connection::open_in_memory().unwrap();
        sql::execute_batch(&db, "CREATE TABLE sample (v)").unwrap();
        for n in 1..=4 {
            sql::execute(&db, "INSERT INTO sample VALUES (?1)", [n]).unwrap();
        }
        // Row 3 fails to read as damage does: `entry` gives SQLITE_CORRUPT.
        let entry = |row: &Row<'_>| {
            if row.get::<_, i64>(0)? == 3 {
                return Err(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                    None,
                ));
            }
            common(row)
        };
        let (mut rows, mut room) = (BTreeMap::new(), Room { left: 10_000 });
        let up = "SELECT rowid, v, v, v, v, v, v, v FROM sample ORDER BY rowid";
        let down = "SELECT rowid, v, v, v, v, v, v, v FROM sample ORDER BY rowid DESC";
        assert_eq!(walk(&db, up, entry, &mut rows, &mut room), Ok(Walk::Damage));
        assert_eq!(rows.keys().copied().collect::<Vec<_>>(), [1, 2]);
        assert_eq!(
            walk(&db, down, entry, &mut rows, &mut room),
            Ok(Walk::Damage)
        );
        assert_eq!(rows.keys().copied().collect::<Vec<_>>(), [1, 2, 4]);
        // The walk back meets rows 1 and 2 again when row 3 reads this time; they take no room twice.
        let size = |entry: &OldEntry| serde_json::to_vec(entry).unwrap().len() as u64;
        let mut exact = Room {
            left: 4 * size(&rows[&1]),
        };
        let mut rows = BTreeMap::new();
        let forward = walk(&db, up, entry, &mut rows, &mut exact);
        assert_eq!(forward, Ok(Walk::Damage));
        let backward = walk(&db, down, common, &mut rows, &mut exact);
        assert_eq!((backward, exact.left), (Ok(Walk::End), 0));
        assert_eq!(rows.len(), 4);
        // A failure of the machine is an error, not the end of the history.
        let busy = |_: &Row<'_>| {
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR),
                None,
            ))
        };
        assert!(walk(&db, up, busy, &mut BTreeMap::new(), &mut room).is_err());
    }
}
