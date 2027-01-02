//! The SQL wrapper (spec 002 T127; SEC-05 item 1, FR-051). Every store query goes through these
//! functions. They take SQL only as `&'static str`, fixed program text, and every value as a bound
//! parameter, so no value is ever made part of a statement. The one SQL built at run time is the
//! SQLCipher key statement in `store.rs` (owner decision D11-A). CI (`check-sec05.sh` check 5)
//! fails on SQL that is not static text and on any SQL call in `crates/meep-storage/src` that does
//! not come through here.
//!
//! A runtime `String` is refused when the code is compiled:
//!
//! ```compile_fail
//! use meep_storage::sql::execute_batch as run;
//! let conn = rusqlite::Connection::open_in_memory().unwrap();
//! let text = String::from("CREATE TABLE sample (v TEXT)");
//! run(&conn, &text).unwrap();
//! ```
//!
//! while the same SQL as fixed text compiles and runs:
//!
//! ```
//! use meep_storage::sql::execute_batch as run;
//! let conn = rusqlite::Connection::open_in_memory().unwrap();
//! run(&conn, "CREATE TABLE sample (v TEXT)").unwrap();
//! ```

use meep_core::errors::Cause;
use rusqlite::{Connection, Params, Row};

/// Run one statement with bound parameters and return the number of rows it changed.
pub fn execute<P: Params>(
    conn: &Connection,
    sql: &'static str,
    params: P,
) -> rusqlite::Result<usize> {
    conn.execute(sql, params)
}

/// Run fixed SQL that takes no parameters: table definitions and settings.
pub fn execute_batch(conn: &Connection, sql: &'static str) -> rusqlite::Result<()> {
    conn.execute_batch(sql)
}

/// Run a query with bound parameters and map its first row with `f`.
pub fn query_row<T, P, F>(
    conn: &Connection,
    sql: &'static str,
    params: P,
    f: F,
) -> rusqlite::Result<T>
where
    P: Params,
    F: FnOnce(&Row<'_>) -> rusqlite::Result<T>,
{
    conn.query_row(sql, params, f)
}

/// Run a query with bound parameters and map every row with `f`, in the order the query gives.
pub fn query_rows<T, P, F>(
    conn: &Connection,
    sql: &'static str,
    params: P,
    mut f: F,
) -> rusqlite::Result<Vec<T>>
where
    P: Params,
    F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
{
    let mut mapped = Vec::new();
    for_each_row(conn, sql, params, |row| {
        mapped.push(f(row)?);
        Ok(())
    })?;
    Ok(mapped)
}

/// Run a query with bound parameters and hand each row to `f`, in the order the query gives. One row at a
/// time is in memory, so this is the way to go through a table that may be long.
pub fn for_each_row<P, F>(
    conn: &Connection,
    sql: &'static str,
    params: P,
    mut f: F,
) -> rusqlite::Result<()>
where
    P: Params,
    F: FnMut(&Row<'_>) -> rusqlite::Result<()>,
{
    let mut statement = conn.prepare(sql)?;
    let mut rows = statement.query(params)?;
    while let Some(row) = rows.next()? {
        f(row)?;
    }
    Ok(())
}

/// What a rusqlite error says about the failure, for the diagnostic log: SQLite's extended result code,
/// or nothing when the error did not come from SQLite. The one place that maps it (issue #189).
pub(crate) fn cause_of(e: &rusqlite::Error) -> Cause {
    match e {
        rusqlite::Error::SqliteFailure(err, _) => Cause::Sqlite(err.extended_code.get()),
        rusqlite::Error::SqlInputError { error, .. } => Cause::Sqlite(error.extended_code.get()),
        _ => Cause::None,
    }
}

#[cfg(test)]
mod tests {
    use super::cause_of;
    use meep_core::errors::Cause;
    use rusqlite::ffi;

    /// Planted fault: one of the two SQLite variants left to `Cause::None`, or the primary code kept
    /// instead of the extended one (267 is one kind of 11).
    #[test]
    fn a_rusqlite_error_maps_to_its_extended_result_code() {
        let failure = rusqlite::Error::SqliteFailure(ffi::Error::new(267), None);
        assert_eq!(cause_of(&failure), Cause::Sqlite(267));
        let input = rusqlite::Error::SqlInputError {
            error: ffi::Error::new(1),
            msg: "synthetic".to_string(),
            sql: "synthetic".to_string(),
            offset: 0,
        };
        assert_eq!(cause_of(&input), Cause::Sqlite(1));
        assert_eq!(cause_of(&rusqlite::Error::QueryReturnedNoRows), Cause::None);
    }
}
