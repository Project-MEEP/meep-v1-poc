//! READ-ME-FIRST.txt for an owner backup (spec 002 T089; FR-037, FR-040, FOUND-05; owner decisions
//! D88-A, D104-A). The fixed text is the owner-approved template, compiled in from
//! `templates/READ-ME-FIRST.txt`, which is byte for byte `docs/format/READ-ME-FIRST.txt` (FR-040;
//! 7f adds the CI comparison). The renderer fills three placeholders, and either drops the rescue block
//! or, for a rescue backup (FR-038), keeps it and fills its unread items. Nothing is guessed: a placeholder left unfilled, or one
//! the renderer does not know, is a programmer error (`BackupBuildRefused`).

use meep_core::errors::Error;

/// The owner-approved fixed text (D104-A): ASCII, LF line endings, no byte-order mark.
pub const TEMPLATE: &str = include_str!("../templates/READ-ME-FIRST.txt");

const FEATURE_SECTIONS: &str = "{{feature_sections}}";
const FORMAT_VERSION: &str = "{{format_version}}";
const AS_OF: &str = "{{as_of}}";
const UNREAD_ITEMS: &str = "{{unread_items}}";
const RESCUE_START: &str = "{{#rescue}}\n";
const RESCUE_END: &str = "{{/rescue}}\n";

/// The read-me for an owner backup: `format_version` (`major.minor`), `as_of` written as D99-A
/// decides (`time_text::read_me`), and each fragment's section, already in fragment-ID order,
/// separated by a blank line. The rescue block is left out whole.
pub fn render_owner(
    format_version: &str,
    as_of: &str,
    sections: &[String],
) -> Result<String, Error> {
    render(TEMPLATE, format_version, as_of, sections, None)
}

/// The read-me for a rescue backup: `render_owner`'s, with the rescue block and `unread_items` in it.
pub fn render_rescue(
    format_version: &str,
    as_of: &str,
    sections: &[String],
    unread_items: &str,
) -> Result<String, Error> {
    render(
        TEMPLATE,
        format_version,
        as_of,
        sections,
        Some(unread_items),
    )
}

/// Either read-me over any template, so the refusals can be tested on a planted template. The rescue block
/// is kept exactly when there are `unread_items`.
pub(crate) fn render(
    template: &str,
    format_version: &str,
    as_of: &str,
    sections: &[String],
    unread_items: Option<&str>,
) -> Result<String, Error> {
    let refused = || Error::BackupBuildRefused;
    let start = template.find(RESCUE_START).ok_or_else(refused)?;
    let end = template[start..].find(RESCUE_END).ok_or_else(refused)? + start;
    let block = match unread_items {
        None => String::new(),
        Some(items) => fill_once(
            &template[start + RESCUE_START.len()..end],
            UNREAD_ITEMS,
            items,
        )?,
    };
    let after = &template[end + RESCUE_END.len()..];
    let mut text = format!("{}{block}{after}", &template[..start]);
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

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{TEMPLATE, render, render_owner, render_rescue};
    use meep_core::errors::Error;

    const AS_OF: &str = "6 December 2026, 08:30 (UTC-06:00); 14:30 UTC";

    fn sections() -> Vec<String> {
        vec!["alpha: synthetic test records, one plain-text item each.".to_string()]
    }

    /// An unknown placeholder, a missing one, one used twice, a missing rescue block, or a
    /// placeholder inside a feature's own section is a programmer error, never guessed.
    #[test]
    fn an_unknown_or_unfilled_placeholder_is_refused() {
        let refused = Err(Error::BackupBuildRefused);
        let unknown = TEMPLATE.replacen("Format version:", "{{owner_name}} Format version:", 1);
        assert_eq!(render(&unknown, "1.0", AS_OF, &sections(), None), refused);
        let missing = TEMPLATE.replacen("{{as_of}}", "", 1);
        assert_eq!(render(&missing, "1.0", AS_OF, &sections(), None), refused);
        let twice = TEMPLATE.replacen("{{as_of}}", "{{as_of}} {{as_of}}", 1);
        assert_eq!(render(&twice, "1.0", AS_OF, &sections(), None), refused);
        let no_rescue = TEMPLATE.replacen("{{#rescue}}", "", 1);
        assert_eq!(render(&no_rescue, "1.0", AS_OF, &sections(), None), refused);
        let planted = vec!["alpha: {{as_of}}".to_string()];
        assert_eq!(render_owner("1.0", AS_OF, &planted), refused);
    }

    /// A filled value that itself carries a placeholder is refused, not passed into the text
    /// (review N2).
    #[test]
    fn a_value_carrying_a_placeholder_is_refused() {
        let refused = Err(Error::BackupBuildRefused);
        assert_eq!(render_owner("{{as_of}}", AS_OF, &sections()), refused);
        assert_eq!(render_owner("1.0", "{{x}}", &sections()), refused);
        assert_eq!(
            render_owner("{{feature_sections}}", AS_OF, &sections()),
            refused
        );
        assert_eq!(render_rescue("1.0", AS_OF, &sections(), "- {{x}}"), refused);
    }
}
