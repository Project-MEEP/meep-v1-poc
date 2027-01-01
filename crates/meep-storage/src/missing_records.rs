//! The rule that finds records the history says should exist but which have no row (#173).
//!
//! Two parts, both read from the tables themselves, never from an index (`quick_check` does not
//! compare a table with its index):
//!
//! - **By name:** an alias with `record_created` or `record_updated` and no `record_deleted` needs
//!   a row. Only these kinds count: a feature's own event may follow a deletion under the same
//!   alias, so it is no sign that the record lives.
//! - **By number:** a restore gives its records new aliases and no entries, so names alone miss
//!   them. Both restore kinds store `record_count`; rows must be at least
//!   restored + created - deleted. A store whose entry lacks the number skips this part.
//!
//! The rule reads only the kind, the alias and, for a restore, `record_count`; every other detail,
//! known or not, is ignored, and a kind this version does not know is ignored too, so an entry
//! from a newer Meep gives no alarm and no error. An entry whose kind, alias or `record_count`
//! cannot be read is `ChainBroken` at its number, never a count and never silence.
//!
//! The answer is only a count. No alias, address or content leaves this module, and nothing is
//! logged.

use crate::log_store::store_failed;
use crate::sql;
use meep_core::detail::{DetailKey, DetailValue};
use meep_core::errors::Error;
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

/// Every record alias, read from the table. `NOT INDEXED` forces a scan of the table itself.
const SELECT_ALIASES: &str = "SELECT alias FROM records NOT INDEXED";
/// The same text, explained: the plan test reads what the query really does.
#[cfg(test)]
const EXPLAIN_ALIASES: &str = "EXPLAIN QUERY PLAN SELECT alias FROM records NOT INDEXED";

/// The history, from the table in entry order; only the members the rule needs.
const SELECT_HISTORY: &str =
    "SELECT seq, kind, record_alias, details FROM change_log NOT INDEXED ORDER BY seq";

const SNAPSHOT_BEGIN: &str = "SAVEPOINT missing_records";
const SNAPSHOT_END: &str = "RELEASE missing_records";
const SNAPSHOT_UNDO: &str = "ROLLBACK TO missing_records";

/// How many records are missing: `None` when none is, else the larger of the two parts' counts.
///
/// Both reads share one snapshot, so a save that commits between them cannot look like a missing
/// record. An entry whose kind, alias or `record_count` cannot be read ends in `ChainBroken` at that
/// entry's number, never in a count (`history-does-not-verify`).
///
/// Called by the start-up health check and the damaged-store view (#173). Read-only.
pub fn missing_records(conn: &Connection) -> Result<Option<NonZeroU64>, Error> {
    count_in_one_snapshot(conn, || ())
}

/// A savepoint begins a read transaction when none is open and nests inside one that is, so this
/// works whether or not the caller is in a transaction. The snapshot starts at the first read.
/// `between` runs after the table is read and before the history is: the tests' seam.
fn count_in_one_snapshot(
    conn: &Connection,
    between: impl FnOnce(),
) -> Result<Option<NonZeroU64>, Error> {
    sql::execute_batch(conn, SNAPSHOT_BEGIN).map_err(|e| store_failed(&e))?;
    let counted = count(conn, between);
    // The savepoint is closed on every path, so the caller's connection is never left inside it.
    let released = match counted {
        Ok(_) => sql::execute_batch(conn, SNAPSHOT_END).map_err(|e| store_failed(&e)),
        Err(_) => Ok(()),
    };
    if counted.is_err() || released.is_err() {
        // Best effort: nothing was written, and an undo that fails leaves nothing to keep.
        let _ = sql::execute_batch(conn, SNAPSHOT_UNDO);
        let _ = sql::execute_batch(conn, SNAPSHOT_END);
    }
    let answer = counted?;
    released?;
    Ok(answer)
}

fn count(conn: &Connection, between: impl FnOnce()) -> Result<Option<NonZeroU64>, Error> {
    let present = aliases_with_rows(conn)?;
    between();
    let history = History::read(conn)?;
    let by_name = history
        .needed
        .iter()
        .filter(|alias| !present.contains(*alias))
        .count();
    let by_number = history.expected_rows().map_or(0, |expected| {
        expected.saturating_sub(u64::try_from(present.len()).unwrap_or(u64::MAX))
    });
    let missing = u64::try_from(by_name).unwrap_or(u64::MAX).max(by_number);
    Ok(NonZeroU64::new(missing))
}

fn aliases_with_rows(conn: &Connection) -> Result<HashSet<String>, Error> {
    sql::query_rows(conn, SELECT_ALIASES, [], |r| r.get::<_, String>(0))
        .map(|rows| rows.into_iter().collect())
        .map_err(|e| store_failed(&e))
}

/// What the history says, reduced to what the rule needs.
struct History {
    /// Aliases that were created or updated and not deleted.
    needed: HashSet<String>,
    created: u64,
    deleted: u64,
    /// Sum of the `record_count` of every restore; `None` when a restore entry lacks the number.
    restored: Option<u64>,
}

/// One history row's members as stored. A member that is not what `append` writes is `None`;
/// `alias` is `Some(None)` for SQL NULL.
struct Row {
    seq: Option<i64>,
    kind: Option<String>,
    alias: Option<Option<String>>,
    details: Option<String>,
}

fn history_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let text = |i| -> rusqlite::Result<Option<String>> {
        Ok(r.get_ref(i)?.as_str().ok().map(str::to_owned))
    };
    let alias = match r.get_ref(2)? {
        ValueRef::Null => Some(None),
        value => value.as_str().ok().map(|alias| Some(alias.to_owned())),
    };
    Ok(Row {
        seq: r.get_ref(0)?.as_i64().ok(),
        kind: text(1)?,
        alias,
        details: text(3)?,
    })
}

/// A restore entry's `record_count`: `Ok(None)` when it has none (an older Meep), an error when it
/// has one that is not a canonical number or its details are not a JSON object.
fn restore_count(details: Option<&str>) -> Option<Option<u64>> {
    let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(details?).ok()?;
    match map.get(DetailKey::RecordCount.as_str()) {
        None => Some(None),
        Some(value) => match DetailValue::from_stored(DetailKey::RecordCount, value.as_str()?) {
            Ok(DetailValue::RecordCount(n)) => Some(Some(u64::from(n))),
            _ => None,
        },
    }
}

impl History {
    fn read(conn: &Connection) -> Result<History, Error> {
        let rows =
            sql::query_rows(conn, SELECT_HISTORY, [], history_row).map_err(|e| store_failed(&e))?;
        let mut alive: HashMap<String, bool> = HashMap::new();
        let mut history = History {
            needed: HashSet::new(),
            created: 0,
            deleted: 0,
            restored: Some(0),
        };
        for (place, row) in rows.into_iter().enumerate() {
            let broken = || Error::ChainBroken {
                first_seq: row
                    .seq
                    .and_then(|s| u64::try_from(s).ok())
                    .unwrap_or_else(|| u64::try_from(place).unwrap_or(u64::MAX)),
            };
            let kind = row.kind.as_deref().ok_or_else(broken)?;
            match kind {
                "record_created" | "record_updated" | "record_deleted" => {
                    let alias = row.alias.clone().ok_or_else(broken)?;
                    match (kind, alias) {
                        ("record_created", alias) => {
                            history.created += 1;
                            if let Some(alias) = alias {
                                alive.insert(alias, true);
                            }
                        }
                        ("record_updated", Some(alias)) => {
                            alive.entry(alias).or_insert(true);
                        }
                        ("record_deleted", alias) => {
                            history.deleted += 1;
                            if let Some(alias) = alias {
                                alive.insert(alias, false);
                            }
                        }
                        _ => {}
                    }
                }
                "restored_from_backup" | "restored_from_rescue_backup" => {
                    let count = restore_count(row.details.as_deref()).ok_or_else(broken)?;
                    history.restored = history.restored.zip(count).map(|(sum, n)| sum + n);
                }
                // Any other kind, known or from a newer Meep, is no sign of a record.
                _ => {}
            }
        }
        history.needed = alive
            .into_iter()
            .filter_map(|(alias, live)| live.then_some(alias))
            .collect();
        Ok(history)
    }

    /// restored + created - deleted, or `None` when the number rule cannot apply.
    fn expected_rows(&self) -> Option<u64> {
        self.restored
            .map(|restored| (restored + self.created).saturating_sub(self.deleted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLES: &str = "CREATE TABLE records (id TEXT PRIMARY KEY, alias TEXT NOT NULL UNIQUE);
        CREATE TABLE change_log (seq INTEGER PRIMARY KEY, ts TEXT NOT NULL, record_alias TEXT,
            actor TEXT NOT NULL, outcome TEXT NOT NULL, kind TEXT NOT NULL, details TEXT NOT NULL);";

    fn plain_store(dir: &std::path::Path) -> Connection {
        let conn = Connection::open(dir.join("plain.db")).unwrap();
        sql::execute_batch(&conn, "PRAGMA journal_mode = WAL;").unwrap();
        sql::execute_batch(&conn, TABLES).unwrap();
        conn
    }

    fn save_committed(conn: &Connection) {
        sql::execute(
            conn,
            "INSERT INTO records (id, alias) VALUES ('id-0', 'abcdefgh')",
            [],
        )
        .unwrap();
        sql::execute(
            conn,
            "INSERT INTO change_log VALUES (0, '2026-11-29T16:00:00Z', 'abcdefgh', 'owner', 'ok',
                'record_created', '{\"address\":\"Alpha.Meep.Personal.Notes.Sample\"}')",
            [],
        )
        .unwrap();
    }

    /// A save that commits between the table read and the history read is in neither, not in one.
    #[test]
    fn a_save_between_the_two_reads_gives_no_alarm() {
        let dir = tempfile::tempdir().unwrap();
        let reader = plain_store(dir.path());
        let writer = Connection::open(dir.path().join("plain.db")).unwrap();
        let answer = count_in_one_snapshot(&reader, || save_committed(&writer));
        assert_eq!(answer, Ok(None));
        // The save is seen by the next call, row and entry together.
        assert_eq!(missing_records(&reader), Ok(None));
    }

    /// The same inside a transaction the caller already holds.
    #[test]
    fn the_snapshot_works_inside_the_callers_transaction() {
        let dir = tempfile::tempdir().unwrap();
        let reader = plain_store(dir.path());
        sql::execute_batch(&reader, "BEGIN").unwrap();
        assert_eq!(missing_records(&reader), Ok(None));
        sql::execute_batch(&reader, "COMMIT").unwrap();
    }

    /// The table is read as a table: the plan scans `records` and names no index. Without
    /// `NOT INDEXED` SQLite reads the alias from its covering index instead.
    #[test]
    fn the_table_is_read_and_not_an_index() {
        let dir = tempfile::tempdir().unwrap();
        let conn = plain_store(dir.path());
        assert!(EXPLAIN_ALIASES.ends_with(SELECT_ALIASES));
        let plan = sql::query_rows(&conn, EXPLAIN_ALIASES, [], |r| r.get::<_, String>(3))
            .unwrap()
            .join("; ");
        assert!(plan.contains("SCAN records"), "{plan}");
        assert!(!plan.contains("INDEX"), "{plan}");
    }

    /// An entry whose kind cannot be read is an error at its number, and the connection is back
    /// in autocommit: the savepoint is closed after an error too.
    #[test]
    fn the_savepoint_is_closed_after_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let conn = plain_store(dir.path());
        sql::execute(
            &conn,
            "INSERT INTO change_log VALUES (0, '2026-11-29T16:00:00Z', NULL, 'owner', 'ok', x'00', '{}')",
            [],
        )
        .unwrap();
        assert_eq!(
            missing_records(&conn),
            Err(Error::ChainBroken { first_seq: 0 })
        );
        assert!(conn.is_autocommit());
        assert_eq!(count_in_one_snapshot(&conn, || ()), missing_records(&conn));
        assert!(conn.is_autocommit());
    }

    /// The same for the answer: closed after success.
    #[test]
    fn the_savepoint_is_closed_after_an_answer() {
        let dir = tempfile::tempdir().unwrap();
        let conn = plain_store(dir.path());
        assert_eq!(missing_records(&conn), Ok(None));
        assert!(conn.is_autocommit());
    }
}
