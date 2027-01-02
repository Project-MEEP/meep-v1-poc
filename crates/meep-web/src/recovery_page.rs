//! The recovery page (spec 002 T162; FR-004, FR-056, D39-A): the way in when Meep cannot open the data by itself,
//! because the key on this computer is missing or out of reach. One field for the recovery key and two buttons.
//! None of the person's data is deleted from here. The one thing that either button can remove is what an interrupted
//! restore had prepared, when the start behind the button rolls that restore back: its staged files and the keychain
//! entry of the store it was making (`rollback.rs` in the storage crate).
//!
//! **Where it stands.** The start page shows it for every refusal that a recovery key can still end
//! (`Refusal::asks_for_recovery_key`). The addresses here only take what the buttons send; a GET of them leads to the
//! start page. An answer that shows this page again is the answer to the POST itself, as on the setup page, so what was
//! typed can stay: reloading it sends the same key again, after the browser has asked. That does no harm.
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
//! - A store that could not be read for a reason that can pass (`Refusal::may_pass`): the page again, with what the
//!   store says, and what was typed stays. The key was not found wrong, so the field is not marked.
//! - A store that is damaged or has gone: the start page, which says so. In this run no new store takes its place; after
//!   Meep was closed and opened again, one does (`docs/known-issues.md`, GONE-01).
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
    in_sync_folder: bool,
    name: &'a str,
    /// Why the key is asked for, or why the store could not be read; nothing beside a mistake.
    reasons: &'a [String],
    /// What was wrong with the key that was typed, one line each.
    mistake: Option<&'a [String]>,
    key_ids: &'a [String],
    typed: &'a str,
}
impl Texts for RecoveryPage<'_> {}

/// Why an answer leads to the page again and not to the start page.
enum Again {
    /// What is wrong with the key that was typed.
    Mistake(Vec<OwnerMessage>),
    /// The store could not be read just now. Nothing is known about the key.
    NotRead(OwnerMessage),
}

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
    let (again, key_ids, typed) = ask(holder, move |holder| {
        let again = try_key(holder, &typed);
        (again, holder.recovery_key_ids(), typed)
    })
    .await?;
    Ok(match again {
        Some(again) => asked_again(&keys, &again, &key_ids, &typed),
        None => to_the_start_page(),
    })
}

/// The button "I don't have my recovery key". It deletes none of the person's data (see the module text).
async fn key_is_lost(
    State(holder): State<Arc<StoreHolder>>,
    keys: FormKeys,
) -> Result<Response, StatusCode> {
    let (again, key_ids) = ask(holder, |holder| {
        (say_lost(holder), holder.recovery_key_ids())
    })
    .await?;
    Ok(match again {
        Some(again) => asked_again(&keys, &again, &key_ids, ""),
        None => to_the_start_page(),
    })
}

/// Tells the store that there is no key. `None` when the start page has the answer.
fn say_lost(holder: &StoreHolder) -> Option<Again> {
    if !asks_for_the_key(&holder.stage()) {
        return None;
    }
    not_read(holder, &holder.retry(Recovery::Lost))
}

/// Opens the store with the key as `typed`. `None` when the start page has the answer, because the store is open, is
/// refused for another reason, or does not ask for a key any more.
fn try_key(holder: &StoreHolder, typed: &str) -> Option<Again> {
    if !asks_for_the_key(&holder.stage()) {
        return None;
    }
    let key = match RecoveryKey::parse(typed) {
        Ok(key) => key,
        Err(error) => return Some(Again::Mistake(error.messages())),
    };
    match holder.retry(Recovery::Key(&key)) {
        Stage::Refused(refusal) if refusal.asks_for_recovery_key() => {
            Some(Again::Mistake(vec![refusal.message()]))
        }
        stage => not_read(holder, &stage),
    }
}

/// Where a try `led_to` a store that could not be read, and the holder still asks for the key (`StoreHolder::retry`).
fn not_read(holder: &StoreHolder, led_to: &Stage) -> Option<Again> {
    match led_to {
        Stage::Refused(refusal) if refusal.may_pass() && asks_for_the_key(&holder.stage()) => {
            Some(Again::NotRead(refusal.message()))
        }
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
        in_sync_folder: keys.in_sync_folder(),
        name: NAME,
        reasons: &texts(&[refusal.message()]),
        mistake: None,
        key_ids: &texts(key_ids),
        typed: "",
    })
}

fn asked_again(keys: &FormKeys, again: &Again, key_ids: &[OwnerMessage], typed: &str) -> Response {
    let (reasons, mistake) = match again {
        Again::Mistake(mistake) => (Vec::new(), Some(texts(mistake))),
        Again::NotRead(reason) => (texts(std::slice::from_ref(reason)), None),
    };
    page(&RecoveryPage {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        in_sync_folder: keys.in_sync_folder(),
        name: NAME,
        reasons: &reasons,
        mistake: mistake.as_deref(),
        key_ids: &texts(key_ids),
        typed,
    })
}
