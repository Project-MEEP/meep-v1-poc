//! Catalog texts for templates (spec 010 FR-006, T005): no text a person reads stands in a template.

use crate::i18n::render;
use meep_core::messages::{MessageId, OwnerMessage};

/// The text of `id` with its values. Without a text there is no page, so a page never shows a raw ID.
pub(super) fn text(id: MessageId, args: Vec<(&'static str, String)>) -> askama::Result<String> {
    render(&OwnerMessage { id, args })
        .ok_or_else(|| askama::Error::custom(format!("no text for the message {}", id.as_str())))
}

/// Gives a template `t("message-id")`, for a text without values.
pub(super) trait Texts {
    fn t(&self, id: &str) -> askama::Result<String> {
        let known = MessageId::ALL.iter().find(|known| known.as_str() == id);
        let known = known.ok_or_else(|| askama::Error::custom(format!("{id} is not a message")))?;
        text(*known, Vec::new())
    }
}
