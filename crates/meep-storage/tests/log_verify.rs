//! Verifying the stored change log (spec 002 T071, T077; FR-013, SC-003, PLAN-17): an untouched
//! chain verifies and reports how many entries it checked; editing a member of an entry, deleting
//! an entry (in the middle or at the end), swapping two entries, leaving a gap in `seq` or breaking
//! the genesis link each fail, naming the first position where the chain deviates (D66-A, D67-A);
//! and an entry written by a newer Meep still verifies (integrity only, T077, T080). Cites
//! data-model.md change_log.seq, change_log.prev_hash, change_log.hash. A change made outside Meep
//! is simulated by dropping the append-only triggers first, as a hand edit of the file could.
//! Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::change_log::{ChainHash, StoredBody, stored_body_hash};
use meep_core::clock::parse_rfc3339;
use meep_core::detail::{DetailValue, NoticeMark, PartRole};
use meep_core::errors::Error;
use meep_core::ports::{Actor, EventKind, Outcome};
use meep_storage::log_store::{self, NewEntry};
use rusqlite::Connection;
use serde_json::{Map, Value};

const TS: &str = "2026-11-29T16:00:00Z";
const ADDRESS: &str = "Alpha.Meep.Personal.Notes.Sample";

fn entry(kind: &str, alias: Option<&str>, details: Vec<DetailValue>) -> NewEntry {
    NewEntry {
        ts: parse_rfc3339(TS).unwrap(),
        record_alias: alias.map(str::to_string),
        actor: Actor::Owner,
        outcome: Outcome::Ok,
        kind: EventKind::new(kind),
        details,
    }
}

fn address() -> DetailValue {
    DetailValue::Address(Address::parse(ADDRESS).unwrap())
}

/// The genesis entry and three record entries.
fn four_entries() -> Vec<NewEntry> {
    vec![
        log_store::genesis(parse_rfc3339(TS).unwrap(), 1),
        entry("record_created", Some("alias-0001"), vec![address()]),
        entry("record_updated", Some("alias-0001"), vec![address()]),
        entry("record_deleted", Some("alias-0001"), vec![]),
    ]
}

/// A database with the change log, holding `entries`, each appended in its own transaction.
fn log_with(conn: &mut Connection, entries: Vec<NewEntry>) {
    let tx = conn.transaction().unwrap();
    log_store::create(&tx).unwrap();
    tx.commit().unwrap();
    for new in entries {
        let tx = conn.transaction().unwrap();
        log_store::append(&tx, new).unwrap();
        tx.commit().unwrap();
    }
}

fn four() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    log_with(&mut conn, four_entries());
    conn
}

/// What a hand edit outside Meep could do first: drop the append-only triggers.
fn drop_triggers(conn: &Connection) {
    conn.execute_batch(
        "DROP TRIGGER change_log_no_update;
         DROP TRIGGER change_log_no_delete;
         DROP TRIGGER change_log_next_seq_only;",
    )
    .unwrap();
}

fn broken(first_seq: u64) -> Result<u64, Error> {
    Err(Error::ChainBroken { first_seq })
}

/// The stored hash of entry `seq`.
fn stored_hash(conn: &Connection, seq: i64) -> String {
    conn.query_row("SELECT hash FROM change_log WHERE seq = ?1", [seq], |r| {
        r.get(0)
    })
    .unwrap()
}

/// The hash `append` would give entry `seq` as it is stored now, linked to `prev`.
fn rehash(conn: &Connection, seq: i64, prev: ChainHash) -> ChainHash {
    conn.query_row(
        "SELECT ts, record_alias, actor, outcome, kind, details FROM change_log WHERE seq = ?1",
        [seq],
        |r| {
            let ts: String = r.get(0)?;
            let alias: Option<String> = r.get(1)?;
            let actor: String = r.get(2)?;
            let outcome: String = r.get(3)?;
            let kind: String = r.get(4)?;
            let details: String = r.get(5)?;
            let details: Map<String, Value> = serde_json::from_str(&details).unwrap();
            Ok(stored_body_hash(
                &StoredBody {
                    seq: u64::try_from(seq).unwrap(),
                    ts: &ts,
                    record_alias: alias.as_deref(),
                    actor: &actor,
                    outcome: &outcome,
                    kind: &kind,
                    details: &details,
                },
                prev,
            )
            .unwrap())
        },
    )
    .unwrap()
}

// FR-013: an untouched chain verifies and reports the number of entries checked.
#[test]
fn an_untouched_chain_verifies_and_reports_its_count() {
    assert_eq!(log_store::verify(&four()), Ok(4));
}

// PLAN-17: a log with no entries verifies with a count of none.
#[test]
fn an_empty_log_verifies_with_no_entries() {
    let mut conn = Connection::open_in_memory().unwrap();
    log_with(&mut conn, vec![]);
    assert_eq!(log_store::verify(&conn), Ok(0));
}

// T077: append and verify hash the same bytes, for every kind of detail value.
#[test]
fn every_detail_value_append_writes_verifies() {
    let mut conn = Connection::open_in_memory().unwrap();
    let details = vec![
        vec![DetailValue::FormatVersion(1)],
        vec![address()],
        vec![DetailValue::ChangedParts(vec![
            (PartRole::Family, 2),
            (PartRole::Particle, 1),
        ])],
        vec![
            DetailValue::AsOf(parse_rfc3339(TS).unwrap()),
            DetailValue::RecordCount(3),
        ],
        vec![DetailValue::Date(parse_rfc3339(TS).unwrap().date())],
        vec![DetailValue::EntrySeq(1)],
        vec![DetailValue::Notice(NoticeMark::Raised)],
    ];
    let count = u64::try_from(details.len()).unwrap();
    log_with(
        &mut conn,
        details
            .into_iter()
            .map(|d| entry("an_event", Some("alias-0001"), d))
            .collect(),
    );
    assert_eq!(log_store::verify(&conn), Ok(count));
}

// SC-003, D67-A: editing any member of one entry's body breaks the chain at that entry.
#[test]
fn editing_any_member_of_an_entry_breaks_the_chain_there() {
    let edits = [
        "UPDATE change_log SET ts = '2026-11-29T16:00:01Z' WHERE seq = 2",
        "UPDATE change_log SET record_alias = 'alias-0002' WHERE seq = 2",
        "UPDATE change_log SET record_alias = NULL WHERE seq = 2",
        "UPDATE change_log SET actor = 'system' WHERE seq = 2",
        "UPDATE change_log SET outcome = 'refused' WHERE seq = 2",
        "UPDATE change_log SET kind = 'record_created' WHERE seq = 2",
        "UPDATE change_log SET details = '{}' WHERE seq = 2",
        "UPDATE change_log SET prev_hash = hash WHERE seq = 2",
        "UPDATE change_log SET hash = prev_hash WHERE seq = 2",
    ];
    for edit in edits {
        let conn = four();
        drop_triggers(&conn);
        conn.execute(edit, []).unwrap();
        assert_eq!(log_store::verify(&conn), broken(2), "{edit}");
    }
}

// PL-64: a member that cannot be read as stored breaks the chain at its entry, never a panic.
#[test]
fn a_member_that_does_not_read_breaks_the_chain_there() {
    let edits = [
        "UPDATE change_log SET ts = CAST(x'80' AS TEXT) WHERE seq = 1",
        "UPDATE change_log SET record_alias = CAST(x'80' AS TEXT) WHERE seq = 1",
        "UPDATE change_log SET kind = CAST(x'80' AS TEXT) WHERE seq = 1",
        "UPDATE change_log SET details = 'not json' WHERE seq = 1",
        "UPDATE change_log SET details = '[]' WHERE seq = 1",
        "UPDATE change_log SET details = CAST(x'80' AS TEXT) WHERE seq = 1",
        "UPDATE change_log SET prev_hash = upper(prev_hash) WHERE seq = 1",
        "UPDATE change_log SET hash = replace(hash, substr(hash, 1, 1), 'z') WHERE seq = 1",
    ];
    for edit in edits {
        let conn = four();
        drop_triggers(&conn);
        conn.execute(edit, []).unwrap();
        assert_eq!(log_store::verify(&conn), broken(1), "{edit}");
    }
}

// SC-003, D67-A: a deleted entry in the middle is named by its own seq.
#[test]
fn a_deleted_middle_entry_is_named_by_its_own_seq() {
    let conn = four();
    drop_triggers(&conn);
    conn.execute("DELETE FROM change_log WHERE seq = 1", [])
        .unwrap();
    assert_eq!(log_store::verify(&conn), broken(1));
}

// SC-003, D66-A: a deleted last entry leaves a shorter valid chain; the head still catches it.
#[test]
fn a_deleted_last_entry_is_caught_by_the_head() {
    let conn = four();
    drop_triggers(&conn);
    conn.execute("DELETE FROM change_log WHERE seq = 3", [])
        .unwrap();
    assert_eq!(log_store::verify(&conn), broken(3));
}

// D66-A: a last entry rewritten with a consistent hash is caught by the head's hash.
#[test]
fn a_rewritten_last_entry_is_caught_by_the_heads_hash() {
    let conn = four();
    drop_triggers(&conn);
    conn.execute(
        "UPDATE change_log SET kind = 'record_created' WHERE seq = 3",
        [],
    )
    .unwrap();
    let prev = ChainHash::from_hex(&stored_hash(&conn, 2)).unwrap();
    let hash = rehash(&conn, 3, prev);
    conn.execute(
        "UPDATE change_log SET hash = ?1 WHERE seq = 3",
        [hash.to_hex()],
    )
    .unwrap();
    assert_eq!(log_store::verify(&conn), broken(3));
}

// D66-A: an entry added after the head outside Meep is named by its seq.
#[test]
fn an_entry_added_after_the_head_is_named() {
    let conn = four();
    drop_triggers(&conn);
    let prev = stored_hash(&conn, 3);
    conn.execute(
        "INSERT INTO change_log SELECT 4, ts, record_alias, actor, outcome, kind, details, ?1, hash
         FROM change_log WHERE seq = 3",
        [&prev],
    )
    .unwrap();
    let hash = rehash(&conn, 4, ChainHash::from_hex(&prev).unwrap());
    conn.execute(
        "UPDATE change_log SET hash = ?1 WHERE seq = 4",
        [hash.to_hex()],
    )
    .unwrap();
    assert_eq!(log_store::verify(&conn), broken(4));
}

// D66-A: a missing head on a log with entries is named at the end of the chain.
#[test]
fn a_missing_head_is_named_at_the_end_of_the_chain() {
    let conn = four();
    conn.execute("DELETE FROM change_log_head", []).unwrap();
    assert_eq!(log_store::verify(&conn), broken(4));
}

/// Append one `record_created` entry in its own transaction, committing only when it lands.
fn append_one(conn: &mut Connection) -> Result<(), Error> {
    let tx = conn.transaction().unwrap();
    log_store::append(
        &tx,
        entry("record_created", Some("alias-0002"), vec![address()]),
    )?;
    tx.commit().unwrap();
    Ok(())
}

fn entries(conn: &Connection) -> i64 {
    conn.query_row("SELECT count(*) FROM change_log", [], |r| r.get(0))
        .unwrap()
}

// D66-A, FR-015 (Codex P1 on #104): after the last entry is cut outside Meep, an append is
// refused, writes nothing, and the cut stays named by verify.
#[test]
fn appending_after_a_cut_last_entry_is_refused_and_writes_nothing() {
    let mut conn = four();
    drop_triggers(&conn);
    conn.execute("DELETE FROM change_log WHERE seq = 3", [])
        .unwrap();
    assert_eq!(
        append_one(&mut conn),
        Err(Error::ChainBroken { first_seq: 3 })
    );
    assert_eq!(entries(&conn), 3);
    assert_eq!(log_store::verify(&conn), broken(3));
}

// D66-A, D67-A: an append is refused wherever the head does not name the last entry, named as
// verify names it.
#[test]
fn appending_when_the_head_does_not_name_the_last_entry_is_refused() {
    let edits = [
        ("DELETE FROM change_log_head", 4),
        (
            "UPDATE change_log_head SET seq = 2, hash = (SELECT hash FROM change_log WHERE seq = 2)",
            3,
        ),
        (
            "UPDATE change_log_head SET hash = (SELECT hash FROM change_log WHERE seq = 2)",
            3,
        ),
        ("UPDATE change_log_head SET seq = 9", 4),
    ];
    for (edit, first_seq) in edits {
        let mut conn = four();
        conn.execute(edit, []).unwrap();
        assert_eq!(
            append_one(&mut conn),
            Err(Error::ChainBroken { first_seq }),
            "{edit}"
        );
        assert_eq!(entries(&conn), 4, "{edit}");
        assert_eq!(log_store::verify(&conn), broken(first_seq), "{edit}");
    }
}

// SC-003, D67-A: two swapped entries are named by the first of them.
#[test]
fn two_swapped_entries_are_named_by_the_first() {
    let conn = four();
    drop_triggers(&conn);
    conn.execute_batch(
        "UPDATE change_log SET seq = 100 WHERE seq = 1;
         UPDATE change_log SET seq = 1 WHERE seq = 2;
         UPDATE change_log SET seq = 2 WHERE seq = 100;",
    )
    .unwrap();
    assert_eq!(log_store::verify(&conn), broken(1));
}

// SC-003, D67-A: a gap in seq is named by the first missing seq.
#[test]
fn a_gap_in_seq_is_named_by_the_first_missing_seq() {
    let conn = four();
    drop_triggers(&conn);
    conn.execute("UPDATE change_log SET seq = 5 WHERE seq = 3", [])
        .unwrap();
    assert_eq!(log_store::verify(&conn), broken(3));
}

// PLAN-17: the genesis entry must link to the zero hash.
#[test]
fn a_genesis_entry_that_does_not_link_to_zero_breaks_at_zero() {
    let conn = four();
    drop_triggers(&conn);
    conn.execute("UPDATE change_log SET prev_hash = hash WHERE seq = 0", [])
        .unwrap();
    assert_eq!(log_store::verify(&conn), broken(0));
}

// T077, T080, LOG-02 item B: an entry with a detail key or value code this version does not know
// still verifies when its hash is right; reading it leaves it out, as one a newer Meep wrote (T155), not as damage.
#[test]
fn an_entry_from_a_newer_meep_still_verifies() {
    let conn = four();
    drop_triggers(&conn);
    let prev = stored_hash(&conn, 3);
    conn.execute(
        "INSERT INTO change_log SELECT 4, ts, record_alias, actor, outcome, 'a_future_kind',
         '{\"a_future_key\":\"a-future-value\",\"name_use\":\"a_future_use\"}', ?1, hash
         FROM change_log WHERE seq = 3",
        [&prev],
    )
    .unwrap();
    let hash = rehash(&conn, 4, ChainHash::from_hex(&prev).unwrap());
    conn.execute(
        "UPDATE change_log SET hash = ?1 WHERE seq = 4",
        [hash.to_hex()],
    )
    .unwrap();
    conn.execute(
        "UPDATE change_log_head SET seq = 4, hash = ?1",
        [hash.to_hex()],
    )
    .unwrap();
    assert_eq!(log_store::verify(&conn), Ok(5));
    assert_eq!(log_store::read(&conn, 4..5).unwrap(), vec![None]);
    assert_eq!(
        log_store::read_rows(&conn, 4..5).unwrap(),
        vec![log_store::Reading::Newer]
    );
}

// FR-015, PL-63: an append that is rolled back moves neither the log nor its head.
#[test]
fn a_rolled_back_append_moves_neither_the_log_nor_its_head() {
    let mut conn = four();
    {
        let tx = conn.transaction().unwrap();
        log_store::append(
            &tx,
            entry("record_created", Some("alias-0002"), vec![address()]),
        )
        .unwrap();
        // Dropped without commit: rolled back.
    }
    assert_eq!(log_store::verify(&conn), Ok(4));
}

// PL-63: the head is stored, so a chain still verifies after the database is closed and reopened.
#[test]
fn a_chain_verifies_after_a_close_and_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.db");
    {
        let mut conn = Connection::open(&path).unwrap();
        log_with(&mut conn, four_entries());
    }
    let mut conn = Connection::open(&path).unwrap();
    assert_eq!(log_store::verify(&conn), Ok(4));
    let tx = conn.transaction().unwrap();
    log_store::append(
        &tx,
        entry("record_created", Some("alias-0002"), vec![address()]),
    )
    .unwrap();
    tx.commit().unwrap();
    assert_eq!(log_store::verify(&conn), Ok(5));
}

// Only an error from the query itself is a store failure.
#[test]
fn a_log_that_cannot_be_queried_is_a_store_failure() {
    let conn = Connection::open_in_memory().unwrap();
    assert!(matches!(
        log_store::verify(&conn),
        Err(Error::StoreFailed { .. })
    ));
}

// FR-013: the record store's own log verifies through the started, encrypted store.
#[cfg(feature = "in-memory-key-store")]
#[test]
fn a_started_stores_log_verifies() {
    use meep_core::ports::{Provenance, RecordStore};
    use meep_storage::startup::Recovery;
    use std::sync::Arc;
    use support::startup_kit::{Keys, open_store, start};

    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let records = open.into_records(Arc::new(support::clock())).unwrap();
    records
        .register_address(Address::parse(ADDRESS).unwrap())
        .unwrap();
    let saved = records
        .save(ADDRESS, b"sentinel".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    records.delete(saved.id, vec![]).unwrap();
    assert_eq!(records.verify(), Ok(3));
}

// T155: a row whose details are damaged is `Damaged` even with an unknown key beside, and a kind
// that is not a well-formed name is `Damaged`, never `Newer`.
#[test]
fn damage_is_never_read_as_newer() {
    for (kind, details) in [
        (
            "a_future_kind",
            r#"{"a_future_key":"x","date":"not-a-date"}"#,
        ),
        ("a_future_kind", "not json"),
        ("Bad-Kind", r#"{"a_future_key":"x"}"#),
    ] {
        let conn = four();
        drop_triggers(&conn);
        conn.execute(
            "INSERT INTO change_log SELECT 4, ts, record_alias, actor, outcome, ?1, ?2, prev_hash, hash
             FROM change_log WHERE seq = 3",
            [kind, details],
        )
        .unwrap();
        assert_eq!(
            log_store::read_rows(&conn, 4..5).unwrap(),
            vec![log_store::Reading::Damaged],
            "{kind} {details}"
        );
    }
}

// T155: the shape of a kind name, shared with registering a kind: lower case letters, digits and underscores from a letter, at most 64.
#[test]
fn a_kind_name_has_one_shape() {
    assert!(EventKind::is_well_formed("record_created"));
    assert!(EventKind::is_well_formed(&"a".repeat(64)));
    for bad in ["", "Record", "9a", "a-b", "a b", "_a"] {
        assert!(!EventKind::is_well_formed(bad), "{bad:?}");
    }
    assert!(!EventKind::is_well_formed(&"a".repeat(65)));
}
