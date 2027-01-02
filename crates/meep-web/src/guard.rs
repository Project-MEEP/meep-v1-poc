//! The request checks in front of every route (spec 002 T114 part; FR-021, FR-052, SEC-05, D203;
//! SHELL work order F5 to F8, N2.1). A request is answered only when every check holds; otherwise
//! it gets the one refusal, which is the same bytes whatever the cause.
//!
//! The checks of the request head are pure functions and come first. A change (any method but GET
//! and HEAD) must also carry the form token, which stands in its body. So the guard reads the body
//! itself, within `MAX_FORM_BYTES` and `FORM_READ_TIMEOUT`, and hands the page the bytes it has
//! checked. No page asks for the check and no page can leave it out: a body that reaches a page's
//! code has passed it. No request value is logged or echoed. With an admitted request the page gets the
//! session's form token for its own forms (`session::FormToken`) and the key that turns them on
//! (`page_check::PageCheck`): every such request brought the cookie.
//!
//! One address is exempt from some of the checks, the launch address (FOUND-11, SEC-08): it is where
//! the launch file, a page opened from a file in a browser without a cookie, asks for the proof that
//! it reached Meep and then brings its launch token. The guard answers it itself and passes nothing
//! on, so the exemption can reach no page.

use crate::headers;
use crate::i18n::render;
use crate::launch::{Exchange, page_that_moves_on};
use crate::page_check::PageCheck;
use crate::session::Session;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Request, State};
use axum::http::header::AsHeaderName;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use meep_core::messages::{MessageId, OwnerMessage};
use std::net::SocketAddrV4;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::time::timeout;

/// The most bytes the body of a change may have. Meep's forms hold a few short fields. A starting
/// value: a page that needs more is a decision of its own, taken here and not in the page.
pub const MAX_FORM_BYTES: usize = 16 * 1024;

/// How long a change has to deliver its whole body, counted from the end of its head. It is a
/// deadline, not a pause between bytes, so a client that sends one byte at a time is cut off too.
pub const FORM_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// The media type of a plain HTML form, the only one the launch address takes.
const FORM_MEDIA_TYPE: &[u8] = b"application/x-www-form-urlencoded";

/// What a request must match for this launch. Built once from the bound address and the launch's
/// secrets.
#[derive(Debug)]
pub struct Launch {
    /// `<ip>:<port>` of this launch, the only accepted `Host`.
    host: String,
    /// `http://<ip>:<port>`, the only accepted `Origin`.
    origin: String,
    session: Session,
    page_check: PageCheck,
    exchange: crate::launch::Current,
    /// Whether the server is about to give up the port (`Guard::refuse_then_free`).
    closing: AtomicBool,
}

/// What a request gets that passed every check.
enum Admitted {
    /// A page, which is handed this body.
    Page(Body),
    /// The session: the request brought the valid launch token, which is now used up.
    Session,
    /// The proof that this is Meep, for the number the launch file sent (SEC-08).
    Proof(String),
}

/// Where a request may come from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sender {
    /// One of Meep's own pages, or the owner's own click or typing.
    Page,
    /// Those, or the launch file: a page opened from a file has the origin `null` and is cross-site.
    LaunchFile,
}

impl Launch {
    pub fn new(address: SocketAddrV4, session: Session, exchange: Arc<Exchange>) -> Self {
        let host = address.to_string();
        let origin = ["http://", &host].concat();
        let page_check = PageCheck::new(session.page_key(), &host);
        Self {
            host,
            origin,
            session,
            page_check,
            exchange: crate::launch::Current::first(exchange),
            closing: AtomicBool::new(false),
        }
    }

    /// What the request gets, and `None` for the one refusal. The checks that hold at every address
    /// come first, before it is even known which address was asked for.
    ///
    /// Whether Meep closes is asked last, when the whole request is there.
    async fn admitted(&self, request: &Parts, body: Body) -> Option<Admitted> {
        if !self.any_address_admits(request) {
            return None;
        }
        let exchange = self.exchange.get();
        let admitted = if exchange.is_at(&request.uri) {
            self.launch_form(request, body, &exchange).await
        } else {
            self.admitted_body(request, body).await.map(Admitted::Page)
        };
        admitted.filter(|_| !self.closing.load(Ordering::Acquire))
    }

    /// The two forms of the launch file, and nothing else: the exchange (FR-052, FOUND-11), a POST
    /// with the valid launch token, and the start-up check (SEC-08), a POST with a number. Only here is
    /// there no cookie, no random part of the session's and no form token to ask for, because a browser
    /// has none of them before the exchange, and only here may a request come from the launch file.
    /// The token is looked at, and used up, only after everything else holds. The check uses nothing
    /// up, and it is answered only while the token waits.
    ///
    /// So a request with the right address and head waits for its body, up to `FORM_READ_TIMEOUT`,
    /// where a wrong address is refused at once. That confirms the address to someone who already
    /// has all of it. It is the same wait when the token has ended: a look at the token before the
    /// body would refuse sooner then, and so tell that the token was used or is too old.
    async fn launch_form(
        &self,
        request: &Parts,
        body: Body,
        exchange: &Exchange,
    ) -> Option<Admitted> {
        let headers = &request.headers;
        let head_ok = request.method == Method::POST
            && self.fetch_metadata_allows(&request.method, headers, Sender::LaunchFile)
            && is_plain_form(headers);
        if !head_ok {
            return None;
        }
        let sent = read_form(body).await?;
        if exchange.takes(&sent) {
            return Some(Admitted::Session);
        }
        let proof = exchange.proof_for(&sent, &self.host);
        proof.map(Admitted::Proof)
    }

    /// The body to hand to the page when every check holds, and `None` for the one refusal. A GET
    /// or HEAD gets an empty body whatever it sent: it carries no form token, so nothing in its
    /// body was checked.
    async fn admitted_body(&self, request: &Parts, body: Body) -> Option<Body> {
        if !self.head_admits(request) {
            return None;
        }
        if !changes_state(&request.method) {
            return Some(Body::empty());
        }
        let form = read_form(body).await?;
        self.session.has_form_token(&form).then(|| Body::from(form))
    }

    /// The checks of the request head that hold at every address, the launch address too.
    ///
    /// `Expect` is refused because of `100-continue`: the HTTP library answers it with
    /// `100 Continue` as soon as the guard reads the body, so a refusal after that would differ from
    /// a refusal of the head and show that the path and the cookie were right, or that the launch
    /// address was. A page's script cannot set the header (Fetch, forbidden request headers).
    fn any_address_admits(&self, request: &Parts) -> bool {
        let headers = &request.headers;
        self.host_is_exact(headers)
            && target_is_origin_form(request)
            && !has_proxy_sign(headers)
            && !has_upgrade_or_worker(headers)
            && !headers.contains_key(header::EXPECT)
    }

    /// The checks of the request head that a page's address adds.
    fn head_admits(&self, request: &Parts) -> bool {
        let headers = &request.headers;
        self.fetch_metadata_allows(&request.method, headers, Sender::Page)
            && self.session.owns_path(request.uri.path())
            && self.session.has_cookie(headers)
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
    /// GET and HEAD) without `Sec-Fetch-Site` must carry the exact `Origin`. At the launch address
    /// `cross-site` and the origin `null` count as well; every other foreign value stays refused.
    ///
    /// What this does not prove (independent security review of S1, 2026-12-13, L1): a GET or
    /// HEAD with neither header passes, and a state-changing request with `Sec-Fetch-Site: none`
    /// and no `Origin` passes. A browser sends `none` only for a request the user started, but a
    /// local program can send any header. So `none` is never proof of a user-made change: the form
    /// token (`admitted_body`) is what a state-changing request must also carry.
    fn fetch_metadata_allows(&self, method: &Method, headers: &HeaderMap, from: Sender) -> bool {
        let from_file = from == Sender::LaunchFile;
        let site = match optional_value(headers, "sec-fetch-site") {
            Ok(site) => site,
            Err(Repeated) => return false,
        };
        let origin = match optional_value(headers, &header::ORIGIN) {
            Ok(origin) => origin,
            Err(Repeated) => return false,
        };
        let site_ok = site
            .is_none_or(|s| s == "same-origin" || s == "none" || (from_file && s == "cross-site"));
        let origin_known = origin
            .is_some_and(|o| o.as_bytes() == self.origin.as_bytes() || (from_file && o == "null"));
        let origin_ok = origin.is_none() || origin_known;
        let change_ok = !changes_state(method) || site.is_some() || origin_known;
        site_ok && origin_ok && change_ok
    }
}

/// Every method but GET and HEAD counts as a change.
fn changes_state(method: &Method) -> bool {
    !(method == Method::GET || method == Method::HEAD)
}

/// Exactly one `Content-Type`, and it is a plain form's. Its parameters are not compared: a script's
/// form says `;charset=UTF-8` and a form element's does not, and both are the same form. Names of
/// media types ignore case (RFC 9110 section 8.3.1).
fn is_plain_form(headers: &HeaderMap) -> bool {
    only_value(headers, header::CONTENT_TYPE)
        .and_then(|value| value.as_bytes().split(|byte| *byte == b';').next())
        .is_some_and(|kind| kind.trim_ascii().eq_ignore_ascii_case(FORM_MEDIA_TYPE))
}

/// The whole body of a change; `None` when it is larger than `MAX_FORM_BYTES`, takes longer than
/// `FORM_READ_TIMEOUT` or breaks off.
async fn read_form(body: Body) -> Option<Bytes> {
    let reading = to_bytes(body, MAX_FORM_BYTES);
    timeout(FORM_READ_TIMEOUT, reading).await.ok()?.ok()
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
    pub(crate) fn current(&self) -> crate::launch::Current {
        self.launch.exchange.clone()
    }

    /// For the server that gives up its `port`: refuses every request from now on, and only then frees the port. A
    /// program that takes the port gets what the owner's browser sends there: the cookie, the address and a page's
    /// question. Over a connection that it has held open since before, it could have Meep answer the question, or
    /// give it a page with the key of the proofs (010:FR-040). So every request that is not admitted by now is
    /// refused; one that was still gets its answer.
    pub(crate) fn refuse_then_free<Port>(&self, port: Port) {
        self.launch.closing.store(true, Ordering::Release);
        drop(port);
    }

    pub fn new(address: SocketAddrV4, session: Session, exchange: Arc<Exchange>) -> Self {
        Self {
            launch: Arc::new(Launch::new(address, session, exchange)),
            refusal: Refusal::new(),
        }
    }
}

/// The layer function: refuse, answer the launch file or pass on, then set the security headers on
/// whatever answers. A valid proof, and no other answer, then gets the one CORS header (SEC-08).
pub async fn guard(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let admitted = guard.launch.admitted(&parts, body).await;
    let is_proof = matches!(admitted, Some(Admitted::Proof(_)));
    let mut response = match admitted {
        Some(Admitted::Page(checked)) => {
            let mut request = Request::from_parts(parts, checked);
            let form_token = guard.launch.session.form_token();
            request.extensions_mut().insert(form_token);
            let page_check = guard.launch.page_check.clone();
            request.extensions_mut().insert(page_check);
            next.run(request).await
        }
        Some(Admitted::Session) => page_that_moves_on(&guard.launch.session),
        // A `String` body is sent as `text/plain; charset=utf-8`.
        Some(Admitted::Proof(proof)) => proof.into_response(),
        None => guard.refusal.response(),
    };
    headers::apply(response.headers_mut());
    if is_proof {
        headers::let_the_launch_file_read(response.headers_mut());
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_origin_form(target: &str) -> bool {
        let request = axum::http::Request::builder().uri(target);
        target_is_origin_form(&request.body(()).unwrap().into_parts().0)
    }

    /// Beside the server tests of the same rule: `*` and an authority have no path under the
    /// random part, so there the path check would refuse them even without this rule.
    #[test]
    fn only_an_origin_form_target_passes() {
        assert!(is_origin_form("/a/page?x=1"));
        assert!(!is_origin_form("*"), "asterisk-form");
        assert!(!is_origin_form("127.0.0.1:80"), "authority-form");
        assert!(!is_origin_form("http://127.0.0.1:80/a"), "absolute-form");
    }

    /// 010:FR-040, SEC-08 (break: the two steps of `refuse_then_free` swapped). Over a socket the moment between
    /// them is too short to be met, so here the port itself looks at the guard when it goes.
    #[test]
    fn the_guard_refuses_before_the_port_is_free() {
        struct Port<'a> {
            guard: &'a Guard,
            refused_when_freed: &'a AtomicBool,
        }
        impl Drop for Port<'_> {
            fn drop(&mut self) {
                let refuses = self.guard.launch.closing.load(Ordering::Acquire);
                self.refused_when_freed.store(refuses, Ordering::Release);
            }
        }
        let (exchange, _pass) = Exchange::begin().unwrap();
        let address = "127.0.0.1:12345".parse().unwrap();
        let guard = Guard::new(address, Session::generate().unwrap(), exchange.into());
        let refused_when_freed = AtomicBool::new(false);
        guard.refuse_then_free(Port {
            guard: &guard,
            refused_when_freed: &refused_when_freed,
        });
        assert!(refused_when_freed.load(Ordering::Acquire));
    }

    // SEC-08 point 7. Hold the exchange as admitted() does before the body
    // arrives. A replacement during that read cannot answer the old path.
    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn a_form_stays_with_the_exchange_its_head_met() {
        use crate::launch::testing::carried;
        let (old, pass) = Exchange::begin().unwrap();
        let launch = Launch::new(
            "127.0.0.1:12345".parse().unwrap(),
            Session::generate().unwrap(),
            old.into(),
        );
        let head = |path: &str| {
            axum::http::Request::post(path)
                .header(header::HOST, &launch.host)
                .header(header::ORIGIN, "null")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(())
                .unwrap()
                .into_parts()
                .0
        };
        let request = head(&carried(&pass).path);
        let snapshot = launch.exchange.get();
        assert!(snapshot.is_at(&request.uri));
        snapshot.retire();
        let fresh = carried(&launch.exchange.renew().unwrap().unwrap());
        let form = || Body::from(format!("token={}", fresh.token));
        let proof = || Body::from("number=00000000000000000000000000000000");
        assert!(
            launch
                .launch_form(&request, proof(), &snapshot)
                .await
                .is_none()
        );
        assert!(
            launch
                .launch_form(&request, form(), &snapshot)
                .await
                .is_none()
        );
        let valid = head(&fresh.path);
        assert!(matches!(
            launch.admitted(&valid, proof()).await,
            Some(Admitted::Proof(_))
        ));
        assert!(matches!(
            launch.admitted(&valid, form()).await,
            Some(Admitted::Session)
        ));
    }
}
