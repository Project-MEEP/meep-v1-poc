//! The entries of the Diagnostic log as rows of its page (spec 010 T046; FR-045). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::alias::Alias;
use meep_core::clock::parse_rfc3339;
use meep_core::detail::{DetailKey, PartRole};
use meep_core::errors::{Cause, Error};
use meep_core::log::{
    self, Area, DiagnosticCode, Entry, FieldRef, LogRow, Place, RuleId, ScriptClass, Shape,
};
use meep_core::messages::Severity;
use std::collections::BTreeSet;

const AT: &str = "2027-01-01T14:05:02Z";

fn row_of(entry: &Entry, from_boot_log: bool) -> LogRow {
    LogRow::of(214, parse_rfc3339(AT).unwrap(), from_boot_log, entry)
}

fn full_entry(alias: Alias) -> Entry {
    log::write(
        |entry| entry,
        &Error::StoreFailed {
            cause: Cause::Sqlite(13),
        },
        Some(FieldRef::NamePart {
            index: 1,
            role: PartRole::Family,
        }),
        Some(alias),
        Some(RuleId::NameVal03),
        Some(Shape {
            grapheme_count: 4,
            byte_count: 5,
            script: ScriptClass::Latin,
            nfc_changed: false,
        }),
    )
}

/// The members stand in the order of data-model.md, "A row", under the names the log itself has for them.
/// (Break: one member left out.)
#[test]
fn every_member_of_an_entry_has_its_place_in_a_row() {
    let alias = Alias::new();
    let row = row_of(&full_entry(alias.clone()), true);
    assert_eq!(row.number, 214);
    assert_eq!(row.at, parse_rfc3339(AT).unwrap());
    assert_eq!(row.severity, Severity::Error);
    assert_eq!(row.code.as_str(), "E-STORE-WRITE-FAILED");
    assert_eq!(row.record_alias, Some(alias));
    assert_eq!(
        row.details_text(),
        "cause=sqlite:13 field=name.part[1].family rule=NAMEVAL-03 grapheme_count=4 byte_count=5 \
         script=latin nfc_changed=false from_boot_log=true"
    );

    let refused = Error::DetailRefused {
        key: DetailKey::Address,
    };
    let row = row_of(&log::write_failure(|entry| entry, &refused), false);
    assert_eq!(row.details_text(), "detail_key=address");

    let count = log::write_count(|entry| entry, DiagnosticCode::ROWS_LEFT_OUT, 3);
    assert_eq!(row_of(&count, false).details_text(), "count=3");

    let panic = log::write_panic(|entry| entry, Place::of(None));
    assert_eq!(row_of(&panic, false).details_text(), "place=<dep>");
}

#[test]
fn an_entry_with_nothing_to_add_has_no_details_and_no_alias() {
    let entry = log::write_code(|entry| entry, DiagnosticCode::BACKUP_FLUSH_UNCONFIRMED);
    let row = row_of(&entry, false);
    assert_eq!(row.details_text(), "");
    assert_eq!(row.record_alias, None);
    assert_eq!(row.severity, Severity::Warning);
}

/// The area is the first word of the code, in small letters, and `records` counts as `record`
/// (data-model.md, "A row"). Each one reads back from its word.
#[test]
fn every_registered_code_has_an_area() {
    let mut words = BTreeSet::new();
    for code in DiagnosticCode::registered() {
        let word = code.area().to_string();
        let in_shape = !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase());
        assert!(in_shape, "{}: {word:?}", code.as_str());
        assert_eq!(Area::find(&word), Some(code.area()), "{}", code.as_str());
        words.insert(word);
    }
    assert!(words.contains("backup") && words.contains("record"));
    assert!(!words.contains("records"));
    let area = |code| DiagnosticCode::find(code).unwrap().area().to_string();
    assert_eq!(area("E-BACKUP-FAILED"), "backup");
    assert_eq!(area("W-RECORDS-MISSING"), "record");
    for never in ["", "BACKUP", "Backup", "records", "backup ", "no-such-area"] {
        assert_eq!(Area::find(never), None, "{never:?}");
    }
}
