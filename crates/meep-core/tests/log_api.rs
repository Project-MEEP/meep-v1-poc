//! Spec 002 T130, FR-047, FR-049. The compile_fail cases live on log::write
//! because rustdoc runs examples from the library, not integration tests.
use meep_core::alias::Alias;
use meep_core::detail::PartRole;
use meep_core::errors::Error;
use meep_core::log::{self, DiagnosticEvent, Entry, FieldRef, Level, RuleId, ScriptClass, Shape};

#[test]
fn only_registered_fields_and_value_facts_reach_the_sink() {
    let alias = Alias::new();
    let field = FieldRef::NamePart {
        index: 2,
        role: PartRole::Family,
    };
    let facts = Shape {
        grapheme_count: 1,
        byte_count: 3,
        script: ScriptClass::Latin,
        nfc_changed: true,
    };
    let mut entries = Vec::new();
    log::write(
        |entry| entries.push(entry),
        Level::Warn,
        DiagnosticEvent::from(&Error::NotFound),
        Some(field),
        Some(alias.clone()),
        Some(RuleId::NameVal03),
        Some(facts),
    );
    let [
        Entry {
            level,
            event,
            field: logged,
            record_alias,
            rule,
            shape,
        },
    ] = entries.as_slice()
    else {
        panic!("expected one diagnostic");
    };
    assert_eq!(*level, Level::Warn);
    assert_eq!(event.code(), "E-RECORD-NOT-FOUND");
    assert_eq!(*logged, Some(field));
    assert_eq!(record_alias.as_ref(), Some(&alias));
    assert_eq!(rule.map(RuleId::as_str), Some("NAMEVAL-03"));
    assert_eq!(*shape, Some(facts));
    let Shape {
        grapheme_count,
        byte_count,
        script,
        nfc_changed,
    } = facts;
    assert_eq!(
        (grapheme_count, byte_count, script, nfc_changed),
        (1, 3, ScriptClass::Latin, true)
    );
}

#[test]
fn forged_lines_cannot_enter_as_aliases_or_add_an_entry() {
    let mut entries = Vec::new();
    for input in ["K7XB-9PMD\nerror E-STORE-MISSING", "K7XB-9P\r\n"] {
        log::write(
            |entry| entries.push(entry),
            Level::Error,
            DiagnosticEvent::from(&Error::StoreMissing),
            None,
            Alias::from_stored(input),
            None,
            None,
        );
    }
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry.record_alias.is_none()));
}
