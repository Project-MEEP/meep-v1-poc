//! The setup page (spec 002 T161; FR-002, FR-030, #175): it shows the new recovery key once, and the setup is
//! finished when the owner has typed the key back.
//!
//! **The key is in one answer only**, the one to the button "Show my recovery key", a POST with the form token. A
//! GET never shows it and never uses it up, so a browser that loads ahead costs nothing. A reload, a second click
//! and a second tab get the page without the key. It never stands in an address, a title, a header or a log, and
//! the guard forbids the browser to keep the answer (`headers.rs`). `shown_once.js` takes the key and what was
//! typed out of a page that is left, because Back can show a page from the browser's memory, and with them the words
//! about a new or an earlier key, which a finished setup makes wrong. After a new proof such a page asks for
//! `setup` again.
//!
//! **Known limits** (`docs/known-issues.md`, KEY-PAGE): Meep's copy of the key is wiped once the page is made. The
//! text of the page itself, and the form with the typed key, are not wiped from Meep's memory. What the browser, a
//! screenshot or a printer keeps is out of Meep's reach; the line beside the key says so.
//!
//! **Where a setup is not under way,** or ends, the answer leads to the start page of this launch (`start_page.rs`),
//! which shows whatever `StoreHolder::stage` says: the open store, a refusal (also of a setup whose last step
//! failed), or this page again.

use crate::i18n::render;
use crate::script::SHOWN_ONCE;
use crate::ui::form::FormKeys;
use crate::ui::store::{ask, to_the_start_page};
use crate::ui::text::{Texts, page};
use askama::Template;
use axum::Router;
use axum::extract::{Form, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use meep_core::messages::OwnerMessage;
use meep_storage::holder::{Stage, StoreHolder};
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::ConfirmationError;
use std::collections::HashMap;
use std::sync::Arc;
use zeroize::Zeroizing;

/// The name of the field for the typed key, in `type_back_form.html` too.
const TYPED_KEY_FIELD: &str = "recovery_key";

/// The setup page over the store of `holder`. Each address stands directly under the random part, as the page check
/// needs it, and answers a GET, so a reload or Enter in the address bar always leads to a page.
pub fn pages(holder: Arc<StoreHolder>) -> Router {
    Router::new()
        .route("/setup", get(setup).post(finish))
        .route("/setup-key", get(setup).post(show_key))
        .route("/shown_once.js", get(script))
        .with_state(holder)
}

/// Before the key was shown.
#[derive(Template)]
#[template(path = "first_run/before_key.html")]
struct BeforeKey<'a> {
    form_token: &'a str,
    page_key: &'a str,
    /// That an earlier setup did not finish.
    notices: &'a [String],
}
impl Texts for BeforeKey<'_> {}

/// The one page with the key. No `Debug`.
#[derive(Template)]
#[template(path = "first_run/key.html")]
struct WithKey<'a> {
    form_token: &'a str,
    page_key: &'a str,
    key: &'a str,
    key_id: &'a str,
    mistake: Option<&'a str>,
    typed: &'a str,
}
impl Texts for WithKey<'_> {}

/// After the key was shown. No `Debug`.
#[derive(Template)]
#[template(path = "first_run/type_back.html")]
struct TypeBack<'a> {
    form_token: &'a str,
    page_key: &'a str,
    mistake: Option<&'a str>,
    typed: &'a str,
}
impl Texts for TypeBack<'_> {}

/// What the page takes from the key. No `Debug` (SEC-07).
struct ShownKey {
    printed: Zeroizing<String>,
    id: String,
}

impl ShownKey {
    fn of(key: &RecoveryKey) -> Self {
        Self {
            printed: key.printed(),
            id: key.key_id().to_string(),
        }
    }
}

async fn setup(
    State(holder): State<Arc<StoreHolder>>,
    keys: FormKeys,
) -> Result<Response, StatusCode> {
    let (stage, notices) = ask(holder, |holder| (holder.stage(), holder.notices())).await?;
    Ok(match stage {
        Stage::Setup { key_shown } => setup_page(&keys, key_shown, &notices),
        _ => to_the_start_page(),
    })
}

/// The button "Show my recovery key". The holder is locked while it lends the key, so `ShownKey::of` only copies.
async fn show_key(
    State(holder): State<Arc<StoreHolder>>,
    keys: FormKeys,
) -> Result<Response, StatusCode> {
    let lender = Arc::clone(&holder);
    match ask(lender, |holder| holder.show_key(ShownKey::of)).await? {
        Some(key) => Ok(with_key(&keys, &key)),
        None => setup(State(holder), keys).await,
    }
}

/// The button "Finish setup". A form without the field counts as one with nothing typed.
async fn finish(
    State(holder): State<Arc<StoreHolder>>,
    keys: FormKeys,
    Form(mut fields): Form<HashMap<String, String>>,
) -> Result<Response, StatusCode> {
    let typed = fields.remove(TYPED_KEY_FIELD).unwrap_or_default();
    let (confirmed, typed) = ask(holder, move |holder| (holder.confirm(&typed), typed)).await?;
    Ok(match confirmed {
        Err(ConfirmationError::Mismatch(mismatch)) => {
            type_back(&keys, Some(&mismatch.message()), &typed)
        }
        // After a failure the stage says what went wrong.
        Ok(()) | Err(ConfirmationError::NotPending | ConfirmationError::Failed(_)) => {
            to_the_start_page()
        }
    })
}

async fn script() -> Response {
    SHOWN_ONCE.answer()
}

/// The page of a setup that is under way, never with the key. The start page shows it too.
pub(crate) fn setup_page(keys: &FormKeys, key_shown: bool, notices: &[OwnerMessage]) -> Response {
    if key_shown {
        type_back(keys, None, "")
    } else {
        before_key(keys, notices)
    }
}

fn before_key(keys: &FormKeys, notices: &[OwnerMessage]) -> Response {
    let notices: Vec<String> = notices.iter().filter_map(render).collect();
    page(&BeforeKey {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        notices: &notices,
    })
}

fn with_key(keys: &FormKeys, key: &ShownKey) -> Response {
    page(&WithKey {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        key: &key.printed,
        key_id: &key.id,
        mistake: None,
        typed: "",
    })
}

fn type_back(keys: &FormKeys, mistake: Option<&OwnerMessage>, typed: &str) -> Response {
    let mistake = mistake.and_then(render);
    page(&TypeBack {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        mistake: mistake.as_deref(),
        typed,
    })
}
