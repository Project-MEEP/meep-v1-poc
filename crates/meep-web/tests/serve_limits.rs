//! The serve limits (#243, review item I7, F4): a cap on simultaneous connections together with a
//! time limit for reading a request's head, one request per connection, and a limit on the life
//! of a whole connection. Slow, idle or never-reading connections must not keep the owner's
//! browser out for ever. Short times are handed in so that the tests are quick; the cap is the
//! standard one. No test sleeps as proof: each waits for the event (the server closing a
//! connection, a reply arriving) under a generous guard that only fails a broken server.
//!
//! macOS is left out because Meep does not bind there (D203, Q7; `binding.rs`).
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap, expect and panic in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use axum::Router;
use axum::routing::get;
use meep_web::server::{CONNECTION_TIME_LIMIT, HEADER_READ_TIMEOUT, Limits, MAX_CONNECTIONS};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use support::{Ask, DUMMY_BODY, Meep, launch_pages_with, launch_with};
use tokio::net::TcpStream;
use tokio::sync::watch;

/// The header timeout the tests hand in: long enough to be no race on a slow runner, short enough
/// to keep each test under a second or two.
const SHORT: Duration = Duration::from_millis(600);

/// Only a broken server reaches this: the longest any test waits for an event.
const GUARD: Duration = Duration::from_secs(20);

/// The standard cap, as a literal: a change to `MAX_CONNECTIONS` must show here (and in
/// `the_standard_limits_are_the_agreed_numbers`), not pass by following the constant.
const CAP: usize = 64;

fn short_limits() -> Limits {
    Limits {
        header_read_timeout: SHORT,
        ..Limits::STANDARD
    }
}

async fn server() -> Meep {
    launch_with(&mut HashSet::new(), short_limits()).await
}

/// The accepted GET of `page`, which leaves the end of the connection to the server.
fn get_page(meep: &Meep, page: &str) -> Vec<u8> {
    Ask {
        target: meep.target(page),
        close: false,
        ..meep.ask("GET")
    }
    .raw()
}

/// Waits until the server ends `stream` (end of stream or reset) and returns what it sent first.
async fn until_closed(stream: &TcpStream) -> Vec<u8> {
    let mut received = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if stream.readable().await.is_err() {
            return received;
        }
        match stream.try_read(&mut chunk) {
            Ok(0) => return received,
            Ok(n) => received.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(_) => return received,
        }
    }
}

/// `until_closed` under the guard; a server that never closes fails the test here. Returns what
/// the server sent before it closed.
async fn assert_closed(stream: &TcpStream, what: &str) -> Vec<u8> {
    tokio::time::timeout(GUARD, until_closed(stream))
        .await
        .unwrap_or_else(|_| panic!("{what}: the server did not close the connection"))
}

/// Writes all of `bytes`; false when the connection no longer takes them.
async fn write_all(stream: &TcpStream, bytes: &[u8]) -> bool {
    let mut sent = 0;
    while sent < bytes.len() {
        if stream.writable().await.is_err() {
            return false;
        }
        match stream.try_write(&bytes[sent..]) {
            Ok(n) => sent += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(_) => return false,
        }
    }
    true
}

/// The chosen defaults (not measured), as literals, and `serve` runs on them.
#[test]
fn the_standard_limits_are_the_agreed_numbers() {
    assert_eq!(MAX_CONNECTIONS, 64);
    assert_eq!(HEADER_READ_TIMEOUT, Duration::from_secs(10));
    assert_eq!(CONNECTION_TIME_LIMIT, Duration::from_secs(30));
    assert_eq!(Limits::STANDARD.max_connections, 64);
    assert_eq!(
        Limits::STANDARD.header_read_timeout,
        Duration::from_secs(10)
    );
    assert_eq!(
        Limits::STANDARD.connection_time_limit,
        Duration::from_secs(30)
    );
    assert_eq!(Limits::default(), Limits::STANDARD);
    // `serve` is the one entry the program uses; it must pass the standard limits on.
    let source = include_str!("../src/server.rs");
    assert!(
        source.contains("serve_with(listener, router, Limits::STANDARD).await"),
        "serve does not run on Limits::STANDARD"
    );
    // A start serves through `Server`, which can be ended.
    assert!(
        source.contains("serve_until(listener, router, Limits::STANDARD, stopped)"),
        "a start does not serve on Limits::STANDARD"
    );
}

/// A client that connects and never sends a byte is cut off after the header limit, with no
/// reply at all.
#[tokio::test]
async fn a_silent_connection_is_closed_after_the_header_limit() {
    let meep = server().await;
    let stream = TcpStream::connect(meep.address).await.unwrap();
    let received = assert_closed(&stream, "silent client").await;
    assert!(received.is_empty(), "answered: {received:?}");
}

/// A client that sends its head one byte at a time, never finishing it, is cut off too, with no
/// reply: the limit is a deadline for the whole head, not a pause between bytes. Each byte comes
/// sooner than the limit, so only a deadline for the whole head ends this connection.
#[tokio::test]
async fn a_head_sent_byte_by_byte_is_cut_off() {
    let meep = server().await;
    let stream = TcpStream::connect(meep.address).await.unwrap();
    let mut pending = get_page(&meep, "");
    // Without the empty line that ends it, the accepted head goes on in one more header.
    pending.truncate(pending.len() - 2);
    pending.extend(b"X-Slow: ");
    pending.extend(std::iter::repeat_n(b'a', 100_000));
    let read_done = AtomicBool::new(false);
    let drip = async {
        // The pace of the drip (one byte per tick) is the client's behaviour, not a proof.
        let mut tick = tokio::time::interval(SHORT / 12);
        for byte in pending {
            tick.tick().await;
            if read_done.load(Ordering::SeqCst) {
                return;
            }
            if !write_all(&stream, &[byte]).await {
                return; // the server closed: the write failed
            }
        }
    };
    let watch = async {
        let received = assert_closed(&stream, "byte-by-byte client").await;
        read_done.store(true, Ordering::SeqCst);
        received
    };
    // Both run to their end: the drip stops when the read has finished (or a write fails), and
    // the read is finished under its guard even if the drip ends first.
    let (_, received) = tokio::join!(drip, watch);
    assert!(received.is_empty(), "answered: {received:?}");
}

/// One request per connection: after the answer the connection is closed, and a second request
/// on it (a cheap request every few seconds would keep a kept-alive connection for ever) is not
/// answered.
#[tokio::test]
async fn a_second_request_on_the_same_connection_is_not_answered() {
    let meep = server().await;
    let stream = TcpStream::connect(meep.address).await.unwrap();
    let raw = get_page(&meep, "");
    assert!(write_all(&stream, &raw).await);
    // Read the first answer up to its body (not to the close: a kept-alive connection would be
    // closed by the header limit, and the test would pass without the mend).
    let mut first = Vec::new();
    let mut chunk = [0u8; 1024];
    tokio::time::timeout(GUARD, async {
        while !String::from_utf8_lossy(&first).contains(DUMMY_BODY) {
            stream.readable().await.unwrap();
            match stream.try_read(&mut chunk) {
                Ok(0) => panic!("closed before the answer"),
                Ok(n) => first.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => panic!("read: {e}"),
            }
        }
    })
    .await
    .expect("the answer to a good request");
    assert!(String::from_utf8_lossy(&first).starts_with("HTTP/1.1 200"));
    // A second request on the same connection gets no answer: the connection is closed.
    let _ = write_all(&stream, &raw).await;
    let second = assert_closed(&stream, "after the second request").await;
    assert!(second.is_empty(), "answered again: {second:?}");
}

/// Counts the requests being served in a handler (the gate route below), so that a test can ask
/// "how many are being served right now" at the moment another request reaches its route. The
/// count falls when the handler's future is dropped, which happens when its connection ends and
/// before the connection's slot is given back.
struct Serving(Arc<watch::Sender<usize>>);

impl Serving {
    fn enter(count: &Arc<watch::Sender<usize>>) -> Self {
        count.send_modify(|n| *n += 1);
        Self(Arc::clone(count))
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        self.0.send_modify(|n| *n -= 1);
    }
}

/// A client that asks for something huge and never reads it keeps the write pending, which hyper
/// does not time. With one slot, that connection holds it until the connection limit ends it;
/// then a good request is answered. Without the connection limit it would wait for ever. The
/// route that was asked for was really reached, and the slot stayed taken for the whole limit.
///
/// The clock starts just before the connect and stops when the second request reaches its route
/// on the server (not when the reply is read), so it also counts the connect, the delivery of the
/// second request and the scheduler. A slot ended early (a system that took the whole answer into
/// its buffers) could hide only behind delays that add up to the limit.
///
/// Not on Windows: there the system took all 256 MiB at once (seen in CI on 2026-12-27, the slot was free after
/// 70 ms), so an unread answer of this kind holds no slot. That the limit ends a connection there too is shown by
/// `connections_beyond_the_cap_wait`, whose holders are never answered.
#[tokio::test]
#[cfg_attr(
    windows,
    ignore = "Windows takes the whole unread answer into its buffers"
)]
async fn a_connection_that_never_reads_its_answer_is_cut_off() {
    const LIMIT: Duration = Duration::from_secs(1);
    let limits = Limits {
        max_connections: 1,
        header_read_timeout: SHORT,
        connection_time_limit: LIMIT,
    };
    let reached = Arc::new(AtomicBool::new(false));
    let arrived: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&reached);
    let arrival = Arc::clone(&arrived);
    // 256 MiB of zeros (pages the system gives lazily): far more than the socket buffers of both
    // sides hold, so the write cannot finish unread. If a system does take it whole, the connection
    // ends at once and the elapsed-time check below fails loudly instead of the test passing for nothing.
    let router = Router::new()
        .route(
            "/",
            get(move || {
                *arrival.lock().unwrap() = Some(Instant::now());
                async { DUMMY_BODY }
            }),
        )
        .route(
            "/huge",
            get(move || {
                seen.store(true, Ordering::SeqCst);
                async { vec![0u8; 256 << 20] }
            }),
        );
    let meep = launch_pages_with(&mut HashSet::new(), router, limits).await;

    let started = Instant::now();
    let never_reads = TcpStream::connect(meep.address).await.unwrap();
    assert!(write_all(&never_reads, &get_page(&meep, "huge")).await);

    let reply = tokio::time::timeout(GUARD, meep.send(&meep.ask("GET")))
        .await
        .expect("a good request is answered once the connection limit ends the first");
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.body_text(), DUMMY_BODY);
    assert!(
        reached.load(Ordering::SeqCst),
        "the huge route was not reached"
    );
    let arrived = arrived
        .lock()
        .unwrap()
        .expect("the second request's route was reached");
    let waited = arrived.duration_since(started);
    assert!(
        waited >= LIMIT,
        "reached after {waited:?}: the slot did not stay taken for the connection limit"
    );
    drop(never_reads);
}

/// With all 64 slots held by requests that are being served, a 65th request is not served until
/// a slot is free. The 64 are held by a gate route that never answers (a
/// short connection limit ends them in the end, so that the 65th can be served at all), the test
/// waits until all 64 are inside the gate, then sends the 65th, and the 65th's own route records
/// how many are inside the gate when it is reached. With the cap that is at most 63, because a
/// slot is given back only after its connection, and the gate with it, has ended. Without the cap
/// the 65th is reached at once and finds all 64. The test sees the order, not its cause: a stall
/// of about the connection limit between the 64th and the 65th could let a holder end by itself,
/// and all 64 have to reach the gate within that limit.
#[tokio::test]
async fn connections_beyond_the_cap_wait() {
    let limits = Limits {
        connection_time_limit: Duration::from_secs(3),
        ..Limits::STANDARD
    };
    let (count, mut inside) = watch::channel(0usize);
    let count = Arc::new(count);
    let at_arrival = Arc::new(AtomicUsize::new(usize::MAX));
    let (gate_count, arrival_count, recorded) = (
        Arc::clone(&count),
        Arc::clone(&count),
        Arc::clone(&at_arrival),
    );
    let router = Router::new()
        .route(
            "/gate",
            get(move || {
                let serving = Serving::enter(&gate_count);
                async move {
                    let _serving = serving;
                    std::future::pending::<&'static str>().await
                }
            }),
        )
        .route(
            "/",
            get(move || {
                recorded.store(*arrival_count.borrow(), Ordering::SeqCst);
                async { DUMMY_BODY }
            }),
        );
    let meep = launch_pages_with(&mut HashSet::new(), router, limits).await;

    let mut holders = Vec::with_capacity(CAP);
    let gate = get_page(&meep, "gate");
    for _ in 0..CAP {
        let holder = TcpStream::connect(meep.address).await.unwrap();
        assert!(write_all(&holder, &gate).await);
        holders.push(holder);
    }
    tokio::time::timeout(GUARD, inside.wait_for(|n| *n >= CAP))
        .await
        .expect("all 64 holders reach the gate")
        .unwrap();

    let reply = tokio::time::timeout(GUARD, meep.send(&meep.ask("GET")))
        .await
        .expect("the 65th request is answered once a slot is free");
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.body_text(), DUMMY_BODY);
    let found = at_arrival.load(Ordering::SeqCst);
    assert!(
        found < CAP,
        "the 65th request found {found} requests being served: it was not held back by the cap"
    );
}

/// A server whose slots were all taken by silent connections answers again after they time out.
#[tokio::test]
async fn a_full_server_answers_again_after_the_limit() {
    let meep = server().await;
    let mut holders = Vec::with_capacity(CAP);
    for _ in 0..CAP {
        holders.push(TcpStream::connect(meep.address).await.unwrap());
    }
    for holder in &holders {
        assert_closed(holder, "holder").await;
    }
    let reply = tokio::time::timeout(GUARD, meep.send(&meep.ask("GET")))
        .await
        .expect("an answer after the holders are gone");
    assert_eq!(reply.status, 200, "{reply:?}");
}
