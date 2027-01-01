//! Injectable clock (PLAN-24): UTC time, RFC 3339 text, and a fixed clock for tests.
//! Used for store_header.created_at, records.created_at, records.updated_at and change_log.ts.

use crate::log::DiagnosticCode;
use std::sync::{Mutex, OnceLock, PoisonError};
use time::error::IndeterminateOffset;
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

/// A source of the current time. Production code takes a `&dyn Clock` so tests can control it.
pub trait Clock: Send + Sync {
    fn now(&self) -> OffsetDateTime;

    /// The local offset in force at `t` (owner decision D99-A; WDP-7b revisions 1 to 3). It is
    /// taken at the instant shown, never today's, so a summer time shown in winter keeps its
    /// summer offset. Required, so no clock can fall silently to UTC.
    fn offset_at(&self, t: OffsetDateTime) -> UtcOffset;
}

/// The diagnostic code when the local offset cannot be determined (contracts/diagnostic-codes.md).
pub const CLOCK_NO_LOCAL_OFFSET: &str = DiagnosticCode::CLOCK_NO_LOCAL_OFFSET.as_str();

static OFFSET_ONCE: OnceLock<()> = OnceLock::new();
static OFFSET_SINK: OnceLock<fn(&'static str)> = OnceLock::new();

/// Where `SystemClock` reports a local offset it could not determine, once per process. The first
/// call wins, and `meep_storage::startup` makes it at the first start, so the code reaches the
/// Diagnostic log. Where no sink is set, the code is dropped silently; the UTC fallback applies
/// either way (LOG-01: code only). Says whether this call set the sink.
pub fn set_diagnostic_sink(f: fn(&'static str)) -> bool {
    // A second call is ignored by design: the first sink set stays.
    OFFSET_SINK.set(f).is_ok()
}

/// The offset to use: the platform's, or UTC when it cannot tell. The `time` crate refuses the
/// local offset in a multi-threaded Unix process, so the fallback is normal there. The failure
/// goes to `sink` only the first time `once` is set.
pub(crate) fn resolve(
    res: Result<UtcOffset, IndeterminateOffset>,
    once: &OnceLock<()>,
    sink: &mut dyn FnMut(&'static str),
) -> UtcOffset {
    match res {
        Ok(offset) => offset,
        Err(_) => {
            if once.set(()).is_ok() {
                sink(CLOCK_NO_LOCAL_OFFSET);
            }
            UtcOffset::UTC
        }
    }
}

/// `t` at `offset`, or `None` when its year there is not one that RFC 3339 can write (0 to 9999).
/// `OffsetDateTime::to_offset` panics after the last one, and a damaged or a made-up file can hold
/// a time next to either end.
pub fn at_offset(t: OffsetDateTime, offset: UtcOffset) -> Option<OffsetDateTime> {
    t.checked_to_offset(offset)
        .filter(|local| (0..=9999).contains(&local.year()))
}

/// RFC 3339 text in UTC with a `Z` suffix, whatever offset the value carries. An error when UTC
/// can't hold the time.
pub fn to_rfc3339(t: OffsetDateTime) -> Result<String, time::error::Format> {
    at_offset(t, UtcOffset::UTC)
        .ok_or(time::error::Format::InvalidComponent("year"))?
        .format(&Rfc3339)
}

/// The time that `s` names, with the offset it is written with. A time that UTC can't hold does
/// not read, so no caller gets one.
pub fn parse_rfc3339(s: &str) -> Result<OffsetDateTime, time::error::Parse> {
    let t = OffsetDateTime::parse(s, &Rfc3339)?;
    if at_offset(t, UtcOffset::UTC).is_none() {
        return Err(time::error::ParseFromDescription::InvalidComponent("year").into());
    }
    Ok(t)
}

/// The real clock: the operating system's time, in UTC.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }

    fn offset_at(&self, t: OffsetDateTime) -> UtcOffset {
        resolve(UtcOffset::local_offset_at(t), &OFFSET_ONCE, &mut report)
    }
}

/// Give `code` to the sink, if one is set.
fn report(code: &'static str) {
    if let Some(sink) = OFFSET_SINK.get() {
        sink(code);
    }
}

/// A clock that holds one time until told otherwise, including backwards (quickstart 28), with a
/// zone rule that gives the offset in force at any instant (UTC unless set).
pub struct FixedClock {
    now: Mutex<OffsetDateTime>,
    zone: fn(OffsetDateTime) -> UtcOffset,
}

impl FixedClock {
    pub fn new(t: OffsetDateTime) -> Self {
        Self::with_zone(t, |_| UtcOffset::UTC)
    }

    /// A fixed clock whose local offset at each instant comes from `zone`, for example a rule
    /// with one offset in summer and another in winter (WDP-7b revision 2, S4).
    pub fn with_zone(t: OffsetDateTime, zone: fn(OffsetDateTime) -> UtcOffset) -> Self {
        Self {
            now: Mutex::new(t),
            zone,
        }
    }

    pub fn set(&self, t: OffsetDateTime) {
        // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = t;
    }
}

impl Clock for FixedClock {
    fn now(&self) -> OffsetDateTime {
        // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn offset_at(&self, t: OffsetDateTime) -> UtcOffset {
        (self.zone)(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Duration;

    fn at(s: &str) -> OffsetDateTime {
        OffsetDateTime::parse(s, &Rfc3339).expect("fixture time")
    }

    #[test]
    fn system_clock_is_utc_and_close_to_real_time() {
        let now = SystemClock.now();
        assert_eq!(now.offset(), UtcOffset::UTC);
        let drift = (now - OffsetDateTime::now_utc()).abs();
        assert!(drift < Duration::seconds(5));
    }

    #[test]
    fn rfc3339_text_is_utc_with_a_z_suffix_and_round_trips() {
        let t = at("2026-11-21T04:07:03Z");
        let text = to_rfc3339(t).unwrap();
        assert_eq!(text, "2026-11-21T04:07:03Z");
        assert_eq!(parse_rfc3339(&text).unwrap(), t);
    }

    #[test]
    fn rfc3339_text_normalizes_other_offsets_to_utc() {
        let t = at("2026-11-21T09:07:03+05:00");
        assert_eq!(to_rfc3339(t).unwrap(), "2026-11-21T04:07:03Z");
    }

    #[test]
    fn rfc3339_keeps_sub_second_precision() {
        let t = at("2026-11-21T04:07:03.250Z");
        let text = to_rfc3339(t).unwrap();
        assert_eq!(parse_rfc3339(&text).unwrap(), t);
    }

    #[test]
    fn parse_refuses_text_that_is_not_rfc3339() {
        assert!(parse_rfc3339("21/11/2026 04:07").is_err());
        assert!(parse_rfc3339("").is_err());
    }

    /// Such a text comes from a damaged or a made-up file. UTC has no such year, or no text for it.
    #[test]
    fn a_time_that_utc_cannot_hold_is_refused_at_both_ends() {
        for text in ["9999-12-31T23:59:59-01:00", "0000-01-01T00:00:00+01:00"] {
            assert!(OffsetDateTime::parse(text, &Rfc3339).is_ok(), "{text}");
            assert!(parse_rfc3339(text).is_err(), "{text}");
            assert!(to_rfc3339(at(text)).is_err(), "{text}");
        }
        for text in ["9999-12-31T23:59:59.999999999Z", "0000-01-01T00:00:00Z"] {
            assert_eq!(to_rfc3339(parse_rfc3339(text).unwrap()).unwrap(), text);
        }
        for text in ["9999-12-31T23:59:59+01:00", "0000-01-01T00:00:00-01:00"] {
            assert_eq!(parse_rfc3339(text).unwrap(), at(text));
        }
    }

    #[test]
    fn fixed_clock_holds_its_time_and_can_move_backwards() {
        let clock = FixedClock::new(at("2026-11-21T04:07:03Z"));
        assert_eq!(clock.now(), at("2026-11-21T04:07:03Z"));
        assert_eq!(clock.now(), clock.now());
        clock.set(at("2026-11-20T00:00:00Z"));
        assert_eq!(clock.now(), at("2026-11-20T00:00:00Z"));
    }

    #[test]
    fn a_clock_can_be_used_through_a_trait_object() {
        let fixed = FixedClock::new(at("2026-11-21T04:07:03Z"));
        let dynamic: &dyn Clock = &fixed;
        assert_eq!(dynamic.now(), at("2026-11-21T04:07:03Z"));
    }

    /// -05:00 from April to October and -06:00 otherwise, a summer and a winter offset.
    fn two_seasons(t: OffsetDateTime) -> UtcOffset {
        use time::Month;
        use time::macros::offset;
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
            offset!(-5)
        } else {
            offset!(-6)
        }
    }

    #[test]
    fn a_fixed_clock_is_utc_unless_given_a_zone() {
        let clock = FixedClock::new(at("2026-07-01T12:00:00Z"));
        assert_eq!(clock.offset_at(clock.now()), UtcOffset::UTC);
    }

    /// The offset is the one in force at the instant shown, not today's (WDP-7b revision 1, S4).
    #[test]
    fn a_summer_time_shown_in_winter_keeps_its_summer_offset() {
        let clock = FixedClock::with_zone(at("2026-12-07T15:00:00Z"), two_seasons);
        let july = at("2026-07-06T14:30:00Z");
        assert_eq!(clock.offset_at(july), time::macros::offset!(-5));
        assert_eq!(clock.offset_at(clock.now()), time::macros::offset!(-6));
    }

    #[test]
    fn a_known_offset_is_used_and_nothing_is_reported() {
        let once = OnceLock::new();
        let mut calls = 0;
        let offset = resolve(Ok(time::macros::offset!(-6)), &once, &mut |_| calls += 1);
        assert_eq!(offset, time::macros::offset!(-6));
        assert_eq!(calls, 0);
    }

    /// An unknown local offset falls back to UTC and is reported once per process, not on every
    /// call (WDP-7b revision 2, item 2).
    #[test]
    fn an_unknown_offset_falls_back_to_utc_and_is_reported_once() {
        let once = OnceLock::new();
        let mut codes = Vec::new();
        for _ in 0..2 {
            let offset = resolve(Err(IndeterminateOffset), &once, &mut |c| codes.push(c));
            assert_eq!(offset, UtcOffset::UTC);
        }
        assert_eq!(codes, vec![CLOCK_NO_LOCAL_OFFSET]);
    }

    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    fn remember(code: &'static str) {
        SEEN.lock().unwrap().push(code);
    }

    fn forget(_: &'static str) {}

    /// The only test that sets the sink: it is one per process and the first call wins.
    #[test]
    fn the_first_sink_set_gets_the_code_and_a_second_is_refused() {
        report(CLOCK_NO_LOCAL_OFFSET);
        assert!(SEEN.lock().unwrap().is_empty(), "no sink is set yet");
        assert!(set_diagnostic_sink(remember));
        assert!(!set_diagnostic_sink(forget));
        report(CLOCK_NO_LOCAL_OFFSET);
        assert!(SEEN.lock().unwrap().contains(&CLOCK_NO_LOCAL_OFFSET));
    }
}
