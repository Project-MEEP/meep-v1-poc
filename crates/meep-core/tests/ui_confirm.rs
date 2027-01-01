//! Confirmations: the typed verb, and the one action each is for (spec 010 T032, unit half; FR-018, FR-036,
//! Q2). "Replace everything" has its own whole phrase and proof: `tests/restore_account.rs`.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::ids::RecordId;
use meep_core::ui::confirm::{Asked, NotCovered, Subject, Verb};
use time::macros::datetime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Delete,
    Retire,
}

fn subject() -> Subject<Action> {
    Subject {
        action: Action::Delete,
        record: RecordId::new(),
        updated_at: datetime!(2027-01-01 08:00 UTC),
    }
}

/// Whether `typed` confirms an action whose verb is `verb`.
fn confirms(verb: &Verb, typed: &str) -> bool {
    Asked::typed(subject(), verb.clone()).confirm(typed).is_ok()
}

#[test]
fn the_verb_is_accepted_whatever_its_capitals_and_the_spaces_around_it() {
    let verb = Verb::in_language(None, "delete");
    for typed in [
        "delete",
        "Delete",
        "DELETE",
        "  delete",
        "delete \t",
        " dElEtE ",
    ] {
        assert!(confirms(&verb, typed), "{typed:?}");
    }
    // The catalog may write it with a capital too.
    assert!(confirms(&Verb::in_language(None, "Delete"), "delete"));
}

#[test]
fn another_word_is_refused() {
    let verb = Verb::in_language(None, "delete");
    for typed in [
        "",
        " ",
        "yes",
        "replace",
        "delet",
        "deleted",
        "delete it",
        "de lete",
        "delete.",
    ] {
        assert!(!confirms(&verb, typed), "{typed:?}");
    }
}

/// The same letters can be stored in two ways (an accent apart or not); both are the same word.
#[test]
fn a_verb_with_an_accent_is_accepted_in_both_spellings() {
    let verb = Verb::in_language(Some("suprim\u{e9}"), "delete");
    assert!(confirms(&verb, "SUPRIM\u{c9}"));
    assert!(confirms(&verb, "suprime\u{301}"));
    assert!(!confirms(&verb, "suprime"));
}

#[test]
fn the_verb_of_the_chosen_language_is_the_one_to_type() {
    let verb = Verb::in_language(Some("borrar"), "delete");
    assert_eq!(verb.as_str(), "borrar");
    assert!(confirms(&verb, "Borrar"));
    assert!(!confirms(&verb, "delete"));
}

#[test]
fn without_a_verb_in_the_chosen_language_the_english_one_is_used() {
    for chosen in [None, Some(""), Some("  ")] {
        let verb = Verb::in_language(chosen, "delete");
        assert_eq!(verb.as_str(), "delete", "{chosen:?}");
        assert!(confirms(&verb, "delete"), "{chosen:?}");
    }
}

/// With no word to type, an empty answer must not pass for it.
#[test]
fn a_missing_english_verb_confirms_nothing() {
    let verb = Verb::in_language(None, " ");
    for typed in ["", " ", "delete"] {
        assert!(!confirms(&verb, typed), "{typed:?}");
    }
}

#[test]
fn a_wrong_word_leaves_the_confirmation_open_for_another_try() {
    let subject = subject();
    let asked = Asked::typed(subject, Verb::in_language(None, "delete"));
    let still_open = asked.confirm("delte").unwrap_err();
    let confirmed = still_open.confirm("delete").unwrap();
    assert_eq!(confirmed.covers(&subject), Ok(()));
}

#[test]
fn a_plain_confirmation_needs_no_word() {
    let subject = subject();
    let confirmed = Asked::plain(subject).confirm("").unwrap();
    assert_eq!(confirmed.covers(&subject), Ok(()));
}

#[test]
fn a_confirmation_covers_only_the_action_and_the_record_it_was_made_for() {
    let shown = subject();
    for (what, wanted) in [
        (
            "another action",
            Subject {
                action: Action::Retire,
                ..shown
            },
        ),
        (
            "another record",
            Subject {
                record: RecordId::new(),
                ..shown
            },
        ),
    ] {
        let confirmed = Asked::plain(shown).confirm("").unwrap();
        assert_eq!(
            confirmed.covers(&wanted),
            Err(NotCovered::NotAsked),
            "{what}"
        );
    }
}

#[test]
fn a_record_changed_since_it_was_shown_makes_the_confirmation_out_of_date() {
    let shown = subject();
    let confirmed = Asked::plain(shown).confirm("").unwrap();
    let changed = Subject {
        updated_at: datetime!(2027-01-01 08:00:00.000000001 UTC),
        ..shown
    };
    assert_eq!(confirmed.covers(&changed), Err(NotCovered::OutOfDate));
}
