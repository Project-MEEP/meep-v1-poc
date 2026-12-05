//! Delete with crypto-shredding (spec 002 T069; FR-009, FR-010, FR-011, R8, PLAN-16). Inside the
//! delete's one transaction the record's wrapped key is overwritten with zeros, then its key row
//! and its record row are deleted; `secure_delete` (on since T023, checked at open) zeroes the
//! freed space. After the commit the write-ahead log is folded into the store file and truncated,
//! so no copy of the old pages stays in the log (data-model.md record_keys.wrapped_key,
//! record_keys.wrap_nonce, records.content_ct).
//!
//! A checkpoint never waits: while a reader holds the log it fails at once, and the record store
//! retries it before its next write (D56-A). Waiting would hold the delete, which FR-041 forbids
//! during a backup. The failpoints (`delete.*`) are for the crash tests (T067) and compile to
//! nothing without the test-only `failpoints` feature. Nothing here logs.

use crate::log_store::store_failed;
use crate::sql;
use crate::store::BUSY_TIMEOUT_MS;
use meep_core::errors::{Cause, Error};
use meep_core::ids::RecordId;
use rusqlite::{Connection, Transaction};
use std::time::Duration;

/// Overwrite the wrapped key and its nonce with zeros of the same length, in place.
const ZERO_KEY: &str = "UPDATE record_keys SET wrapped_key = zeroblob(length(wrapped_key)),
    wrap_nonce = zeroblob(length(wrap_nonce)) WHERE record_id = ?1";

const DELETE_KEY: &str = "DELETE FROM record_keys WHERE record_id = ?1";

const DELETE_RECORD: &str = "DELETE FROM records WHERE id = ?1";

/// Its first column is 1 when the checkpoint could not finish (a reader holds the log).
const CHECKPOINT: &str = "PRAGMA wal_checkpoint(TRUNCATE)";

/// Destroy record `id`'s key inside `tx`: zeros over the wrapped key, then the row deleted. A record
/// whose key row is already gone (destroyed by restore) is not an error.
pub(crate) fn destroy_key(tx: &Transaction<'_>, id: &RecordId) -> Result<(), Error> {
    failpoint("delete.before_zero")?;
    sql::execute(tx, ZERO_KEY, [id.to_string()]).map_err(|e| store_failed(&e))?;
    failpoint("delete.after_zero")?;
    sql::execute(tx, DELETE_KEY, [id.to_string()]).map_err(|e| store_failed(&e))?;
    Ok(())
}

/// Destroy record `id`'s key, then delete its row, inside `tx`.
pub(crate) fn shred(tx: &Transaction<'_>, id: &RecordId) -> Result<(), Error> {
    destroy_key(tx, id)?;
    sql::execute(tx, DELETE_RECORD, [id.to_string()]).map_err(|e| store_failed(&e))?;
    failpoint("delete.after_rows")
}

/// Fold the write-ahead log into the store file and truncate it, without waiting for readers.
/// `Err` when it could not finish; the busy timeout is put back either way.
pub(crate) fn checkpoint(conn: &Connection) -> Result<(), Error> {
    failpoint("delete.checkpoint")?;
    conn.busy_timeout(Duration::ZERO)
        .map_err(|e| store_failed(&e))?;
    let blocked = sql::query_row(conn, CHECKPOINT, [], |r| r.get::<_, i64>(0));
    conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
        .map_err(|e| store_failed(&e))?;
    match blocked.map_err(|e| store_failed(&e))? {
        0 => Ok(()),
        _ => Err(Error::StoreFailed { cause: Cause::None }),
    }
}

/// A crash-test failpoint (T067); an injected error is a store failure with its I/O kind.
pub(crate) fn failpoint(name: &str) -> Result<(), Error> {
    meep_core::failpoint!(name).map_err(|e| Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    })
}
