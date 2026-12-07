//! How a backup's as-of moment is written (owner decision D99-A; WDP-7b revision 2, S5).
//!
//! On screen the owner sees local time only, `6 December 2026, 08:30`, because that is how the
//! owner thinks about it (D99's own reasoning). READ-ME-FIRST.txt is read later, perhaps on
//! another computer, so it adds the offset and the UTC time: `6 December 2026, 08:30
//! (UTC-06:00); 14:30 UTC`. The offset is the one in force at `as_of`, never today's. If the owner
//! answers D144 with B or C, only `on_screen` and its tests change.

use time::{Month, OffsetDateTime, UtcOffset};

/// `{day} {Month} {year}, {HH}:{MM}` in local time: day without a leading zero, the English month
/// name, a four-digit year and a 24-hour time.
pub fn on_screen(as_of: OffsetDateTime, offset: UtcOffset) -> String {
    let local = as_of.to_offset(offset);
    format!(
        "{} {} {}, {:02}:{:02}",
        local.day(),
        month_name(local.month()),
        local.year(),
        local.hour(),
        local.minute()
    )
}

/// The on-screen form, then the offset and the UTC time: `… (UTC-06:00); 14:30 UTC`. A zero offset
/// is written `(UTC)`.
pub fn read_me(as_of: OffsetDateTime, offset: UtcOffset) -> String {
    let utc = as_of.to_offset(UtcOffset::UTC);
    format!(
        "{} ({}); {:02}:{:02} UTC",
        on_screen(as_of, offset),
        offset_text(offset),
        utc.hour(),
        utc.minute()
    )
}

fn offset_text(offset: UtcOffset) -> String {
    if offset.is_utc() {
        return "UTC".to_string();
    }
    let sign = if offset.is_negative() { '-' } else { '+' };
    format!(
        "UTC{sign}{:02}:{:02}",
        offset.whole_hours().unsigned_abs(),
        offset.minutes_past_hour().unsigned_abs()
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
