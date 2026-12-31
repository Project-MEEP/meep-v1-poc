//! What a rescue backup is made from (spec 002 T105; FR-030, FR-031, FOUND-03): a damaged store as far as it
//! can be read. The store implements `RescueSource` over its private working copy; the backup writer reads
//! only this port and writes nothing back.

use crate::address::Address;
use crate::fragment::Snapshot;
use crate::ids::RecordId;
use serde::Serialize;
use serde_json::Value;

/// What a rescue backup could not hold, as far as it is known. Never anything of a record's content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// The records that are there but do not decrypt or fail their integrity checks.
    pub records: Vec<UnreadRecord>,
    pub missing: Missing,
    /// Part of the data file failed its checks, so records may be lost that nothing names.
    pub damaged_part: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadRecord {
    pub record_id: RecordId,
    /// The address its row names, which says the feature it belongs to; `None` when the row does not say.
    pub address: Option<Address>,
}

/// The records the history says should exist whose rows are gone (#173).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// The history verified, so this is how many; 0 is proven to be none.
    Counted(u64),
    /// The history or the data file is damaged, so nothing can say whether any is missing.
    NotChecked,
}

/// One old change-log entry as found: nothing is checked, corrected or interpreted (data-model.md
/// `unverified_log_archive`). A stored value that is no JSON value is `{"hex": "..."}`, or
/// `{"real": "inf"}` or `{"real": "-inf"}` for an infinite number.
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
    /// Who, and how it ended: both or neither. An archive that did not keep them has neither.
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

/// The most a rescue backup holds of the old history, in bytes as JSON: the reader's limit for one data part
/// (D159). A source stops reading past it, so a very large history never fills the memory.
pub const OLD_HISTORY_LIMIT: u64 = 1024 * 1024 * 1024;

/// The old history as a source found it.
#[derive(Clone, PartialEq)]
pub enum OldHistory {
    Read(OldEntries),
    /// Over the limit, so none of it is given: the records come first.
    TooLarge,
}

/// The old change log, and what an earlier rescue restore had archived.
#[derive(Clone, PartialEq, Serialize)]
pub struct OldEntries {
    /// `false` when part of the history could not be read, so entries are missing here.
    pub read_to_end: bool,
    pub entries: Vec<OldEntry>,
    pub earlier_archive: Vec<OldEntry>,
}

/// A damaged store, read for a rescue backup. As a `Snapshot` it lists only records that decrypt and pass
/// their integrity checks, says `opened_read_only_for_damage`, so no ordinary backup is made from it, and
/// has no `log_head`, because its history is not vouched for.
pub trait RescueSource: Snapshot {
    fn unread(&self) -> &Unread;

    /// The validation warnings of listed records, by rule id (FR-053). The records are kept as they are.
    fn warnings(&self) -> &[(RecordId, &'static str)];

    fn old_history(&self) -> &OldHistory;
}
