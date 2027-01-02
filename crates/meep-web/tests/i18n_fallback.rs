//! A text the chosen language lacks shows in English, never as its message ID (spec 010 T024, FR-036).
//! The catalogue here is made up and belongs to this test only: `tests/locales` is not built into the
//! program. `qaa` is the code that BCP 47 reserves for local use.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fluent_templates::{LanguageIdentifier, static_loader};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_web::i18n::render_in;

static_loader! {
    static TEST_LOCALES = {
        locales: "./tests/locales",
        fallback_language: "en",
    };
}

fn language(code: &str) -> LanguageIdentifier {
    code.parse().unwrap()
}

fn plain(id: MessageId) -> OwnerMessage {
    OwnerMessage {
        id,
        args: Vec::new(),
    }
}

/// Guards the fixture: the chosen language has its own text for one message.
#[test]
fn a_text_the_language_has_shows_in_that_language() {
    assert_eq!(
        render_in(
            &TEST_LOCALES,
            &language("qaa"),
            &plain(MessageId::StoreAlreadyOpen)
        )
        .unwrap(),
        "Test Qaa: already open"
    );
}

#[test]
fn a_text_the_language_lacks_shows_in_english() {
    let text = render_in(
        &TEST_LOCALES,
        &language("qaa"),
        &plain(MessageId::StartWaiting),
    )
    .unwrap();
    assert_eq!(text, "Test English: waiting");
    assert!(!text.contains(MessageId::StartWaiting.as_str()));
}

#[test]
fn a_language_with_no_catalogue_at_all_shows_english() {
    let text = render_in(
        &TEST_LOCALES,
        &language("qab"),
        &plain(MessageId::StartWaiting),
    )
    .unwrap();
    assert_eq!(text, "Test English: waiting");
}

/// No catalog holds it, English included: the answer is `None` for the caller to handle, not the ID as text.
#[test]
fn a_message_that_no_catalogue_has_gives_none_not_its_id() {
    assert_eq!(
        render_in(
            &TEST_LOCALES,
            &language("qaa"),
            &plain(MessageId::BackupFailed)
        ),
        None
    );
}
