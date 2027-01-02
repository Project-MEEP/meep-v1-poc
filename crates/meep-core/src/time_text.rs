//! A moment as the owner sees it on screen (owner decision D99-A): local time only, such as
//! `6 December 2026, 08:30`, because that is how the owner thinks about it. The offset is the one in force
//! at that moment, never today's (`Clock::offset_at`).
//!
//! A moment with no local time, such as the last second of the year 9999 ahead of UTC, is written in UTC.

use crate::clock::at_offset;
use time::{Month, OffsetDateTime, UtcOffset};

/// `{day} {Month} {year}, {HH}:{MM}` in local time: day without a leading zero, the English month
/// name, a four-digit year and a 24-hour time.
pub fn on_screen(at: OffsetDateTime, offset: UtcOffset) -> String {
    let (local, _) = local(at, offset);
    format!(
        "{} {} {}, {:02}:{:02}",
        local.day(),
        month_name(local.month()),
        local.year(),
        local.hour(),
        local.minute()
    )
}

/// `at` at `offset` and that offset, or both in UTC when there is no such local time. A moment that
/// UTC can't hold either never comes from `parse_rfc3339`; it stays as it is.
pub fn local(at: OffsetDateTime, offset: UtcOffset) -> (OffsetDateTime, UtcOffset) {
    match at_offset(at, offset) {
        Some(local) => (local, offset),
        None => (at_offset(at, UtcOffset::UTC).unwrap_or(at), UtcOffset::UTC),
    }
}

fn month_name(month: Month) -> &'static str {
    match month {
        Month::January => "January",
        Month::February => "February",
        Month::March => "March",
        Month::April => "April",
        Month::May => "May",
        Month::June => "June",
        Month::July => "July",
        Month::August => "August",
        Month::September => "September",
        Month::October => "October",
        Month::November => "November",
        Month::December => "December",
    }
}
