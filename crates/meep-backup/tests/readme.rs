//! READ-ME-FIRST.txt for an owner backup (spec 002 T083 owner half, T089, T090; FR-037, FR-040,
//! FOUND-05; owner decisions D99-A, D100-A, D104-A). The template is the owner-approved text byte
//! for byte, equal to the published copy, and the renderer fills it without guessing. Synthetic
//! values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_backup::readme::{TEMPLATE, render, render_owner};
use meep_core::errors::Error;
use sha2::{Digest, Sha256};

/// SHA-256 of the READ-ME text the owner approved as written (D104-A), as proposed in directive
/// `Meep-Directive-ORC_2026-12-06_1150-CT`.
const APPROVED_SHA256: &str = "f6935bc5cee6d29e8bd24e898feda45fc228046c723e33277dd40f9da1c33bcd";

/// The plain-language check (D100-A): words the fixed text may not use. Placeholders are exempt,
/// because each feature owns its own section.
const JARGON: &[&str] = &[
    "sqlcipher",
    "sqlite",
    "wal",
    "write-ahead",
    "hash",
    "chain",
    "envelope",
    "fragment",
    "payload",
    "serialize",
    "utf-8",
    "rfc",
    "api",
    "endpoint",
    "seq",
    "byte",
    "plaintext",
    "ciphertext",
];

const AS_OF: &str = "6 December 2026, 08:30 (UTC-06:00); 14:30 UTC";

fn sections() -> Vec<String> {
    vec![
        "alpha: synthetic test records, one plain-text item each.".to_string(),
        "beta: synthetic test records, one plain-text item each.".to_string(),
    ]
}

fn owner() -> String {
    render_owner("1.0", AS_OF, &sections()).unwrap()
}

/// T089, FR-040: the compiled-in template is the published copy, byte for byte.
#[test]
fn the_template_equals_the_published_copy_byte_for_byte() {
    let published = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/format/READ-ME-FIRST.txt"
    ))
    .unwrap();
    assert_eq!(TEMPLATE.as_bytes(), published.as_slice());
}

/// T090, D104-A: the template is the text the owner approved, unchanged.
#[test]
fn the_template_equals_the_owner_approved_text() {
    let digest = Sha256::digest(TEMPLATE.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, APPROVED_SHA256);
}

/// T083, FR-037: every required topic, as the six section headings, in order.
#[test]
fn the_rendered_readme_covers_every_required_topic_in_order() {
    let text = owner();
    let headings = [
        "1. What Meep is",
        "2. What is in this file",
        "3. How your information maps to the standard formats",
        "4. How to put this backup back into Meep",
        "5. This file is not encrypted",
        "6. Which version and which moment this backup covers",
    ];
    let mut from = 0;
    for heading in headings {
        let at = text[from..]
            .find(&format!("\n{heading}\n"))
            .unwrap_or_else(|| panic!("missing or out of order: {heading}"));
        from += at + heading.len();
    }
}

/// D99-A: the format version and the as-of moment are filled in.
#[test]
fn the_format_version_and_as_of_are_filled_in() {
    let text = owner();
    assert!(text.contains("\nFormat version: 1.0\n"));
    assert!(text.contains(&format!("\nCovers changes up to: {AS_OF}\n")));
}

/// Each fragment's section appears once, in the order given (fragment-ID order), a blank line
/// apart.
#[test]
fn each_fragment_section_appears_once_in_order() {
    let text = owner();
    let [a, b] = [&sections()[0], &sections()[1]];
    assert_eq!(text.matches(a.as_str()).count(), 1);
    assert_eq!(text.matches(b.as_str()).count(), 1);
    assert!(text.contains(&format!("{a}\n\n{b}")));
}

/// No placeholder is left, and an owner backup has no rescue section (7e fills it).
#[test]
fn no_placeholder_is_left_and_there_is_no_rescue_section() {
    let text = owner();
    assert!(!text.contains("{{"));
    assert!(!text.contains("}}"));
    assert!(!text.contains("7. What could not be read"));
    assert!(text.ends_with("Changes you made after that moment are not in this backup.\n"));
}

/// An unknown placeholder, a missing one, a missing rescue block, or a placeholder inside a
/// feature's own section is a programmer error, never guessed.
#[test]
fn an_unknown_or_unfilled_placeholder_is_refused() {
    let refused = Err(Error::BackupBuildRefused);
    let unknown = TEMPLATE.replacen("Format version:", "{{owner_name}} Format version:", 1);
    assert_eq!(render(&unknown, "1.0", AS_OF, &sections()), refused);
    let missing = TEMPLATE.replacen("{{as_of}}", "", 1);
    assert_eq!(render(&missing, "1.0", AS_OF, &sections()), refused);
    let twice = TEMPLATE.replacen("{{as_of}}", "{{as_of}} {{as_of}}", 1);
    assert_eq!(render(&twice, "1.0", AS_OF, &sections()), refused);
    let no_rescue = TEMPLATE.replacen("{{#rescue}}", "", 1);
    assert_eq!(render(&no_rescue, "1.0", AS_OF, &sections()), refused);
    let planted = vec!["alpha: {{as_of}}".to_string()];
    assert_eq!(render_owner("1.0", AS_OF, &planted), refused);
}

/// D100-A: the fixed text uses no word from the jargon list (whole words, any case).
#[test]
fn the_fixed_text_uses_no_word_from_the_jargon_list() {
    let fixed = TEMPLATE.to_lowercase();
    let words: Vec<&str> = fixed
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    for word in JARGON {
        assert!(!words.contains(word), "jargon in the fixed text: {word}");
    }
}

/// The fixed text is ASCII with LF line endings and no byte-order mark.
#[test]
fn the_text_is_ascii_with_lf_line_endings() {
    assert!(TEMPLATE.is_ascii());
    assert!(!TEMPLATE.contains('\r'));
    assert!(!TEMPLATE.starts_with('\u{feff}'));
    assert!(TEMPLATE.ends_with('\n'));
}
