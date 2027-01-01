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

/// The owner-facing text of `message` in English, or `None` when no catalog has its ID.
pub fn render(message: &OwnerMessage) -> Option<String> {
    let english: LanguageIdentifier = "en".parse().ok()?;
    render_in(&LOCALES, &english, message)
}

/// The text of `message` in `language` from `loader`. A text the language lacks comes from the loader's
/// fallback language, English; a message no catalog has gives `None`, never the raw ID (spec 010 FR-036).
/// Tests pass their own loader, built from a made-up catalogue.
pub fn render_in(
    loader: &StaticLoader,
    language: &LanguageIdentifier,
    message: &OwnerMessage,
) -> Option<String> {
    let args: HashMap<Cow<'static, str>, FluentValue> = message
        .args
        .iter()
        .map(|(name, value)| (Cow::Borrowed(*name), FluentValue::from(value.clone())))
        .collect();
    loader.try_lookup_with_args(language, message.id.as_str(), &args)
}
