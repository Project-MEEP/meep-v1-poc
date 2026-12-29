//! Spec 001 FR-001a/b, FR-004. Never truncate a name or part.
#[derive(Clone, Copy, Debug)]
pub enum Limits {
    Part,
    FullName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    Empty,
    ControlCharacter,
    TooManyCharacters,
    TooManyBytes,
}

/// PLAN-06. Implement with NFC and UAX #29 extended grapheme clusters.
pub trait Unicode {
    fn nfc(&self, text: &str) -> String;
    fn grapheme_count(&self, normalized: &str) -> usize;
}

/// FR-001c rejects Cc controls, including tabs and control line breaks.
/// Proposed FR-004 clarification: trim Unicode whitespace at the edges.
/// Only ordinary spaces (U+0020) collapse inside the name.
pub fn normalize(raw: &str, limits: Limits, unicode: &impl Unicode) -> Result<String, TextError> {
    let nfc = unicode.nfc(raw);
    if nfc.chars().any(char::is_control) {
        return Err(TextError::ControlCharacter);
    }
    let text = nfc
        .trim()
        .split(' ')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let characters = unicode.grapheme_count(&text);
    let (max_chars, max_bytes) = match limits {
        Limits::Part => (128, 512),
        Limits::FullName => (384, 1536),
    };
    if characters == 0 {
        return Err(TextError::Empty);
    }
    if characters > max_chars {
        return Err(TextError::TooManyCharacters);
    }
    if text.len() > max_bytes {
        return Err(TextError::TooManyBytes);
    }
    Ok(text)
}
