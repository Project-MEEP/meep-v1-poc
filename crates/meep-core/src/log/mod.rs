//! Typed diagnostic logging (spec 002 T130-T131, LOG-01, FR-047, FR-049).
//! History already uses Actor and Outcome in the change-log port.

use crate::alias::Alias;
use crate::detail::PartRole;
use crate::errors::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

/// Only Error's registered code survives projection (ERR-01). The private
/// field excludes arbitrary literals, and no error payload reaches the sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagnosticCode(&'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticEvent {
    Error(DiagnosticCode),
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
    pub level: Level,
    pub event: DiagnosticEvent,
    pub field: Option<FieldRef>,
    pub record_alias: Option<Alias>,
    pub rule: Option<RuleId>,
    pub shape: Option<Shape>,
}

/// Send one structured entry to the adapter and propagate its result.
/// Neither borrowed nor owned text can supply data (LOG-01 item 6).
///
/// ```compile_fail,E0308
/// use meep_core::log::{write, Level};
/// write(|_| (), Level::Info, "fake\nentry", None, None, None, None);
/// ```
///
/// ```compile_fail,E0308
/// use meep_core::{errors::Error, log::{write, Level}};
/// write(|_| (), Level::Info, (&Error::NotFound).into(), None,
///       Some(String::from("fake\nentry")), None, None);
/// ```
///
/// ```compile_fail
/// use meep_core::log::DiagnosticCode;
/// let code = DiagnosticCode("fake\nentry");
/// ```
pub fn write<R>(
    sink: impl FnOnce(Entry) -> R,
    level: Level,
    event: DiagnosticEvent,
    field: Option<FieldRef>,
    record_alias: Option<Alias>,
    rule: Option<RuleId>,
    shape: Option<Shape>,
) -> R {
    sink(Entry {
        level,
        event,
        field,
        record_alias,
        rule,
        shape,
    })
}
