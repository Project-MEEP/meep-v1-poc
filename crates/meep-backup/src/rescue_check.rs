//! Checking what a rescue backup says of itself (spec 002 T105; FR-030, FR-031, FOUND-03; contracts/
//! backup-archive-format.md, "The rescue section"): its reasons, its records and its old history have to
//! agree. A file in which they do not is damaged and is refused whole; nothing of it is believed.
//!
//! What the owner is told is made from the checked reasons. The sentence the file carries is input and is never
//! shown.

use crate::history_check::{HistoryFile, HistoryFound};
use crate::layout;
use crate::manifest::{self, FORMAT_VERSION, LeftOut, Manifest, RecordWarnings, Rescue};
use crate::rescue::HistoryKept;
use crate::rescue_text::{self, Omission};
use crate::verify::Fault;
use meep_core::address::Address;
use meep_core::clock::parse_rfc3339;
use meep_core::fragment::FormatVersion;
use meep_core::ids::RecordId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::rescue::UnreadRecord;
use std::collections::BTreeSet;
use time::OffsetDateTime;

/// What a checked rescue backup holds and what it does not, for the owner to see before a restore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RescueReport {
    /// The moment the damaged store was read.
    pub as_of: OffsetDateTime,
    pub record_count: u64,
    /// What is not in it or could not be checked, in the file's order; empty when Meep knew of nothing.
    pub left_out: Vec<Omission>,
    /// It gives a reason this Meep does not know, from a newer version. `message` says so.
    pub unknown_left_out: bool,
    /// The records that could not be read, as many as the file names; `Omission::Unreadable` has the total.
    pub unread: Vec<UnreadRecord>,
    /// How many warnings its records have (FR-053).
    pub record_warnings: u64,
    pub history: HistoryFound,
    /// It holds an entry that this Meep does not know, from a newer version. A restore would leave that out, so
    /// it must be told before one can start; no text says it yet. A member of the manifest that this Meep does
    /// not know is not noticed yet.
    pub unknown_parts: bool,
}

impl RescueReport {
    /// `restore-rescue-warning`, which every import repeats (FR-030).
    pub fn message(&self) -> OwnerMessage {
        let phrase = rescue_text::phrase_with_unknown(&self.left_out, self.unknown_left_out);
        OwnerMessage {
            id: MessageId::RestoreRescueWarning,
            args: vec![("unreadable", phrase)],
        }
    }
}

/// The ids of the records a backup holds.
pub(crate) struct HeldRecords {
    pub(crate) ids: BTreeSet<RecordId>,
    /// `false` when a feature this Meep does not know has records whose ids it cannot tell.
    pub(crate) complete: bool,
}

/// The report of a rescue backup whose entries match its manifest. `Damaged` when it contradicts itself; `TooNew`
/// when a newer Meep added to the old history: a restore would lose that part, and the history is kept as it was
/// found or the backup is not restored (FR-031).
pub(crate) fn report(
    manifest: &Manifest,
    held: &HeldRecords,
    history: &HistoryFile,
) -> Result<RescueReport, Fault> {
    if is_newer(manifest) && (history.unknown_members || lists_more_history(manifest)) {
        return Err(Fault::TooNew);
    }
    agreed(manifest, held, history).ok_or(Fault::Damaged)
}

/// Whether the old history an owner backup carries is one that Meep writes there: only what the store keeps from
/// rescue restores, with its imports, all of it or as far as the imports are known. The store's own change log is never in it. `history` is `None`
/// when the backup lacks the one file this Meep knows; another one is never passed over.
pub(crate) fn carried(manifest: &Manifest, history: Option<&HistoryFile>) -> Result<(), Fault> {
    if lists_more_history(manifest) || history.is_some_and(|history| history.unknown_members) {
        return Err(if is_newer(manifest) {
            Fault::TooNew
        } else {
            Fault::Damaged
        });
    }
    if history.is_none_or(is_an_archive) {
        Ok(())
    } else {
        Err(Fault::Damaged)
    }
}

fn is_an_archive(history: &HistoryFile) -> bool {
    let only_kept = history.found.kept != HistoryKept::TooLarge && history.found.entries == 0;
    let has_imports = history.imports.is_some_and(|count| count > 0);
    only_kept && has_imports && !history.unfit_number
}

fn agreed(manifest: &Manifest, held: &HeldRecords, history: &HistoryFile) -> Option<RescueReport> {
    if history.unfit_number {
        return None;
    }
    let rescue = manifest.rescue.as_ref()?;
    if rescue.warning.message_id != MessageId::RestoreRescueWarning.as_str() {
        return None;
    }
    let unknown_parts = lists_an_unknown_path(manifest);
    let reasons = reasons(rescue, held)?;
    let unknown = history.unknown_members || unknown_parts || reasons.unknown;
    if unknown && !is_newer(manifest) {
        return None;
    }
    if !agrees_with(&reasons.known, history.found.kept) {
        return None;
    }
    Some(RescueReport {
        as_of: parse_rfc3339(&manifest.as_of).ok()?,
        record_count: rescue.record_count,
        left_out: reasons.known,
        unknown_left_out: reasons.unknown,
        unread: reasons.unread,
        record_warnings: warnings(&rescue.record_warnings, held)?,
        history: history.found,
        unknown_parts,
    })
}

/// Whether a newer Meep wrote the backup, one whose format this Meep still reads (FR-039).
fn is_newer(manifest: &Manifest) -> bool {
    FormatVersion::parse(&manifest.format_version).is_some_and(|v| v > FORMAT_VERSION)
}

/// Whether the manifest lists old history beside the one file this Meep knows.
fn lists_more_history(manifest: &Manifest) -> bool {
    let mut paths = manifest.files.iter().map(|f| f.path.as_str());
    paths.any(|path| layout::is_history(path) && path != layout::HISTORY)
}

/// Whether the manifest lists an entry that a rescue backup of its features does not have.
fn lists_an_unknown_path(manifest: &Manifest) -> bool {
    let mut known: BTreeSet<String> = layout::RESCUE_ENTRIES.map(str::to_string).into();
    for feature in &manifest.features {
        known.insert(layout::data_path(&feature.fragment_id));
        known.insert(layout::schema_path(&feature.fragment_id));
    }
    manifest.files.iter().any(|f| !known.contains(&f.path))
}

/// `rescue.left_out`, checked.
#[derive(Default)]
struct Reasons {
    known: Vec<Omission>,
    unknown: bool,
    unread: Vec<UnreadRecord>,
}

fn reasons(rescue: &Rescue, held: &HeldRecords) -> Option<Reasons> {
    let mut seen = BTreeSet::new();
    let mut reasons = Reasons::default();
    for item in &rescue.left_out {
        if !seen.insert(item.reason.as_str()) {
            return None;
        }
        let Some(omission) = Omission::of_code(&item.reason, item.count.unwrap_or(0)) else {
            reasons.unknown = true;
            continue;
        };
        // The right reasons have a count, and never one of nothing.
        if omission.count() != item.count || item.count == Some(0) {
            return None;
        }
        match omission {
            Omission::Unreadable(count) => reasons.unread = unread_records(item, count, held)?,
            _ if item.records.is_empty() => {}
            _ => return None,
        }
        reasons.known.push(omission);
    }
    let counted = reasons
        .known
        .iter()
        .any(|o| matches!(o, Omission::Missing(_)));
    if counted && reasons.known.contains(&Omission::MissingNotChecked) {
        return None;
    }
    Some(reasons)
}

/// The records `item` names: each once, none of them in the backup, and no more than its `count`. They are
/// fewer when the list was cut to fit.
fn unread_records(item: &LeftOut, count: u64, held: &HeldRecords) -> Option<Vec<UnreadRecord>> {
    if !is_part_of(item.records.len(), count) {
        return None;
    }
    let mut named = BTreeSet::new();
    item.records
        .iter()
        .map(|record| {
            let record = unread_record(record)?;
            let new = !held.ids.contains(&record.record_id) && named.insert(record.record_id);
            new.then_some(record)
        })
        .collect()
}

fn unread_record(record: &manifest::UnreadRecord) -> Option<UnreadRecord> {
    let address = match &record.address {
        Some(address) => Some(Address::parse(address).ok()?),
        None => None,
    };
    Some(UnreadRecord {
        record_id: record.record_id.parse().ok()?,
        address,
    })
}

/// How many warnings there are, when each one listed is about a record the backup holds. A record can have the
/// same one more than once.
fn warnings(warnings: &RecordWarnings, held: &HeldRecords) -> Option<u64> {
    if !is_part_of(warnings.records.len(), warnings.count) {
        return None;
    }
    let sound = warnings.records.iter().all(|warning| {
        let id = warning.record_id.parse::<RecordId>();
        id.is_ok_and(|id| held.ids.contains(&id) || !held.complete)
    });
    sound.then_some(warnings.count)
}

/// Whether a list of `listed` items can stand for `count`: at least one of them unless there are none.
fn is_part_of(listed: usize, count: u64) -> bool {
    let listed = u64::try_from(listed).unwrap_or(u64::MAX);
    listed <= count && (listed == 0) == (count == 0)
}

/// Whether the reasons say of the history what its file shows.
fn agrees_with(reasons: &[Omission], kept: HistoryKept) -> bool {
    reasons.contains(&Omission::HistoryPart) == (kept == HistoryKept::Part)
        && reasons.contains(&Omission::HistoryTooLarge) == (kept == HistoryKept::TooLarge)
}
