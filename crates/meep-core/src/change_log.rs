//! The stored change-log entry: its hashed body, RFC 8785 canonical encoding and SHA-256
//! chain hash (specs/002-foundation/contracts/change-log-entry.md, PLAN-17, FR-013, FR-014).
//! Content-free by construction (LOG-01): the body holds only typed fields, the record alias
//! and registered detail values, never record content.
//!
//! Each `details` value is a JSON string of the detail's canonical stored text (D17-A), so
//! `format_version` 1 is `"1"`, not `1`. Kind registration, allowed-detail checks, the stored
//! table and `verify()` are T033 and T034.

use crate::clock::to_rfc3339;
use crate::detail::DetailKey;
use crate::errors::{Cause, Error};
use crate::ports::{Actor, LogEntryView, Outcome};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// A SHA-256 chain hash. Shown as 64 lowercase hex characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChainHash([u8; 32]);

impl ChainHash {
    /// The `prev_hash` of the first entry: 32 zero bytes.
    pub const GENESIS: ChainHash = ChainHash([0; 32]);

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Only exactly 64 characters of `0-9a-f` parse; anything else is `None`.
    pub fn from_hex(text: &str) -> Option<ChainHash> {
        let bytes = text.as_bytes();
        if bytes.len() != 64 {
            return None;
        }
        let mut out = [0u8; 32];
        for (i, slot) in out.iter_mut().enumerate() {
            let high = nibble(*bytes.get(2 * i)?)?;
            let low = nibble(*bytes.get(2 * i + 1)?)?;
            *slot = (high << 4) | low;
        }
        Some(ChainHash(out))
    }
}

fn nibble(c: u8) -> Option<u8> {
    if c.is_ascii_digit() {
        Some(c - b'0')
    } else if (b'a'..=b'f').contains(&c) {
        Some(c - b'a' + 10)
    } else {
        None
    }
}

/// An entry together with the hash it was linked to and its own hash. `seal` is the only way
/// to build one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainedEntry {
    entry: LogEntryView,
    prev_hash: ChainHash,
    hash: ChainHash,
}

impl ChainedEntry {
    /// Links `entry` to `prev_hash` and computes its hash: SHA-256 of the canonical body.
    pub fn seal(entry: LogEntryView, prev_hash: ChainHash) -> Result<ChainedEntry, Error> {
        let body = canonical_body(&entry, prev_hash)?;
        let hash = ChainHash(Sha256::digest(&body).into());
        Ok(ChainedEntry {
            entry,
            prev_hash,
            hash,
        })
    }

    pub fn entry(&self) -> &LogEntryView {
        &self.entry
    }

    pub fn prev_hash(&self) -> ChainHash {
        self.prev_hash
    }

    pub fn hash(&self) -> ChainHash {
        self.hash
    }
}

fn actor_text(actor: &Actor) -> &'static str {
    match actor {
        Actor::Owner => "owner",
        Actor::System => "system",
    }
}

fn outcome_text(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Ok => "ok",
        Outcome::Refused => "refused",
        Outcome::Failed => "failed",
    }
}

fn store_failed() -> Error {
    Error::StoreFailed { cause: Cause::None }
}

/// The RFC 8785 canonical bytes of the entry's body, with `prev_hash` inside it.
pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {
    let is_genesis_link = prev_hash == ChainHash::GENESIS;
    if (entry.seq == 0) != is_genesis_link {
        return Err(Error::ChainBroken {
            first_seq: entry.seq,
        });
    }

    let mut details = Map::new();
    let mut seen: Vec<DetailKey> = Vec::new();
    for value in &entry.details {
        let key = value.key();
        if seen.contains(&key) {
            return Err(Error::DetailRefused { key });
        }
        seen.push(key);
        details.insert(key.as_str().to_string(), Value::String(value.to_stored()));
    }

    let ts = to_rfc3339(entry.ts).map_err(|_| store_failed())?;
    let alias = match &entry.record_alias {
        Some(alias) => Value::String(alias.clone()),
        None => Value::Null,
    };

    let mut body = Map::new();
    body.insert("seq".to_string(), Value::from(entry.seq));
    body.insert("ts".to_string(), Value::String(ts));
    body.insert("record_alias".to_string(), alias);
    body.insert(
        "actor".to_string(),
        Value::String(actor_text(&entry.actor).to_string()),
    );
    body.insert(
        "outcome".to_string(),
        Value::String(outcome_text(&entry.outcome).to_string()),
    );
    body.insert(
        "kind".to_string(),
        Value::String(entry.kind.as_str().to_string()),
    );
    body.insert("details".to_string(), Value::Object(details));
    body.insert("prev_hash".to_string(), Value::String(prev_hash.to_hex()));

    serde_json_canonicalizer::to_vec(&Value::Object(body)).map_err(|_| store_failed())
}
