//! The first page of every launch, and the end of Meep (spec 002 T161; 010:FR-039).
//!
//! **The start page** shows where the store stands (`StoreHolder::stage`): a setup that is under way, the open
//! Meep with what the start has to tell, or why the data is not open, with the field for the recovery key where that
//! key can still open it (`recovery_page.rs`). Each is shown here and not by a redirect, so that a browser that has just
//! signed in gets its page at once.
//!
//! **"Close Meep"** is on every page (`templates/ui/close_meep.html`) and is a POST with the form token, so no
//! link and no other page can close Meep. It asks the holder for the end, and its answer is the last page. The
//! launch then ends the server after the answers that have begun (`start.rs`). Closing the tab leaves Meep running.
//!
//! **Still missing here:** the rescue backup of a damaged store (FR-028); and the buttons for a setup that Meep cannot
//! prove unfinished, whose one place is `templates/start/unfinished_setup.html`.

use crate::first_run::setup_page;
use crate::recovery_page::recovery_page;
use crate::ui::form::FormKeys;
use crate::ui::store::{ask, to_the_start_page};
use crate::ui::text::{NAME, Texts, page, texts};
use askama::Template;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use meep_core::errors::Error;
use meep_core::messages::OwnerMessage;
use meep_storage::holder::{Stage, StoreHolder};
use meep_storage::startup::Refusal;
use std::sync::Arc;

/// The start page over the store of `holder`, and the button that ends Meep. Each address stands directly under
/// the random part, as the page check needs it, and answers a GET.
pub fn pages(holder: Arc<StoreHolder>) -> Router {
    Router::new()
        .route("/", get(start))
        .route("/close", get(start_again).post(close))
        .with_state(holder)
}

/// The data is open, to change or to look at only; `notices` says which and why.
#[derive(Template)]
#[template(path = "start/open.html")]
struct Open<'a> {
    form_token: &'a str,
    page_key: &'a str,
    in_sync_folder: bool,
    notices: &'a [String],
}
impl Texts for Open<'_> {}

/// The data is not open, and `reasons` says why.
#[derive(Template)]
#[template(path = "start/not_open.html")]
struct NotOpen<'a> {
    form_token: &'a str,
    page_key: &'a str,
    in_sync_folder: bool,
    name: &'a str,
    reasons: &'a [String],
    /// That a setup stands in the way which Meep cannot prove unfinished (FIRST-01).
    is_unfinished_setup: bool,
}
impl Texts for NotOpen<'_> {}

/// The last page.
#[derive(Template)]
#[template(path = "start/closed.html")]
struct Closed;
impl Texts for Closed {}

async fn start(
    State(holder): State<Arc<StoreHolder>>,
    keys: FormKeys,
) -> Result<Response, StatusCode> {
    let (stage, notices, key_ids) = ask(holder, |holder| {
        (holder.stage(), holder.notices(), holder.recovery_key_ids())
    })
    .await?;
    Ok(match stage {
        Stage::Setup { key_shown } => setup_page(&keys, key_shown, &notices),
        Stage::Open | Stage::ViewOnly => open(&keys, &notices),
        Stage::Damaged => not_open(&keys, &notices, false),
        Stage::Refused(refusal) if refusal.asks_for_recovery_key() => {
            recovery_page(&keys, &refusal, &key_ids)
        }
        Stage::Refused(refusal) => {
            let is_unfinished_setup = refusal == Refusal::Failed(Error::StoreFirstRunUnproven);
            not_open(&keys, &[refusal.message()], is_unfinished_setup)
        }
        Stage::Closed => page(&Closed),
    })
}

/// A GET of the button's address, as after Enter in the address bar: it closes nothing.
async fn start_again() -> Response {
    to_the_start_page()
}

/// The button "Close Meep". `ask_to_close` waits for nothing.
async fn close(State(holder): State<Arc<StoreHolder>>) -> Response {
    holder.ask_to_close();
    page(&Closed)
}

fn open(keys: &FormKeys, notices: &[OwnerMessage]) -> Response {
    page(&Open {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        in_sync_folder: keys.in_sync_folder(),
        notices: &texts(notices),
    })
}

fn not_open(keys: &FormKeys, reasons: &[OwnerMessage], is_unfinished_setup: bool) -> Response {
    page(&NotOpen {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        in_sync_folder: keys.in_sync_folder(),
        name: NAME,
        reasons: &texts(reasons),
        is_unfinished_setup,
    })
}
