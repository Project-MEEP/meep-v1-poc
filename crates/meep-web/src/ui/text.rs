//! How a template gets its words and becomes an answer (spec 010 T007; FR-006, FR-026).

use crate::i18n::render;
use crate::script::integrity_of;
use askama::Template;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use meep_core::messages::{MessageId, OwnerMessage};

/// The title where nothing better is confirmed: the program's name, which no language changes.
pub(crate) const NAME: &str = "Meep";

/// Gives a template the helpers `t` and `integrity`: the engine turns `t(...)` in a template into `self.t(...)`.
/// `tests/ui_templates.rs` checks the IDs and the values of every template, and that every script has its hash.
pub(crate) trait Texts {
    /// The catalog text of the message `id` with its values. An ID without a text is an error, so the page is not
    /// made and never shows a raw ID.
    fn t(&self, id: &str, values: &[(&'static str, &str)]) -> askama::Result<String> {
        let known = MessageId::ALL.iter().find(|known| known.as_str() == id);
        let args = values
            .iter()
            .map(|(name, value)| (*name, (*value).to_string()));
        known
            .and_then(|id| {
                render(&OwnerMessage {
                    id: *id,
                    args: args.collect(),
                })
            })
            .ok_or(askama::Error::Fmt)
    }

    /// What the tag of Meep's own script `name` has to name as its `integrity`. A script that Meep does not have is
    /// an error, as above.
    fn integrity(&self, name: &str) -> askama::Result<String> {
        integrity_of(name).ok_or(askama::Error::Fmt)
    }
}

/// The catalog texts of `messages`, for a template that shows them one after the other.
pub(crate) fn texts(messages: &[OwnerMessage]) -> Vec<String> {
    messages.iter().filter_map(render).collect()
}

/// The page as an answer. The tests make every page, so a page that cannot be made is a fault of this build; the
/// answer is then an empty 500.
pub(crate) fn page(template: &impl Template) -> Response {
    match template.render() {
        Ok(text) => Html(text).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
