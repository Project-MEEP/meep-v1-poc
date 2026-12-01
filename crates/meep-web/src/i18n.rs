//! The Fluent loader for owner-facing text (spec 002 T115; R10, PLAN-08, PLAN-26). The catalogs in
//! `locales/` are built into the program; later specs add their own `.ftl` files beside
//! `foundation.ftl`, and this loader reads them too.

use fluent_templates::fluent_bundle::FluentValue;
use fluent_templates::{LanguageIdentifier, Loader, static_loader};
use meep_core::messages::OwnerMessage;
use std::borrow::Cow;
use std::collections::HashMap;

static_loader! {
    static LOCALES = {
        locales: "./locales",
        fallback_language: "en",
        // The text is also written to standard error, so values are not wrapped in Unicode
        // direction marks. v1.0 is English only (PLAN-08).
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

/// The owner-facing text of `message` in English, or `None` when no catalog has its ID.
pub fn render(message: &OwnerMessage) -> Option<String> {
    let english: LanguageIdentifier = "en".parse().ok()?;
    let args: HashMap<Cow<'static, str>, FluentValue> = message
        .args
        .iter()
        .map(|(name, value)| (Cow::Borrowed(*name), FluentValue::from(value.clone())))
        .collect();
    LOCALES.try_lookup_with_args(&english, message.id.as_str(), &args)
}
