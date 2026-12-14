//! Shared set-up for the server tests (spec 002 T109, T110, T147; D203). Every server here is
//! created directly by the test: a fresh address from `bind_fresh` with a fixed source, the
//! guarded router with dummy routes, and raw HTTP/1.x over a real socket. Raw requests are needed
//! because a missing or repeated `Host`, HTTP/1.0, an absolute-form target and an HTTP/2 preface
//! cannot be sent through tower `oneshot` (and `tower` is not a dependency).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use axum::Router;
use axum::http::header;
use axum::routing::get;
use meep_web::address::bind_fresh;
use meep_web::server::{guarded, serve};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// The body of every dummy route, so a test can tell Meep's answer from anyone else's.
pub const DUMMY_BODY: &str = "meep-dummy-route";

/// A deterministic stand-in for the random source (xorshift32). The system source is wired by S2.
pub fn xorshift(mut state: u32) -> impl FnMut() -> u32 + Send {
    move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    }
}

/// A different fixed seed for every launch in one test binary.
pub fn next_seed() -> u32 {
    static SEEDS: AtomicU32 = AtomicU32::new(1);
    SEEDS
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_mul(0x9E37_79B9)
        | 1
}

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

/// Binds a fresh address and serves the guarded dummy routes on it. Returns the bound address.
pub async fn launch(used: &mut HashSet<Ipv4Addr>) -> SocketAddrV4 {
    let mut source = xorshift(next_seed());
    let (listener, address) = bind_fresh(&mut source, used)
        .await
        .expect("a fresh address");
    tokio::spawn(serve(listener, guarded(dummy_routes(), address)));
    address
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
    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.write_all(&raw)?;
        let mut received = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => received.extend_from_slice(&chunk[..n]),
                Err(e) if received.is_empty() => return Err(e),
                Err(_) => break,
            }
        }
        Ok(received)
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

/// An HTTP/1.1 request to `/` with `method`, this launch's exact `Host`, the `extra` header lines
/// (each without its line end) and `Connection: close`. A POST carries an empty body.
pub fn request(method: &str, address: SocketAddrV4, extra: &[&str]) -> String {
    let mut raw = format!("{method} / HTTP/1.1\r\nHost: {address}\r\n");
    for line in extra {
        raw.push_str(line);
        raw.push_str("\r\n");
    }
    if method == "POST" {
        raw.push_str("Content-Length: 0\r\n");
    }
    raw.push_str("Connection: close\r\n\r\n");
    raw
}

/// The same as `request`, with the `Host` line written by the test (or left out when `None`).
pub fn request_with_host(method: &str, host: Option<&str>, extra: &[&str]) -> String {
    let mut raw = format!("{method} / HTTP/1.1\r\n");
    if let Some(host) = host {
        raw.push_str(&format!("Host: {host}\r\n"));
    }
    for line in extra {
        raw.push_str(line);
        raw.push_str("\r\n");
    }
    raw.push_str("Connection: close\r\n\r\n");
    raw
}

/// `Origin` value of this launch.
pub fn origin(address: SocketAddrV4) -> String {
    format!("http://{address}")
}
