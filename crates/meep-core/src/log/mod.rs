//! Typed diagnostic logging (spec 002 T130-T131, T133, LOG-01, FR-047, FR-049).
//! History already uses Actor and Outcome in the change-log port.

use crate::alias::Alias;
use crate::detail::{DetailKey, PartRole, StoredValueError, closed_set, code_grammar};
use crate::errors::{Cause, Error};
use crate::messages::Severity;
use std::fmt;

mod area;
mod codes;
mod debug_view;
mod export;
mod filter;
mod place;
mod row;
mod stored;

pub use area::Area;
pub use codes::DiagnosticCode;
pub use debug_view::{AliasResolver, DebugView, DisplayedLine};
pub use export::{FileKind, MARKDOWN_COLUMNS, csv_head, markdown_head, table_cells};
pub use filter::{CodeChoice, Filter, LogQuery, TimeSpan, UnknownFilter};
pub use place::Place;
pub use row::LogRow;
pub use stored::StoredEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticEvent {
    Error(DiagnosticCode),
}

/// The last resort when no log file can take `code`: its fixed text goes to standard error, so the
/// failure to log is not silent. No path and no operating system text (LOG-01 item 3).
pub fn last_resort(code: DiagnosticCode) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr().lock(), "{}", code.as_str());
}

/// As [`last_resort`], for a panic at `place`, which stands behind the code.
pub fn last_resort_panic(place: &Place) {
    use std::io::Write;
    let code = DiagnosticCode::PANIC.as_str();
    let _ = writeln!(std::io::stderr().lock(), "{code} {}", place.as_str());
}

impl From<&Error> for DiagnosticCode {
    fn from(error: &Error) -> Self {
        DiagnosticCode(error.diagnostic_code())
    }
}

impl From<&Error> for DiagnosticEvent {
    fn from(error: &Error) -> Self {
        Self::Error(DiagnosticCode::from(error))
    }
}

impl DiagnosticEvent {
    pub fn code(self) -> &'static str {
        match self {
            Self::Error(code) => code.0,
        }
    }
}

/// The path name.part[index].role, without the part's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldRef {
    NamePart { index: u16, role: PartRole },
}

/// Features add variants alongside their registered rules (SEC-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleId {
    /// Contract example. The names rules define its meaning (spec 001 T104, T106).
    NameVal03,
}

impl RuleId {
    /// Every rule, in a fixed order.
    pub const ALL: &'static [RuleId] = &[RuleId::NameVal03];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NameVal03 => "NAMEVAL-03",
        }
    }
}

closed_set! {
    /// The caller reports a class, never a sample character or script name.
    ScriptClass ['-'] {
        Latin => "latin",
        Arabic => "arabic",
        Cyrillic => "cyrillic",
        Han => "han",
        Common => "common",
        Mixed => "mixed",
        Other => "other",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub grapheme_count: usize,
    pub byte_count: usize,
    pub script: ScriptClass,
    pub nfc_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    level: Severity,
    event: DiagnosticEvent,
    cause: Cause,
    detail_key: Option<DetailKey>,
    field: Option<FieldRef>,
    record_alias: Option<Alias>,
    rule: Option<RuleId>,
    shape: Option<Shape>,
    count: Option<u64>,
    place: Option<Place>,
}

impl Entry {
    /// The severity of the message the code goes with (FR-046).
    pub fn level(&self) -> Severity {
        self.level
    }

    pub fn event(&self) -> DiagnosticEvent {
        self.event
    }

    pub fn cause(&self) -> Cause {
        self.cause
    }

    pub fn detail_key(&self) -> Option<DetailKey> {
        self.detail_key
    }

    pub fn field(&self) -> Option<FieldRef> {
        self.field
    }

    pub fn record_alias(&self) -> Option<&Alias> {
        self.record_alias.as_ref()
    }

    pub fn rule(&self) -> Option<RuleId> {
        self.rule
    }

    pub fn shape(&self) -> Option<Shape> {
        self.shape
    }

    /// How many times the event happened, for an entry that stands for several.
    pub fn count(&self) -> Option<u64> {
        self.count
    }

    /// Where a panic started, for the entry of a panic.
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }
}

/// Send one structured entry to the adapter and propagate its result.
/// The caller supplies the error once. Only its registered diagnostic
/// code, content-free cause and refused detail key reach the adapter (ERR-01).
/// Its level is the severity of its owner message, so the caller cannot choose another.
///
/// A borrowed line cannot replace a typed error (LOG-01 item 6).
///
/// ```
/// use meep_core::{errors::Error, log::write};
/// write(|_| (), &Error::NotFound, None, None, None, None);
/// ```
///
/// ```compile_fail
/// use meep_core::{errors::Error, log::write};
/// write(|_| (), "fake\nentry", None, None, None, None);
/// ```
///
/// Owned text cannot replace an alias.
///
/// ```
/// use meep_core::{alias::Alias, errors::Error, log::write};
/// write(|_| (), &Error::NotFound, None, Some(Alias::new()), None, None);
/// ```
///
/// ```compile_fail
/// use meep_core::{alias::Alias, errors::Error, log::write};
/// write(|_| (), &Error::NotFound, None, Some(String::from("fake\nentry")), None, None);
/// ```
///
/// The sink can read the level only through its accessor.
///
/// ```
/// use meep_core::{log::Entry, messages::Severity};
/// fn level(entry: &Entry) -> Severity { entry.level() }
/// ```
///
/// ```compile_fail
/// use meep_core::{log::Entry, messages::Severity};
/// fn level(entry: &Entry) -> Severity { entry.level }
/// ```
pub fn write<R>(
    sink: impl FnOnce(Entry) -> R,
    error: &Error,
    field: Option<FieldRef>,
    record_alias: Option<Alias>,
    rule: Option<RuleId>,
    shape: Option<Shape>,
) -> R {
    sink(Entry {
        level: error.severity(),
        event: DiagnosticEvent::from(error),
        cause: error.cause(),
        detail_key: error.detail_key(),
        field,
        record_alias,
        rule,
        shape,
        count: None,
        place: None,
    })
}

/// As [`write`], for an action that failed with `error` and has nothing else to say: no field, record,
/// rule or shape. The one line of a failed action (contracts/logging.md, "Failed actions").
pub fn write_failure<R>(sink: impl FnOnce(Entry) -> R, error: &Error) -> R {
    write(sink, error, None, None, None, None)
}

/// Send an entry for `code` alone to the adapter: a registered condition that is no [`Error`], such
/// as a backup that counts as made but could not be flushed. It has the code's severity as its level and no
/// other member. As in [`write`], there is no parameter that takes text.
///
/// ```compile_fail
/// use meep_core::log::write_code;
/// write_code(|_| (), "E-PANIC");
/// ```
pub fn write_code<R>(sink: impl FnOnce(Entry) -> R, code: DiagnosticCode) -> R {
    sink(Entry {
        level: code.severity(),
        event: DiagnosticEvent::Error(code),
        cause: Cause::None,
        detail_key: None,
        field: None,
        record_alias: None,
        rule: None,
        shape: None,
        count: None,
        place: None,
    })
}

/// As [`write_code`], for something that happened `count` times: one entry instead of `count`. A
/// number is all it takes (LOG-01, clarification of 2026-11-22).
///
/// ```
/// use meep_core::log::{write_count, DiagnosticCode};
/// write_count(|_| (), DiagnosticCode::ROWS_LEFT_OUT, 3);
/// ```
///
/// ```compile_fail
/// use meep_core::log::{write_count, DiagnosticCode};
/// write_count(|_| (), DiagnosticCode::ROWS_LEFT_OUT, "3");
/// ```
pub fn write_count<R>(sink: impl FnOnce(Entry) -> R, code: DiagnosticCode, count: u64) -> R {
    write_code(
        |entry| {
            sink(Entry {
                count: Some(count),
                ..entry
            })
        },
        code,
    )
}

/// As [`write_code`], for a panic: its code and its place, never its message (ERR-01 item 1).
///
/// ```
/// use meep_core::log::{write_panic, Place};
/// write_panic(|_| (), Place::of(None));
/// ```
///
/// ```compile_fail
/// use meep_core::log::write_panic;
/// write_panic(|_| (), "the panic's message");
/// ```
pub fn write_panic<R>(sink: impl FnOnce(Entry) -> R, place: Place) -> R {
    write_code(
        |entry| {
            sink(Entry {
                place: Some(place),
                ..entry
            })
        },
        DiagnosticCode::PANIC,
    )
}
