//! What a stored value is when it is read, and when the current rules apply to it (spec 002 T141;
//! FR-053, CHK022). Pure code: no file access, nothing is stored or changed here.
//!
//! A store calls [`read_field`] once for each field it returns from a record, after it has tried to
//! decrypt the value and check the record's integrity, and calls [`rules_on_edit`] when the owner
//! saves an edit. Nothing here is wired up yet; the store's read path does that.
//!
//! - A value that decrypts but fails today's rules is [`StoredField::Warned`]: the value is
//!   returned unchanged, with the rule IDs, and [`StoredField::render_safely`] is true so the
//!   screen escapes and isolates it. It is never hidden.
//! - A value that does not decrypt, or whose record fails its integrity check, is
//!   [`StoredField::Unread`] with the reason. The validation rules never run on it.
//! - The rules apply to a field only when the owner edits that field ([`rules_on_edit`]), so a
//!   stored value that fails them blocks no other edit.

use crate::errors::Error;
use crate::ids::RecordId;
use crate::log::{FieldRef, RuleId};

/// Why a record is unread (FR-053, FR-030). No content, only the kind of failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnreadReason {
    Decrypt,
    Integrity,
}

impl UnreadReason {
    /// The stable word for the reason, for the list of what is unread.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Decrypt => "decrypt",
            Self::Integrity => "integrity",
        }
    }
}

/// One stored field as it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredField<V> {
    /// Decrypts and passes today's rules.
    Valid { field: FieldRef, value: V },
    /// Decrypts but fails today's rules: `value` is exactly as stored, and `rules` is never empty.
    Warned {
        field: FieldRef,
        value: V,
        rules: Vec<RuleId>,
    },
    /// The record does not decrypt or fails its integrity check.
    Unread { id: RecordId, reason: UnreadReason },
}

impl<V> StoredField<V> {
    /// The value as stored; `None` when it is unread.
    pub fn value(&self) -> Option<&V> {
        match self {
            Self::Valid { value, .. } | Self::Warned { value, .. } => Some(value),
            Self::Unread { .. } => None,
        }
    }

    /// The rules the value fails today; empty when it passes or is unread.
    pub fn rules(&self) -> &[RuleId] {
        match self {
            Self::Warned { rules, .. } => rules,
            Self::Valid { .. } | Self::Unread { .. } => &[],
        }
    }

    /// The rule IDs as text, as a rescue source lists them (`RescueSource::warnings`).
    pub fn rule_codes(&self) -> Vec<&'static str> {
        self.rules().iter().map(|rule| rule.as_str()).collect()
    }

    /// Whether the screen must escape and isolate the value (FR-053): true for a value that fails a rule.
    pub fn render_safely(&self) -> bool {
        matches!(self, Self::Warned { .. })
    }

    /// The error for an unread record; `None` for a value that was read.
    pub fn unread_error(&self) -> Option<Error> {
        match self {
            Self::Unread { id, .. } => Some(Error::Unreadable { id: *id }),
            Self::Valid { .. } | Self::Warned { .. } => None,
        }
    }
}

/// Classify a stored field. `decoded` is what the store got from decrypting it and checking the
/// record's integrity. `validate` gives the rules the value fails today, and runs only on a value
/// that was read.
pub fn read_field<V>(
    id: RecordId,
    field: FieldRef,
    decoded: Result<V, UnreadReason>,
    validate: impl Fn(&V) -> Vec<RuleId>,
) -> StoredField<V> {
    match decoded {
        Err(reason) => StoredField::Unread { id, reason },
        Ok(value) => {
            let rules = validate(&value);
            if rules.is_empty() {
                StoredField::Valid { field, value }
            } else {
                StoredField::Warned {
                    field,
                    value,
                    rules,
                }
            }
        }
    }
}

/// The rules an edit breaks. `edited` names the fields the owner changed and `fields` holds every
/// field of the record with its value as it would be saved; `validate` runs only on the edited ones,
/// so a stored value that fails a rule in a field the owner did not touch blocks nothing. An empty
/// result means the edit is accepted.
pub fn rules_on_edit<V>(
    edited: &[FieldRef],
    fields: &[(FieldRef, V)],
    validate: impl Fn(FieldRef, &V) -> Vec<RuleId>,
) -> Vec<(FieldRef, RuleId)> {
    fields
        .iter()
        .filter(|(field, _)| edited.contains(field))
        .flat_map(|(field, value)| {
            validate(*field, value)
                .into_iter()
                .map(move |rule| (*field, rule))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail::PartRole;
    use std::cell::Cell;

    fn part(index: u16, role: PartRole) -> FieldRef {
        FieldRef::NamePart { index, role }
    }

    /// A made-up rule: text with a `!` fails NAMEVAL-03.
    fn no_bang(value: &String) -> Vec<RuleId> {
        if value.contains('!') {
            vec![RuleId::NameVal03]
        } else {
            Vec::new()
        }
    }

    #[test]
    fn a_value_that_fails_todays_rule_is_returned_unchanged_with_the_rule_and_flagged() {
        let field = part(0, PartRole::Family);
        let stored = "Synthetic!<b>".to_string();
        let read = read_field(RecordId::new(), field, Ok(stored.clone()), no_bang);
        assert_eq!(read.value(), Some(&stored));
        assert_eq!(read.rules(), &[RuleId::NameVal03]);
        assert_eq!(read.rule_codes(), vec!["NAMEVAL-03"]);
        assert!(read.render_safely());
        assert_eq!(read.unread_error(), None);
    }

    #[test]
    fn a_value_that_passes_is_returned_without_a_warning_or_flag() {
        let field = part(0, PartRole::Given);
        let read = read_field(RecordId::new(), field, Ok("Synthetic".to_string()), no_bang);
        assert_eq!(
            read,
            StoredField::Valid {
                field,
                value: "Synthetic".to_string()
            }
        );
        assert!(read.rules().is_empty());
        assert!(!read.render_safely());
    }

    #[test]
    fn a_decrypt_or_integrity_failure_is_unread_with_its_reason_and_no_rule_runs() {
        for reason in [UnreadReason::Decrypt, UnreadReason::Integrity] {
            let id = RecordId::new();
            let calls = Cell::new(0);
            let read: StoredField<String> =
                read_field(id, part(0, PartRole::Given), Err(reason), |_| {
                    calls.set(calls.get() + 1);
                    Vec::new()
                });
            assert_eq!(read, StoredField::Unread { id, reason });
            assert_eq!(read.value(), None);
            assert!(!read.render_safely());
            assert_eq!(read.unread_error(), Some(Error::Unreadable { id }));
            assert_eq!(calls.get(), 0);
        }
        assert_eq!(UnreadReason::Decrypt.as_str(), "decrypt");
        assert_eq!(UnreadReason::Integrity.as_str(), "integrity");
    }

    #[test]
    fn the_rules_run_only_on_the_field_that_is_edited() {
        let family = part(0, PartRole::Family);
        let given = part(1, PartRole::Given);
        let fields = vec![(family, "Stored!".to_string()), (given, "New!".to_string())];
        let validate = |_: FieldRef, value: &String| no_bang(value);

        assert_eq!(
            rules_on_edit(&[given], &fields, validate),
            vec![(given, RuleId::NameVal03)]
        );
        assert!(rules_on_edit(&[], &fields, validate).is_empty());

        let fixed = vec![(family, "Stored!".to_string()), (given, "New".to_string())];
        assert!(rules_on_edit(&[given], &fixed, validate).is_empty());
    }
}
