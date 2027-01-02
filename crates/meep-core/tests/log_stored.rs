//! Spec 002 T133 (the part with no file): the closed registry of codes and the stored form of an
//! entry (LOG-01 items 2 and 6, FR-047, FR-049, contracts/diagnostic-codes.md). Synthetic only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::alias::Alias;
use meep_core::detail::{DetailKey, PartRole};
use meep_core::errors::{Cause, Error, OpenStep};
use meep_core::log::{
    self, DiagnosticCode, Entry, FieldRef, Place, RuleId, ScriptClass, Shape, StoredEntry,
};
use meep_core::messages::Severity;
use std::collections::BTreeSet;
use std::io::ErrorKind;

/// A name the contract mentions as a draft that never became a code (D170 C1).
const DRAFT: &str = "E-RESTORE-PLAN-UNREADABLE";

fn contract_codes() -> BTreeSet<String> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/002-foundation/contracts/diagnostic-codes.md"
    ))
    .unwrap();
    text.split('`')
        .skip(1)
        .step_by(2)
        .filter(|word| word.starts_with("E-") || word.starts_with("W-"))
        .filter(|word| {
            word.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
        })
        .filter(|word| *word != DRAFT)
        .map(str::to_owned)
        .collect()
}

/// The registry in code and the contract name the same codes, so a code can neither be written
/// without being listed nor be listed and then not read back.
#[test]
fn the_registry_holds_exactly_the_contracts_codes() {
    let registered: BTreeSet<String> = DiagnosticCode::registered()
        .map(|code| code.as_str().to_owned())
        .collect();
    assert_eq!(registered, contract_codes());
}

/// LOG-01 item 3: a line of the plaintext boot log is only believed when it names a registered
/// code, so text that merely looks like a code is not one.
#[test]
fn only_a_registered_code_is_found() {
    for code in DiagnosticCode::registered() {
        assert_eq!(DiagnosticCode::find(code.as_str()), Some(code));
    }
    for text in [
        "",
        "E-CANARY-SURNAME",
        "e-panic",
        "E-PANIC ",
        "E-PANIC\nE-PANIC",
        DRAFT,
    ] {
        assert_eq!(DiagnosticCode::find(text), None, "{text:?}");
    }
}

#[test]
fn a_code_alone_becomes_an_entry_with_its_severity_and_nothing_else() {
    for (text, level) in [
        ("W-BACKUP-FLUSH-UNCONFIRMED", Severity::Warning),
        ("E-PANIC", Severity::Error),
        ("E-STORE-LOST-BOTH-KEYS", Severity::Blocking),
        ("W-WAL-REMINDER-SKIPPED", Severity::Warning),
    ] {
        let entry = log::write_code(|entry| entry, DiagnosticCode::find(text).unwrap());
        assert_eq!(entry.event().code(), text);
        assert_eq!(entry.level(), level);
        assert_eq!(entry.cause(), Cause::None);
        assert_eq!(entry.detail_key(), None);
        assert_eq!(entry.field(), None);
        assert_eq!(entry.record_alias(), None);
        assert_eq!(entry.rule(), None);
        assert_eq!(entry.shape(), None);
    }
}

/// FR-046, spec 010 FR-033: a code begins with W when it is a warning, and only then. (Break: a code goes with a
/// message of another severity than its first letter says.)
#[test]
fn the_first_letter_of_a_code_says_whether_it_is_a_warning() {
    for code in DiagnosticCode::registered() {
        assert_eq!(
            code.as_str().starts_with("W-"),
            code.severity() == Severity::Warning,
            "{}",
            code.as_str()
        );
    }
}

fn entry(error: &Error) -> Entry {
    log::write(|entry| entry, error, None, None, None, None)
}

fn round_trip(entry: &Entry) -> Option<Entry> {
    Entry::from_stored(&entry.to_stored())
}

#[test]
fn every_member_survives_the_stored_form() {
    let full = log::write(
        |entry| entry,
        &Error::DetailRefused {
            key: DetailKey::Address,
        },
        Some(FieldRef::NamePart {
            index: 12,
            role: PartRole::GivenAdditional,
        }),
        Some(Alias::new()),
        Some(RuleId::NameVal03),
        Some(Shape {
            grapheme_count: 3,
            byte_count: 9,
            script: ScriptClass::Han,
            nfc_changed: true,
        }),
    );
    assert_eq!(round_trip(&full), Some(full));
    for code in DiagnosticCode::registered() {
        let one = log::write_code(|e| e, code);
        assert_eq!(round_trip(&one), Some(one));
    }
}

#[test]
fn every_cause_survives_the_stored_form() {
    let steps = OpenStep::ALL.map(|step| Cause::SqliteAt { step, code: 14 });
    let causes = [
        Cause::None,
        Cause::Sqlite(-1),
        Cause::Sqlite(3338),
        Cause::Io(ErrorKind::StorageFull),
        Cause::Io(ErrorKind::PermissionDenied),
        Cause::Io(ErrorKind::Other),
    ];
    let mut seen = BTreeSet::new();
    for cause in causes.into_iter().chain(steps) {
        let one = entry(&Error::StoreFailed { cause });
        assert_eq!(round_trip(&one), Some(one.clone()), "{cause:?}");
        assert!(seen.insert(one.to_stored().cause), "{cause:?} is not alone");
    }
}

/// LOG-01, clarification of 2026-11-22: a detail may be a number. One entry can stand for several.
#[test]
fn a_count_survives_the_stored_form_and_changes_nothing_else() {
    for (count, kept) in [(0, 0), (7, 7), (u64::MAX, i64::MAX.unsigned_abs())] {
        let one = log::write_count(|e| e, DiagnosticCode::ROWS_LEFT_OUT, count);
        assert_eq!(one.count(), Some(count));
        assert_eq!(round_trip(&one).unwrap().count(), Some(kept));
        let plain = log::write_code(|e| e, DiagnosticCode::ROWS_LEFT_OUT);
        assert_eq!(plain.count(), None);
        let without = StoredEntry {
            count: None,
            ..one.to_stored()
        };
        assert_eq!(without, plain.to_stored());
    }
}

/// ERR-01 item 1: the entry of a panic has the code and the place, and nothing else.
#[test]
fn a_panics_place_survives_the_stored_form_and_changes_nothing_else() {
    for place in [
        Place::of(Some(("crates/meep-core/src/clock.rs", 40))),
        Place::of(None),
    ] {
        let one = log::write_panic(|e| e, place.clone());
        assert_eq!(one.place(), Some(&place));
        assert_eq!(round_trip(&one), Some(one.clone()));
        let plain = log::write_code(|e| e, DiagnosticCode::find("E-PANIC").unwrap());
        assert_eq!(plain.place(), None);
        let without = StoredEntry {
            place: None,
            ..one.to_stored()
        };
        assert_eq!(without, plain.to_stored());
    }
}

/// An I/O kind without a name of its own is kept as `other`: less is known, nothing is invented.
#[test]
fn an_unnamed_io_kind_is_kept_as_other() {
    let one = entry(&Error::StoreFailed {
        cause: Cause::Io(ErrorKind::AddrInUse),
    });
    assert_eq!(one.to_stored().cause, "io:other");
}

/// FR-047: the record id an error carries for its owner message never reaches the stored form.
#[test]
fn the_stored_form_has_no_record_id() {
    let id = meep_core::ids::RecordId::new();
    let stored = entry(&Error::Unreadable { id }).to_stored();
    assert_eq!(
        stored,
        StoredEntry {
            level: "error".into(),
            code: "E-RECORD-UNREADABLE".into(),
            cause: "none".into(),
            ..StoredEntry::default()
        }
    );
}

/// LOG-02 item B: text that is not exactly what this version writes gives no entry.
#[test]
fn stored_text_in_another_form_is_not_an_entry() {
    let good = entry(&Error::Stale).to_stored();
    assert!(Entry::from_stored(&good).is_some());
    let changed = |change: fn(&mut StoredEntry)| {
        let mut stored = good.clone();
        change(&mut stored);
        Entry::from_stored(&stored)
    };
    let changes: [fn(&mut StoredEntry); 14] = [
        |s| s.level = "fatal".into(),
        |s| s.code = "E-CANARY".into(),
        |s| s.cause = "canary".into(),
        |s| s.cause = "sqlite:007".into(),
        |s| s.cause = "sqlite:nowhere:7".into(),
        |s| s.cause = "io:canary".into(),
        |s| s.detail_key = Some("canary".into()),
        |s| s.field = Some("name.part[01].family".into()),
        |s| s.field = Some("name.part[1].canary".into()),
        |s| s.record_alias = Some("CANARY".into()),
        |s| s.rule = Some("NAMEVAL-99".into()),
        // A shape has all four facts or none.
        |s| s.grapheme_count = Some(1),
        |s| s.count = Some(-1),
        |s| s.place = Some("/home/bob/canary.rs:1".into()),
    ];
    for (at, change) in changes.into_iter().enumerate() {
        assert_eq!(changed(change), None, "change {at}");
    }
}
