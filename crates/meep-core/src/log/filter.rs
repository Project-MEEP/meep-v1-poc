//! The filter of the log page (spec 010 FR-046; data-model.md, "A filter"). It is the query of an address, and
//! a browser writes addresses into its history, outside the store. So every value is from a closed list, and
//! what is not in the lists is refused as a whole, with nothing kept that could be repeated or logged.

use super::{Area, DiagnosticCode, DiagnosticEvent, Entry};
use crate::detail::{StoredValueError, closed_set, code_grammar};
use crate::messages::Severity;
use std::fmt;
use time::{Duration, OffsetDateTime};

closed_set! {
    /// How far back from now an entry's time may lie.
    TimeSpan ['-'] {
        Day => "day",
        Week => "week",
        Month => "month",
    }
}

impl TimeSpan {
    const fn length(self) -> Duration {
        match self {
            Self::Day => Duration::days(1),
            Self::Week => Duration::days(7),
            Self::Month => Duration::days(30),
        }
    }

    /// Later times than `now` are in it: the clock may have been set back since.
    fn holds(self, at: OffsetDateTime, now: OffsetDateTime) -> bool {
        now.checked_sub(self.length())
            .is_none_or(|start| at >= start)
    }
}

/// One code, or every code of an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeChoice {
    Area(Area),
    Code(DiagnosticCode),
}

impl CodeChoice {
    fn find(text: &str) -> Option<CodeChoice> {
        let code = DiagnosticCode::find(text).map(CodeChoice::Code);
        code.or_else(|| Area::find(text).map(CodeChoice::Area))
    }

    fn holds(self, code: DiagnosticCode) -> bool {
        match self {
            Self::Area(area) => code.area() == area,
            Self::Code(chosen) => code == chosen,
        }
    }
}

impl fmt::Display for CodeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Area(area) => fmt::Display::fmt(area, f),
            Self::Code(code) => f.write_str(code.as_str()),
        }
    }
}

/// What the owner chose. The chosen values all apply together; the default keeps every entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Filter {
    pub severity: Option<Severity>,
    pub code: Option<CodeChoice>,
    pub time: Option<TimeSpan>,
}

impl Filter {
    /// Whether an entry written at `at` is listed.
    pub fn keeps(&self, entry: &Entry, at: OffsetDateTime, now: OffsetDateTime) -> bool {
        let DiagnosticEvent::Error(code) = entry.event();
        self.severity.is_none_or(|chosen| chosen == entry.level())
            && self.code.is_none_or(|chosen| chosen.holds(code))
            && self.time.is_none_or(|span| span.holds(at, now))
    }
}

/// Something in the address is not in the lists, or a name is given twice. It does not say what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownFilter;

/// What an address of the log page asks for. Its text is the query of that address, without the `?`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LogQuery {
    pub filter: Filter,
    /// Only entries with a lower number: where the next page starts.
    pub before: Option<u64>,
}

impl LogQuery {
    /// Reads `query` as it stands. No value in the lists needs an escape, so none is undone.
    ///
    /// # Errors
    /// `UnknownFilter` for everything that `Display` does not write, but for a name without a value: a form
    /// sends that for a list that stands on "All".
    pub fn read(query: &str) -> Result<LogQuery, UnknownFilter> {
        let mut read = LogQuery::default();
        if query.is_empty() {
            return Ok(read);
        }
        let mut given = Vec::new();
        for pair in query.split('&') {
            let (name, value) = pair.split_once('=').ok_or(UnknownFilter)?;
            if given.contains(&name) {
                return Err(UnknownFilter);
            }
            match name {
                "severity" => {
                    read.filter.severity = chosen(value, |v| Severity::from_code(v).ok())?;
                }
                "code" => read.filter.code = chosen(value, CodeChoice::find)?,
                "time" => read.filter.time = chosen(value, |v| TimeSpan::from_code(v).ok())?,
                "before" => read.before = chosen(value, number)?,
                _ => return Err(UnknownFilter),
            }
            given.push(name);
        }
        Ok(read)
    }
}

fn chosen<T>(
    value: &str,
    find: impl FnOnce(&str) -> Option<T>,
) -> Result<Option<T>, UnknownFilter> {
    if value.is_empty() {
        return Ok(None);
    }
    find(value).map(Some).ok_or(UnknownFilter)
}

/// A number has more than one spelling; only the one that `Display` writes is known.
fn number(text: &str) -> Option<u64> {
    let number: u64 = text.parse().ok()?;
    (number.to_string() == text).then_some(number)
}

impl fmt::Display for LogQuery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Filter {
            severity,
            code,
            time,
        } = self.filter;
        let values = [
            ("severity", severity.map(|chosen| chosen.to_string())),
            ("code", code.map(|chosen| chosen.to_string())),
            ("time", time.map(|chosen| chosen.to_string())),
            ("before", self.before.map(|number| number.to_string())),
        ];
        let mut between = "";
        for (name, value) in values {
            if let Some(value) = value {
                write!(f, "{between}{name}={value}")?;
                between = "&";
            }
        }
        Ok(())
    }
}
