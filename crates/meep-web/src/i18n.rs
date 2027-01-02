//! The Fluent loader for owner-facing text (spec 002 T115; R10, PLAN-08, PLAN-26). The catalogs in
//! `locales/` are built into the program; later specs add their own `.ftl` files beside
//! `foundation.ftl`, and this loader reads them too.

use fluent_templates::fluent_bundle::FluentValue;
use fluent_templates::{LanguageIdentifier, Loader, StaticLoader, static_loader};
use meep_core::messages::OwnerMessage;
use std::borrow::Cow;
use std::collections::HashMap;

static_loader! {
    static LOCALES = {
        locales: "./locales",
        fallback_language: "en",
        // Isolation stays on, the library default: every value is wrapped in Unicode direction
        // isolation marks (SEC-05 item 5, Confirmed). v1.0 is English only (PLAN-08).
    };
}

/// Whether `c` is one of the direction characters that SEC-05 item 4 refuses in a name: an embedding or override
/// with its end mark (U+202A to U+202E), an isolate with its end mark (U+2066 to U+2069).
///
/// Out of a value they go, because U+2069 ends the isolation that Fluent puts around it, an opened isolate takes
/// the end mark meant for Fluent's own, and an override after a line break reaches past the value. No name in
/// Arabic or Hebrew needs them. The plain marks U+200E, U+200F and U+061C stay: they only steer signs and digits
/// beside them, end or open nothing, and do occur in such text.
fn steers_direction(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `value` as it goes into a message. Only this copy changes, never what is stored.
fn for_message(value: &str) -> String {
    value.chars().filter(|c| !steers_direction(*c)).collect()
}

/// The owner-facing text of `message` in English, or `None` when no catalog has its ID.
pub fn render(message: &OwnerMessage) -> Option<String> {
    let english: LanguageIdentifier = "en".parse().ok()?;
    render_in(&LOCALES, &english, message)
}

/// The text of `message` in `language` from `loader`. A text the language lacks comes from the loader's
/// fallback language, English; a message no catalog has gives `None`, never the raw ID (spec 010 FR-036).
/// Tests pass their own loader, built from a made-up catalogue. Every value goes through `for_message` here, the one
/// place where a value meets a text.
pub fn render_in(
    loader: &StaticLoader,
    language: &LanguageIdentifier,
    message: &OwnerMessage,
) -> Option<String> {
    let args: HashMap<Cow<'static, str>, FluentValue> = message
        .args
        .iter()
        .map(|(name, value)| (Cow::Borrowed(*name), FluentValue::from(for_message(value))))
        .collect();
    loader.try_lookup_with_args(language, message.id.as_str(), &args)
}
