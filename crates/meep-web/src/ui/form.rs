//! What the frame of a page (`templates/ui/layout.html`) takes from its request (FOUND-11, 010:FR-040): the form token
//! and the key of the page check, which only the guard puts there, and only for a request with this session's cookie;
//! and whether to warn of a sync folder (D163), which `program::pages` puts there. And the recovery key as it was typed
//! into a form.

use crate::page_check::PageCheck;
use crate::session::FormToken;
use crate::sync_folder::SyncCheck;
use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::request::Parts;
use std::collections::HashMap;
use zeroize::Zeroizing;

/// The name of the field in `templates/ui/typed_key.html`.
const TYPED_KEY_FIELD: &str = "recovery_key";

/// The recovery key as typed, wiped when it is dropped. A form without the field counts as one with nothing typed.
pub(crate) fn typed_key(mut fields: HashMap<String, String>) -> Zeroizing<String> {
    Zeroizing::new(fields.remove(TYPED_KEY_FIELD).unwrap_or_default())
}

/// Its `Debug` shows neither the token nor the key (SEC-07).
#[derive(Debug)]
pub(crate) struct FormKeys {
    form_token: FormToken,
    page_check: PageCheck,
    in_sync_folder: bool,
}

impl FormKeys {
    /// For the hidden field of a POST form, and nothing else.
    pub(crate) fn form_token(&self) -> &str {
        self.form_token.field_value()
    }

    /// For the script's `data-page-key`, and nothing else.
    pub(crate) fn page_key(&self) -> String {
        self.page_check.key_text()
    }

    /// Whether the start's check had found the store in a sync folder when this request came.
    pub(crate) fn in_sync_folder(&self) -> bool {
        self.in_sync_folder
    }
}

impl<S: Sync> FromRequestParts<S> for FormKeys {
    /// Comes up only for a page that is served without the guard, which `server::Guarded` rules out.
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, StatusCode> {
        let given = &parts.extensions;
        match (given.get::<FormToken>(), given.get::<PageCheck>()) {
            (Some(form_token), Some(page_check)) => Ok(Self {
                form_token: form_token.clone(),
                page_check: page_check.clone(),
                in_sync_folder: given.get::<SyncCheck>().is_some_and(SyncCheck::has_found),
            }),
            _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
        }
    }
}
