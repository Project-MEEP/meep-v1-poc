//! How a backup's as-of moment is written (owner decision D99-A; WDP-7b revision 2, S5).
//!
//! On screen the owner sees local time only, `6 December 2026, 08:30`, because that is how the
//! owner thinks about it (D99's own reasoning). READ-ME-FIRST.txt is read later, perhaps on
//! another computer, so it adds the offset and the UTC time: `6 December 2026, 08:30
//! (UTC-06:00); 14:30 UTC`. The offset is the one in force at `as_of`, never today's. If the owner
//! answers D144 with B or C, only `on_screen` and its tests change.
//!
//! A moment with no local time, such as the last second of the year 9999 ahead of UTC, is written
//! in UTC: a backup's file can name any moment.

use meep_core::time_text::local;
pub use meep_core::time_text::on_screen;
use time::{OffsetDateTime, UtcOffset};

/// The on-screen form, then the offset and the UTC time: `… (UTC-06:00); 14:30 UTC`. A zero offset
/// is written `(UTC)`.
pub fn read_me(as_of: OffsetDateTime, offset: UtcOffset) -> String {
    let (_, offset) = local(as_of, offset);
    let (utc, _) = local(as_of, UtcOffset::UTC);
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
