//! Confirmations before an action that matters (spec 010 T034; NAMES-07, FR-017 to FR-019, FR-022, Q2).
//! The feature says which action it asks about and whether a word has to be typed; nothing here
//! decides that. Every answer is checked here, on the server, and never by the page alone.
//!
//! "Replace everything" is not a verb but a whole phrase (owner, 2026-12-31), and its confirmation is tied
//! to a preview, not to a record: `restore::ReplaceConfirmation` has both.

use crate::ids::RecordId;
use crate::text::{NameUnicode, Unicode};
use time::OffsetDateTime;

/// What a confirmation is for: one action on one record as it was shown. `A` is the feature's own list
/// of actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject<A> {
    pub action: A,
    pub record: RecordId,
    /// The record's `updated_at` when the page showed it.
    pub updated_at: OffsetDateTime,
}

/// The word that confirms an action: its own verb, such as "delete" (Q2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verb(String);

impl Verb {
    /// The catalog's verb in the `chosen` language, or the `english` one where that is missing or
    /// blank (FR-036).
    pub fn in_language(chosen: Option<&str>, english: &str) -> Verb {
        let verb = chosen
            .filter(|verb| !verb.trim().is_empty())
            .unwrap_or(english);
        Verb(verb.trim().to_string())
    }

    /// The word to show beside the field.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `typed` is this word, whatever its capitals and the spaces around it. A blank verb is
    /// never typed, so a text missing from the catalog cannot confirm anything.
    fn is(&self, typed: &str) -> bool {
        !self.0.is_empty() && folded(typed) == folded(&self.0)
    }
}

fn folded(text: &str) -> String {
    NameUnicode.nfc(text.trim()).to_lowercase()
}

/// A confirmation that is open: the owner was asked and has not answered. In memory only.
#[derive(Debug, PartialEq, Eq)]
pub struct Asked<A> {
    subject: Subject<A>,
    /// The word to type; `None` for a plain confirmation.
    verb: Option<Verb>,
}

impl<A> Asked<A> {
    /// "Are you sure": Confirm or Cancel.
    pub fn plain(subject: Subject<A>) -> Asked<A> {
        Asked {
            subject,
            verb: None,
        }
    }

    /// The owner has to type `verb` before Confirm counts.
    pub fn typed(subject: Subject<A>, verb: Verb) -> Asked<A> {
        Asked {
            subject,
            verb: Some(verb),
        }
    }

    /// The owner pressed Confirm with `typed` in the field. The wrong word gives the open confirmation
    /// back, to try again. A plain confirmation has no field, and `typed` does not count.
    pub fn confirm(self, typed: &str) -> Result<Confirmed<A>, Asked<A>> {
        if self.verb.as_ref().is_none_or(|verb| verb.is(typed)) {
            Ok(Confirmed {
                subject: self.subject,
            })
        } else {
            Err(self)
        }
    }
}

/// Proof that the owner confirmed one action. Only [`Asked::confirm`] makes one, and it cannot be copied, so
/// one answer is used once:
///
/// ```
/// fn copied<T: Clone>() {}
/// copied::<meep_core::ui::confirm::Subject<()>>();
/// ```
///
/// ```compile_fail
/// fn copied<T: Clone>() {}
/// copied::<meep_core::ui::confirm::Confirmed<()>>();
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Confirmed<A> {
    subject: Subject<A>,
}

/// Why a confirmation does not cover what is about to be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotCovered {
    /// It was made for another action or another record.
    NotAsked,
    /// The record changed after it was shown. The owner sees what a stale save shows (`Error::Stale`).
    OutOfDate,
}

impl<A: PartialEq> Confirmed<A> {
    /// Whether this confirms `wanted`: the action about to be done, and the record as it is now.
    pub fn covers(self, wanted: &Subject<A>) -> Result<(), NotCovered> {
        if self.subject.action != wanted.action || self.subject.record != wanted.record {
            Err(NotCovered::NotAsked)
        } else if self.subject.updated_at != wanted.updated_at {
            Err(NotCovered::OutOfDate)
        } else {
            Ok(())
        }
    }
}
