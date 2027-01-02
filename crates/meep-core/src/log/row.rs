//! One entry of the Diagnostic log as a row of its page (spec 010 FR-045; data-model.md, "A row"). Typed
//! members and an alias only: a row is made without a resolver, so it has no way to reach a value.

use super::{DiagnosticCode, DiagnosticEvent, Entry, StoredEntry};
use crate::alias::Alias;
use crate::messages::Severity;
use time::OffsetDateTime;

/// The details of a row by the log's own names, in their order on the page. They are columns of the CSV file, so
/// a new one goes to the end and none is renamed or removed (data-model.md, "The files").
pub(super) const DETAIL_NAMES: [&str; 11] = [
    "cause",
    "detail_key",
    "field",
    "rule",
    "grapheme_count",
    "byte_count",
    "script",
    "nfc_changed",
    "count",
    "place",
    FROM_BOOT_LOG,
];
/// The one detail that every entry has: a row without it did not come from the boot log.
pub(super) const FROM_BOOT_LOG: &str = "from_boot_log";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    /// The entry's number in the log. It gives the order, because a clock can be set back.
    pub number: u64,
    pub at: OffsetDateTime,
    pub severity: Severity,
    pub code: DiagnosticCode,
    pub record_alias: Option<Alias>,
    /// Each further member that the entry has, under the name the log has for it.
    pub details: Vec<(&'static str, String)>,
}

impl LogRow {
    pub fn of(number: u64, at: OffsetDateTime, from_boot_log: bool, entry: &Entry) -> LogRow {
        let DiagnosticEvent::Error(code) = entry.event();
        LogRow {
            number,
            at,
            severity: entry.level(),
            code,
            record_alias: entry.record_alias().cloned(),
            details: details_of(entry.to_stored(), from_boot_log),
        }
    }

    /// `name=value` for each detail, with a space between them.
    pub fn details_text(&self) -> String {
        self.details
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The stored form is taken apart whole: a member added to it later does not compile here until it has its
/// place in the row and its name in `DETAIL_NAMES`.
fn details_of(stored: StoredEntry, from_boot_log: bool) -> Vec<(&'static str, String)> {
    let StoredEntry {
        level: _,
        code: _,
        cause,
        detail_key,
        field,
        record_alias: _,
        rule,
        grapheme_count,
        byte_count,
        script,
        nfc_changed,
        count,
        place,
    } = stored;
    let number = |member: Option<i64>| member.map(|n| n.to_string());
    let members: [Option<String>; DETAIL_NAMES.len()] = [
        Some(cause).filter(|cause| cause != "none"),
        detail_key,
        field,
        rule,
        number(grapheme_count),
        number(byte_count),
        script,
        nfc_changed.map(|is| is.to_string()),
        number(count),
        place,
        from_boot_log.then(|| "true".to_owned()),
    ];
    DETAIL_NAMES
        .into_iter()
        .zip(members)
        .filter_map(|(name, member)| member.map(|text| (name, text)))
        .collect()
}
