//! The recovery page (spec 002 T162; FR-004, FR-056, D39-A): the way in when Meep cannot open the data by itself,
//! because the key on this computer is missing or out of reach. One field for the recovery key and two buttons.
//! Nothing is ever deleted from here.
//!
//! **Where it stands.** The start page shows it for every refusal that a recovery key can still end
//! (`Refusal::asks_for_recovery_key`). The addresses here only take what the buttons send; a GET of them leads to the
//! start page, so a reload after an answer asks nothing twice.
//!
//! **What an answer leads to:**
//! - Text that is no recovery key, and a group whose check digit does not fit: the page again, naming every such group,
//!   with what was typed. The store is not asked.
//! - A whole key that is not this store's: the page again, saying so. Neither case leaves a line in any log or on
//!   standard error (owner, 2027-01-01: "Don't log typing slips").
//! - The right key: the start page of the open store, without a restart. Meep has put a fresh key on this computer, or
//!   says that it could not.
//! - "I don't have my recovery key": that nothing else opens the data. The field stays, because a key can turn up.
//!   Where the keychain is only out of reach, the page goes on saying that, since then the key may not be lost.
//! - A store that is damaged, has gone or cannot be read from its drive: the start page, which says so. No new store
//!   takes its place.
//!
//! **Tries are not limited.** The key is a random number of 256 bits, so nobody finds it by trying, and the spec asks
//! for no limit. A limit would only hold up the owner.
//!
//! **Another Meep** cannot be open beside this page: this one holds the store's lock while it asks, and a second start
//! gets this page (`second_start.rs`).
//!
//! **Known limits** are those of the setup page (`first_run.rs`; `docs/known-issues.md`, KEY-PAGE). The typed key is
//! wiped once it was tried or its page is made, but the form that brought it and the text of the page are not.
//! `shown_once.js`, which `first_run::pages` serves, empties the field of a page that is left.

use crate::ui::form::{FormKeys, typed_key};
use crate::ui::store::{ask, to_the_start_page};
use crate::ui::text::{NAME, Texts, page, texts};
use askama::Template;
use axum::Router;
use axum::extract::{Form, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use meep_core::messages::OwnerMessage;
use meep_storage::holder::{Stage, StoreHolder};
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{Recovery, Refusal};
use std::collections::HashMap;
use std::sync::Arc;

/// What the two buttons send to. Each address stands directly under the random part, as the page check needs it.
pub fn pages(holder: Arc<StoreHolder>) -> Router {
    Router::new()
        .route("/recovery", get(start_again).post(open_data))
        .route("/recovery-lost", get(start_again).post(key_is_lost))
        .with_state(holder)
}

/// No `Debug`: it can hold a typed key (SEC-07).
#[derive(Template)]
#[template(path = "recovery/recovery_key.html")]
struct RecoveryPage<'a> {
    form_token: &'a str,
    page_key: &'a str,
    name: &'a str,
    /// Why the key is asked for; nothing beside a mistake.
    reasons: &'a [String],
    /// What was wrong with the key that was typed, one line each.
    mistake: Option<&'a [String]>,
    key_ids: &'a [String],
    typed: &'a str,
}
impl Texts for RecoveryPage<'_> {}

/// A GET, as after Enter in the address bar: it tries nothing.
async fn start_again() -> Response {
    to_the_start_page()
}

/// The button "Open my data".
async fn open_data(
    State(holder): State<Arc<StoreHolder>>,
    keys: FormKeys,
    Form(fields): Form<HashMap<String, String>>,
) -> Result<Response, StatusCode> {
    let typed = typed_key(fields);
    let (mistake, key_ids, typed) = ask(holder, move |holder| {
        let mistake = try_key(holder, &typed);
        (mistake, holder.recovery_key_ids(), typed)
    })
    .await?;
    Ok(match mistake {
        Some(mistake) => mistyped(&keys, &mistake, &key_ids, &typed),
        None => to_the_start_page(),
    })
}

/// The button "I don't have my recovery key". It deletes nothing.
async fn key_is_lost(State(holder): State<Arc<StoreHolder>>) -> Result<Response, StatusCode> {
    ask(holder, |holder| {
        if asks_for_the_key(&holder.stage()) {
            holder.retry(Recovery::Lost);
        }
    })
    .await?;
    Ok(to_the_start_page())
}

/// Opens the store with the key as `typed`. It gives what is wrong with the key; `None` when the start page has the
/// answer, because the store is open, is refused for another reason, or does not ask for a key any more.
fn try_key(holder: &StoreHolder, typed: &str) -> Option<Vec<OwnerMessage>> {
    if !asks_for_the_key(&holder.stage()) {
        return None;
    }
    let key = match RecoveryKey::parse(typed) {
        Ok(key) => key,
        Err(error) => return Some(error.messages()),
    };
    match holder.retry(Recovery::Key(&key)) {
        Stage::Refused(refusal) if refusal.asks_for_recovery_key() => Some(vec![refusal.message()]),
        _ => None,
    }
}

fn asks_for_the_key(stage: &Stage) -> bool {
    matches!(stage, Stage::Refused(refusal) if refusal.asks_for_recovery_key())
}

/// The page of a start that `refusal` stopped. The start page shows it.
pub(crate) fn recovery_page(
    keys: &FormKeys,
    refusal: &Refusal,
    key_ids: &[OwnerMessage],
) -> Response {
    page(&RecoveryPage {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        name: NAME,
        reasons: &texts(&[refusal.message()]),
        mistake: None,
        key_ids: &texts(key_ids),
        typed: "",
    })
}

fn mistyped(
    keys: &FormKeys,
    mistake: &[OwnerMessage],
    key_ids: &[OwnerMessage],
    typed: &str,
) -> Response {
    page(&RecoveryPage {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        name: NAME,
        reasons: &[],
        mistake: Some(&texts(mistake)),
        key_ids: &texts(key_ids),
        typed,
    })
}
