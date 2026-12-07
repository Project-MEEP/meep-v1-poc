//! READ-ME-FIRST.txt for an owner backup (spec 002 T089; FR-037, FR-040, FOUND-05; owner decisions
//! D88-A, D104-A). The fixed text is the owner-approved template, compiled in from
//! `templates/READ-ME-FIRST.txt`, which is byte for byte `docs/format/READ-ME-FIRST.txt` (FR-040;
//! 7f adds the CI comparison). The renderer fills three placeholders and drops the rescue block,
//! which only a rescue backup fills (7e). Nothing is guessed: a placeholder left unfilled, or one
//! the renderer does not know, is a programmer error (`BackupBuildRefused`).

use meep_core::errors::Error;

/// The owner-approved fixed text (D104-A): ASCII, LF line endings, no byte-order mark.
pub const TEMPLATE: &str = include_str!("../templates/READ-ME-FIRST.txt");

const FEATURE_SECTIONS: &str = "{{feature_sections}}";
const FORMAT_VERSION: &str = "{{format_version}}";
const AS_OF: &str = "{{as_of}}";
const RESCUE_START: &str = "{{#rescue}}";
const RESCUE_END: &str = "{{/rescue}}\n";

/// The read-me for an owner backup: `format_version` (`major.minor`), `as_of` written as D99-A
/// decides (`time_text::read_me`), and each fragment's section, already in fragment-ID order,
/// separated by a blank line. The rescue block is left out whole.
pub fn render_owner(
    format_version: &str,
    as_of: &str,
    sections: &[String],
) -> Result<String, Error> {
    render(TEMPLATE, format_version, as_of, sections)
}

/// `render_owner` over any template, so the refusals can be tested on a planted template.
pub fn render(
    template: &str,
    format_version: &str,
    as_of: &str,
    sections: &[String],
) -> Result<String, Error> {
    let refused = || Error::BackupBuildRefused;
    let start = template.find(RESCUE_START).ok_or_else(refused)?;
    let end = template[start..].find(RESCUE_END).ok_or_else(refused)? + start + RESCUE_END.len();
    let mut text = format!("{}{}", &template[..start], &template[end..]);
    for (placeholder, value) in [(FORMAT_VERSION, format_version), (AS_OF, as_of)] {
        text = fill_once(&text, placeholder, value)?;
    }
    // Every placeholder but the feature sections is filled now; anything else in braces is a
    // placeholder this renderer does not know.
    if text.replacen(FEATURE_SECTIONS, "", 1).contains("{{") {
        return Err(refused());
    }
    let joined = sections.join("\n\n");
    // A feature's own section must not carry a placeholder either.
    if joined.contains("{{") {
        return Err(refused());
    }
    fill_once(&text, FEATURE_SECTIONS, &joined)
}

/// `text` with `placeholder` replaced by `value`, which must occur exactly once.
fn fill_once(text: &str, placeholder: &str, value: &str) -> Result<String, Error> {
    if text.matches(placeholder).count() != 1 {
        return Err(Error::BackupBuildRefused);
    }
    Ok(text.replacen(placeholder, value, 1))
}
