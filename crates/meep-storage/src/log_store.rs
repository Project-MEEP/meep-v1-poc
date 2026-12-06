//! The stored change log (spec 002 T034; FR-013, FR-014, FR-015, PLAN-17, PLAN-18).
//! One `change_log` row per entry: the members of the hashed body (data-model.md change_log.seq,
//! change_log.kind, change_log.prev_hash) plus its hash (change_log.hash). Triggers refuse any
//! update or delete of a row and any insert that is not the next `seq`. An append runs inside the
//! caller's transaction and reads the previous hash in that same transaction, so the entry lands
//! with the change it records or not at all. Kind registration, allowed-detail checks and
//! `verify()` come with the ports (T077 and on).

use crate::sql;
use meep_core::change_log::{ChainHash, ChainedEntry};
use meep_core::clock::to_rfc3339;
use meep_core::detail::DetailValue;
use meep_core::errors::{Cause, Error};
use meep_core::ports::{Actor, EventKind, LogEntryView, Outcome};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Map, Value};
use std::ops::Range;
use time::OffsetDateTime;

/// The kind of the genesis entry (contracts/change-log-entry.md).
const STORE_CREATED: &str = "store_created";

/// The table and its triggers. The error text is fixed and content-free (LOG-01).
const CREATE_CHANGE_LOG: &str = "CREATE TABLE change_log (
    seq INTEGER PRIMARY KEY CHECK (seq >= 0),
    ts TEXT NOT NULL,
    record_alias TEXT,
    actor TEXT NOT NULL CHECK (actor IN ('owner', 'system')),
    outcome TEXT NOT NULL CHECK (outcome IN ('ok', 'refused', 'failed')),
    kind TEXT NOT NULL,
    details TEXT NOT NULL,
    prev_hash TEXT NOT NULL CHECK (length(prev_hash) = 64),
    hash TEXT NOT NULL CHECK (length(hash) = 64)
) STRICT;
CREATE TRIGGER change_log_no_update BEFORE UPDATE ON change_log
BEGIN
    SELECT RAISE(ABORT, 'change_log is append-only');
END;
CREATE TRIGGER change_log_no_delete BEFORE DELETE ON change_log
BEGIN
    SELECT RAISE(ABORT, 'change_log is append-only');
END;
CREATE TRIGGER change_log_next_seq_only BEFORE INSERT ON change_log
WHEN NEW.seq IS NOT (SELECT coalesce(max(seq) + 1, 0) FROM change_log)
BEGIN
    SELECT RAISE(ABORT, 'change_log is append-only');
END;";

const SELECT_LAST: &str = "SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1";

const INSERT_ENTRY: &str = "INSERT INTO change_log
    (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";

/// An entry to append. Its `seq` and `prev_hash` come from the log itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    pub ts: OffsetDateTime,
    pub record_alias: Option<String>,
    pub actor: Actor,
    pub outcome: Outcome,
    pub kind: EventKind,
    pub details: Vec<DetailValue>,
}

/// The genesis entry written when a store is created: `store_created` by the system, with no
/// record and only `format_version` (contracts/change-log-entry.md).
pub fn genesis(ts: OffsetDateTime, format_version: u32) -> NewEntry {
    NewEntry {
        ts,
        record_alias: None,
        actor: Actor::System,
        outcome: Outcome::Ok,
        kind: EventKind::new(STORE_CREATED),
        details: vec![DetailValue::FormatVersion(format_version)],
    }
}

/// Create the `change_log` table and its triggers inside `tx`.
pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
    sql::execute_batch(tx, CREATE_CHANGE_LOG).map_err(|e| store_failed(&e))
}

/// Append `new` as the next entry inside `tx`: the previous entry's `seq` and hash are read in
/// `tx`, the entry is sealed, and its row is inserted. Nothing is kept unless the caller commits.
pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error> {
    let last: Option<(i64, String)> =
        sql::query_row(tx, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(|e| store_failed(&e))?;
    let unreadable = Error::StoreFailed { cause: Cause::None };
    let (seq, prev_hash) = match last {
        None => (0, ChainHash::GENESIS),
        Some((last_seq, last_hash)) => {
            let next = u64::try_from(last_seq)
                .ok()
                .and_then(|s| s.checked_add(1))
                .ok_or_else(|| unreadable.clone())?;
            let prev = ChainHash::from_hex(&last_hash).ok_or_else(|| unreadable.clone())?;
            (next, prev)
        }
    };
    let sealed = ChainedEntry::seal(
        LogEntryView {
            seq,
            ts: new.ts,
            record_alias: new.record_alias,
            actor: new.actor,
            outcome: new.outcome,
            kind: new.kind,
            details: new.details,
        },
        prev_hash,
    )?;
    let entry = sealed.entry();
    let ts = to_rfc3339(entry.ts).map_err(|_| unreadable.clone())?;
    let details = details_text(&entry.details).ok_or_else(|| unreadable.clone())?;
    sql::execute(
        tx,
        INSERT_ENTRY,
        params![
            i64::try_from(entry.seq).map_err(|_| unreadable)?,
            ts,
            entry.record_alias,
            actor_text(entry.actor),
            outcome_text(entry.outcome),
            entry.kind.as_str(),
            details,
            sealed.prev_hash().to_hex(),
            sealed.hash().to_hex(),
        ],
    )
    .map_err(|e| store_failed(&e))?;
    Ok(sealed)
}

/// The entries whose `seq` lies in `range` (T077's read half, D63-A). Not yet: wave 5a, S2.
pub fn read(_conn: &Connection, _range: Range<u64>) -> Result<Vec<Option<LogEntryView>>, Error> {
    Ok(Vec::new())
}

/// The `details` member as stored: the canonical JSON object of each key's stored text, the same
/// object that is inside the hashed body (D17-A).
fn details_text(details: &[DetailValue]) -> Option<String> {
    let mut map = Map::new();
    for value in details {
        map.insert(
            value.key().as_str().to_string(),
            Value::String(value.to_stored()),
        );
    }
    serde_json_canonicalizer::to_string(&Value::Object(map)).ok()
}

fn actor_text(actor: Actor) -> &'static str {
    match actor {
        Actor::Owner => "owner",
        Actor::System => "system",
    }
}

fn outcome_text(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Ok => "ok",
        Outcome::Refused => "refused",
        Outcome::Failed => "failed",
    }
}

pub(crate) fn store_failed(e: &rusqlite::Error) -> Error {
    let cause = match e {
        rusqlite::Error::SqliteFailure(err, _) => Cause::Sqlite(err.extended_code),
        _ => Cause::None,
    };
    Error::StoreFailed { cause }
}
