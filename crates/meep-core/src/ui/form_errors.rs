//! The problems of a form and the result of its saves (spec 010 T029; FR-025, FR-029, VAL-01). Nothing here
//! holds what the owner typed: a problem is a field, a rule and a message, each from a closed set, and
//! a save is known by its position in the form, because its name on the page can be typed text.

use crate::errors::Error;
use crate::log::{FieldRef, RuleId};
use crate::messages::MessageId;

/// One problem of one field. None of its members can be text, so what was typed cannot get in (SC-006).
///
/// ```
/// use meep_core::{detail::PartRole, log::{FieldRef, RuleId}, messages::MessageId};
/// use meep_core::ui::form_errors::FieldError;
/// let field = FieldRef::NamePart { index: 0, role: PartRole::Given };
/// FieldError { field, rule: RuleId::NameVal03, message: MessageId::AddressInvalidSegment };
/// ```
///
/// ```compile_fail
/// use meep_core::{detail::PartRole, log::{FieldRef, RuleId}};
/// use meep_core::ui::form_errors::FieldError;
/// let field = FieldRef::NamePart { index: 0, role: PartRole::Given };
/// FieldError { field, rule: RuleId::NameVal03, message: String::from("typed") };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldError {
    pub field: FieldRef,
    pub rule: RuleId,
    /// What is wrong and what to do next. Its text must need no values: there is no place for them here,
    /// because they could bring typed text back, and a text that misses one does not render.
    pub message: MessageId,
}

/// Every problem of a form or of one of its saves, in the order of the form's fields. There is at least one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormErrors(Vec<FieldError>);

impl FormErrors {
    /// `problems` in the order of `fields`, the fields as the form shows them; those of one field keep
    /// their order. One in a field the form does not show stands last. `None` when there is no problem.
    pub fn in_field_order(
        fields: &[FieldRef],
        mut problems: Vec<FieldError>,
    ) -> Option<FormErrors> {
        problems.sort_by_key(|problem| {
            fields
                .iter()
                .position(|field| *field == problem.field)
                .unwrap_or(fields.len())
        });
        (!problems.is_empty()).then_some(FormErrors(problems))
    }

    /// All of them, for the summary at the top.
    pub fn all(&self) -> &[FieldError] {
        &self.0
    }

    /// The problems of `field`, to show beside it.
    pub fn of(&self, field: FieldRef) -> impl Iterator<Item = &FieldError> {
        self.0.iter().filter(move |problem| problem.field == field)
    }

    /// The rules that were broken, each once.
    fn rules(&self) -> Vec<RuleId> {
        let mut rules = Vec::new();
        for problem in &self.0 {
            if !rules.contains(&problem.rule) {
                rules.push(problem.rule);
            }
        }
        rules
    }
}

/// What became of one save of a form: one item, or one batch that is saved whole or not at all (VAL-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// It broke these rules, so nothing of it was saved.
    Refused(FormErrors),
    /// It broke no rule, and the store did not take it.
    Failed(Error),
}

/// Why a save did not go through, for the result message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSaved {
    Refused(Vec<RuleId>),
    Failed(Error),
}

/// What the result message of a form that was saved in part says (VAL-01). Saves are named by their
/// position in the form, from 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartlySaved {
    pub saved: Vec<usize>,
    pub not_saved: Vec<(usize, NotSaved)>,
}

/// The result of a form whose saves ended as `outcomes`, in the form's order. `None` unless some were
/// saved and some were not.
pub fn partly_saved(outcomes: &[SaveOutcome]) -> Option<PartlySaved> {
    let mut saved = Vec::new();
    let mut not_saved = Vec::new();
    for (position, outcome) in outcomes.iter().enumerate() {
        match outcome {
            SaveOutcome::Saved => saved.push(position),
            SaveOutcome::Refused(errors) => {
                not_saved.push((position, NotSaved::Refused(errors.rules())));
            }
            SaveOutcome::Failed(error) => {
                not_saved.push((position, NotSaved::Failed(error.clone())));
            }
        }
    }
    (!saved.is_empty() && !not_saved.is_empty()).then_some(PartlySaved { saved, not_saved })
}
