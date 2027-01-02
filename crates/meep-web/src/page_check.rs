//! The page check (spec 010 FR-040, D207; spec 002 T161): a page's forms stay off until its script has proof
//! that the Meep that made the page still answers at its address. Without it, a page that stayed in the browser
//! could hand what the owner types to another program that took the address after Meep closed.
//!
//! The script, `page_check.js`, sends a fresh number. Meep answers with the proof of `launch_proof.rs`, under a
//! key and a label of its own. The key stands in the page and is never sent. Like the form token it goes only to
//! a request with this session's cookie. The question is a GET, because a change would have to carry the form
//! token, and so would hand it to whoever answers.
//!
//! **What a page with a form has to do:**
//! - Stand directly under the random part, where the two addresses below are. `guarded` adds them to every Meep.
//! - Load the script: `<script src="page_check.js" defer data-page-key="...">`, with `PageCheck::key_text`.
//! - Put everything a form holds into `<fieldset disabled data-off-until-checked>`. So the form is off in the
//!   page as sent, and with JavaScript off it stays off. Not into the fieldset's `<legend>`: a control there
//!   stays on, by the HTML standard.
//! - Say why the form is off without JavaScript: `MessageId::FormNeedsJavascript` in a `<noscript>` beside it.
//!
//! **SENTENCE STILL TO BE CONFIRMED BY THE OWNER:** the one for a check that failed. There is none in Meep yet.
//! Its place in a page is an element with `hidden data-page-check-failed`, which the script then shows.
//!
//! **What it does not show:** who answers a later request. A page that was checked and stays open is not
//! checked again before its form is sent. SEC-08 says the same of the start-up check.

use crate::launch_proof::{ProofKey, number_in};
use axum::extract::RawQuery;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Router};
use std::sync::Arc;

const SCRIPT: &str = include_str!("page_check.js");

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
    let kind = [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")];
    (kind, SCRIPT).into_response()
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
