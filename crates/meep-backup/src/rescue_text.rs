//! The owner's words for what a rescue backup does not hold (FR-030, FR-038): the read-me's list and what
//! fills the warning an import repeats. **Proposed** wording inside the approved read-me block (D104-A) and the
//! approved `restore-rescue-warning`. Counts, record ids and addresses only, never content.

use meep_core::rescue::{Unread, UnreadReason};

/// The most records the read-me names; the manifest lists them all. Without it a badly damaged store would
/// make a read-me past the reader's limit, and then no rescue backup at all.
const NAMED: usize = 100;

/// The read-me's list of what could not be read, one item a line.
pub(crate) fn read_me_items(unread: &[Unread]) -> String {
    if unread.is_empty() {
        return "- No records: Meep could read every record it found.".to_string();
    }
    let mut lines = Vec::new();
    let unreadable = count(unread, UnreadReason::Unreadable);
    if unreadable > 0 {
        lines.push(format!("- Records that could not be read: {unreadable}"));
        lines.extend(
            of(unread, UnreadReason::Unreadable)
                .take(NAMED)
                .map(|u| format!("  - {}", name(u))),
        );
        if unreadable > NAMED {
            let more = unreadable - NAMED;
            lines.push(format!("  - and {more} more, listed in manifest.json"));
        }
    }
    let missing = count(unread, UnreadReason::Missing);
    if missing > 0 {
        lines.push(format!("- Records missing from the data file: {missing}"));
    }
    if count(unread, UnreadReason::DamagedPart) > 0 {
        lines.push(
            "- Parts of the data file are damaged, so there may be other records that\n  Meep could not find."
                .to_string(),
        );
    }
    lines.join("\n")
}

/// What is not in the backup, in one phrase: `restore-rescue-warning`'s `unreadable`.
pub(crate) fn left_out(unread: &[Unread]) -> String {
    let mut parts = Vec::new();
    let unreadable = count(unread, UnreadReason::Unreadable);
    if unreadable > 0 {
        parts.push(format!("records that could not be read ({unreadable})"));
    }
    let missing = count(unread, UnreadReason::Missing);
    if missing > 0 {
        parts.push(format!("records missing from the data file ({missing})"));
    }
    if count(unread, UnreadReason::DamagedPart) > 0 {
        parts.push("any records Meep could not find in the damaged parts".to_string());
    }
    if parts.is_empty() {
        return "none (Meep could read every record it found)".to_string();
    }
    parts.join(", ")
}

fn of(unread: &[Unread], reason: UnreadReason) -> impl Iterator<Item = &Unread> {
    unread.iter().filter(move |u| u.reason == reason)
}

fn count(unread: &[Unread], reason: UnreadReason) -> usize {
    of(unread, reason).count()
}

/// A record by where it belongs and its id, as far as each is known.
fn name(unread: &Unread) -> String {
    let id = unread.record_id.map(|id| id.to_string());
    let address = unread.address.as_ref().map(|a| a.as_str().to_string());
    match (address, id) {
        (Some(address), Some(id)) => format!("{address}, record {id}"),
        (Some(address), None) => address,
        (None, Some(id)) => format!("record {id}"),
        (None, None) => "a record Meep cannot name".to_string(),
    }
}
