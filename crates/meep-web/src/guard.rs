//! The request checks in front of every route (spec 002 T114 part; FR-021, SEC-05, D203; SHELL
//! work order F7, F8, N2.1). A request is answered only when every check holds; otherwise it gets
//! the one refusal, which is the same bytes whatever the cause.
//!
//! Checks are pure functions of the request head, so they run before any routing. No request
//! value is logged or echoed.

use crate::headers;
use crate::i18n::render;
use axum::extract::{Request, State};
use axum::http::header::AsHeaderName;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use meep_core::messages::{MessageId, OwnerMessage};
use std::net::SocketAddrV4;
use std::sync::Arc;

/// What a request must match for this launch. Built once from the bound address.
///
/// Seam for S2: the session secret (for the cookie, FR-052) and the form token check are added
/// here and to `admits`. Until then there is no session check at all, and nothing pretends to
/// make one.
#[derive(Debug, Clone)]
pub struct Launch {
    /// `<ip>:<port>` of this launch, the only accepted `Host`.
    host: String,
    /// `http://<ip>:<port>`, the only accepted `Origin`.
    origin: String,
}

impl Launch {
    pub fn new(address: SocketAddrV4) -> Self {
        let host = address.to_string();
        let origin = ["http://", &host].concat();
        Self { host, origin }
    }

    /// Whether every check holds for a request with this head.
    pub fn admits(&self, request: &Parts) -> bool {
        let headers = &request.headers;
        self.host_is_exact(headers)
            && target_is_origin_form(request)
            && !has_proxy_sign(headers)
            && !has_upgrade_or_worker(headers)
            && self.fetch_metadata_allows(&request.method, headers)
        // S2: the session cookie and form token checks join here (FR-052).
    }

    /// F7: exactly one `Host`, byte-equal to this launch's `<ip>:<port>`. No case folding, no
    /// trimming beyond what the HTTP parser already removed (RFC 9112 section 5: whitespace around
    /// a field value is not part of it).
    fn host_is_exact(&self, headers: &HeaderMap) -> bool {
        only_value(headers, header::HOST)
            .is_some_and(|host| host.as_bytes() == self.host.as_bytes())
    }

    /// F8: `Sec-Fetch-Site`, when present, is `same-origin` or `none`; `Origin`, when present, is
    /// exactly this launch's origin (`null` refused). A state-changing request (any method but
    /// GET and HEAD) without `Sec-Fetch-Site` must carry the exact `Origin`.
    ///
    /// What this does not prove (independent security review of S1, 2026-12-13, L1): a GET or
    /// HEAD with neither header passes, and a state-changing request with `Sec-Fetch-Site: none`
    /// and no `Origin` passes. A browser sends `none` only for a request the user started, but a
    /// local program can send any header. So `none` is never proof of a user-made change: S2's
    /// form token (FR-052) is what a state-changing request must also carry.
    fn fetch_metadata_allows(&self, method: &Method, headers: &HeaderMap) -> bool {
        let site = match optional_value(headers, "sec-fetch-site") {
            Ok(site) => site,
            Err(Repeated) => return false,
        };
        let origin = match optional_value(headers, &header::ORIGIN) {
            Ok(origin) => origin,
            Err(Repeated) => return false,
        };
        let site_ok = site.is_none_or(|s| s == "same-origin" || s == "none");
        let origin_exact = origin.is_some_and(|o| o.as_bytes() == self.origin.as_bytes());
        let origin_ok = origin.is_none() || origin_exact;
        let changes_state = !(method == Method::GET || method == Method::HEAD);
        let change_ok = !changes_state || site.is_some() || origin_exact;
        site_ok && origin_ok && change_ok
    }
}

/// A header that may appear at most once appeared more than once.
struct Repeated;

/// The header's value when it appears exactly once; `None` when it is missing or repeated.
fn only_value(headers: &HeaderMap, name: HeaderName) -> Option<&HeaderValue> {
    optional_value(headers, name).ok().flatten()
}

/// The header's value when it appears at most once.
fn optional_value<K: AsHeaderName>(
    headers: &HeaderMap,
    name: K,
) -> Result<Option<&HeaderValue>, Repeated> {
    let mut values = headers.get_all(name).iter();
    match (values.next(), values.next()) {
        (value, None) => Ok(value),
        _ => Err(Repeated),
    }
}

/// The request target is origin-form (`/path`). Absolute-form (`http://...`, a proxy sign),
/// authority-form (`CONNECT host:port`) and asterisk-form (`*`) are refused (RFC 9112 section 3.2).
fn target_is_origin_form(request: &Parts) -> bool {
    let uri = &request.uri;
    uri.scheme().is_none() && uri.authority().is_none() && uri.path().starts_with('/')
}

/// N2.1: `Via`, `Forwarded` or any `X-Forwarded-*` header shows a proxy passed the request on.
fn has_proxy_sign(headers: &HeaderMap) -> bool {
    headers.keys().any(|name| {
        name == header::VIA
            || name == header::FORWARDED
            || name.as_str().starts_with("x-forwarded-")
    })
}

/// F8: an `Upgrade` (WebSocket and the rest) or a request for a service worker script.
fn has_upgrade_or_worker(headers: &HeaderMap) -> bool {
    headers.contains_key(header::UPGRADE) || headers.contains_key("service-worker")
}

/// The one refusal: status 403, the English `request-refused` text, the four security headers,
/// and `Connection: close`. Its bytes never depend on the request, apart from the HTTP library's
/// `Date` header and the version in the status line, which follows the request's (RFC 9112
/// section 2.3).
///
/// `Connection: close` is the project's own choice: without it hyper sends the header only when
/// the request asked for it (an HTTP/1.0 request never does), so refusals would differ by
/// request; with it every refusal carries it and ends the connection.
#[derive(Debug, Clone)]
struct Refusal {
    body: Arc<str>,
}

impl Refusal {
    fn new() -> Self {
        let message = OwnerMessage {
            id: MessageId::RequestRefused,
            args: Vec::new(),
        };
        // Every message ID has catalog text (tests/i18n.rs); the ID itself is the last resort.
        let text = render(&message).unwrap_or_else(|| message.id.as_str().to_string());
        Self { body: text.into() }
    }

    fn response(&self) -> Response {
        // A `String` body is sent as `text/plain; charset=utf-8`.
        let close = [(header::CONNECTION, HeaderValue::from_static("close"))];
        (StatusCode::FORBIDDEN, close, self.body.to_string()).into_response()
    }
}

/// The state of the guard layer.
#[derive(Debug, Clone)]
pub struct Guard {
    launch: Arc<Launch>,
    refusal: Refusal,
}

impl Guard {
    pub fn new(address: SocketAddrV4) -> Self {
        Self {
            launch: Arc::new(Launch::new(address)),
            refusal: Refusal::new(),
        }
    }
}

/// The layer function: refuse or pass on, then set the security headers on whatever answers.
pub async fn guard(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let mut response = if guard.launch.admits(&parts) {
        next.run(Request::from_parts(parts, body)).await
    } else {
        guard.refusal.response()
    };
    headers::apply(response.headers_mut());
    response
}
