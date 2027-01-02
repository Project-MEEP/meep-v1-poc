//! The area of a diagnostic code, such as `backup` of `E-BACKUP-FAILED` (spec 010 data-model.md, "A row").
//! It is read from the code, so there is no second list to keep.

use super::DiagnosticCode;
use std::fmt;

/// The first word of a registered code. `RECORDS` counts as `RECORD`. Shown and written in small letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Area(&'static str);

impl Area {
    /// The area with exactly this text, if a registered code has it.
    pub fn find(text: &str) -> Option<Area> {
        DiagnosticCode::registered()
            .map(DiagnosticCode::area)
            .find(|area| area.to_string() == text)
    }
}

impl DiagnosticCode {
    pub fn area(self) -> Area {
        // A code is a letter, then words, with a hyphen between them (contracts/diagnostic-codes.md).
        match self.as_str().split('-').nth(1).unwrap_or_default() {
            "RECORDS" => Area("RECORD"),
            word => Area(word),
        }
    }
}

impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_ascii_lowercase())
    }
}
