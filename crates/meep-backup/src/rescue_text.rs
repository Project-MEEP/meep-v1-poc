//! What a rescue backup does not hold, or could not check, and Meep's words for it (FR-030, FR-038): one
//! `Reason` for each, with its code for the manifest, its line for the read-me, and its phrase for the owner
//! messages that take `unreadable`. The project's owner confirmed the phrases and the read-me's own lines, which
//! stand inside the approved block (D104-A), on 2026-12-30. Counts, record ids and addresses only, never content.
//!
//! Nothing here says that a backup is complete: where Meep could not check, that is a reason of its own.

use crate::rescue::HistoryKept;
use meep_core::rescue::{Missing, Unread, UnreadRecord};

/// The most records the read-me names. Without it a badly damaged store would make a read-me past the
/// reader's limit.
const NAMED: usize = 100;

/// One reason why something is not in the backup.
#[derive(Clone, Copy)]
pub(crate) enum Reason<'a> {
    /// These records do not read; never an empty list.
    Unreadable(&'a [UnreadRecord]),
    /// So many records are gone; never 0.
    Missing(u64),
    MissingNotChecked,
    DamagedPart,
    HistoryPart,
    HistoryTooLarge,
}

/// Every reason that holds, in the order it is told.
pub(crate) fn reasons(unread: &Unread, history: HistoryKept) -> Vec<Reason<'_>> {
    let records = (!unread.records.is_empty()).then_some(Reason::Unreadable(&unread.records));
    let missing = match unread.missing {
        Missing::Counted(0) => None,
        Missing::Counted(count) => Some(Reason::Missing(count)),
        Missing::NotChecked => Some(Reason::MissingNotChecked),
    };
    let part = unread.damaged_part.then_some(Reason::DamagedPart);
    let history = match history {
        HistoryKept::Whole => None,
        HistoryKept::Part => Some(Reason::HistoryPart),
        HistoryKept::TooLarge => Some(Reason::HistoryTooLarge),
    };
    [records, missing, part, history]
        .into_iter()
        .flatten()
        .collect()
}

impl Reason<'_> {
    /// The code in the manifest (contracts/backup-archive-format.md).
    pub(crate) fn code(self) -> &'static str {
        match self {
            Reason::Unreadable(_) => "unreadable",
            Reason::Missing(_) => "missing",
            Reason::MissingNotChecked => "missing-not-checked",
            Reason::DamagedPart => "damaged-part",
            Reason::HistoryPart => "history-part",
            Reason::HistoryTooLarge => "history-too-large",
        }
    }

    /// How many records, where that is known.
    pub(crate) fn count(self) -> Option<u64> {
        match self {
            Reason::Unreadable(records) => Some(count(records)),
            Reason::Missing(count) => Some(count),
            Reason::MissingNotChecked
            | Reason::DamagedPart
            | Reason::HistoryPart
            | Reason::HistoryTooLarge => None,
        }
    }

    fn read_me(self) -> String {
        match self {
            Reason::Unreadable(records) => named(records),
            Reason::Missing(count) => format!("- Records missing from the data file: {count}"),
            Reason::MissingNotChecked => {
                "- Perhaps more records: Meep could not check whether any are missing.".to_string()
            }
            Reason::DamagedPart => {
                "- Perhaps more records: parts of the data file are damaged, and Meep\n  \
                 cannot tell what was in them."
                    .to_string()
            }
            Reason::HistoryPart => {
                "- Part of your old history: Meep could not read all of it.".to_string()
            }
            Reason::HistoryTooLarge => {
                "- Your old history: it is too large for a backup, so the file named\n  \
                 below holds none of it."
                    .to_string()
            }
        }
    }

    fn phrase(self) -> String {
        match self {
            Reason::Unreadable(records) => {
                format!("records that could not be read ({})", count(records))
            }
            Reason::Missing(count) => format!("records missing from the data file ({count})"),
            Reason::MissingNotChecked => {
                "any other missing records, which Meep could not check".to_string()
            }
            Reason::DamagedPart => {
                "any records in the damaged parts, which Meep could not find".to_string()
            }
            Reason::HistoryPart => "part of the old history".to_string(),
            Reason::HistoryTooLarge => {
                "the old history, which is too large for a backup".to_string()
            }
        }
    }
}

/// The read-me's list, one item a reason.
pub(crate) fn read_me_items(reasons: &[Reason<'_>]) -> String {
    if reasons.is_empty() {
        return "- Nothing that Meep knows of.".to_string();
    }
    let lines: Vec<String> = reasons.iter().map(|r| r.read_me()).collect();
    lines.join("\n")
}

/// The one phrase that fills `unreadable`.
pub(crate) fn phrase(reasons: &[Reason<'_>]) -> String {
    if reasons.is_empty() {
        return "nothing that Meep knows of".to_string();
    }
    let phrases: Vec<String> = reasons.iter().map(|r| r.phrase()).collect();
    phrases.join(", ")
}

/// The records that could not be read: how many, and the first of them by name.
fn named(records: &[UnreadRecord]) -> String {
    let mut lines = vec![format!(
        "- Records that could not be read: {}",
        count(records)
    )];
    lines.extend(
        records
            .iter()
            .take(NAMED)
            .map(|r| format!("  - {}", name(r))),
    );
    if records.len() > NAMED {
        let more = records.len() - NAMED;
        lines.push(format!(
            "  - and {more} more; manifest.json names as many as fit"
        ));
    }
    lines.join("\n")
}

fn count(records: &[UnreadRecord]) -> u64 {
    u64::try_from(records.len()).unwrap_or(u64::MAX)
}

/// A record by where it belongs, when its row says so, and its id.
fn name(record: &UnreadRecord) -> String {
    let id = record.record_id;
    match &record.address {
        Some(address) => format!("{}, record {id}", address.as_str()),
        None => format!("record {id}"),
    }
}
