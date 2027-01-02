//! The notification tray (spec 010 T038; UI-03, FR-012 to FR-016, FR-043, FR-044): a view of the History.
//! The History entry of a change that worked is its tray entry, if it was written as a notice, until a
//! `notice_dismissed` entry carries its number. Nothing else is stored, so nothing can be damaged,
//! out of order or left behind (data-model.md).

use crate::detail::{DetailKey, DetailValue, NoticeMark};
use crate::errors::Error;
use crate::messages::MessageId;
use crate::ports::{ChangeLog, EventKind, FoundationLog, LogEntryView, Outcome};
use std::collections::BTreeSet;
use time::OffsetDateTime;

/// A kind of History entry that the tray lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeKind {
    pub kind: &'static str,
    pub message: MessageId,
    /// The values the message's text needs: the name in the text, and the detail that holds it.
    pub values: &'static [(&'static str, DetailKey)],
}

/// Every kind the tray lists. A change that raises a notice gets its line here, with its message, and writes the
/// detail `notice` in its entry: without it an entry is never listed, so a kind added later shows no event from
/// before the update (FR-013; data-model.md, "Only new events"). A test makes the change of every kind here and fails
/// when no notice comes of it (`notice_dismissed.rs` in the storage crate). Before a deletion gets one:
/// the exact time of its dismissal would hint at the time of the deletion, of which the History keeps only the date (spec 002 FR-011; data-model.md, "Notice").
pub const NOTICES: &[NoticeKind] = &[NoticeKind {
    kind: "backup_made",
    message: MessageId::BackupMade,
    values: &[("time", DetailKey::AsOf)],
}];

const DISMISSED: &str = "notice_dismissed";

/// One entry of the tray. The page writes the values in the owner's language and time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayEntry {
    /// The number of the History entry, which `dismiss` takes.
    pub seq: u64,
    /// When it happened.
    pub at: OffsetDateTime,
    pub message: MessageId,
    pub values: Vec<(&'static str, DetailValue)>,
}

/// What the owner has not dismissed, newest first by the entry's number, because a clock can be set back
/// (FR-013). An entry this version cannot show is not listed and hides no other (FR-044). A dismissal that
/// cannot be read does not count, so its entry is listed again: shown twice is better than never.
///
/// # Errors
/// The History could not be read: that is no empty tray.
pub fn entries(log: &impl ChangeLog) -> Result<Vec<TrayEntry>, Error> {
    let history = log.try_read_log(0..u64::MAX)?;
    let dismissed: BTreeSet<u64> = history.iter().filter_map(dismissed_number).collect();
    Ok(history
        .iter()
        .rev()
        .filter(|entry| !dismissed.contains(&entry.seq))
        .filter_map(shown)
        .collect())
}

/// Record that the owner dismissed the entry with this number: one `notice_dismissed` entry (UI-03, FR-014).
/// `NotFound` when the tray does not list it. A store that can only be read refuses with `StoreReadOnly`; the
/// page does not offer it there (FR-015).
pub fn dismiss(log: &(impl ChangeLog + FoundationLog), seq: u64) -> Result<(), Error> {
    if !entries(log)?.iter().any(|entry| entry.seq == seq) {
        return Err(Error::NotFound);
    }
    log.append(
        EventKind::new(DISMISSED),
        None,
        vec![DetailValue::EntrySeq(seq)],
    )
}

fn dismissed_number(entry: &LogEntryView) -> Option<u64> {
    if entry.kind.as_str() != DISMISSED {
        return None;
    }
    entry.details.iter().find_map(|detail| match detail {
        DetailValue::EntrySeq(seq) => Some(*seq),
        _ => None,
    })
}

/// Whether the entry was written as a notice.
fn was_raised(entry: &LogEntryView) -> bool {
    entry
        .details
        .contains(&DetailValue::Notice(NoticeMark::Raised))
}

fn shown(entry: &LogEntryView) -> Option<TrayEntry> {
    let notice = NOTICES
        .iter()
        .find(|notice| notice.kind == entry.kind.as_str())
        .filter(|_| entry.outcome == Outcome::Ok && was_raised(entry))?;
    let values = notice
        .values
        .iter()
        .map(|(name, key)| {
            let value = entry.details.iter().find(|detail| detail.key() == *key)?;
            Some((*name, value.clone()))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(TrayEntry {
        seq: entry.seq,
        at: entry.ts,
        message: notice.message,
        values,
    })
}
