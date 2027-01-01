//! What a rescue backup is made from (spec 002 T105; FR-030, FR-031, FOUND-03): a damaged store as far as it
//! can be read. The store implements `RescueSource` over its private working copy; the backup writer reads
//! only this port and writes nothing back.

use crate::address::Address;
use crate::fragment::Snapshot;
use crate::ids::RecordId;
use serde::{Deserialize, Deserializer, Serialize};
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
#[derive(Clone, PartialEq, Serialize, Deserialize)]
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

/// The most bytes that the values of one old entry, or of one import, take in a store. SQLite holds no row over
/// 1,000,000,000 bytes, by its default limit; the rest is for what a row has beside these values: its header and the
/// number of its import.
pub const OLD_ROW_LIMIT: u64 = 999_999_000;

/// The old history as a source found it.
#[derive(Clone, PartialEq)]
pub enum OldHistory {
    Read(OldEntries),
    /// Over the limit, so no entry is given: the records come first. What was imported before is still told, as
    /// far as it reads.
    TooLarge {
        imports: Vec<OldImport>,
    },
}

/// The old change log, and what an earlier rescue restore had archived.
#[derive(Clone, PartialEq)]
pub struct OldEntries {
    /// `false` when part of the history could not be read, so entries are missing here.
    pub read_to_end: bool,
    pub entries: Vec<OldEntry>,
    pub earlier: OldArchive,
}

/// The old entries a store keeps from rescue restores (data-model.md `unverified_log_archive` and
/// `unverified_log_import`): never vouched for, and never part of the store's own change log.
#[derive(Clone, Default, PartialEq)]
pub struct OldArchive {
    /// Oldest first. Each is followed by as many of `entries` as it holds.
    pub imports: Vec<OldImport>,
    pub entries: Vec<OldEntry>,
}

impl OldArchive {
    /// Whether the imports divide the entries, with none left over.
    pub fn is_sound(&self) -> bool {
        let mut held = self.imports.iter().map(|import| import.held);
        let total = held.try_fold(0u64, u64::checked_add);
        total == u64::try_from(self.entries.len()).ok()
            && self.imports.iter().all(OldImport::is_sound)
    }
}

/// An `OldArchive` as a sound store gives it for an owner backup.
#[derive(Clone, PartialEq)]
pub struct KeptArchive {
    pub archive: OldArchive,
    /// `false` when what the store knew of an import is gone or contradicts itself, as after an edit outside Meep.
    /// That import is then given as `OldImport::unknown`, and the entries found are all there.
    pub read_to_end: bool,
}

/// One import of an old history by a rescue restore, and what was known of that history then. `None` is
/// unknown, and never means that it was whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldImport {
    /// The moment the damaged store was read.
    #[serde(deserialize_with = "given")]
    pub source_as_of: Option<String>,
    #[serde(deserialize_with = "given")]
    pub imported_at: Option<String>,
    /// As in `OldEntries`.
    #[serde(deserialize_with = "given")]
    pub read_to_end: Option<bool>,
    /// The history did not fit in the rescue backup, so none of it was imported.
    #[serde(deserialize_with = "given")]
    pub too_large: Option<bool>,
    /// How many entries were imported.
    #[serde(deserialize_with = "given")]
    pub entry_count: Option<u64>,
    /// How many of them are here. Fewer than `entry_count` when some were lost since.
    pub held: u64,
}

impl OldImport {
    /// An import nothing is known of but `held` of its entries.
    pub fn unknown(held: u64) -> OldImport {
        OldImport {
            source_as_of: None,
            imported_at: None,
            read_to_end: None,
            too_large: None,
            entry_count: None,
            held,
        }
    }

    /// Whether nothing is known of it but how many entries it holds.
    pub fn is_unknown(&self) -> bool {
        *self == OldImport::unknown(self.held)
    }

    /// Whether what it says agrees: it holds no more than came with it, and nothing came with a history that was
    /// too large.
    pub fn is_sound(&self) -> bool {
        let too_large = self.too_large == Some(true);
        self.entry_count.is_none_or(|count| self.held <= count)
            && (!too_large || (self.read_to_end, self.entry_count) == (Some(false), Some(0)))
    }
}

/// A member that may be null but has to be there.
fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(value: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(value)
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
