//! What a rescue backup is made from (spec 002 T105; FR-030, FR-031, FOUND-03): a damaged store as far as it
//! can be read. The store implements `RescueSource` over its private working copy; the backup writer reads
//! only this port and writes nothing back.

use crate::address::Address;
use crate::fragment::Snapshot;
use crate::ids::RecordId;
use serde::Serialize;
use serde_json::Value;

/// Why something is not in a rescue backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnreadReason {
    /// The record is there but does not decrypt or fails its integrity checks.
    Unreadable,
    /// The history, which verified, says a record should exist whose row is gone (#173).
    Missing,
    /// Part of the data file failed its checks, so records may be lost that nothing names.
    DamagedPart,
}

impl UnreadReason {
    /// The code in the backup's manifest (contracts/backup-archive-format.md).
    pub fn as_str(self) -> &'static str {
        match self {
            UnreadReason::Unreadable => "unreadable",
            UnreadReason::Missing => "missing",
            UnreadReason::DamagedPart => "damaged-part",
        }
    }
}

/// One thing a rescue backup could not hold: which record, where it belongs, and why, as far as each is
/// known. Never anything of its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub record_id: Option<RecordId>,
    /// The address its row names, which says the feature it belongs to.
    pub address: Option<Address>,
    pub reason: UnreadReason,
}

/// One old change-log entry as found: nothing is checked, corrected or interpreted (data-model.md
/// `unverified_log_archive`). A stored value that is no JSON value is `{"hex": "..."}`.
#[derive(Clone, PartialEq, Serialize)]
pub struct OldEntry {
    pub seq: Value,
    pub ts: Value,
    /// The record concerned, as the log names it: its alias, never its id (FR-048).
    pub record_id: Value,
    pub kind: Value,
    pub details: Value,
    pub stored_prev_hash: Value,
    pub stored_hash: Value,
    /// Only the live log keeps who and how it ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Value>,
    /// Only an entry an earlier rescue restore archived has these two. For the store's own entries the
    /// moment is the manifest's `as_of`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_as_of: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported_at: Option<Value>,
}

/// The old change log, and what an earlier rescue restore had archived.
#[derive(Clone, PartialEq, Serialize)]
pub struct OldHistory {
    /// `false` when part of the history could not be read, so entries are missing here.
    pub read_to_end: bool,
    pub entries: Vec<OldEntry>,
    pub earlier_archive: Vec<OldEntry>,
}

/// A damaged store, read for a rescue backup. As a `Snapshot` it lists only records that decrypt and pass
/// their integrity checks, says `opened_read_only_for_damage`, so no ordinary backup is made from it, and
/// has no `log_head`, because its history is not vouched for.
pub trait RescueSource: Snapshot {
    /// Everything known to be left out; empty when only the history is damaged.
    fn unread(&self) -> &[Unread];

    /// The validation warnings of listed records, by rule id (FR-053). The records are kept as they are.
    fn warnings(&self) -> &[(RecordId, &'static str)];

    fn old_history(&self) -> &OldHistory;
}
