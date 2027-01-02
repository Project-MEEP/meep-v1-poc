//! The filter of the log page (spec 010 T046; FR-046): closed lists only, and nothing of an unknown value is
//! kept. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::clock::parse_rfc3339;
use meep_core::log::{
    self, CodeChoice, DiagnosticCode, Entry, Filter, LogQuery, TimeSpan, UnknownFilter,
};
use meep_core::messages::Severity;

const NOW: &str = "2027-01-31T12:00:00Z";

fn entry(code: &str) -> Entry {
    log::write_code(|entry| entry, DiagnosticCode::find(code).expect("a code"))
}

/// Whether the filter in `query` keeps an entry with this code and time.
fn keeps(query: &str, code: &str, at: &str) -> bool {
    let filter = LogQuery::read(query).expect("a known filter").filter;
    let time = |text| parse_rfc3339(text).expect("a fixture time");
    filter.keeps(&entry(code), time(at), time(NOW))
}

/// (Break: an area compared with the start of the code's text, so that `store` also takes `E-STORED-…`, or a
/// span that is open at the wrong end.)
#[test]
fn each_value_keeps_its_entries_and_no_others() {
    let failed = "E-BACKUP-FAILED";
    let flush = "W-BACKUP-FLUSH-UNCONFIRMED";
    for (query, code, kept) in [
        ("", failed, true),
        ("severity=error", failed, true),
        ("severity=error", flush, false),
        ("severity=warning", flush, true),
        ("severity=blocking", "E-STORE-TOO-NEW", true),
        ("severity=info", failed, false),
        ("code=E-BACKUP-FAILED", failed, true),
        ("code=E-BACKUP-FAILED", flush, false),
        ("code=backup", failed, true),
        ("code=backup", flush, true),
        ("code=backup", "E-RECORD-STALE", false),
        ("code=record", "W-RECORDS-MISSING", true),
    ] {
        assert_eq!(keeps(query, code, NOW), kept, "{query:?} {code}");
    }
    for (query, inside, outside) in [
        ("time=day", "2027-01-30T12:00:00Z", "2027-01-30T11:59:59Z"),
        ("time=week", "2027-01-24T12:00:00Z", "2027-01-24T11:59:59Z"),
        ("time=month", "2027-01-01T12:00:00Z", "2027-01-01T11:59:59Z"),
    ] {
        assert!(keeps(query, failed, inside), "{query} {inside}");
        assert!(!keeps(query, failed, outside), "{query} {outside}");
    }
}

#[test]
fn two_values_apply_together() {
    let query = "severity=error&code=backup&time=day";
    assert!(keeps(query, "E-BACKUP-FAILED", NOW));
    assert!(!keeps(query, "W-BACKUP-FLUSH-UNCONFIRMED", NOW));
    assert!(!keeps(query, "E-RECORD-STALE", NOW));
    assert!(!keeps(query, "E-BACKUP-FAILED", "2027-01-01T12:00:00Z"));
}

/// The clock can have been set back since.
#[test]
fn a_time_from_the_future_passes_every_span() {
    for query in ["time=day", "time=week", "time=month"] {
        assert!(keeps(query, "E-PANIC", "2031-01-01T00:00:00Z"), "{query}");
    }
}

/// The clock can stand in the first year there is: a span has no start then, or one before it.
#[test]
fn a_clock_at_the_start_of_time_keeps_every_entry() {
    let first = parse_rfc3339("0000-01-01T00:00:00Z").unwrap();
    for span in TimeSpan::ALL {
        let filter = Filter {
            time: Some(*span),
            ..Filter::default()
        };
        assert!(filter.keeps(&entry("E-PANIC"), first, first), "{span}");
    }
}

/// (Break: an unknown name passed over, or an unknown value taken for "All".)
#[test]
fn an_unknown_value_is_refused_and_not_repeated() {
    for query in [
        "severity=fatal",
        "severity=Error",
        "severity=error%20",
        "severity",
        "code=E-NO-SUCH-CODE",
        "code=BACKUP",
        "code=<script>alert(1)</script>",
        "code=Synthetic+Name",
        "time=year",
        "time=2027-01-01",
        "before=-1",
        "before=+1",
        "before=007",
        "before=18446744073709551616",
        "record=K7XB-9PMD",
        "entry=12",
        "q=Synthetic",
        "=error",
        "&severity=error",
        "severity=error&",
        "severity=error;code=backup",
    ] {
        let refused = LogQuery::read(query).unwrap_err();
        assert_eq!(refused, UnknownFilter, "{query}");
        assert_eq!(format!("{refused:?}"), "UnknownFilter");
    }
}

#[test]
fn a_name_given_twice_is_refused() {
    for query in [
        "severity=error&severity=error",
        "severity=&severity=error",
        "before=1&code=backup&before=2",
    ] {
        assert_eq!(LogQuery::read(query), Err(UnknownFilter), "{query}");
    }
}

/// A form sends every list, also one that stands on "All".
#[test]
fn an_empty_value_is_no_choice() {
    assert_eq!(LogQuery::read(""), Ok(LogQuery::default()));
    assert_eq!(
        LogQuery::read("severity=&code=&time="),
        Ok(LogQuery::default())
    );
}

#[test]
fn a_filter_written_as_an_address_reads_back_the_same() {
    let mut seen = 0;
    let areas = DiagnosticCode::registered().map(|code| CodeChoice::Area(code.area()));
    let codes = DiagnosticCode::registered().map(CodeChoice::Code);
    for code in areas.chain(codes).map(Some).chain([None]) {
        for severity in Severity::ALL.iter().copied().map(Some).chain([None]) {
            for time in TimeSpan::ALL.iter().copied().map(Some).chain([None]) {
                for before in [None, Some(0), Some(u64::MAX)] {
                    let filter = Filter {
                        severity,
                        code,
                        time,
                    };
                    let query = LogQuery { filter, before };
                    assert_eq!(LogQuery::read(&query.to_string()), Ok(query), "{query}");
                    seen += 1;
                }
            }
        }
    }
    assert!(seen > 1000, "{seen}");
}

/// What a browser writes into its history is made of fixed words and a number: nothing that would need an
/// escape, and so nothing that an alias or typed text could be (FR-046).
#[test]
fn an_address_is_made_of_fixed_words_and_a_number() {
    let query = LogQuery {
        before: Some(165),
        ..LogQuery::read("time=week&code=backup&severity=error").unwrap()
    };
    assert_eq!(
        query.to_string(),
        "severity=error&code=backup&time=week&before=165"
    );
    for code in DiagnosticCode::registered() {
        for choice in [CodeChoice::Code(code), CodeChoice::Area(code.area())] {
            let text = choice.to_string();
            let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
            assert!(text.bytes().all(plain), "{text}");
        }
    }
}
