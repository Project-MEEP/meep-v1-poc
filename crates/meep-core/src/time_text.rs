//! A moment as the owner sees it on screen (owner decision D99-A): local time only, such as
//! `6 December 2026, 08:30`, because that is how the owner thinks about it. The offset is the one in force
//! at that moment, never today's (`Clock::offset_at`).
//!
//! A file to take along has UTC instead (`in_utc`).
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

/// The date and the time in UTC and whole seconds, such as `2027-01-01` and `14:05:02`, for a file that the
/// owner takes along: such times can be sorted, and they keep the owner's time zone out (spec 010 FR-047).
pub fn in_utc(at: OffsetDateTime) -> (String, String) {
    let (utc, _) = local(at, UtcOffset::UTC);
    let (year, month, day) = (utc.year(), u8::from(utc.month()), utc.day());
    let (hour, minute, second) = utc.to_hms();
    (
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{hour:02}:{minute:02}:{second:02}"),
    )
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
