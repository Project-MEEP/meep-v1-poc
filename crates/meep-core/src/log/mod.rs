//! Typed diagnostic logging (spec 002 T130-T131, LOG-01, FR-047, FR-049).
//! History already uses Actor and Outcome in the change-log port.

use crate::alias::Alias;
use crate::detail::{DetailKey, PartRole};
use crate::errors::{Cause, Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

/// Only a registered code can be extracted from an error (ERR-01).
///
/// ```
/// use meep_core::{errors::Error, log::{DiagnosticCode, DiagnosticEvent}};
/// let DiagnosticEvent::Error(code) = DiagnosticEvent::from(&Error::NotFound);
/// let _: DiagnosticCode = code;
/// ```
///
/// ```compile_fail
/// use meep_core::{errors::Error, log::{DiagnosticCode, DiagnosticEvent}};
/// let DiagnosticEvent::Error(code) = DiagnosticEvent::from(&Error::NotFound);
/// let _: DiagnosticCode = DiagnosticCode("fake\nentry");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagnosticCode(&'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticEvent {
    Error(DiagnosticCode),
}

/// Best-effort startup diagnostic until the durable sink is wired (T133).
/// One fixed code per scan, with no folder name or operating system text.
pub fn wal_reminder_skipped() {
    use std::io::Write;
    let event = DiagnosticEvent::Error(DiagnosticCode("W-WAL-REMINDER-SKIPPED"));
    let _ = writeln!(std::io::stderr().lock(), "{}", event.code());
}

impl From<&Error> for DiagnosticEvent {
    fn from(error: &Error) -> Self {
        Self::Error(DiagnosticCode(error.diagnostic_code()))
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
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NameVal03 => "NAMEVAL-03",
        }
    }
}

/// The caller reports a class, never a sample character or script name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptClass {
    Latin,
    Arabic,
    Cyrillic,
    Han,
    Common,
    Mixed,
    Other,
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
    level: Level,
    event: DiagnosticEvent,
    cause: Cause,
    detail_key: Option<DetailKey>,
    field: Option<FieldRef>,
    record_alias: Option<Alias>,
    rule: Option<RuleId>,
    shape: Option<Shape>,
}

impl Entry {
    pub fn level(&self) -> Level {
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
}

/// Send one structured entry to the adapter and propagate its result.
/// The caller supplies the error once. Only its registered diagnostic
/// code, content-free cause and refused detail key reach the adapter (ERR-01).
///
/// A borrowed line cannot replace a typed error (LOG-01 item 6).
///
/// ```
/// use meep_core::{errors::Error, log::{write, Level}};
/// write(|_| (), Level::Info, &Error::NotFound, None, None, None, None);
/// ```
///
/// ```compile_fail
/// use meep_core::{errors::Error, log::{write, Level}};
/// write(|_| (), Level::Info, "fake\nentry", None, None, None, None);
/// ```
///
/// Owned text cannot replace an alias.
///
/// ```
/// use meep_core::{alias::Alias, errors::Error, log::{write, Level}};
/// write(|_| (), Level::Info, &Error::NotFound, None, Some(Alias::new()), None, None);
/// ```
///
/// ```compile_fail
/// use meep_core::{alias::Alias, errors::Error, log::{write, Level}};
/// write(|_| (), Level::Info, &Error::NotFound, None, Some(String::from("fake\nentry")), None, None);
/// ```
///
/// The sink can read the level only through its accessor.
///
/// ```
/// use meep_core::log::{Entry, Level};
/// fn level(entry: &Entry) -> Level { entry.level() }
/// ```
///
/// ```compile_fail
/// use meep_core::log::{Entry, Level};
/// fn level(entry: &Entry) -> Level { entry.level }
/// ```
pub fn write<R>(
    sink: impl FnOnce(Entry) -> R,
    level: Level,
    error: &Error,
    field: Option<FieldRef>,
    record_alias: Option<Alias>,
    rule: Option<RuleId>,
    shape: Option<Shape>,
) -> R {
    sink(Entry {
        level,
        event: DiagnosticEvent::from(error),
        cause: error.cause(),
        detail_key: error.detail_key(),
        field,
        record_alias,
        rule,
        shape,
    })
}
