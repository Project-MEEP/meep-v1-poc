//! The change log when the clock goes backwards (spec 002 T075; FR-013, quickstart scenario 28,
//! spec edge cases): entries stay in `seq` order and the chain still verifies, because `ts` is
//! informational only and the order is `seq` (data-model.md change_log.ts, change_log.seq).
//! Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::clock::parse_rfc3339;
use meep_core::ports::{Actor, EventKind, Outcome};
use meep_storage::log_store::{self, NewEntry};
use rusqlite::Connection;

/// Times that go backwards after the first, then forwards again.
const TIMES: [&str; 5] = [
    "2026-11-29T16:00:00Z",
    "2026-11-29T15:00:00Z",
    "2026-11-28T09:30:00Z",
    "2026-11-29T15:00:00Z",
    "2026-11-30T08:00:00Z",
];

fn at(ts: &str) -> NewEntry {
    NewEntry {
        ts: parse_rfc3339(ts).unwrap(),
        record_alias: Some("alias-0001".to_string()),
        actor: Actor::Owner,
        outcome: Outcome::Ok,
        kind: EventKind::new("record_updated"),
        details: vec![],
    }
}

fn log_going_backwards() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    let tx = conn.transaction().unwrap();
    log_store::create(&tx).unwrap();
    tx.commit().unwrap();
    for ts in TIMES {
        let tx = conn.transaction().unwrap();
        log_store::append(&tx, at(ts)).unwrap();
        tx.commit().unwrap();
    }
    conn
}

// FR-013, quickstart 28: a clock that goes backwards does not break the chain.
#[test]
fn a_clock_going_backwards_still_verifies() {
    let conn = log_going_backwards();
    assert_eq!(
        log_store::verify(&conn),
        Ok(u64::try_from(TIMES.len()).unwrap())
    );
}

// data-model.md change_log.seq: entries stay in the order they were appended, whatever their ts.
#[test]
fn entries_stay_in_seq_order_with_their_own_times() {
    let conn = log_going_backwards();
    let read = log_store::read(&conn, 0..u64::MAX).unwrap();
    let seqs: Vec<u64> = read.iter().map(|e| e.as_ref().unwrap().seq).collect();
    assert_eq!(seqs, (0..5).collect::<Vec<u64>>());
    for (entry, ts) in read.iter().zip(TIMES) {
        assert_eq!(entry.as_ref().unwrap().ts, parse_rfc3339(ts).unwrap());
    }
}
