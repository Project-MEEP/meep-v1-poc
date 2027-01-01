#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Change-log entry body, RFC 8785 canonical encoding and SHA-256 chain hash
//! (spec 002 T029; contracts/change-log-entry.md, PLAN-17, FR-013, FR-014, ERR-01).

use meep_core::address::Address;
use meep_core::change_log::{ChainHash, ChainedEntry, ShortHash, canonical_body};
use meep_core::detail::{DetailKey, DetailValue};
use meep_core::errors::{Cause, Error};
use meep_core::ports::{Actor, EventKind, LogEntryView, Outcome};
use sha2::{Digest, Sha256};
use time::macros::datetime;

const GENESIS_BODY: &str = r#"{"actor":"system","details":{"format_version":"1"},"kind":"store_created","outcome":"ok","prev_hash":"0000000000000000000000000000000000000000000000000000000000000000","record_alias":null,"seq":0,"ts":"2026-11-22T08:00:00Z"}"#;
const GENESIS_HASH: &str = "843075eaa49aeb5e58e6b30012810df611d07bdfa4e6399492686ef7622e7938";
const SECOND_BODY: &str = r#"{"actor":"owner","details":{"address":"Alpha.Meep.Personal.Notes.Sample"},"kind":"record_created","outcome":"ok","prev_hash":"843075eaa49aeb5e58e6b30012810df611d07bdfa4e6399492686ef7622e7938","record_alias":"kq7m-x2rt","seq":1,"ts":"2026-11-22T08:00:01.5Z"}"#;
const SECOND_HASH: &str = "76b0b8280002b01912b6e5d3b33b4c5aeeb2936695e79bdca9344ad801cf7bd1";

fn genesis_entry() -> LogEntryView {
    LogEntryView {
        seq: 0,
        ts: datetime!(2026-11-22 08:00:00 UTC),
        record_alias: None,
        actor: Actor::System,
        outcome: Outcome::Ok,
        kind: EventKind::new("store_created"),
        details: vec![DetailValue::FormatVersion(1)],
    }
}

fn second_entry() -> LogEntryView {
    LogEntryView {
        seq: 1,
        ts: datetime!(2026-11-22 08:00:01.5 UTC),
        record_alias: Some("kq7m-x2rt".to_string()),
        actor: Actor::Owner,
        outcome: Outcome::Ok,
        kind: EventKind::new("record_created"),
        details: vec![DetailValue::Address(
            Address::parse("Alpha.Meep.Personal.Notes.Sample").unwrap(),
        )],
    }
}

fn genesis_hash() -> ChainHash {
    ChainHash::from_hex(GENESIS_HASH).unwrap()
}

// contracts/change-log-entry.md; data-model.md change_log.hash; PLAN-17.
#[test]
fn the_genesis_entry_has_the_known_body_and_hash() {
    let body = canonical_body(&genesis_entry(), ChainHash::GENESIS).unwrap();
    assert_eq!(std::str::from_utf8(&body).unwrap(), GENESIS_BODY);
    let sealed = ChainedEntry::seal(genesis_entry(), ChainHash::GENESIS).unwrap();
    assert_eq!(sealed.hash().to_hex(), GENESIS_HASH);
}

// data-model.md change_log.prev_hash; FR-013.
#[test]
fn a_linked_entry_has_the_known_body_and_hash() {
    let body = canonical_body(&second_entry(), genesis_hash()).unwrap();
    assert_eq!(std::str::from_utf8(&body).unwrap(), SECOND_BODY);
    let sealed = ChainedEntry::seal(second_entry(), genesis_hash()).unwrap();
    assert_eq!(sealed.hash().to_hex(), SECOND_HASH);
    assert_eq!(sealed.prev_hash(), genesis_hash());
    assert_eq!(sealed.entry(), &second_entry());
}

// PLAN-17: RFC 8785 sorts members, so input order does not matter.
#[test]
fn reordered_members_give_identical_canonical_bytes() {
    let reversed = r#"{"ts":"2026-11-22T08:00:00Z","seq":0,"record_alias":null,"prev_hash":"0000000000000000000000000000000000000000000000000000000000000000","outcome":"ok","kind":"store_created","details":{"format_version":"1"},"actor":"system"}"#;
    let value: serde_json::Value = serde_json::from_str(reversed).unwrap();
    let bytes = serde_json_canonicalizer::to_vec(&value).unwrap();
    assert_eq!(
        bytes,
        canonical_body(&genesis_entry(), ChainHash::GENESIS).unwrap()
    );
}

// data-model.md change_log.hash: SHA-256 of the canonical body, lowercase hex.
#[test]
fn the_hash_is_sha256_of_the_canonical_body() {
    let sealed = ChainedEntry::seal(second_entry(), genesis_hash()).unwrap();
    let body = canonical_body(&second_entry(), genesis_hash()).unwrap();
    let digest = Sha256::digest(&body);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sealed.hash().to_hex(), hex);
}

// FR-014: the previous hash is part of the hashed body.
#[test]
fn prev_hash_is_inside_the_body() {
    let body = canonical_body(&second_entry(), genesis_hash()).unwrap();
    let text = std::str::from_utf8(&body).unwrap();
    assert!(text.contains(&format!(r#""prev_hash":"{GENESIS_HASH}""#)));
    let other = ChainHash::from_hex(SECOND_HASH).unwrap();
    let a = ChainedEntry::seal(second_entry(), genesis_hash()).unwrap();
    let b = ChainedEntry::seal(second_entry(), other).unwrap();
    assert_ne!(a.hash(), b.hash());
}

// data-model.md change_log.seq and change_log.prev_hash: genesis is seq 0 with 64 zeros.
#[test]
fn the_genesis_entry_has_seq_zero_and_64_zeros() {
    assert_eq!(ChainHash::GENESIS.to_hex(), "0".repeat(64));
    assert_eq!(
        ChainedEntry::seal(genesis_entry(), genesis_hash()),
        Err(Error::ChainBroken { first_seq: 0 })
    );
    assert_eq!(
        ChainedEntry::seal(second_entry(), ChainHash::GENESIS),
        Err(Error::ChainBroken { first_seq: 1 })
    );
}

// data-model.md change_log.hash: 64 lowercase hex characters.
#[test]
fn hashes_are_64_lowercase_hex() {
    let hash = ChainedEntry::seal(second_entry(), genesis_hash())
        .unwrap()
        .hash();
    let hex = hash.to_hex();
    assert_eq!(hex.len(), 64);
    assert!(hex.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
    assert_eq!(ChainHash::from_hex(&hex), Some(hash));
    assert_eq!(ChainHash::from_hex(&hex.to_uppercase()), None);
    assert_eq!(ChainHash::from_hex(&hex[..63]), None);
    assert_eq!(ChainHash::from_hex(&format!("{hex}0")), None);
}

// contracts/change-log-entry.md: `details` is always an object.
#[test]
fn an_entry_without_details_has_an_empty_details_object() {
    let mut entry = second_entry();
    entry.kind = EventKind::new("record_deleted");
    entry.details = Vec::new();
    let body = canonical_body(&entry, genesis_hash()).unwrap();
    assert!(
        std::str::from_utf8(&body)
            .unwrap()
            .contains(r#""details":{}"#)
    );
}

// ERR-01: an object cannot hold one key twice; refuse rather than lose a value.
#[test]
fn a_repeated_detail_key_is_refused() {
    let mut entry = genesis_entry();
    entry.details = vec![DetailValue::RecordCount(1), DetailValue::RecordCount(2)];
    assert_eq!(
        canonical_body(&entry, ChainHash::GENESIS),
        Err(Error::DetailRefused {
            key: DetailKey::RecordCount
        })
    );
}

// ERR-01: a time that cannot be written is a store failure, never a panic.
#[test]
fn a_time_that_cannot_be_written_is_refused() {
    let mut entry = genesis_entry();
    entry.ts = datetime!(-0001-01-01 00:00:00 UTC);
    assert_eq!(
        canonical_body(&entry, ChainHash::GENESIS),
        Err(Error::StoreFailed { cause: Cause::None })
    );
}

// T131, FR-013: verify both pre-existing stored fixtures without resealing either.
#[test]
fn typed_logging_preserves_the_existing_two_row_chain() {
    use meep_core::change_log::{ChainHead, ChainRow, verify_chain};
    let row = |body: &str, hash: &str| {
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let text = |key: &str| value[key].as_str().map(str::to_owned);
        ChainRow {
            seq: value["seq"].as_i64(),
            ts: text("ts"),
            record_alias: Some(text("record_alias")),
            actor: text("actor"),
            outcome: text("outcome"),
            kind: text("kind"),
            details: Some(value["details"].to_string()),
            prev_hash: text("prev_hash"),
            hash: Some(hash.to_owned()),
        }
    };
    let rows = [
        row(GENESIS_BODY, GENESIS_HASH),
        row(SECOND_BODY, SECOND_HASH),
    ];
    let head = ChainHead {
        seq: Some(1),
        hash: ChainHash::from_hex(SECOND_HASH),
    };
    assert_eq!(verify_chain(&rows, Some(head)), Ok(2));
}

#[test]
fn t131_history_actor_and_outcome_have_closed_stored_spellings() {
    for (actor, who) in [(Actor::Owner, "owner"), (Actor::System, "system")] {
        for (outcome, result) in [
            (Outcome::Ok, "ok"),
            (Outcome::Refused, "refused"),
            (Outcome::Failed, "failed"),
        ] {
            let entry = LogEntryView {
                actor,
                outcome,
                ..second_entry()
            };
            let bytes = canonical_body(&entry, genesis_hash()).unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["actor"], who);
            assert_eq!(body["outcome"], result);
        }
    }
}

/// FOUND-10, T158: the History view shows the first 12 hex characters of a hash, zeros included. (Break: the last
/// characters; a byte below 16 as one character.)
#[test]
fn a_short_hash_is_the_first_12_characters() {
    let with_zeros = format!("000a0b{}", &SECOND_HASH[6..]);
    for whole in [GENESIS_HASH, SECOND_HASH, with_zeros.as_str()] {
        let short = ChainHash::from_hex(whole).unwrap().short();
        assert_eq!(short.to_string(), whole[..12]);
    }
}

/// A short hash holds the 6 bytes it shows and no others, so no text made from it can show more than 12 characters.
/// (Break: it keeps the whole hash and cuts it only when it is shown.)
#[test]
fn a_short_hash_holds_no_more_than_it_shows() {
    assert_eq!(std::mem::size_of::<ShortHash>(), 6);
    let same_start = format!("{}{}", &GENESIS_HASH[..12], &SECOND_HASH[12..]);
    assert_eq!(
        ChainHash::from_hex(&same_start).unwrap().short(),
        genesis_hash().short()
    );
}
