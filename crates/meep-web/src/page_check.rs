//! The page check (spec 010 FR-040, D207; spec 002 T161): a page's forms stay off until its script has proof
//! that the Meep that made the page still answers at its address. Without it, a page that stayed in the browser
//! could hand what the owner types to another program that took the address after Meep closed. Before each
//! sending the script asks again; without a new proof nothing is sent (owner, 2027-01-01: "Yes, check each time").
//!
//! The script, `page_check.js`, sends a fresh number. Meep answers with the proof of `launch_proof.rs`, under a
//! key and a label of its own. The key stands in the page and is never sent. Like the form token it goes only to
//! a request with this session's cookie. The question is a GET, because a change would have to carry the form
//! token, and so would hand it to whoever answers.
//!
//! **What a page with a form has to do:**
//! - Stand directly under the random part, where the two addresses below are. `guarded` adds them to every Meep.
//! - Load the script, and this text of it only (`script.rs`): `<script src="page_check.js" integrity="..." defer
//!   data-page-key="...">`, with `Texts::integrity` and `PageCheck::key_text`. `ui/layout.html` does both.
//! - Put everything a form holds into `<fieldset disabled data-off-until-checked>`. So the form is off in the
//!   page as sent, and with JavaScript off it stays off. Not into the fieldset's `<legend>`: a control there
//!   stays on, by the HTML standard.
//! - Say why the form is off without JavaScript: `MessageId::FormNeedsJavascript` in a `<noscript>` beside it.
//!
//! - Show `MessageId::PageCheckFailed` in an element with `hidden data-page-check-failed`. The script shows it when
//!   a check failed, the first one or the one before a sending.
//! - Give a button no name, value or address of its own, and no field the name `submit`: the script sends the form
//!   itself, and then only the form's own fields and address count.
//! - Name an address in `data-when-back` on its form if its words can be out of date when Back shows it out of the
//!   browser's memory. After a new proof the script goes there.
//! - Let no other script call a form's `submit()`: it raises no event, so nothing would ask before that sending.
//!   `requestSubmit()` raises one, as a button and the Enter key do.
//!
//! **What it does not show:** who answers the sending itself. It is a request of its own, a moment after the proof:
//! usually milliseconds, longer when the browser or the computer stands still in between. If Meep ends in that
//! moment and another program takes the address, that program gets the form. The program that takes it only later
//! gets nothing: a Meep that closes gives no proof from before its port is free (`Guard::refuse_then_free`).
//! SEC-08 says the same of the start-up check.

use crate::launch_proof::{ProofKey, number_in};
use crate::script::PAGE_CHECK;
use axum::extract::RawQuery;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Router};
use std::sync::Arc;

/// What a page needs for the check, and what answers it. A page takes it from its request
/// (`axum::Extension<PageCheck>`), where only the guard puts it. Its `Debug` shows nothing of the key (SEC-07).
#[derive(Debug, Clone)]
pub struct PageCheck {
    key: Arc<ProofKey>,
    /// `<ip>:<port>` of this launch.
    host: Arc<str>,
}

impl PageCheck {
    pub(crate) fn new(key: Arc<ProofKey>, host: &str) -> Self {
        let host = host.into();
        Self { key, host }
    }

    /// The value of the script's `data-page-key`. Never for a log (SEC-07), nor for an address.
    pub fn key_text(&self) -> String {
        self.key.as_text().as_str().to_owned()
    }
}

/// The script and the answer to its question. Both lie behind the guard, like every page.
pub(crate) fn routes() -> Router {
    Router::new()
        .route("/page_check.js", get(script))
        .route("/page-check", get(prove))
}

async fn script() -> Response {
    PAGE_CHECK.answer()
}

/// The proof for the query `number=<32 lowercase hex digits>`; any other query gets an empty 400.
async fn prove(Extension(check): Extension<PageCheck>, RawQuery(query): RawQuery) -> Response {
    let number = query
        .as_deref()
        .and_then(|query| number_in(query.as_bytes()));
    match number.and_then(|number| check.key.proof(&check.host, number)) {
        // A `String` body is sent as `text/plain; charset=utf-8`.
        Some(proof) => proof.into_response(),
        None => StatusCode::BAD_REQUEST.into_response(),
    }
}
