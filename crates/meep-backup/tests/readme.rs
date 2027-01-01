//! READ-ME-FIRST.txt for an owner backup (spec 002 T083 owner half, T089, T090; FR-037, FR-040,
//! FOUND-05; owner decisions D99-A, D100-A, D104-A). The template is the owner-approved text byte
//! for byte, equal to the published copy, and the renderer fills it without guessing. Synthetic
//! values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "support/jargon.rs"]
mod jargon;

use meep_backup::readme::{TEMPLATE, render_owner, render_owner_with_old_history};
use meep_backup::time_text;
use meep_core::clock::parse_rfc3339;
use sha2::{Digest, Sha256};
use time::UtcOffset;

/// SHA-256 of the READ-ME text the owner approved as written (D104-A), as proposed in directive
/// `Meep-Directive-ORC_2026-12-06_1150-CT`.
const APPROVED_SHA256: &str = "f6935bc5cee6d29e8bd24e898feda45fc228046c723e33277dd40f9da1c33bcd";

/// The as-of text as the writer makes it (D99-A, D144-A), from the code, not a literal (review N1).
fn as_of() -> String {
    time_text::read_me(
        parse_rfc3339("2026-12-06T14:30:00Z").unwrap(),
        UtcOffset::from_hms(-6, 0, 0).unwrap(),
    )
}

fn sections() -> Vec<String> {
    vec![
        "alpha: synthetic test records, one plain-text item each.".to_string(),
        "beta: synthetic test records, one plain-text item each.".to_string(),
    ]
}

fn owner() -> String {
    render_owner("1.0", &as_of(), &sections()).unwrap()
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

/// T090, D104-A: the template is the text the owner approved, and the one block the owner added on 2026-12-31, word
/// for word.
#[test]
fn the_template_equals_the_owner_approved_text() {
    let (start, end) = ("{{#old_history}}\n", "{{/old_history}}\n");
    let (before, rest) = TEMPLATE.split_once(start).unwrap();
    let (added, after) = rest.split_once(end).unwrap();
    let digest = Sha256::digest([before, after].concat());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, APPROVED_SHA256);
    assert_eq!(
        added.trim().replace('\n', " "),
        "This backup also holds old history from a damaged store, in unverified-history/change-log.json. Meep could not verify it. It is kept only as a record."
    );
}

/// FR-031, FR-037: a backup that carries old history has the same read-me with one paragraph more, after the list of
/// its parts.
#[test]
fn old_history_adds_one_paragraph_to_the_read_me() {
    let with = render_owner_with_old_history("1.0", &as_of(), &sections()).unwrap();
    let paragraphs: Vec<&str> = with.split("\n\n").collect();
    let is_added = |text: &str| text.starts_with("This backup also holds old history");
    let at = paragraphs.iter().position(|p| is_added(p)).unwrap();
    assert!(paragraphs[at - 1].starts_with("- READ-ME-FIRST.txt:"));
    let others: Vec<&str> = paragraphs.into_iter().filter(|p| !is_added(p)).collect();
    assert_eq!(others.join("\n\n"), owner());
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
    assert!(text.contains(&format!("\nCovers changes up to: {}\n", as_of())));
    assert!(
        text.contains("\nCovers changes up to: 6 December 2026, 08:30 (UTC-06:00); 14:30 UTC\n")
    );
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

// The placeholder refusals are unit tests in `src/readme.rs`, where `render` is visible.

/// D100-A: the fixed text uses no word from the jargon list (whole words, any case).
#[test]
fn the_fixed_text_uses_no_word_from_the_jargon_list() {
    assert_eq!(jargon::found_in(TEMPLATE), [""; 0]);
}

/// The fixed text is ASCII with LF line endings and no byte-order mark.
#[test]
fn the_text_is_ascii_with_lf_line_endings() {
    assert!(TEMPLATE.is_ascii());
    assert!(!TEMPLATE.contains('\r'));
    assert!(!TEMPLATE.starts_with('\u{feff}'));
    assert!(TEMPLATE.ends_with('\n'));
}
