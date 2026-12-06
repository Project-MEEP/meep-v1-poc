//! Property tests over Meep's own chain walk (T072, D73-A, D79-A; FR-013, PLAN-27). Each
//! generated log is sealed with `stored_body_hash`, the hash `append` seals with, and checked with
//! `change_log::verify_chain`, the walk `log_store::verify` runs. A whole log verifies with its
//! length as the count; one change anywhere gives `ChainBroken` at the first position where the
//! chain deviates, never an earlier one (D66-A, D67-A).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::change_log::{
    ChainHash, ChainHead, ChainRow, StoredBody, stored_body_hash, verify_chain,
};
use meep_core::errors::Error;
use proptest::prelude::*;
use proptest::sample::{Index, select};
use serde_json::{Map, Value};

/// One entry's hashed members, before it is sealed. Nothing here is checked against a registry,
/// so any kind and any detail key may appear (T080: integrity only).
#[derive(Debug, Clone)]
struct Body {
    ts: String,
    alias: Option<String>,
    actor: &'static str,
    outcome: &'static str,
    kind: String,
    details: Map<String, Value>,
}

fn body() -> impl Strategy<Value = Body> {
    (
        // Times in any order, so they often go backwards: `ts` is informational only (T075).
        "2026-1[0-2]-[0-2][1-9]T[01][0-9]:[0-5][0-9]:[0-5][0-9](\\.[0-9]{1,3})?Z",
        proptest::option::of("[a-z0-9]{4}-[a-z0-9]{4}"),
        select(vec!["owner", "system"]),
        select(vec!["ok", "refused", "failed"]),
        "[a-z][a-z_]{0,15}",
        proptest::collection::btree_map("[a-z][a-z_]{0,7}", "[ -~]{0,12}", 0..4),
    )
        .prop_map(|(ts, alias, actor, outcome, kind, details)| Body {
            ts,
            alias,
            actor,
            outcome,
            kind,
            details: details
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect(),
        })
}

/// A log of 1 to 40 entries.
fn log() -> impl Strategy<Value = Vec<Body>> {
    proptest::collection::vec(body(), 1..=40)
}

/// The rows as `append` stores them, and the head it leaves on the last entry.
fn seal(bodies: &[Body]) -> (Vec<ChainRow>, Option<ChainHead>) {
    let mut rows = Vec::new();
    let mut prev = ChainHash::GENESIS;
    for (seq, b) in bodies.iter().enumerate() {
        let stored = StoredBody {
            seq: seq as u64,
            ts: &b.ts,
            record_alias: b.alias.as_deref(),
            actor: b.actor,
            outcome: b.outcome,
            kind: &b.kind,
            details: &b.details,
        };
        let hash = stored_body_hash(&stored, prev).unwrap();
        rows.push(ChainRow {
            seq: Some(seq as i64),
            ts: Some(b.ts.clone()),
            record_alias: Some(b.alias.clone()),
            actor: Some(b.actor.to_string()),
            outcome: Some(b.outcome.to_string()),
            kind: Some(b.kind.clone()),
            details: Some(serde_json::to_string(&b.details).unwrap()),
            prev_hash: Some(prev.to_hex()),
            hash: Some(hash.to_hex()),
        });
        prev = hash;
    }
    let head = ChainHead {
        seq: Some(bodies.len() as u64 - 1),
        hash: Some(prev),
    };
    (rows, Some(head))
}

fn broken_at(seq: usize) -> Result<u64, Error> {
    Err(Error::ChainBroken {
        first_seq: seq as u64,
    })
}

/// A valid hash that is not `other`.
fn another_hash(other: Option<&str>) -> String {
    let a = "ab".repeat(32);
    if other == Some(a.as_str()) {
        "cd".repeat(32)
    } else {
        a
    }
}

/// Change member `member` of `row` so that it still reads but holds something else.
fn edit_member(row: &mut ChainRow, member: usize) {
    match member {
        0 => row.ts.as_mut().unwrap().push('0'),
        1 => {
            let alias = row.record_alias.as_mut().unwrap();
            *alias = match alias {
                Some(_) => None,
                None => Some("zzzz-zzzz".to_string()),
            };
        }
        2 => {
            let actor = row.actor.as_mut().unwrap();
            *actor = if actor == "owner" { "system" } else { "owner" }.to_string();
        }
        3 => {
            let outcome = row.outcome.as_mut().unwrap();
            *outcome = if outcome == "ok" { "failed" } else { "ok" }.to_string();
        }
        4 => row.kind.as_mut().unwrap().push('x'),
        5 => {
            // A key the generator never makes (it has a digit), so this is always a change.
            let mut details: Map<String, Value> =
                serde_json::from_str(row.details.as_deref().unwrap()).unwrap();
            details.insert("edit0".to_string(), Value::String("x".to_string()));
            row.details = Some(serde_json::to_string(&details).unwrap());
        }
        _ => *row.seq.as_mut().unwrap() += 1,
    }
}

/// Make member `member` of `row` unreadable, as a value of the wrong type or bad text reads.
fn blank_member(row: &mut ChainRow, member: usize) {
    match member {
        0 => row.seq = None,
        1 => row.ts = None,
        2 => row.record_alias = None,
        3 => row.actor = None,
        4 => row.outcome = None,
        5 => row.kind = None,
        6 => row.details = Some("{not json".to_string()),
        7 => row.prev_hash = Some("not a hash".to_string()),
        _ => row.hash = None,
    }
}

#[test]
fn an_empty_log_with_no_head_verifies_with_no_entries() {
    assert_eq!(verify_chain(&[], None), Ok(0));
}

#[test]
fn an_empty_log_with_a_head_is_broken_at_its_start() {
    let head = ChainHead {
        seq: Some(0),
        hash: Some(ChainHash::GENESIS),
    };
    assert_eq!(verify_chain(&[], Some(head)), broken_at(0));
}

proptest! {
    // No regression file beside the test: a failure is reported, not saved into the tree.
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// P1: a log as `append` leaves it verifies, and the count is its length.
    #[test]
    fn prop_every_sealed_log_verifies(bodies in log()) {
        let (rows, head) = seal(&bodies);
        prop_assert_eq!(verify_chain(&rows, head), Ok(bodies.len() as u64));
    }

    /// P2: one member changed at `k` breaks the chain at `k`.
    #[test]
    fn prop_an_edited_member_breaks_at_that_entry(bodies in log(), k in any::<Index>(), member in 0usize..7) {
        let (mut rows, head) = seal(&bodies);
        let k = k.index(rows.len());
        edit_member(&mut rows[k], member);
        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
    }

    /// P2: a member at `k` that does not read breaks the chain at `k`.
    #[test]
    fn prop_an_unreadable_member_breaks_at_that_entry(bodies in log(), k in any::<Index>(), member in 0usize..9) {
        let (mut rows, head) = seal(&bodies);
        let k = k.index(rows.len());
        blank_member(&mut rows[k], member);
        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
    }

    /// P2: a changed `prev_hash` at `k` breaks the chain at `k`, the genesis link included.
    #[test]
    fn prop_a_changed_link_breaks_at_that_entry(bodies in log(), k in any::<Index>()) {
        let (mut rows, head) = seal(&bodies);
        let k = k.index(rows.len());
        rows[k].prev_hash = Some(another_hash(rows[k].prev_hash.as_deref()));
        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
    }

    /// P2: a changed stored `hash` at `k` breaks the chain at `k`.
    #[test]
    fn prop_a_changed_hash_breaks_at_that_entry(bodies in log(), k in any::<Index>()) {
        let (mut rows, head) = seal(&bodies);
        let k = k.index(rows.len());
        rows[k].hash = Some(another_hash(rows[k].hash.as_deref()));
        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
    }

    /// P2: removing the entry at `k`, the last one included, breaks the chain at `k`.
    #[test]
    fn prop_a_removed_entry_breaks_at_its_position(bodies in log(), k in any::<Index>()) {
        let (mut rows, head) = seal(&bodies);
        let k = k.index(rows.len());
        rows.remove(k);
        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
    }

    /// P2: swapping the entries at `k` and `k + 1` breaks the chain at `k`.
    #[test]
    fn prop_two_swapped_entries_break_at_the_first(bodies in log(), k in any::<Index>()) {
        prop_assume!(bodies.len() >= 2);
        let (mut rows, head) = seal(&bodies);
        let k = k.index(rows.len() - 1);
        rows.swap(k, k + 1);
        prop_assert_eq!(verify_chain(&rows, head), broken_at(k));
    }

    /// P2: a copy of the entry at `k` placed after it breaks the chain at the copy.
    #[test]
    fn prop_a_repeated_entry_breaks_at_the_copy(bodies in log(), k in any::<Index>()) {
        let (mut rows, head) = seal(&bodies);
        let k = k.index(rows.len());
        let copy = rows[k].clone();
        rows.insert(k + 1, copy);
        prop_assert_eq!(verify_chain(&rows, head), broken_at(k + 1));
    }

    /// P3: a tail cut off with the head left in place breaks at the first missing entry
    /// (D66-A), the whole log included.
    #[test]
    fn prop_a_cut_tail_breaks_at_the_first_missing_entry(bodies in log(), cut in any::<Index>()) {
        let (mut rows, head) = seal(&bodies);
        let keep = cut.index(rows.len());
        rows.truncate(keep);
        prop_assert_eq!(verify_chain(&rows, head), broken_at(keep));
    }

    /// P3: a head behind the end names the entry after the one it names (D67-A).
    #[test]
    fn prop_a_head_behind_the_end_breaks_after_it(bodies in log(), j in any::<Index>()) {
        prop_assume!(bodies.len() >= 2);
        let (rows, _) = seal(&bodies);
        let j = j.index(rows.len() - 1);
        let head = ChainHead {
            seq: Some(j as u64),
            hash: ChainHash::from_hex(rows[j].hash.as_deref().unwrap()),
        };
        prop_assert_eq!(verify_chain(&rows, Some(head)), broken_at(j + 1));
    }

    /// P3: a head on the last entry with another hash names the last entry.
    #[test]
    fn prop_a_head_with_another_hash_breaks_at_the_last_entry(bodies in log()) {
        let (rows, head) = seal(&bodies);
        let head = head.unwrap();
        let other = another_hash(head.hash.map(|h| h.to_hex()).as_deref());
        let head = ChainHead { hash: ChainHash::from_hex(&other), ..head };
        prop_assert_eq!(verify_chain(&rows, Some(head)), broken_at(rows.len() - 1));
    }

    /// P3: a missing head, an unreadable one or one beyond the end names the position after the
    /// last entry.
    #[test]
    fn prop_a_missing_or_wrong_head_breaks_after_the_last_entry(bodies in log(), which in 0usize..3) {
        let (rows, head) = seal(&bodies);
        let head = match which {
            0 => None,
            1 => Some(ChainHead { seq: None, hash: None }),
            _ => Some(ChainHead { seq: Some(rows.len() as u64), ..head.unwrap() }),
        };
        prop_assert_eq!(verify_chain(&rows, head), broken_at(rows.len()));
    }
}
