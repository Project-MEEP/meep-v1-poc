//! The stored change log (spec 002 T033; FR-013, FR-014, FR-015, PLAN-17, PLAN-18): the rows of
//! `change_log` hold exactly the entry body (data-model.md change_log.seq, change_log.prev_hash,
//! change_log.hash), triggers refuse any update or delete of a row, and an append is part of the
//! caller's transaction; and `read` gives the entries back by `seq`, with `None` in place of a row
//! that is not what `append` writes (T077's read half, D63-A). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::change_log::{ChainHash, ChainedEntry, canonical_body};
use meep_core::clock::parse_rfc3339;
use meep_core::detail::DetailValue;
use meep_core::ports::{Actor, EventKind, Outcome};
use meep_storage::log_store::{self, NewEntry};
use rusqlite::Connection;
use serde_json::{Map, Value};

const TS: &str = "2026-11-29T16:00:00Z";
const ALIAS: &str = "alias-0001";
const ADDRESS: &str = "Alpha.Meep.Personal.Notes.Sample";
const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The columns of `change_log`, in order: the entry body's members plus its own hash.
const COLUMNS: [&str; 9] = [
    "seq",
    "ts",
    "record_alias",
    "actor",
    "outcome",
    "kind",
    "details",
    "prev_hash",
    "hash",
];

/// One stored row, as text and numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    seq: i64,
    ts: String,
    record_alias: Option<String>,
    actor: String,
    outcome: String,
    kind: String,
    details: String,
    prev_hash: String,
    hash: String,
}

fn genesis() -> NewEntry {
    log_store::genesis(parse_rfc3339(TS).unwrap(), 1)
}

fn record_created() -> NewEntry {
    NewEntry {
        ts: parse_rfc3339(TS).unwrap(),
        record_alias: Some(ALIAS.to_string()),
        actor: Actor::Owner,
        outcome: Outcome::Ok,
        kind: EventKind::new("record_created"),
        details: vec![DetailValue::Address(Address::parse(ADDRESS).unwrap())],
    }
}

/// An in-memory database with the `change_log` table and its triggers.
fn log_db() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    let tx = conn.transaction().unwrap();
    log_store::create(&tx).unwrap();
    tx.commit().unwrap();
    conn
}

/// `log_db` holding the genesis entry and one `record_created` entry.
fn two_entries() -> (Connection, Vec<ChainedEntry>) {
    let mut conn = log_db();
    let tx = conn.transaction().unwrap();
    let sealed = vec![
        log_store::append(&tx, genesis()).unwrap(),
        log_store::append(&tx, record_created()).unwrap(),
    ];
    tx.commit().unwrap();
    (conn, sealed)
}

fn rows(conn: &Connection) -> Vec<Row> {
    let mut stmt = conn
        .prepare(
            "SELECT seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash
             FROM change_log ORDER BY seq",
        )
        .unwrap();
    stmt.query_map([], |r| {
        Ok(Row {
            seq: r.get(0)?,
            ts: r.get(1)?,
            record_alias: r.get(2)?,
            actor: r.get(3)?,
            outcome: r.get(4)?,
            kind: r.get(5)?,
            details: r.get(6)?,
            prev_hash: r.get(7)?,
            hash: r.get(8)?,
        })
    })
    .unwrap()
    .map(|row| row.unwrap())
    .collect()
}

/// The entry body rebuilt from a stored row's columns, in canonical form.
fn body_from_row(row: &Row) -> Vec<u8> {
    let mut body = Map::new();
    body.insert("seq".to_string(), Value::from(row.seq));
    body.insert("ts".to_string(), Value::String(row.ts.clone()));
    body.insert(
        "record_alias".to_string(),
        row.record_alias.clone().map_or(Value::Null, Value::String),
    );
    body.insert("actor".to_string(), Value::String(row.actor.clone()));
    body.insert("outcome".to_string(), Value::String(row.outcome.clone()));
    body.insert("kind".to_string(), Value::String(row.kind.clone()));
    body.insert(
        "details".to_string(),
        serde_json::from_str(&row.details).unwrap(),
    );
    body.insert(
        "prev_hash".to_string(),
        Value::String(row.prev_hash.clone()),
    );
    serde_json_canonicalizer::to_vec(&Value::Object(body)).unwrap()
}

/// True when `result` failed because a trigger raised (SQLITE_CONSTRAINT_TRIGGER).
fn refused_by_trigger(result: rusqlite::Result<usize>) -> bool {
    matches!(result, Err(rusqlite::Error::SqliteFailure(e, _))
        if e.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER)
}

/// data-model.md change_log: the table has exactly the body's members plus `hash`, and nothing
/// else (no record id, no content).
#[test]
fn the_table_has_exactly_the_body_columns() {
    let conn = log_db();
    let mut stmt = conn
        .prepare("SELECT name FROM pragma_table_info('change_log') ORDER BY cid")
        .unwrap();
    let names: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|n| n.unwrap())
        .collect();
    assert_eq!(names, COLUMNS);
}

/// FR-013, PLAN-17 (change_log.seq, change_log.prev_hash, change_log.hash): each row rebuilds the
/// exact canonical body that was hashed, and stores that hash.
#[test]
fn rows_hold_exactly_the_entry_body() {
    let (conn, sealed) = two_entries();
    let stored = rows(&conn);
    assert_eq!(stored.len(), 2);
    for (row, entry) in stored.iter().zip(&sealed) {
        let expected = canonical_body(entry.entry(), entry.prev_hash()).unwrap();
        assert_eq!(body_from_row(row), expected, "body of seq {}", row.seq);
        assert_eq!(row.hash, entry.hash().to_hex(), "hash of seq {}", row.seq);
        assert_eq!(row.prev_hash, entry.prev_hash().to_hex());
    }
    assert_eq!(stored[0].seq, 0);
    assert_eq!(stored[1].seq, 1);
    assert_eq!(stored[1].prev_hash, stored[0].hash, "the chain links");
}

/// PLAN-17, contracts/change-log-entry.md: the genesis entry is `store_created` at seq 0, by the
/// system, with no record and only `format_version`, linked to 64 zeros.
#[test]
fn the_genesis_entry_is_store_created_at_seq_zero() {
    let (conn, _) = two_entries();
    let first = rows(&conn).remove(0);
    assert_eq!(
        first,
        Row {
            seq: 0,
            ts: TS.to_string(),
            record_alias: None,
            actor: "system".to_string(),
            outcome: "ok".to_string(),
            kind: "store_created".to_string(),
            details: r#"{"format_version":"1"}"#.to_string(),
            prev_hash: ZEROS.to_string(),
            hash: first.hash.clone(),
        }
    );
    assert_eq!(first.prev_hash, ChainHash::GENESIS.to_hex());
    let second = rows(&conn).remove(1);
    assert_eq!(second.record_alias.as_deref(), Some(ALIAS));
    assert_eq!(second.actor, "owner");
    assert_eq!(
        second.details,
        r#"{"address":"Alpha.Meep.Personal.Notes.Sample"}"#
    );
}

/// FR-013, FR-014: triggers refuse every way of changing or removing a stored row, and the rows
/// are unchanged afterwards.
#[test]
fn triggers_refuse_any_update_or_delete() {
    let (conn, _) = two_entries();
    let before = rows(&conn);
    let attempts = [
        "UPDATE change_log SET kind = 'record_deleted' WHERE seq = 1",
        "UPDATE change_log SET hash = prev_hash",
        "DELETE FROM change_log WHERE seq = 1",
        "DELETE FROM change_log",
        // A REPLACE removes the old row without firing delete triggers; the insert trigger
        // refuses it because its seq is not the next one.
        "INSERT OR REPLACE INTO change_log
             (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
             SELECT seq, ts, record_alias, actor, outcome, 'record_deleted', details, prev_hash, hash
             FROM change_log WHERE seq = 1",
        "INSERT INTO change_log
             (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
             SELECT seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash
             FROM change_log WHERE seq = 1
             ON CONFLICT (seq) DO UPDATE SET kind = 'record_deleted'",
    ];
    for sql in attempts {
        assert!(refused_by_trigger(conn.execute(sql, [])), "refused: {sql}");
    }
    assert_eq!(rows(&conn), before, "no row changed");
}

/// FR-013: a row can only be added as the next entry; a gap in `seq` is refused.
#[test]
fn an_insert_out_of_sequence_is_refused() {
    let (conn, _) = two_entries();
    let before = rows(&conn);
    let gap = "INSERT INTO change_log
         (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
         SELECT 5, ts, record_alias, actor, outcome, kind, details, hash, hash
         FROM change_log WHERE seq = 1";
    assert!(refused_by_trigger(conn.execute(gap, [])));
    assert_eq!(rows(&conn), before);
}

/// FR-015, PLAN-18: an append is part of the caller's transaction, so a rolled-back transaction
/// leaves no entry, even after several appends.
#[test]
fn a_rolled_back_transaction_leaves_no_entry() {
    let mut conn = log_db();
    {
        let tx = conn.transaction().unwrap();
        log_store::append(&tx, genesis()).unwrap();
        log_store::append(&tx, record_created()).unwrap();
        assert_eq!(rows(&tx).len(), 2, "visible inside the transaction");
        // Dropped without commit: rolled back.
    }
    assert!(rows(&conn).is_empty());
}

/// FR-015: a later failure in the same transaction takes the append with it.
#[test]
fn a_failure_after_the_append_takes_the_entry_with_it() {
    let mut conn = log_db();
    let tx = conn.transaction().unwrap();
    log_store::append(&tx, genesis()).unwrap();
    assert!(
        tx.execute("INSERT INTO no_such_table VALUES (1)", [])
            .is_err()
    );
    tx.rollback().unwrap();
    assert!(rows(&conn).is_empty());
}

/// PLAN-17: the previous hash is read in the appending transaction, so an entry appended in a
/// later transaction links to the last committed one.
#[test]
fn a_later_transaction_links_to_the_last_committed_entry() {
    let mut conn = log_db();
    let tx = conn.transaction().unwrap();
    let first = log_store::append(&tx, genesis()).unwrap();
    tx.commit().unwrap();

    let tx = conn.transaction().unwrap();
    let second = log_store::append(&tx, record_created()).unwrap();
    tx.commit().unwrap();

    assert_eq!(second.entry().seq, 1);
    assert_eq!(second.prev_hash(), first.hash());
    assert_eq!(rows(&conn).len(), 2);
}

/// PLAN-17: the first entry of an empty log gets seq 0 and the zero link, whatever its kind.
#[test]
fn the_first_entry_gets_seq_zero_and_the_zero_link() {
    let mut conn = log_db();
    let tx = conn.transaction().unwrap();
    let first = log_store::append(&tx, record_created()).unwrap();
    tx.commit().unwrap();
    // The first entry always gets seq 0 and the zero link; the genesis kind is the caller's job,
    // and store creation is the one caller that writes it.
    assert_eq!(first.entry().seq, 0);
    assert_eq!(first.prev_hash(), ChainHash::GENESIS);
}

/// An in-memory log whose rows can be edited: the update trigger is dropped, as only a damaged or
/// hand-edited store could be.
fn editable(conn: &Connection) {
    conn.execute_batch("DROP TRIGGER change_log_no_update")
        .unwrap();
}

/// T077 (read half, D63-A): `read` gives back exactly what `append` wrote, in `seq` order.
#[test]
fn read_gives_back_the_appended_entries_in_seq_order() {
    let (conn, sealed) = two_entries();
    let expected: Vec<_> = sealed.iter().map(|s| Some(s.entry().clone())).collect();
    assert_eq!(log_store::read(&conn, 0..u64::MAX).unwrap(), expected);
}

/// contracts/ports.md `read(range)`: only the entries whose `seq` lies in the range.
#[test]
fn read_gives_only_the_entries_in_the_range() {
    let (conn, sealed) = two_entries();
    assert_eq!(
        log_store::read(&conn, 1..2).unwrap(),
        [Some(sealed[1].entry().clone())]
    );
    assert_eq!(
        log_store::read(&conn, 0..1).unwrap(),
        [Some(sealed[0].entry().clone())]
    );
    assert!(log_store::read(&conn, 1..1).unwrap().is_empty());
    assert!(log_store::read(&conn, 2..u64::MAX).unwrap().is_empty());
}

/// PL-64, D51-C, D54-A: a row that is not what `append` writes reads as `None` in its place, the
/// other entries still read, and nothing fails. One damage per column the reader decodes.
#[test]
fn a_row_append_did_not_write_reads_as_none_in_its_place() {
    let damages = [
        "UPDATE change_log SET ts = 'not a time' WHERE seq = 1",
        "UPDATE change_log SET ts = '2026-11-29T16:00:00+00:00' WHERE seq = 1",
        "UPDATE change_log SET ts = CAST(x'80' AS TEXT) WHERE seq = 1",
        "UPDATE change_log SET record_alias = CAST(x'80' AS TEXT) WHERE seq = 1",
        "UPDATE change_log SET kind = CAST(x'80' AS TEXT) WHERE seq = 1",
        "UPDATE change_log SET details = 'not json' WHERE seq = 1",
        "UPDATE change_log SET details = '[]' WHERE seq = 1",
        "UPDATE change_log SET details = '{\"address\":\"not an address\"}' WHERE seq = 1",
        "UPDATE change_log SET details = '{\"address\":1}' WHERE seq = 1",
        "UPDATE change_log SET details = '{\"never_a_key\":\"1\"}' WHERE seq = 1",
        "UPDATE change_log SET details = '{\"notice_id\":\"newer-notice\"}' WHERE seq = 1",
        "UPDATE change_log SET details = CAST(x'80' AS TEXT) WHERE seq = 1",
    ];
    for damage in damages {
        let (conn, sealed) = two_entries();
        editable(&conn);
        assert_eq!(conn.execute(damage, []).unwrap(), 1, "{damage}");
        assert_eq!(
            log_store::read(&conn, 0..u64::MAX).unwrap(),
            [Some(sealed[0].entry().clone()), None],
            "{damage}"
        );
    }
}

/// data-model.md state transitions: creating a store writes the genesis entry in the same
/// transaction as the header, and the created store's log refuses a delete.
#[cfg(feature = "plaintext-test-store")]
#[test]
fn store_creation_writes_the_genesis_entry() {
    use meep_core::clock::FixedClock;
    use meep_storage::store::Store;

    let dir = tempfile::tempdir().unwrap();
    let clock = FixedClock::new(parse_rfc3339(TS).unwrap());
    drop(Store::create_plaintext(dir.path(), &clock).unwrap());
    let conn = Connection::open(dir.path().join("store.db")).unwrap();
    let stored = rows(&conn);
    assert_eq!(stored.len(), 1, "only the genesis entry");
    let genesis = &stored[0];
    assert_eq!(genesis.seq, 0);
    assert_eq!(genesis.ts, TS);
    assert_eq!(genesis.kind, "store_created");
    assert_eq!(genesis.actor, "system");
    assert_eq!(genesis.record_alias, None);
    assert_eq!(genesis.details, r#"{"format_version":"1"}"#);
    assert_eq!(genesis.prev_hash, ZEROS);
    assert!(refused_by_trigger(
        conn.execute("DELETE FROM change_log", [])
    ));
    assert_eq!(rows(&conn).len(), 1);
}
