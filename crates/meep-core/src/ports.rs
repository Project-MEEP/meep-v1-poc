//! The three ports features may call (contracts/ports.md, FOUND-01, FR-025): `RecordStore`,
//! `ChangeLog` and `KeyCustody`. Features never touch encryption, storage or the log directly,
//! and no operation here returns key material (principle 15). The foundation-internal append
//! is a separate trait, `FoundationLog`, that features do not use (FOUND-08, FR-014).

use crate::address::Address;
use crate::detail::{DetailKey, DetailValue};
use crate::errors::Error;
use crate::ids::RecordId;
use std::ops::Range;
use time::OffsetDateTime;

/// The record envelope and its provenance live in `envelope` (T060); features keep this path.
pub use crate::envelope::{Envelope, Provenance};

/// A record as read back: its envelope and its decrypted content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub envelope: Envelope,
    pub content: Vec<u8>,
}

/// The name of a kind of event, such as `record_created` or a feature's own (`name_added`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventKind(String);

impl EventKind {
    pub fn new(kind: impl Into<String>) -> Self {
        Self(kind.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The most characters a kind name has (T155).
    pub const MOST_CHARS: usize = 64;

    /// Whether `name` is a well-formed kind name: `^[a-z][a-z0-9_]*$`, at most [`EventKind::MOST_CHARS`]
    /// long. Registering a kind and reading a stored entry ask the same question, so a kind that cannot be
    /// registered is never taken for one a newer Meep wrote (T155).
    pub fn is_well_formed(name: &str) -> bool {
        let mut chars = name.chars();
        name.len() <= Self::MOST_CHARS
            && matches!(chars.next(), Some('a'..='z'))
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    }
}

/// One feature event to log with a record change (FOUND-08): a registered kind and details whose
/// keys are registered for that kind. Details never hold content or key material (FR-014, R8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub kind: EventKind,
    pub details: Vec<DetailValue>,
}

/// Who or what caused an entry (data-model.md change_log.actor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    Owner,
    System,
}

/// How an entry ended (data-model.md change_log.outcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Refused,
    Failed,
}

/// A change-log entry as features and the owner's History view see it. The chain hashes belong
/// to the stored entry (`change_log.rs`); `ChangeLog::verify` checks them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntryView {
    pub seq: u64,
    pub ts: OffsetDateTime,
    /// The record concerned, by alias; `None` for store-level events (FR-048).
    pub record_alias: Option<String>,
    pub actor: Actor,
    pub outcome: Outcome,
    pub kind: EventKind,
    pub details: Vec<DetailValue>,
}

/// One change inside an atomic batch (FOUND-09, FR-058).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Save {
        address: String,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    },
    Update {
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    },
    Delete {
        id: RecordId,
        events: Vec<Event>,
    },
}

/// Why a batch was refused: the first failing change's error and its position, or `None` when
/// the whole batch failed (a read-only store, a failed write).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyError {
    pub index: Option<usize>,
    pub error: Error,
}

/// Saving, reading and deleting records, each in one transaction (FR-006, FR-010, FR-015).
pub trait RecordStore {
    /// Create a record with a full envelope, a fresh record key, a `record_created` entry and
    /// the calling feature's `events`, all or nothing. The address goes through the shared
    /// checker (FR-008).
    fn save(
        &self,
        address: &str,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    ) -> Result<Envelope, Error>;

    /// Replace content and append `record_updated` plus the feature's `events`. Refused with
    /// `Stale` when the record changed since `expected_updated_at` (NAMES-05).
    fn update(
        &self,
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    ) -> Result<Envelope, Error>;

    /// The envelope and decrypted content; `Unreadable{id}` when it cannot be decrypted.
    fn read(&self, id: RecordId) -> Result<Record, Error>;

    /// Envelopes, optionally for one feature's address prefix.
    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope>;

    /// Destroy the record key, delete the record and append `record_deleted` with only the date
    /// and the feature's `events` (FR-010, FR-011).
    fn delete(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error>;

    /// Apply an ordered list of changes in one transaction: all land or none do. Each change is
    /// validated and then written, in order, so it sees the changes before it; the first failure
    /// rolls everything back and is reported with its position (D61-A). The log gets, per change
    /// in the order given, the foundation's entry and then that change's events. A deleted record
    /// is reported by its last envelope.
    fn apply(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError>;
}

/// The tamper-evident history (FR-013, FR-014). There is no operation to change or remove an
/// entry. Features add entries only by passing `events` to the record operations.
pub trait ChangeLog {
    /// Declare an address a feature owns. A record can be saved, and an address detail logged,
    /// only at a registered address (FOUND-13). Comparison ignores ASCII case; registering the
    /// same address twice is refused.
    fn register_address(&self, address: Address) -> Result<(), Error>;

    /// Declare an event kind and the only detail keys it may carry.
    fn register_kind(&self, kind: EventKind, allowed_details: &[DetailKey]) -> Result<(), Error>;

    /// Recompute the chain from the genesis entry: the number of entries checked, or
    /// `ChainBroken{first_seq}`.
    fn verify(&self) -> Result<u64, Error>;

    /// Entries whose `seq` lies in `range`; a log that cannot be read gives none (`try_read_log` says so).
    fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView>;

    /// As `read_log`, for a caller to whom a log that cannot be read is no empty one.
    fn try_read_log(&self, range: Range<u64>) -> Result<Vec<LogEntryView>, Error>;
}

/// Foundation-internal appends for store-level kinds (`store_created`, `backup_made`,
/// `restored_from_rescue_backup`, `notice_dismissed`). Features do not call this (FOUND-08).
pub trait FoundationLog {
    /// Append one entry in a transaction of its own. `record` is stored by its alias (FR-048); an id the
    /// store does not have is `NotFound`.
    fn append(
        &self,
        kind: EventKind,
        record: Option<RecordId>,
        details: Vec<DetailValue>,
    ) -> Result<(), Error>;
}

/// Keyed values tied to a record's own key. There is no operation that returns key material
/// (FR-025, principle 15).
pub trait KeyCustody {
    /// A keyed, non-reversible value for `purpose` and `input`, tied to the record's own key
    /// and meaningless once that key is destroyed (FR-012).
    fn purpose_value(
        &self,
        record: RecordId,
        purpose: &str,
        input: &[u8],
    ) -> Result<Vec<u8>, Error>;

    /// Destroy the record's key. Only `delete` and restore call it (FR-010).
    fn destroy_record_key(&self, record: RecordId) -> Result<(), Error>;
}

/// The record of owner backups (T091, FR-042, FR-044; owner decisions D97-A, D98-A). The
/// foundation's own port: features do not call it. `meep-backup` reaches the store only through
/// it, so the backup crate never depends on storage (clean code A1).
pub trait BackupLedger {
    /// In one transaction, set the store's last successful backup time to `as_of` and append
    /// `backup_made` with `AsOf`, `RecordCount` (D97-A) and `Notice`. Returns the `seq` of that entry, so
    /// "changed after" can leave the ledger's own entry out (FR-042).
    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error>;

    /// Whether the change log holds an entry after `snapshot_seq` other than `own` (FR-042,
    /// SC-016). `own` is the seq `record_backup` returned, or `None` when recording failed
    /// (D98-A): then every later entry counts.
    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error>;

    /// The last successful backup time, or `None` before the first one (FR-044).
    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error>;
}
