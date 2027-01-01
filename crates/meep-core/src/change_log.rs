//! The stored change-log entry: its hashed body, RFC 8785 canonical encoding and SHA-256
//! chain hash (specs/002-foundation/contracts/change-log-entry.md, PLAN-17, FR-013, FR-014).
//! Content-free by construction (LOG-01): the body holds only typed fields, the record alias
//! and registered detail values, never record content.
//!
//! Each `details` value is a JSON string of the detail's canonical stored text (D17-A), so
//! `format_version` 1 is `"1"`, not `1`. The stored table is T034 and `verify()` is T077; the
//! walk it runs over the stored rows, `verify_chain`, is here, so the store and the property tests
//! run the same rules (T072, D79-A). The kind and address registry (`Registry`) is the part of
//! T078 the record store needs (D47-A).

use crate::address::Address;
use crate::clock::to_rfc3339;
use crate::detail::{DetailKey, DetailValue, NoticeId};
use crate::errors::{AddressReason, Cause, Error};
use crate::ports::{Actor, Event, EventKind, FoundationLog, LogEntryView, Outcome};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// D9: the layout version a new store starts at; meep-storage knows the newest one this Meep opens (T051). Its
/// genesis entry `store_created` carries it as `format_version` (contracts/change-log-entry.md).
/// The one source for the real store and the test fake, so the two cannot drift (WDP-7c N2).
pub const STORE_FORMAT_VERSION: u32 = 1;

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

    /// The start of this hash, as the History view shows it (FOUND-10).
    pub fn short(&self) -> ShortHash {
        let [a, b, c, d, e, f, ..] = self.0;
        ShortHash([a, b, c, d, e, f])
    }
}

/// The start of a chain hash: 6 bytes, shown as 12 lowercase hex characters (FOUND-10, T158). It holds
/// only what it shows, so no text made from it can show more of the hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShortHash([u8; 6]);

impl fmt::Display for ShortHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// The change log's present head as the History view shows it (FOUND-10, T158): the last entry's number
/// and the start of its hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryHead {
    pub seq: u64,
    pub hash: ShortHash,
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

/// An entry's hashed members in the form they are stored in (D17-A): the one form both sealing
/// and verification hash, so the two cannot drift apart (T077). `details` is the JSON object of
/// each key's stored text; nothing here is checked against the registry, so an entry written by a
/// newer Meep still hashes (T077, T080: integrity only).
#[derive(Debug, Clone, Copy)]
pub struct StoredBody<'a> {
    pub seq: u64,
    pub ts: &'a str,
    pub record_alias: Option<&'a str>,
    pub actor: &'a str,
    pub outcome: &'a str,
    pub kind: &'a str,
    pub details: &'a Map<String, Value>,
}

/// The RFC 8785 canonical bytes of a stored body, with `prev_hash` inside it. Only `seq` 0 links
/// to `ChainHash::GENESIS`; any other pairing is `ChainBroken` at that `seq`.
pub fn stored_body_bytes(body: &StoredBody<'_>, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {
    let is_genesis_link = prev_hash == ChainHash::GENESIS;
    if (body.seq == 0) != is_genesis_link {
        return Err(Error::ChainBroken {
            first_seq: body.seq,
        });
    }
    let alias = match body.record_alias {
        Some(alias) => Value::String(alias.to_string()),
        None => Value::Null,
    };
    let mut map = Map::new();
    map.insert("seq".to_string(), Value::from(body.seq));
    map.insert("ts".to_string(), Value::String(body.ts.to_string()));
    map.insert("record_alias".to_string(), alias);
    map.insert("actor".to_string(), Value::String(body.actor.to_string()));
    map.insert(
        "outcome".to_string(),
        Value::String(body.outcome.to_string()),
    );
    map.insert("kind".to_string(), Value::String(body.kind.to_string()));
    map.insert("details".to_string(), Value::Object(body.details.clone()));
    map.insert("prev_hash".to_string(), Value::String(prev_hash.to_hex()));
    serde_json_canonicalizer::to_vec(&Value::Object(map)).map_err(|_| store_failed())
}

/// The chain hash of a stored body: SHA-256 of `stored_body_bytes`.
pub fn stored_body_hash(body: &StoredBody<'_>, prev_hash: ChainHash) -> Result<ChainHash, Error> {
    Ok(ChainHash(
        Sha256::digest(stored_body_bytes(body, prev_hash)?).into(),
    ))
}

/// One `change_log` row as stored, for `verify_chain`: each member as the store holds it, `None`
/// when it does not read as `append` writes it (a value of another type, or text that is not valid
/// UTF-8); `record_alias` is `Some(None)` when it is SQL NULL. The store reads the rows; the rules
/// that judge them live here, so the property tests run over Meep's own walk (T072, D79-A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainRow {
    pub seq: Option<i64>,
    pub ts: Option<String>,
    pub record_alias: Option<Option<String>>,
    pub actor: Option<String>,
    pub outcome: Option<String>,
    pub kind: Option<String>,
    pub details: Option<String>,
    pub prev_hash: Option<String>,
    pub hash: Option<String>,
}

/// The one `change_log_head` row (D66-A): its `seq` and `hash`, each `None` when it does not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainHead {
    pub seq: Option<u64>,
    pub hash: Option<ChainHash>,
}

/// Recompute the chain from its genesis entry (T077, D79-A; FR-013, PLAN-17): the number of
/// entries checked, or `ChainBroken { first_seq }` naming the first position where the chain
/// deviates (D67-A). `rows` are in `seq` order as stored. Each must be the next `seq`, hold
/// readable members, link to the hash before it and hash to its own stored `hash`; the last must be
/// the one `head` names, so a chain cut short is caught too (D66-A, SC-003). Integrity only: the
/// kind, detail keys and values are hashed as stored and never checked against this version's
/// registry, so an entry written by a newer Meep still verifies (T077, T080, LOG-02 item B).
pub fn verify_chain(rows: &[ChainRow], head: Option<ChainHead>) -> Result<u64, Error> {
    let mut next: u64 = 0;
    let mut prev = ChainHash::GENESIS;
    for row in rows {
        prev = row
            .check(next, prev)
            .ok_or(Error::ChainBroken { first_seq: next })?;
        next += 1;
    }
    match head_break(head, next, prev) {
        None => Ok(next),
        Some(first_seq) => Err(Error::ChainBroken { first_seq }),
    }
}

/// Where a log of `next` entries, the last with hash `last`, and its head disagree (D66-A,
/// D67-A): `None` when the head names exactly the last entry, or there are no entries and no head.
/// A head on the last entry with another hash names that entry; a head behind it names the entry
/// after the head; a missing or unreadable head, or one beyond the end, names the position after
/// the last entry. `verify_chain` and the store's `append` both use it, so they judge the end of
/// the chain alike.
pub fn head_break(head: Option<ChainHead>, next: u64, last: ChainHash) -> Option<u64> {
    match head {
        None if next == 0 => None,
        Some(ChainHead {
            seq: Some(seq),
            hash: Some(hash),
        }) if seq.checked_add(1) == Some(next) => (hash != last).then_some(seq),
        Some(ChainHead { seq: Some(seq), .. }) if seq < next => Some(seq + 1),
        _ => Some(next),
    }
}

impl ChainRow {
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

/// The RFC 8785 canonical bytes of the entry's body, with `prev_hash` inside it: the entry in its
/// stored form, hashed by `stored_body_bytes`.
pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error> {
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
    stored_body_bytes(
        &StoredBody {
            seq: entry.seq,
            ts: &ts,
            record_alias: entry.record_alias.as_deref(),
            actor: actor_text(&entry.actor),
            outcome: outcome_text(&entry.outcome),
            kind: entry.kind.as_str(),
            details: &details,
        },
        prev_hash,
    )
}

/// `import_count` only when the store keeps old history (FR-031).
const RESTORE_DETAILS: &[DetailKey] = &[
    DetailKey::Date,
    DetailKey::RecordCount,
    DetailKey::ImportCount,
];

/// The foundation's own kinds and the detail keys each may carry (contracts/change-log-entry.md).
/// The foundation writes only `address` on `record_updated`; a feature that reports the changed
/// parts sends them in its own event (D52-A).
const FOUNDATION_KINDS: &[(&str, &[DetailKey])] = &[
    ("store_created", &[DetailKey::FormatVersion]),
    ("record_created", &[DetailKey::Address]),
    ("record_updated", &[DetailKey::Address]),
    ("record_deleted", &[]),
    ("backup_made", &[DetailKey::AsOf, DetailKey::RecordCount]),
    ("restored_from_rescue_backup", RESTORE_DETAILS),
    ("restored_from_backup", RESTORE_DETAILS),
    ("notice_dismissed", &[DetailKey::NoticeId]),
];

/// Record in the History log that the owner dismissed a tray notice (T136; LOG-01 item 7, UI-03): one
/// `notice_dismissed` entry with the notice's registered ID and nothing else, about no record. Each call is
/// one dismissal: the ID names the kind of notice, so the same ID again is another notice. A view-only
/// store refuses it with `StoreReadOnly`, and the caller tells the owner (spec 010 FR-015).
pub fn record_notice_dismissed(log: &dyn FoundationLog, notice: NoticeId) -> Result<(), Error> {
    log.append(
        EventKind::new("notice_dismissed"),
        None,
        vec![DetailValue::NoticeId(notice)],
    )
}

/// The registry of event kinds and addresses (the part of T078 the record store needs, D47-A;
/// FR-014, FOUND-08, FOUND-13). Features register their kinds and addresses when the program
/// starts; nothing here is stored. The in-memory fakes and the real record store both check
/// against it, so their rules cannot drift apart.
#[derive(Debug, Clone)]
pub struct Registry {
    kinds: BTreeMap<String, BTreeSet<DetailKey>>,
    /// Registered addresses, lowercased for the ASCII case-insensitive comparison (R16).
    addresses: BTreeSet<String>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    /// A registry holding only the foundation's kinds and no address.
    pub fn new() -> Registry {
        let kinds = FOUNDATION_KINDS
            .iter()
            .map(|(k, d)| ((*k).to_string(), d.iter().copied().collect()))
            .collect();
        Registry {
            kinds,
            addresses: BTreeSet::new(),
        }
    }

    /// Declare an address a feature owns. Registering it twice, in any case, is refused.
    pub fn register_address(&mut self, address: &Address) -> Result<(), Error> {
        if self.addresses.insert(address.as_str().to_ascii_lowercase()) {
            Ok(())
        } else {
            Err(Error::AddressInvalid {
                reason: AddressReason::AlreadyRegistered,
            })
        }
    }

    /// Declare an event kind and the only detail keys it may carry. A name that is not a well-formed
    /// kind name (`EventKind::is_well_formed`) is refused as `UnknownKind`: it could never be read
    /// back, and would read as damage (T155). A kind a later Meep retires must stay registered.
    pub fn register_kind(&mut self, kind: &EventKind, allowed: &[DetailKey]) -> Result<(), Error> {
        if !EventKind::is_well_formed(kind.as_str()) {
            return Err(Error::UnknownKind);
        }
        if self.kinds.contains_key(kind.as_str()) {
            return Err(Error::KindExists);
        }
        self.kinds
            .insert(kind.as_str().to_string(), allowed.iter().copied().collect());
        Ok(())
    }

    /// Every registered kind with the detail keys it may carry, in name order.
    pub fn kinds(&self) -> impl Iterator<Item = (&str, &BTreeSet<DetailKey>)> {
        self.kinds.iter().map(|(name, keys)| (name.as_str(), keys))
    }

    /// `Ok` when a feature registered `address`, compared ignoring ASCII case (FOUND-13).
    pub fn check_address(&self, address: &Address) -> Result<(), Error> {
        if self
            .addresses
            .contains(&address.as_str().to_ascii_lowercase())
        {
            Ok(())
        } else {
            Err(Error::AddressInvalid {
                reason: AddressReason::Unregistered,
            })
        }
    }

    /// `Ok` when `kind` is registered and every detail is allowed for it, appears once, is at a
    /// registered address where it is one, and survives its own stored round trip.
    pub fn check_details(&self, kind: &EventKind, details: &[DetailValue]) -> Result<(), Error> {
        let allowed = self.kinds.get(kind.as_str()).ok_or(Error::UnknownKind)?;
        let mut seen = BTreeSet::new();
        for value in details {
            if let DetailValue::Address(address) = value {
                self.check_address(address)?;
            }
            let key = value.key();
            // One value per key: the details are a JSON object, so a repeated key is refused here,
            // before anything is written, as the chain itself would refuse it (T073, FOUND-08).
            if !allowed.contains(&key) || !seen.insert(key) {
                return Err(Error::DetailRefused { key });
            }
            // A value that would not survive its own stored round trip is refused (for example an
            // empty or over-long ChangedParts).
            if !key.accepts(&value.to_stored()) {
                return Err(Error::DetailRefused { key });
            }
        }
        Ok(())
    }

    /// `Ok` when every event a feature sends passes `check_details` (FOUND-08) and none carries a
    /// foundation kind: a feature's `record_created` after a restore, or in a store never restored,
    /// would raise a permanent false missing-records alarm (#173). `KindExists`, as registering the
    /// same kind is refused.
    /// No kind is exempt here; the events of a deletion have `check_delete_events`.
    pub fn check_events(&self, events: &[Event]) -> Result<(), Error> {
        self.check_events_except(events, &[])
    }

    /// The events of a deletion: as `check_events`, except that `notice_dismissed` passes, by name, with its
    /// allowed details. The ban guards the count of records; a dismissal entry changes no count, and spec 010
    /// FR-014 and FR-015 need it in the same transaction as the deletion of the notice. It passes only where a
    /// record is deleted, never through `save` or `update`. Every other foundation kind stays refused.
    pub fn check_delete_events(&self, events: &[Event]) -> Result<(), Error> {
        self.check_events_except(events, &["notice_dismissed"])
    }

    fn check_events_except(&self, events: &[Event], allowed: &[&str]) -> Result<(), Error> {
        events.iter().try_for_each(|event| {
            let name = event.kind.as_str();
            if !allowed.contains(&name) && FOUNDATION_KINDS.iter().any(|(kind, _)| *kind == name) {
                return Err(Error::KindExists);
            }
            self.check_details(&event.kind, &event.details)
        })
    }
}
