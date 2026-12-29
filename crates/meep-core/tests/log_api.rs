//! Spec 002 T130, FR-047, FR-049, ERR-01. Paired doctests cover log::write and DiagnosticCode.
use meep_core::alias::Alias;
use meep_core::detail::{DetailKey, PartRole};
use meep_core::errors::{Cause, Error, OpenStep};
use meep_core::log::{self, FieldRef, Level, RuleId, ScriptClass, Shape};
use std::io::ErrorKind;

#[test]
fn registered_fields_and_normalized_value_facts_reach_the_sink() {
    let alias = Alias::new();
    let entry = log::write(
        |entry| entry,
        Level::Warn,
        &Error::NotFound,
        Some(FieldRef::NamePart {
            index: 2,
            role: PartRole::Family,
        }),
        Some(alias.clone()),
        Some(RuleId::NameVal03),
        Some(Shape {
            grapheme_count: 1,
            byte_count: 2,
            script: ScriptClass::Latin,
            nfc_changed: true,
        }),
    );
    assert_eq!(entry.level(), Level::Warn);
    assert_eq!(entry.event().code(), "E-RECORD-NOT-FOUND");
    assert_eq!(
        entry.field(),
        Some(FieldRef::NamePart {
            index: 2,
            role: PartRole::Family
        })
    );
    assert_eq!(entry.record_alias(), Some(&alias));
    assert_eq!(entry.rule().map(RuleId::as_str), Some("NAMEVAL-03"));
    let Some(Shape {
        grapheme_count,
        byte_count,
        script,
        nfc_changed,
    }) = entry.shape()
    else {
        panic!("missing shape");
    };
    assert_eq!(
        (grapheme_count, byte_count, script, nfc_changed),
        (1, 2, ScriptClass::Latin, true)
    );
}

#[test]
fn storage_diagnostics_preserve_level_code_and_content_free_cause() {
    let io = Cause::Io(ErrorKind::PermissionDenied);
    let sqlite = Cause::Sqlite(5);
    let opening = Cause::SqliteAt {
        step: OpenStep::Connect,
        code: 14,
    };
    for (level, error, code, cause) in [
        (
            Level::Error,
            Error::StoreFailed { cause: io },
            "E-STORE-WRITE-FAILED",
            io,
        ),
        (
            Level::Debug,
            Error::BackupFailed { cause: sqlite },
            "E-BACKUP-FAILED",
            sqlite,
        ),
        (
            Level::Info,
            Error::StoreOpenFailed { cause: opening },
            "E-STORE-OPEN-FAILED",
            opening,
        ),
    ] {
        let entry = log::write(|entry| entry, level, &error, None, None, None, None);
        assert_eq!(entry.level(), level);
        assert_eq!(entry.event().code(), code);
        assert_eq!(entry.cause(), cause);
        assert_eq!(entry.detail_key(), None);
    }
}

#[test]
fn refused_details_identify_the_key_without_a_value() {
    for &key in DetailKey::ALL {
        let entry = log::write(
            |entry| entry,
            Level::Warn,
            &Error::DetailRefused { key },
            None,
            None,
            None,
            None,
        );
        assert_eq!(entry.event().code(), "E-DETAIL-REFUSED");
        assert_eq!(entry.detail_key(), Some(key));
        assert_eq!(entry.cause(), Cause::None);
    }
}

#[test]
fn forged_lines_cannot_enter_as_aliases_or_add_an_entry() {
    let mut entries = Vec::new();
    for stored in ["K7XB-9PMD\nerror E-STORE-MISSING", "K7XB-9P\r\n"] {
        log::write(
            |entry| entries.push(entry),
            Level::Error,
            &Error::StoreMissing,
            None,
            Alias::from_stored(stored),
            None,
            None,
        );
    }
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry.record_alias().is_none()));
}
