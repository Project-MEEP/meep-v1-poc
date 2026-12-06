//! The stored change log (spec 002 T034; FR-013, FR-014, FR-015, PLAN-17, PLAN-18).
//! One `change_log` row per entry: the members of the hashed body (data-model.md change_log.seq,
//! change_log.kind, change_log.prev_hash) plus its hash (change_log.hash). Triggers refuse any
//! update or delete of a row and any insert that is not the next `seq`. An append runs inside the
//! caller's transaction and reads the previous hash in that same transaction, so the entry lands
//! with the change it records or not at all. `read` gives entries back by `seq` (T077's read half,
//! D63-A). Every append also moves the one-row `change_log_head` to the new last entry in the same
//! transaction, so `verify` can tell a chain cut short from a whole one (D66-A); `verify`
//! recomputes the chain from its genesis entry and checks it against that head (T077, D67-A).

use crate::sql;
use meep_core::change_log::{ChainHash, ChainedEntry, StoredBody, stored_body_hash};
use meep_core::clock::{parse_rfc3339, to_rfc3339};
use meep_core::detail::{DetailKey, DetailValue};
use meep_core::errors::{Cause, Error};
use meep_core::ports::{Actor, EventKind, LogEntryView, Outcome};
use rusqlite::types::ValueRef;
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
END;
CREATE TABLE change_log_head (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    seq INTEGER NOT NULL CHECK (seq >= 0),
    hash TEXT NOT NULL CHECK (length(hash) = 64)
) STRICT;";

const SELECT_LAST: &str = "SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1";

const SELECT_RANGE: &str = "SELECT seq, ts, record_alias, actor, outcome, kind, details
    FROM change_log WHERE seq >= ?1 AND seq < ?2 ORDER BY seq";

const SELECT_CHAIN: &str =
    "SELECT seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash
    FROM change_log ORDER BY seq";

const SELECT_HEAD: &str = "SELECT seq, hash FROM change_log_head WHERE id = 1";

const SET_HEAD: &str = "INSERT INTO change_log_head (id, seq, hash) VALUES (1, ?1, ?2)
    ON CONFLICT (id) DO UPDATE SET seq = excluded.seq, hash = excluded.hash";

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

/// Create the `change_log` table, its triggers and its one-row head inside `tx`.
pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
    sql::execute_batch(tx, CREATE_CHANGE_LOG).map_err(|e| store_failed(&e))
}

/// Append `new` as the next entry inside `tx`: the previous entry's `seq` and hash are read in
/// `tx`, the entry is sealed, its row is inserted and the head moves to it (D66-A). When the head
/// does not name the last entry, nothing is written and the append fails with `ChainBroken` where
/// `verify` would (D67-A). Nothing is kept unless the caller commits.
pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error> {
    let (seq, prev_hash) = chain_end(tx)?;
    let unreadable = Error::StoreFailed { cause: Cause::None };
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
    let stored_seq = i64::try_from(entry.seq).map_err(|_| unreadable)?;
    sql::execute(
        tx,
        INSERT_ENTRY,
        params![
            stored_seq,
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
    sql::execute(tx, SET_HEAD, params![stored_seq, sealed.hash().to_hex()])
        .map_err(|e| store_failed(&e))?;
    Ok(sealed)
}

/// The next `seq` and the last entry's hash, read inside `tx`, when the head names the last
/// entry (or the log is empty and has no head). Otherwise the log was cut or changed outside Meep,
/// and writing would hide that: `ChainBroken` at the position `verify` names (D66-A, D67-A). Every
/// write checks it first: `append` before it inserts, and destroying a record key, which logs
/// nothing, before it destroys (contracts/ports.md).
pub fn chain_end(tx: &Transaction<'_>) -> Result<(u64, ChainHash), Error> {
    let last: Option<(i64, String)> =
        sql::query_row(tx, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(|e| store_failed(&e))?;
    let unreadable = Error::StoreFailed { cause: Cause::None };
    let (next, last_hash) = match last {
        None => (0, ChainHash::GENESIS),
        Some((last_seq, last_hash)) => {
            let next = u64::try_from(last_seq)
                .ok()
                .and_then(|s| s.checked_add(1))
                .ok_or_else(|| unreadable.clone())?;
            let hash = ChainHash::from_hex(&last_hash).ok_or(unreadable)?;
            (next, hash)
        }
    };
    match head_break(read_head(tx)?, next, last_hash) {
        None => Ok((next, last_hash)),
        Some(first_seq) => Err(Error::ChainBroken { first_seq }),
    }
}

/// Recompute the chain from its genesis entry (contracts/ports.md `verify`; T077, FR-013, PLAN-17):
/// the number of entries checked, or `ChainBroken { first_seq }` naming the first position where
/// the chain deviates (D67-A). Each entry must be the next `seq`, hold readable members, link to
/// the hash before it and hash to its own stored `hash`; the last must be the one `change_log_head`
/// names, so a chain cut short is caught too (D66-A, SC-003). Integrity only: the kind, detail keys
/// and values are hashed as stored and never checked against this version's registry, so an entry
/// written by a newer Meep still verifies (T077, T080, LOG-02 item B). Only an error from a query
/// itself is `StoreFailed`.
pub fn verify(conn: &Connection) -> Result<u64, Error> {
    // The rows and the head are read in one snapshot, so a save committed by another connection
    // between the two reads cannot make a whole chain look broken (T074, FR-041). A savepoint
    // works whether or not the caller is already inside a transaction.
    sql::execute_batch(conn, "SAVEPOINT verify_chain").map_err(|e| store_failed(&e))?;
    let checked = check_chain(conn);
    sql::execute_batch(conn, "RELEASE verify_chain").map_err(|e| store_failed(&e))?;
    checked
}

/// The chain check itself, for `verify`, which runs it inside one read snapshot.
fn check_chain(conn: &Connection) -> Result<u64, Error> {
    let rows =
        sql::query_rows(conn, SELECT_CHAIN, [], ChainRow::read).map_err(|e| store_failed(&e))?;
    let mut next: u64 = 0;
    let mut prev = ChainHash::GENESIS;
    for row in rows {
        prev = row
            .check(next, prev)
            .ok_or(Error::ChainBroken { first_seq: next })?;
        next += 1;
    }
    match head_break(read_head(conn)?, next, prev) {
        None => Ok(next),
        Some(first_seq) => Err(Error::ChainBroken { first_seq }),
    }
}

/// The one `change_log_head` row: its `seq` and `hash`, each `None` when it does not read; `None`
/// when there is no row.
type Head = Option<(Option<u64>, Option<ChainHash>)>;

fn read_head(conn: &Connection) -> Result<Head, Error> {
    sql::query_row(conn, SELECT_HEAD, [], |r| {
        Ok((
            r.get_ref(0)?
                .as_i64()
                .ok()
                .and_then(|s| u64::try_from(s).ok()),
            r.get_ref(1)?.as_str().ok().and_then(ChainHash::from_hex),
        ))
    })
    .optional()
    .map_err(|e| store_failed(&e))
}

/// Where a log of `next` entries, the last with hash `last`, and its head disagree (D66-A,
/// D67-A): `None` when the head names exactly the last entry, or there are no entries and no head.
/// A head on the last entry with another hash names that entry; a head behind it names the entry
/// after the head; a missing or unreadable head, or one beyond the end, names the position after
/// the last entry. `verify` and `append` both use it, so they judge the end of the chain alike.
fn head_break(head: Head, next: u64, last: ChainHash) -> Option<u64> {
    match head {
        None if next == 0 => None,
        Some((Some(seq), Some(hash))) if seq.checked_add(1) == Some(next) => {
            (hash != last).then_some(seq)
        }
        Some((Some(seq), _)) if seq < next => Some(seq + 1),
        _ => Some(next),
    }
}

/// One `change_log` row as stored, for `verify`. A member that is not text (or, for `seq`, not an
/// integer) reads as `None`; `record_alias` is `Some(None)` when it is SQL NULL.
struct ChainRow {
    seq: Option<i64>,
    ts: Option<String>,
    record_alias: Option<Option<String>>,
    actor: Option<String>,
    outcome: Option<String>,
    kind: Option<String>,
    details: Option<String>,
    prev_hash: Option<String>,
    hash: Option<String>,
}

impl ChainRow {
    fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChainRow> {
        let text = |i| -> rusqlite::Result<Option<String>> {
            Ok(r.get_ref(i)?.as_str().ok().map(str::to_owned))
        };
        let record_alias = match r.get_ref(2)? {
            ValueRef::Null => Some(None),
            value => value.as_str().ok().map(|alias| Some(alias.to_owned())),
        };
        Ok(ChainRow {
            seq: r.get_ref(0)?.as_i64().ok(),
            ts: text(1)?,
            record_alias,
            actor: text(3)?,
            outcome: text(4)?,
            kind: text(5)?,
            details: text(6)?,
            prev_hash: text(7)?,
            hash: text(8)?,
        })
    }

    /// This row's own hash, when it is entry `expected`, links to `prev` and hashes to its stored
    /// `hash`; otherwise `None`, and the chain breaks here (D67-A).
    fn check(&self, expected: u64, prev: ChainHash) -> Option<ChainHash> {
        if u64::try_from(self.seq?).ok()? != expected {
            return None;
        }
        if ChainHash::from_hex(self.prev_hash.as_deref()?)? != prev {
            return None;
        }
        let details: Map<String, Value> = serde_json::from_str(self.details.as_deref()?).ok()?;
        let body = StoredBody {
            seq: expected,
            ts: self.ts.as_deref()?,
            record_alias: self.record_alias.as_ref()?.as_deref(),
            actor: self.actor.as_deref()?,
            outcome: self.outcome.as_deref()?,
            kind: self.kind.as_deref()?,
            details: &details,
        };
        let stored = ChainHash::from_hex(self.hash.as_deref()?)?;
        (stored_body_hash(&body, prev).ok()? == stored).then_some(stored)
    }
}

/// The entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md `read`; T077's
/// read half, D63-A). An entry whose row is not what `append` writes is `None` in its place, so the
/// caller can leave it out and count it (D51-C, D54-A); only an error from the query itself fails.
/// The hash columns are not read: checking the chain is `verify` (T077).
pub fn read(conn: &Connection, range: Range<u64>) -> Result<Vec<Option<LogEntryView>>, Error> {
    let bound = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    sql::query_rows(
        conn,
        SELECT_RANGE,
        params![bound(range.start), bound(range.end)],
        StoredEntry::read,
    )
    .map(|rows| rows.into_iter().map(StoredEntry::view).collect())
    .map_err(|e| store_failed(&e))
}

/// One `change_log` row's body columns as stored. A column that is not what `append` writes is
/// `None`; `record_alias` is `Some(None)` when it is SQL NULL (a store-level entry).
struct StoredEntry {
    seq: Option<i64>,
    ts: Option<String>,
    record_alias: Option<Option<String>>,
    actor: Option<String>,
    outcome: Option<String>,
    kind: Option<String>,
    details: Option<String>,
}

impl StoredEntry {
    /// Columns 0 to 6 of `r`. Text that is not valid UTF-8, or a value of another type, reads as
    /// `None`, so the entry is left out instead of failing the read (PL-64).
    fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredEntry> {
        let text = |i| -> rusqlite::Result<Option<String>> {
            Ok(r.get_ref(i)?.as_str().ok().map(str::to_owned))
        };
        let record_alias = match r.get_ref(2)? {
            ValueRef::Null => Some(None),
            value => value.as_str().ok().map(|alias| Some(alias.to_owned())),
        };
        Ok(StoredEntry {
            seq: r.get_ref(0)?.as_i64().ok(),
            ts: text(1)?,
            record_alias,
            actor: text(3)?,
            outcome: text(4)?,
            kind: text(5)?,
            details: text(6)?,
        })
    }

    /// The entry, or `None` when any column is not what `append` writes.
    fn view(self) -> Option<LogEntryView> {
        let ts_text = self.ts?;
        let ts = parse_rfc3339(&ts_text).ok()?;
        if to_rfc3339(ts).ok()? != ts_text {
            return None;
        }
        Some(LogEntryView {
            seq: u64::try_from(self.seq?).ok()?,
            ts,
            record_alias: self.record_alias?,
            actor: actor_from(&self.actor?)?,
            outcome: outcome_from(&self.outcome?)?,
            kind: EventKind::new(self.kind?),
            details: details_from(&self.details?)?,
        })
    }
}

/// The details of a stored `details` member, in key order, or `None` when it is not a JSON object
/// of known keys, each holding the canonical text of a value of its key's type.
fn details_from(text: &str) -> Option<Vec<DetailValue>> {
    let map: Map<String, Value> = serde_json::from_str(text).ok()?;
    map.iter()
        .map(|(key, value)| {
            let key = DetailKey::from_code(key).ok()?;
            DetailValue::from_stored(key, value.as_str()?).ok()
        })
        .collect()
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

fn actor_from(text: &str) -> Option<Actor> {
    match text {
        "owner" => Some(Actor::Owner),
        "system" => Some(Actor::System),
        _ => None,
    }
}

fn outcome_from(text: &str) -> Option<Outcome> {
    match text {
        "ok" => Some(Outcome::Ok),
        "refused" => Some(Outcome::Refused),
        "failed" => Some(Outcome::Failed),
        _ => None,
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
