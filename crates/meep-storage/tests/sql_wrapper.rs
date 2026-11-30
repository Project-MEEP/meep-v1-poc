//! The SQL wrapper (spec 002 T126; SEC-05 item 1, FR-051): its functions take SQL only as
//! `&'static str` with bound parameters, so a hostile value is stored and read back as plain data.
//! That a runtime `String` is refused at compile time is the `compile_fail` example in the
//! wrapper's own documentation (`src/sql.rs`), which `cargo test` runs. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_storage::sql;
use rusqlite::{Connection, params};

const CREATE_SAMPLE: &str = "CREATE TABLE sample (id INTEGER PRIMARY KEY, v TEXT NOT NULL) STRICT";
const CREATE_RECORDS: &str = "CREATE TABLE records (id INTEGER PRIMARY KEY) STRICT";
const INSERT_SAMPLE: &str = "INSERT INTO sample (id, v) VALUES (?1, ?2)";
const SELECT_SAMPLE: &str = "SELECT v FROM sample WHERE id = ?1";
const COUNT_SAMPLE: &str = "SELECT count(*) FROM sample";
const COUNT_TABLES: &str = "SELECT count(*) FROM sqlite_master WHERE type = 'table'";

/// Values that would change the statement if they were spliced into SQL text.
const HOSTILE: [&str; 5] = [
    "'; DROP TABLE records;--",
    "Robert'); DROP TABLE sample;--",
    "\" OR 1=1 --",
    "x'00'; PRAGMA key = \"x'00'\";",
    "?1 ?2 :name @name $name",
];

fn db() -> Connection {
    let conn = Connection::open_in_memory().expect("open an in-memory database");
    sql::execute_batch(&conn, CREATE_SAMPLE).expect("create the sample table");
    sql::execute_batch(&conn, CREATE_RECORDS).expect("create the records table");
    conn
}

/// SEC-05 item 1: the wrapper's signatures accept SQL only as `&'static str`.
#[test]
fn the_wrapper_takes_sql_only_as_static_text() {
    let _: fn(&Connection, &'static str) -> rusqlite::Result<()> = sql::execute_batch;
    let _: fn(&Connection, &'static str, [i64; 1]) -> rusqlite::Result<usize> = sql::execute;
}

/// SEC-05 item 1, FR-051: a hostile value is bound, never spliced, so it is stored and read back
/// unchanged and no statement inside it runs.
#[test]
fn a_hostile_value_is_stored_and_read_back_as_plain_data() {
    let conn = db();
    for (i, value) in HOSTILE.iter().enumerate() {
        let id = i64::try_from(i).unwrap();
        let changed = sql::execute(&conn, INSERT_SAMPLE, params![id, value]).unwrap();
        assert_eq!(changed, 1, "one row for {value:?}");
        let back: String = sql::query_row(&conn, SELECT_SAMPLE, [id], |r| r.get(0)).unwrap();
        assert_eq!(back, *value, "read back unchanged");
    }
    let tables: i64 = sql::query_row(&conn, COUNT_TABLES, [], |r| r.get(0)).unwrap();
    assert_eq!(tables, 2, "no DROP TABLE inside a value ran");
    let rows: i64 = sql::query_row(&conn, COUNT_SAMPLE, [], |r| r.get(0)).unwrap();
    assert_eq!(rows, i64::try_from(HOSTILE.len()).unwrap());
}

/// The wrapper takes a transaction too (a `Transaction` is a `Connection`), and a rolled-back
/// transaction keeps nothing it wrote.
#[test]
fn the_wrapper_runs_inside_a_transaction() {
    let mut conn = db();
    let tx = conn.transaction().unwrap();
    sql::execute(&tx, INSERT_SAMPLE, params![1_i64, "kept only on commit"]).unwrap();
    drop(tx);
    let rows: i64 = sql::query_row(&conn, COUNT_SAMPLE, [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0, "the rollback kept nothing");

    let tx = conn.transaction().unwrap();
    sql::execute(&tx, INSERT_SAMPLE, params![2_i64, "committed"]).unwrap();
    tx.commit().unwrap();
    let rows: i64 = sql::query_row(&conn, COUNT_SAMPLE, [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1, "the commit kept the row");
}
