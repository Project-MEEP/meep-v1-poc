//! The problems of a form, and what it says when only some of its saves went through (spec 010 T027;
//! FR-025, FR-029, SC-006, VAL-01). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::detail::PartRole;
use meep_core::errors::Error;
use meep_core::log::{self, FieldRef, Level, RuleId};
use meep_core::messages::MessageId;
use meep_core::ui::form_errors::{FieldError, FormErrors, NotSaved, SaveOutcome, partly_saved};

/// The fields in the order the made-up form shows them. It is not the order of their positions, so
/// sorting by position would be seen.
const FAMILY: FieldRef = part(2, PartRole::Family);
const GIVEN: FieldRef = part(0, PartRole::Given);
const SUFFIX: FieldRef = part(1, PartRole::Suffix);
const FORM: [FieldRef; 3] = [FAMILY, GIVEN, SUFFIX];

const fn part(index: u16, role: PartRole) -> FieldRef {
    FieldRef::NamePart { index, role }
}

/// Only one rule is registered yet, so the message tells two problems of one field apart. The names
/// rules bring their own messages (spec 001 T106); these stand in for them.
fn problem(field: FieldRef, message: MessageId) -> FieldError {
    FieldError {
        field,
        rule: RuleId::NameVal03,
        message,
    }
}

fn refused(problems: Vec<FieldError>) -> SaveOutcome {
    SaveOutcome::Refused(FormErrors::in_field_order(&FORM, problems).unwrap())
}

#[test]
fn every_problem_comes_back_at_once_in_the_order_of_the_form() {
    let first = problem(GIVEN, MessageId::AddressInvalidSegment);
    let second = problem(GIVEN, MessageId::AddressInvalidSegments);
    let family = problem(FAMILY, MessageId::AddressInvalidSegment);
    let suffix = problem(SUFFIX, MessageId::AddressInvalidSegment);

    let errors = FormErrors::in_field_order(&FORM, vec![suffix, first, second, family]).unwrap();

    assert_eq!(errors.all(), [family, first, second, suffix]);
}

#[test]
fn a_field_shows_its_own_problems_and_no_others() {
    let first = problem(GIVEN, MessageId::AddressInvalidSegment);
    let second = problem(GIVEN, MessageId::AddressInvalidSegments);
    let family = problem(FAMILY, MessageId::AddressInvalidSegment);

    let errors = FormErrors::in_field_order(&FORM, vec![first, family, second]).unwrap();

    assert_eq!(errors.of(GIVEN).collect::<Vec<_>>(), [&first, &second]);
    assert_eq!(errors.of(FAMILY).collect::<Vec<_>>(), [&family]);
    assert_eq!(errors.of(SUFFIX).count(), 0);
}

/// A problem is never dropped without a word: one in a field the form does not show stands last.
#[test]
fn a_problem_in_a_field_the_form_does_not_show_stands_last() {
    let hidden = problem(part(9, PartRole::Prefix), MessageId::AddressInvalidSegment);
    let suffix = problem(SUFFIX, MessageId::AddressInvalidSegment);

    let errors = FormErrors::in_field_order(&FORM, vec![hidden, suffix]).unwrap();

    assert_eq!(errors.all(), [suffix, hidden]);
}

#[test]
fn without_a_problem_there_are_no_form_errors() {
    assert_eq!(FormErrors::in_field_order(&FORM, Vec::new()), None);
}

/// SC-006, LOG-01: a log line about a refused field has the rule and the field of the error and nothing
/// about the value. That typed text cannot be put into the error is shown by the doctests of `FieldError`.
#[test]
fn a_log_line_carries_the_rule_and_the_field_only() {
    let errors = FormErrors::in_field_order(
        &FORM,
        vec![problem(FAMILY, MessageId::AddressInvalidSegment)],
    )
    .unwrap();
    let error = errors.all()[0];

    // No diagnostic code is registered for a refused field yet, so another error's stands in.
    let entry = log::write(
        |entry| entry,
        Level::Info,
        &Error::NotFound,
        Some(error.field),
        None,
        Some(error.rule),
        None,
    );

    assert_eq!(entry.rule().map(RuleId::as_str), Some("NAMEVAL-03"));
    assert_eq!(entry.field(), Some(FAMILY));
    assert_eq!(entry.shape(), None);
    assert_eq!(entry.detail_key(), None);
}

/// VAL-01: which saves went through, which did not, and the rules of the refused ones, each once.
#[test]
fn a_form_saved_in_part_says_which_saves_went_through_and_why_the_others_did_not() {
    let outcomes = [
        refused(vec![
            problem(FAMILY, MessageId::AddressInvalidSegment),
            problem(GIVEN, MessageId::AddressInvalidSegment),
        ]),
        SaveOutcome::Saved,
        SaveOutcome::Failed(Error::Stale),
        SaveOutcome::Saved,
    ];

    let result = partly_saved(&outcomes).unwrap();

    assert_eq!(result.saved, [1, 3]);
    assert_eq!(
        result.not_saved,
        [
            (0, NotSaved::Refused(vec![RuleId::NameVal03])),
            (2, NotSaved::Failed(Error::Stale)),
        ]
    );
}

/// The result message is for a form that was saved in part. One that was saved whole, or not at all, has
/// nothing to tell apart.
#[test]
fn a_form_with_one_outcome_for_every_save_has_no_result_message() {
    let broken = || refused(vec![problem(GIVEN, MessageId::AddressInvalidSegment)]);
    for outcomes in [
        vec![],
        vec![SaveOutcome::Saved],
        vec![SaveOutcome::Saved, SaveOutcome::Saved],
        vec![broken()],
        vec![broken(), SaveOutcome::Failed(Error::StoreReadOnly)],
    ] {
        assert_eq!(partly_saved(&outcomes), None, "{outcomes:?}");
    }
}
