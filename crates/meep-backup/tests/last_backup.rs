//! The last-backup message and the as-of time text (spec 002 FR-044, T144's 7b half; owner
//! decision D99-A; WDP-7b findings F7 and F14, revisions 1 to 3). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_backup::last_backup_message;
use meep_backup::time_text::{on_screen, read_me};
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::BackupLedger;
use meep_core::testing::FakeStore;
use std::sync::Arc;
use time::{Month, OffsetDateTime, UtcOffset};

fn at(s: &str) -> OffsetDateTime {
    parse_rfc3339(s).unwrap()
}

fn hours(h: i8) -> UtcOffset {
    UtcOffset::from_hms(h, 0, 0).unwrap()
}

/// -05:00 from April to October and -06:00 otherwise.
fn two_seasons(t: OffsetDateTime) -> UtcOffset {
    if matches!(
        t.month(),
        Month::April
            | Month::May
            | Month::June
            | Month::July
            | Month::August
            | Month::September
            | Month::October
    ) {
        hours(-5)
    } else {
        hours(-6)
    }
}

#[test]
fn on_screen_is_local_time_only() {
    assert_eq!(
        on_screen(at("2026-12-06T14:30:00Z"), hours(-6)),
        "6 December 2026, 08:30"
    );
}

#[test]
fn the_read_me_adds_the_offset_and_the_utc_time() {
    assert_eq!(
        read_me(at("2026-12-06T14:30:00Z"), hours(-6)),
        "6 December 2026, 08:30 (UTC-06:00); 14:30 UTC"
    );
}

#[test]
fn a_utc_fallback_is_written_plainly() {
    assert_eq!(
        read_me(at("2026-12-06T14:30:00Z"), UtcOffset::UTC),
        "6 December 2026, 14:30 (UTC); 14:30 UTC"
    );
}

#[test]
fn before_the_first_backup_the_message_is_none() {
    let clock = Arc::new(FixedClock::new(at("2026-12-07T14:00:00Z")));
    let store = FakeStore::new(clock.clone());
    assert_eq!(
        last_backup_message(&store, clock.as_ref()).unwrap(),
        OwnerMessage {
            id: MessageId::LastSuccessfulBackupNone,
            args: vec![]
        }
    );
}

/// A July backup shown while the clock reads December keeps July's offset (S4): the offset is
/// taken at `as_of`, not now.
#[test]
fn after_a_backup_the_message_carries_its_local_time_at_that_instant() {
    let clock = Arc::new(FixedClock::with_zone(
        at("2026-12-07T15:00:00Z"),
        two_seasons,
    ));
    let store = FakeStore::new(clock.clone());
    store.record_backup(at("2026-07-06T14:30:00Z"), 0).unwrap();
    assert_eq!(
        last_backup_message(&store, clock.as_ref()).unwrap(),
        OwnerMessage {
            id: MessageId::LastSuccessfulBackup,
            args: vec![("time", "6 July 2026, 09:30".to_string())]
        }
    );
}

/// A ledger whose store read fails, to prove the error reaches the caller (review F1).
struct FailingLedger;

impl BackupLedger for FailingLedger {
    fn record_backup(&self, _: OffsetDateTime, _: u32) -> Result<u64, Error> {
        Err(Error::StoreFailed { cause: Cause::None })
    }
    fn changed_after(&self, _: u64, _: Option<u64>) -> Result<bool, Error> {
        Err(Error::StoreFailed { cause: Cause::None })
    }
    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
        Err(Error::StoreFailed { cause: Cause::None })
    }
}

/// A store that cannot say when the last backup was is an error, never a silent "none" (R2).
#[test]
fn a_failed_read_is_an_error_not_none() {
    let clock = FixedClock::new(at("2026-12-07T14:00:00Z"));
    assert_eq!(
        last_backup_message(&FailingLedger, &clock),
        Err(Error::StoreFailed { cause: Cause::None })
    );
}

/// A half-hour offset (review F5).
#[test]
fn a_half_hour_offset_is_written_with_its_minutes() {
    let half = UtcOffset::from_hms(-3, -30, 0).unwrap();
    assert_eq!(
        read_me(at("2026-12-06T14:30:00Z"), half),
        "6 December 2026, 11:00 (UTC-03:30); 14:30 UTC"
    );
}

/// The local date can be a day before the UTC date (review F5).
#[test]
fn the_local_date_is_used_when_it_differs_from_the_utc_date() {
    assert_eq!(
        on_screen(at("2026-12-07T02:00:00Z"), hours(-6)),
        "6 December 2026, 20:00"
    );
}

/// The last second of UTC has no local time ahead of UTC, so it is shown in UTC.
#[test]
fn a_time_with_no_local_time_is_shown_in_utc() {
    let last = at("9999-12-31T23:59:59Z");
    assert_eq!(on_screen(last, hours(1)), "31 December 9999, 23:59");
    // The offset it was written with has no part in it.
    let same = at("9999-12-31T22:59:59-01:00");
    assert_eq!(on_screen(same, hours(1)), "31 December 9999, 23:59");
    assert_eq!(on_screen(last, hours(-1)), "31 December 9999, 22:59");
    let first = at("0000-01-01T00:00:00Z");
    assert_eq!(on_screen(first, hours(-1)), "1 January 0, 00:00");
}

/// The read-me then names UTC as the zone, never the offset that it couldn't use.
#[test]
fn the_read_me_names_utc_when_there_is_no_local_time() {
    assert_eq!(
        read_me(at("9999-12-31T23:59:59Z"), hours(1)),
        "31 December 9999, 23:59 (UTC); 23:59 UTC"
    );
    assert_eq!(
        read_me(at("0000-01-01T00:00:00Z"), hours(-1)),
        "1 January 0, 00:00 (UTC); 00:00 UTC"
    );
}

/// The code the clock reports is the one the contract lists (review F6).
#[test]
fn the_clock_code_is_registered() {
    let codes = include_str!("../../../specs/002-foundation/contracts/diagnostic-codes.md");
    assert!(codes.contains(&format!("`{}`", meep_core::clock::CLOCK_NO_LOCAL_OFFSET)));
}
