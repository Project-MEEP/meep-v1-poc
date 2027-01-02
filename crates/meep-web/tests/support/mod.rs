//! Shared set-up for the server tests (spec 002 T109, T110, T147; D203). Every server here is
//! created directly by the test: a fresh address from `bind_fresh` (the system's random source), the
//! guarded router with dummy routes, and raw HTTP/1.x over a real socket. Raw requests are needed
//! because a missing or repeated `Host`, HTTP/1.0, an absolute-form target and an HTTP/2 preface
//! cannot be sent through tower `oneshot` (and `tower` is not a dependency).
//!
//! A test starts from a request that is accepted, with this launch's random part, cookie and form
//! token (`Meep::ask`), and changes the one thing it is about, so a refusal has one possible cause.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

pub mod browser;
pub mod log_pages;
pub mod store_pages;

use axum::Router;
use axum::http::header;
use axum::routing::get;
use meep_web::address::bind_fresh;
use meep_web::launch::testing::{Carried, begin_with_clock, carried};
use meep_web::launch::{Exchange, LaunchPass, TokenEnd};
use meep_web::launch_page::testing::page_for;
use meep_web::server::testing::serve_with;
use meep_web::server::{Guarded, Limits, guarded, serve};
use meep_web::session::testing::{SignedIn, signed_in};
use meep_web::session::{FORM_TOKEN_FIELD, Session};
use std::collections::HashSet;
use std::io::{Error, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;

/// The body of every dummy route, so a test can tell Meep's answer from anyone else's.
pub const DUMMY_BODY: &str = "meep-dummy-route";

/// The dummy routes: GET and POST on `/`, and `/weak`, which tries to send weaker cache headers
/// and a CORS header so the test can show the outer layer overrides them. Anything else is the
/// router's own 404.
pub fn dummy_routes() -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { DUMMY_BODY }).post(|| async { DUMMY_BODY }),
        )
        .route(
            "/weak",
            get(|| async {
                (
                    [
                        (header::CACHE_CONTROL, "max-age=3600"),
                        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
                        (header::REFERRER_POLICY, "unsafe-url"),
                    ],
                    DUMMY_BODY,
                )
            }),
        )
}

/// One running Meep, what its launch file carries, that file's page, and what the owner's browser
/// holds after sign-in.
#[derive(Clone)]
pub struct Meep {
    pub address: SocketAddrV4,
    pub file: Carried,
    pub page: String,
    pub browser: SignedIn,
    /// The exchange that the guard answers with, for a test that ends it from outside.
    pub exchange: Arc<Exchange>,
}

/// Binds a fresh address and serves the guarded dummy routes on it.
pub async fn launch(used: &mut HashSet<Ipv4Addr>) -> Meep {
    launch_pages(used, dummy_routes()).await
}

/// The same with the test's own pages.
pub async fn launch_pages(used: &mut HashSet<Ipv4Addr>, pages: Router) -> Meep {
    let (listener, router, meep) = ready(used, pages).await;
    tokio::spawn(serve(listener, router));
    meep
}

/// The same as `launch`, with the clock that the launch token lives by.
pub async fn launch_at(
    used: &mut HashSet<Ipv4Addr>,
    clock: impl Fn() -> Instant + Send + Sync + 'static,
) -> Meep {
    let begun = begin_with_clock(clock).expect("the system source works");
    let (listener, router, meep) = ready_with(used, dummy_routes(), begun).await;
    tokio::spawn(serve(listener, router));
    meep
}

/// Like `launch`, with the serve limits handed in (a test passes a short header timeout).
pub async fn launch_with(used: &mut HashSet<Ipv4Addr>, limits: Limits) -> Meep {
    launch_pages_with(used, dummy_routes(), limits).await
}

/// The same with the test's own pages.
pub async fn launch_pages_with(
    used: &mut HashSet<Ipv4Addr>,
    pages: Router,
    limits: Limits,
) -> Meep {
    let (listener, router, meep) = ready(used, pages).await;
    tokio::spawn(serve_with(listener, router, limits));
    meep
}

/// A fresh address, the guarded pages for it and what the owner's browser holds: all that a launch
/// needs before it serves.
async fn ready(used: &mut HashSet<Ipv4Addr>, pages: Router) -> (TcpListener, Guarded, Meep) {
    let begun = Exchange::begin().expect("the system source works");
    ready_with(used, pages, begun).await
}

/// The same with a launch that has begun.
async fn ready_with(
    used: &mut HashSet<Ipv4Addr>,
    pages: Router,
    (exchange, pass): (Exchange, LaunchPass),
) -> (TcpListener, Guarded, Meep) {
    let (listener, address) = bind_fresh(used).await.expect("a fresh address");
    let session = Session::generate().expect("the system source works");
    let exchange = Arc::new(exchange);
    let meep = Meep {
        address,
        file: carried(&pass),
        page: page_for(pass, address),
        browser: signed_in(&session),
        exchange: Arc::clone(&exchange),
    };
    let router = guarded(pages, address, session, exchange);
    (listener, router, meep)
}

impl Meep {
    /// The address of `page` (without a slash before it) under this launch's random part.
    pub fn target(&self, page: &str) -> String {
        format!("{}{page}", self.browser.address_prefix)
    }

    /// `<name>=<value>` of the cookie, as a browser sends it back.
    pub fn cookie(&self) -> String {
        let pair = self.browser.set_cookie.split(';').next();
        pair.expect("a cookie").to_string()
    }

    /// The form field with this launch's form token.
    pub fn token_field(&self) -> String {
        format!("{FORM_TOKEN_FIELD}={}", self.browser.form_token)
    }

    /// A request that is accepted: this launch's `Host`, random part and cookie, and for a change
    /// the exact `Origin` and a form with the form token.
    pub fn ask(&self, method: &str) -> Ask {
        let changes = method != "GET" && method != "HEAD";
        Ask {
            method: method.to_string(),
            target: self.target(""),
            host: Some(self.address.to_string()),
            cookies: vec![self.cookie().into_bytes()],
            lines: if changes {
                vec![format!("Origin: {}", origin(self.address))]
            } else {
                Vec::new()
            },
            body: if changes {
                self.token_field()
            } else {
                String::new()
            },
            content_type: Some("application/x-www-form-urlencoded"),
            chunked: false,
            close: true,
        }
    }

    /// The exchange as Chrome and Edge send it from the launch file (SEC-08, "Evidence"): a POST form
    /// with the launch token and no cookie.
    pub fn sign_in(&self) -> Ask {
        Ask {
            method: "POST".to_string(),
            target: self.file.path.clone(),
            host: Some(self.address.to_string()),
            cookies: Vec::new(),
            lines: [
                "Origin: null",
                "Sec-Fetch-Site: cross-site",
                "Sec-Fetch-Mode: navigate",
                "Sec-Fetch-Dest: document",
                "Upgrade-Insecure-Requests: 1",
            ]
            .map(str::to_string)
            .to_vec(),
            body: format!("token={}", self.file.token),
            content_type: Some("application/x-www-form-urlencoded"),
            chunked: false,
            close: true,
        }
    }

    /// The start-up check as Chrome and Edge send it from the launch file (SEC-08, "Evidence"): a POST
    /// form with a number, sent by a script, and no cookie.
    pub fn check(&self, number: &str) -> Ask {
        Ask {
            lines: [
                "Origin: null",
                "Sec-Fetch-Site: cross-site",
                "Sec-Fetch-Mode: cors",
                "Sec-Fetch-Dest: empty",
            ]
            .map(str::to_string)
            .to_vec(),
            body: format!("number={number}"),
            ..self.sign_in()
        }
    }

    pub async fn send(&self, ask: &Ask) -> Reply {
        send(self.address, ask.raw()).await
    }
}

/// A request to be sent, open for a test to change.
#[derive(Clone)]
pub struct Ask {
    pub method: String,
    pub target: String,
    pub host: Option<String>,
    /// One `Cookie` line each. Bytes, because another program can plant a cookie that is not text.
    pub cookies: Vec<Vec<u8>>,
    /// Further header lines, each without its line end.
    pub lines: Vec<String>,
    /// A form; no body and no length when it is empty.
    pub body: String,
    /// The `Content-Type` sent with a body, or none.
    pub content_type: Option<&'static str>,
    /// The body goes out in two chunks, cut in its middle, instead of with a `Content-Length`.
    pub chunked: bool,
    /// The client asks for `Connection: close`. Without it, only the server can end the connection.
    pub close: bool,
}

impl Ask {
    pub fn raw(&self) -> Vec<u8> {
        let mut raw = format!("{} {} HTTP/1.1\r\n", self.method, self.target).into_bytes();
        let mut line = |parts: &[&[u8]]| {
            raw.extend(parts.concat());
            raw.extend(b"\r\n");
        };
        if let Some(host) = &self.host {
            line(&[b"Host: ", host.as_bytes()]);
        }
        for cookie in &self.cookies {
            line(&[b"Cookie: ", cookie]);
        }
        for extra in &self.lines {
            line(&[extra.as_bytes()]);
        }
        let body = self.body.as_bytes();
        if !body.is_empty() {
            if let Some(content_type) = self.content_type {
                line(&[b"Content-Type: ", content_type.as_bytes()]);
            }
            if self.chunked {
                line(&[b"Transfer-Encoding: chunked"]);
            } else {
                line(&[b"Content-Length: ", body.len().to_string().as_bytes()]);
            }
        }
        if self.close {
            line(&[b"Connection: close"]);
        }
        line(&[]);
        if self.chunked {
            let (first, second) = body.split_at(body.len() / 2);
            for chunk in [first, second, b""] {
                line(&[format!("{:x}", chunk.len()).as_bytes()]);
                line(&[chunk]);
            }
        } else {
            raw.extend(body);
        }
        raw
    }
}

pub fn with_method(ask: Ask, method: &str) -> Ask {
    Ask {
        method: method.into(),
        ..ask
    }
}

pub fn with_lines(ask: Ask, lines: &[&str]) -> Ask {
    Ask {
        lines: lines.iter().map(|line| line.to_string()).collect(),
        ..ask
    }
}

pub fn with_target(ask: Ask, target: String) -> Ask {
    Ask { target, ..ask }
}

pub fn with_cookies(ask: Ask, cookies: Vec<Vec<u8>>) -> Ask {
    Ask { cookies, ..ask }
}

pub fn with_body(ask: Ask, body: String) -> Ask {
    Ask { body, ..ask }
}

pub fn in_chunks(ask: Ask) -> Ask {
    Ask {
        chunked: true,
        ..ask
    }
}

pub fn with_line(mut ask: Ask, line: &str) -> Ask {
    ask.lines.push(line.into());
    ask
}

/// A reply read off the wire.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status_line: String,
    pub status: u16,
    /// Header names lower-cased, in the order sent.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The headers apart from `date`, which hyper adds with the current second.
    pub fn stable_headers(&self) -> Vec<(String, String)> {
        let mut headers: Vec<_> = self
            .headers
            .iter()
            .filter(|(n, _)| n != "date")
            .cloned()
            .collect();
        headers.sort();
        headers
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Sends `raw` on a new connection and reads until the server closes it (or 5 seconds pass).
/// Returns the raw bytes received; empty when the connection was refused or reset at once.
pub async fn exchange_raw(address: SocketAddr, raw: Vec<u8>) -> std::io::Result<Vec<u8>> {
    match exchange(address, raw).await? {
        (received, Some(error)) if received.is_empty() => Err(error),
        (received, _) => Ok(received),
    }
}

/// The same for a test that is also about the end of the connection: the server must close it, so
/// one that is still open after 5 seconds without a byte is a failure.
pub async fn exchange_until_closed(address: SocketAddrV4, raw: Vec<u8>) -> Vec<u8> {
    let exchanged = exchange(SocketAddr::V4(address), raw).await;
    let (received, error) = exchanged.expect("a connection to Meep");
    let still_open =
        error.is_some_and(|e| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut));
    assert!(!still_open, "the server left the connection open");
    received
}

/// The bytes received, and the error that ended the reading when it was not the server's close.
async fn exchange(address: SocketAddr, raw: Vec<u8>) -> std::io::Result<(Vec<u8>, Option<Error>)> {
    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.write_all(&raw)?;
        let mut received = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => return Ok((received, None)),
                Ok(n) => received.extend_from_slice(&chunk[..n]),
                Err(error) => return Ok((received, Some(error))),
            }
        }
    })
    .await
    .expect("the client task")
}

/// Parses an HTTP/1.x reply.
pub fn parse(raw: &[u8]) -> Reply {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a reply head");
    let head = String::from_utf8(raw[..split].to_vec()).expect("an ASCII head");
    let mut lines = head.split("\r\n");
    let status_line = lines.next().expect("a status line").to_string();
    let status = status_line
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("a status code");
    let headers = lines
        .map(|line| {
            let (name, value) = line.split_once(':').expect("a header line");
            (name.trim().to_ascii_lowercase(), value.trim().to_string())
        })
        .collect();
    Reply {
        status_line,
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

/// Sends `raw` to `address` and parses the reply.
pub async fn send(address: SocketAddrV4, raw: impl Into<Vec<u8>>) -> Reply {
    let received = exchange_raw(SocketAddr::V4(address), raw.into())
        .await
        .expect("a connection to Meep");
    parse(&received)
}

/// The accepted request to `/` of this launch, with only `extra` as its further header lines: a
/// change goes without the `Origin` that `Meep::ask` gives it, unless `extra` holds one.
pub fn request(method: &str, meep: &Meep, extra: &[&str]) -> Vec<u8> {
    request_with_host(method, meep, Some(&meep.address.to_string()), extra)
}

/// The same as `request`, with the `Host` line written by the test (or left out when `None`).
pub fn request_with_host(method: &str, meep: &Meep, host: Option<&str>, extra: &[&str]) -> Vec<u8> {
    Ask {
        host: host.map(str::to_string),
        lines: extra.iter().map(|line| line.to_string()).collect(),
        ..meep.ask(method)
    }
    .raw()
}

/// `Origin` value of this launch.
pub fn origin(address: SocketAddrV4) -> String {
    format!("http://{address}")
}

/// An answer as it came over the wire, but without the `Date` line that hyper adds to its head. What
/// follows the head stays as it is, a line that looks like a date included.
pub fn without_date(raw: &[u8]) -> String {
    let text = String::from_utf8(raw.to_vec()).expect("an answer in UTF-8");
    let (head, rest) = text.split_once("\r\n\r\n").expect("an answer's head");
    let head: Vec<&str> = head
        .split("\r\n")
        .filter(|line| !line.to_ascii_lowercase().starts_with("date:"))
        .collect();
    format!("{}\r\n\r\n{rest}", head.join("\r\n"))
}

/// The whole answer but its `Date` line; a connection that the server leaves open is a failure.
pub async fn answer(meep: &Meep, ask: &Ask) -> String {
    without_date(&exchange_until_closed(meep.address, ask.raw()).await)
}

/// The whole answer but its `Date` line, when the exchange is retired while `ask` is on its way: Meep
/// has all of it but the last byte, and gets that afterwards.
pub async fn answer_when_retired_on_its_way(meep: &Meep, ask: &Ask) -> String {
    let (asked, address) = (ask.raw(), meep.address);
    let exchange = Arc::clone(&meep.exchange);
    let received = tokio::task::spawn_blocking(move || {
        let (last, before) = asked.split_last().unwrap();
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(before).unwrap();
        assert_eq!(exchange.retire(), TokenEnd::NoExchange);
        stream.write_all(&[*last]).unwrap();
        let mut received = Vec::new();
        stream.read_to_end(&mut received).unwrap();
        received
    });
    without_date(&received.await.expect("the client task"))
}

/// The one refusal of this launch: what a wrong `Host` gets, a cause that has nothing to do with
/// the secrets. A refused HEAD has the same head and no body, so it has its own.
pub async fn the_refusal(meep: &Meep, method: &str) -> String {
    let ask = Ask {
        host: Some("localhost".into()),
        ..meep.ask(if method == "HEAD" { "HEAD" } else { "GET" })
    };
    let refusal = answer(meep, &ask).await;
    assert!(refusal.starts_with("HTTP/1.1 403 "));
    refusal
}

/// `ask` gets the one refusal, byte for byte apart from the `Date` line.
pub async fn assert_refused(meep: &Meep, ask: &Ask, what: &str) {
    let refusal = the_refusal(meep, &ask.method).await;
    assert!(
        answer(meep, ask).await == refusal,
        "{what}: not the one refusal"
    );
}

/// `secret` with its last digit changed: as near a miss as there is.
pub fn near_miss(secret: &str) -> String {
    let (start, last) = secret.split_at(secret.len() - 1);
    format!("{start}{}", if last == "0" { "1" } else { "0" })
}
