//! T105, FR-031. The old change log of a damaged store, and an archive an earlier rescue restore left, read
//! as found: gaps, duplicates and unreadable details stay as they are, and nothing is checked or repaired.
//! Damage in the history never stops the rescue of the records; what cannot be read is said by
//! `read_to_end`, and a history too large to hold is not held at all.
use super::classify::copy_result;
use crate::old_log::{
    self, ArchivedRow, Json, Room, archived_in, common, found, gather, import_in,
};
use crate::{log_store::store_failed, sql, store};
use meep_core::errors::Error;
use meep_core::rescue::{OldEntries, OldEntry, OldHistory, OldImport};
use rusqlite::{Connection, Row};
use std::collections::BTreeMap;

const TABLE_EXISTS: &str =
    "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?1)";

/// Every column, the generated ones too, which `table_info` keeps to itself.
const COLUMNS: &str = "SELECT name FROM pragma_table_xinfo(?1)";

/// One table whose rows are read as `T`, in each shape it may have. The first whose columns are all there is read.
struct Table<T: 'static> {
    name: &'static str,
    shapes: &'static [Shape<T>],
}

/// Both statements give the row id and then what `row` reads; the second walks from the other end, for the rows
/// past a damaged page.
struct Shape<T> {
    columns: &'static [&'static str],
    forward: &'static str,
    backward: &'static str,
    row: fn(&Row<'_>) -> rusqlite::Result<T>,
}

const LIVE: Table<OldEntry> = Table {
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
        row: |row| {
            Ok(OldEntry {
                actor: Some(found(row, 8)?),
                outcome: Some(found(row, 9)?),
                ..common(row)?
            })
        },
    }],
};

/// data-model.md `unverified_log_import`; there exactly when `ARCHIVED` is.
const IMPORTS: Table<OldImport> = Table {
    name: "unverified_log_import",
    shapes: &[Shape {
        columns: &[
            "id",
            "source_as_of",
            "imported_at",
            "read_to_end",
            "too_large",
            "entry_count",
        ],
        forward: old_log::IMPORTS,
        backward: "SELECT id, source_as_of, imported_at, read_to_end, too_large, entry_count
            FROM unverified_log_import NOT INDEXED ORDER BY id DESC",
        row: import_in,
    }],
};

/// data-model.md `unverified_log_archive`; absent unless a rescue restore happened.
const ARCHIVED: Table<ArchivedRow> = Table {
    name: "unverified_log_archive",
    shapes: &[ARCHIVED_BY_IMPORT, ARCHIVED_WITH_WHO, ARCHIVED_WITHOUT_WHO],
};

/// The shape `old_log` makes.
const ARCHIVED_BY_IMPORT: Shape<ArchivedRow> = Shape {
    columns: &[
        "id",
        "import_id",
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
    forward: old_log::ENTRIES,
    backward: "SELECT id, seq, ts, record_id, kind, details, stored_prev_hash, stored_hash,
        source_as_of, imported_at, actor, outcome, import_id
        FROM unverified_log_archive NOT INDEXED ORDER BY id DESC",
    row: archived_in,
};

/// An archive that does not say what was imported when.
const ARCHIVED_WITH_WHO: Shape<ArchivedRow> = Shape {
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
    row: |row| {
        let (_, entry) = (ARCHIVED_WITHOUT_WHO.row)(row)?;
        let entry = OldEntry {
            actor: Some(found(row, 10)?),
            outcome: Some(found(row, 11)?),
            ..entry
        };
        Ok((None, entry))
    },
};

/// An archive that keeps neither who nor how it ended: both are left out, never guessed.
const ARCHIVED_WITHOUT_WHO: Shape<ArchivedRow> = Shape {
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
    row: |row| {
        let entry = OldEntry {
            source_as_of: Some(found(row, 8)?),
            imported_at: Some(found(row, 9)?),
            ..common(row)?
        };
        Ok((None, entry))
    },
};

/// Everything readable of all three, or `TooLarge` once it passes `limit` bytes as JSON; it is not read past
/// that. `open` gives a fresh connection to the working copy each time, because a failed page can spoil later
/// reads on the same one. `has_archive` is whether the store's version says that it keeps old history. A failure
/// of the machine is an error, never a gap.
pub(super) fn read(
    open: impl Fn() -> Result<store::Store, Error>,
    has_archive: bool,
    limit: u64,
) -> Result<OldHistory, Error> {
    let mut room = Room { left: limit };
    let count = if has_archive {
        import_count(&open)?
    } else {
        None
    };
    // First, because they are few and are told even when the entries are too many.
    let Some(imports) = read_table(&open, &IMPORTS, &mut room)? else {
        return Ok(OldHistory::TooLarge {
            imports: Vec::new(),
        });
    };
    let live = read_table(&open, &LIVE, &mut room)?;
    let archived = match live {
        Some(_) => read_table(&open, &ARCHIVED, &mut room)?,
        None => None,
    };
    let (Some(live), Some(archived)) = (live, archived) else {
        return Ok(OldHistory::TooLarge {
            imports: gather(imports.rows, [], count).archive.imports,
        });
    };
    let names_imports = archived.rows.values().any(|(import, _)| import.is_some());
    let gathered = gather(imports.rows, archived.rows.into_values(), count);
    let archive_whole = if has_archive || imports.there || names_imports {
        imports.whole && archived.whole && gathered.sound
    } else {
        archived.whole || !archived.there
    };
    Ok(OldHistory::Read(OldEntries {
        // A store without its own log has lost it.
        read_to_end: live.whole && archive_whole,
        entries: live.rows.into_values().collect(),
        earlier: gathered.archive,
    }))
}

/// `None` when the damaged change log does not say it, or is not there to say it.
fn import_count(open: &impl Fn() -> Result<store::Store, Error>) -> Result<Option<u32>, Error> {
    let Some(copy) = copy_result(open())? else {
        return Ok(None);
    };
    // Asked first, so a lost or changed table is damage and not an SQL error, which would end the rescue.
    let there = store::has_columns(copy.conn(), LIVE.name, &["seq", "kind", "details"]);
    if copy_result(there)? != Some(true) {
        return Ok(None);
    }
    copy_result(old_log::import_count(copy.conn())).map(Option::flatten)
}

/// What one table gave, by row id.
struct Found<T> {
    rows: BTreeMap<i64, T>,
    /// Whether the store has the table, or may have it.
    there: bool,
    /// Whether all of it was read.
    whole: bool,
}

impl<T> Found<T> {
    /// No row of the table: there is none to read, or none that reads.
    fn nothing(there: bool) -> Found<T> {
        Found {
            rows: BTreeMap::new(),
            there,
            whole: false,
        }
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

/// `None` when there is not enough room.
fn read_table<T: Json>(
    open: &impl Fn() -> Result<store::Store, Error>,
    table: &Table<T>,
    room: &mut Room,
) -> Result<Option<Found<T>>, Error> {
    let Some(copy) = copy_result(open())? else {
        return Ok(Some(Found::nothing(true)));
    };
    let exists = sql::query_row(copy.conn(), TABLE_EXISTS, [table.name], |r| {
        r.get::<_, bool>(0)
    });
    let exists = copy_result(exists.map_err(|e| store_failed(&e)))?;
    if exists != Some(true) {
        return Ok(Some(Found::nothing(exists.is_none())));
    }
    // Asked first, so a changed table is damage and not an SQL error.
    let Some((shape, all_columns)) = shape_of(copy.conn(), table)? else {
        return Ok(Some(Found::nothing(true)));
    };
    let mut rows = BTreeMap::new();
    let mut walked = walk(copy.conn(), shape.forward, shape.row, &mut rows, room)?;
    let whole = all_columns && walked == Walk::End;
    if walked == Walk::Damage
        && let Some(copy) = copy_result(open())?
    {
        walked = walk(copy.conn(), shape.backward, shape.row, &mut rows, room)?;
    }
    if walked == Walk::OutOfRoom {
        return Ok(None);
    }
    Ok(Some(Found {
        rows,
        there: true,
        whole,
    }))
}

/// The shape `table` has in the copy, and whether that is all of its columns: one that Meep does not know is not
/// read. `None` when it is no shape that Meep makes, or its columns do not read.
fn shape_of<T>(
    conn: &Connection,
    table: &Table<T>,
) -> Result<Option<(&'static Shape<T>, bool)>, Error> {
    let names = sql::query_rows(conn, COLUMNS, [table.name], |r| r.get::<_, String>(0));
    let Some(names) = copy_result(names.map_err(|e| store_failed(&e)))? else {
        return Ok(None);
    };
    let has_all = |shape: &&Shape<T>| {
        let mut columns = shape.columns.iter();
        columns.all(|column| names.iter().any(|name| name == column))
    };
    let shape = table.shapes.iter().find(has_all);
    Ok(shape.map(|shape| (shape, names.len() == shape.columns.len())))
}

/// Keep each row as it comes, so a page that fails later loses none before it. A row the walk from the other end
/// already gave is passed over: it has taken its room once. In the first walk nothing was given before, so there it
/// is a repeat.
fn walk<T: Json>(
    conn: &Connection,
    statement: &'static str,
    read: fn(&Row<'_>) -> rusqlite::Result<T>,
    rows: &mut BTreeMap<i64, T>,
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
        let found = read(row)?;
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

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use serde_json::{Value, json};

    const NINE_COLUMNS: &str =
        "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details,
            stored_prev_hash, stored_hash, source_as_of, imported_at);
        INSERT INTO unverified_log_archive VALUES (7, 't', 'r', 'k', 'd', 'p', 'h', 's', 'i');";

    const ELEVEN_COLUMNS: &str = "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details,
            stored_prev_hash, stored_hash, source_as_of, imported_at, actor, outcome);
        INSERT INTO unverified_log_archive VALUES (7, 't', 'r', 'k', 'd', 'p', 'h', 's', 'i', 'a', 'o');";

    const THIRTEEN_COLUMNS: &str = "CREATE TABLE unverified_log_archive (id INTEGER PRIMARY KEY, import_id, seq,
            ts, record_id, kind, details, stored_prev_hash, stored_hash, actor, outcome, source_as_of, imported_at);
        INSERT INTO unverified_log_archive VALUES
            (1, 3, 7, 't', 'r', 'k', 'd', 'p', 'h', 'a', 'o', 's', 'i');";

    const IMPORT_COLUMNS: &str =
        "CREATE TABLE unverified_log_import (id INTEGER PRIMARY KEY, source_as_of, imported_at,
            read_to_end, too_large, entry_count);
        INSERT INTO unverified_log_import VALUES (1, 's', 'i', 1, 0, 5);";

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
        let import = json!({
            "source_as_of": "s", "imported_at": "i", "read_to_end": true, "too_large": false,
            "entry_count": 5, "held": 0
        });
        let db = Connection::open_in_memory().unwrap();
        sql::execute_batch(&db, LIVE_COLUMNS).unwrap();
        assert_reads(&db, &LIVE, |row| json!(row), &live);
        sql::execute_batch(&db, NINE_COLUMNS).unwrap();
        assert_reads(&db, &ARCHIVED, |row| json!(row), &json!([null, nine]));
        sql::execute_batch(&db, "DROP TABLE unverified_log_archive").unwrap();
        sql::execute_batch(&db, ELEVEN_COLUMNS).unwrap();
        assert_reads(&db, &ARCHIVED, |row| json!(row), &json!([null, eleven]));
        sql::execute_batch(&db, "DROP TABLE unverified_log_archive").unwrap();
        sql::execute_batch(&db, THIRTEEN_COLUMNS).unwrap();
        assert_reads(&db, &ARCHIVED, |row| json!(row), &json!([3, eleven]));
        sql::execute_batch(&db, IMPORT_COLUMNS).unwrap();
        assert_reads(&db, &IMPORTS, |row| json!(row), &import);
    }

    /// The table's one row, with row id 1, is `expected` from both ends, and all its columns are known.
    fn assert_reads<T: Json>(
        db: &Connection,
        table: &Table<T>,
        as_json: fn(&T) -> Value,
        expected: &Value,
    ) {
        let (shape, all_columns) = shape_of(db, table).unwrap().unwrap();
        assert!(all_columns);
        for statement in [shape.forward, shape.backward] {
            let (mut rows, mut room) = (BTreeMap::new(), Room { left: 10_000 });
            let walked = walk(db, statement, shape.row, &mut rows, &mut room);
            assert_eq!(walked, Ok(Walk::End));
            assert_eq!(as_json(&rows[&1]), *expected);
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
        assert!(
            walk(
                &db,
                up,
                busy,
                &mut BTreeMap::<_, OldEntry>::new(),
                &mut room
            )
            .is_err()
        );
    }
}
