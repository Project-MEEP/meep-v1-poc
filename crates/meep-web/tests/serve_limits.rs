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

use axum::routing::get;
use meep_web::address::bind_fresh;
use meep_web::server::{
    CONNECTION_TIME_LIMIT, HEADER_READ_TIMEOUT, Limits, MAX_CONNECTIONS, guarded, serve_with,
};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};
use support::{DUMMY_BODY, dummy_routes, launch_with, request, send};
use tokio::net::TcpStream;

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

async fn server() -> SocketAddrV4 {
    launch_with(&mut HashSet::new(), short_limits()).await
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

/// The numbers the owner agreed, as literals, and `serve` runs on them.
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
}

/// A client that connects and never sends a byte is cut off after the header limit, with no
/// reply at all.
#[tokio::test]
async fn a_silent_connection_is_closed_after_the_header_limit() {
    let address = server().await;
    let stream = TcpStream::connect(address).await.unwrap();
    let received = assert_closed(&stream, "silent client").await;
    assert!(received.is_empty(), "answered: {received:?}");
}

/// A client that sends its head one byte at a time, never finishing it, is cut off too, with no
/// reply: the limit is a deadline for the whole head, not a pause between bytes. Each byte comes
/// sooner than the limit, so only a deadline for the whole head ends this connection.
#[tokio::test]
async fn a_head_sent_byte_by_byte_is_cut_off() {
    let address = server().await;
    let stream = TcpStream::connect(address).await.unwrap();
    let mut pending: Vec<u8> =
        format!("GET / HTTP/1.1\r\nHost: {address}\r\nX-Slow: ").into_bytes();
    pending.extend(std::iter::repeat_n(b'a', 100_000));
    let drip = async {
        // The pace of the drip (one byte per tick) is the client's behaviour, not a proof.
        let mut tick = tokio::time::interval(SHORT / 12);
        for byte in pending {
            tick.tick().await;
            if !write_all(&stream, &[byte]).await {
                return; // the server closed: the write failed
            }
        }
    };
    let watch = assert_closed(&stream, "byte-by-byte client");
    // Both run to their end: the drip ends when a write fails after the close, and the read
    // assertion is finished under its guard even if the drip ends first.
    let (_, received) = tokio::join!(drip, watch);
    assert!(received.is_empty(), "answered: {received:?}");
}

/// One request per connection: after the answer the connection is closed, and a second request
/// on it (a cheap request every few seconds would keep a kept-alive connection for ever) is not
/// answered.
#[tokio::test]
async fn a_second_request_on_the_same_connection_is_not_answered() {
    let address = server().await;
    let stream = TcpStream::connect(address).await.unwrap();
    let raw = request("GET", address, &[]).replace("Connection: close\r\n", "");
    assert!(write_all(&stream, raw.as_bytes()).await);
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
    let _ = write_all(&stream, raw.as_bytes()).await;
    let second = assert_closed(&stream, "after the second request").await;
    assert!(second.is_empty(), "answered again: {second:?}");
}

/// A client that asks for something big and never reads it keeps the write pending, which hyper
/// does not time. With one slot, that connection holds it until the connection limit ends it;
/// then a good request is answered. Without the connection limit it would wait for ever.
#[tokio::test]
async fn a_connection_that_never_reads_its_answer_is_cut_off() {
    let limits = Limits {
        max_connections: 1,
        header_read_timeout: SHORT,
        connection_time_limit: Duration::from_secs(1),
    };
    let (listener, address) = bind_fresh(&mut HashSet::new()).await.unwrap();
    // Far more than the socket buffers of both sides hold, so the write cannot finish unread.
    let router = dummy_routes().route("/big", get(|| async { vec![b'x'; 64 << 20] }));
    tokio::spawn(serve_with(listener, guarded(router, address), limits));

    let reader_that_never_reads = TcpStream::connect(address).await.unwrap();
    let ask = format!("GET /big HTTP/1.1\r\nHost: {address}\r\n\r\n");
    assert!(write_all(&reader_that_never_reads, ask.as_bytes()).await);

    let reply = tokio::time::timeout(GUARD, send(address, request("GET", address, &[])))
        .await
        .expect("a good request is answered once the connection limit ends the first");
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.body_text(), DUMMY_BODY);
    drop(reader_that_never_reads);
}

/// With every slot held by a silent connection, one more request waits (it is neither served nor
/// refused) until the holders time out; then it is answered. Without the cap it would be answered
/// at once, long before the holders time out.
#[tokio::test]
async fn connections_beyond_the_cap_wait() {
    let address = server().await;
    // The clock starts before the first holder: no holder's timer can start sooner, so the first
    // slot cannot free up sooner than SHORT after this.
    let started = Instant::now();
    let mut holders = Vec::with_capacity(CAP);
    for _ in 0..CAP {
        holders.push(TcpStream::connect(address).await.unwrap());
    }
    let reply = tokio::time::timeout(GUARD, send(address, request("GET", address, &[])))
        .await
        .expect("the good request is answered once the holders time out");
    let waited = started.elapsed();
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.body_text(), DUMMY_BODY);
    assert!(
        waited >= SHORT,
        "answered after {waited:?}: the cap did not hold the request back"
    );
    // The holders were cut off, not served.
    for holder in &holders {
        let received = assert_closed(holder, "holder").await;
        assert!(received.is_empty(), "a holder was answered: {received:?}");
    }
}

/// A server whose slots were all taken by silent connections answers again after they time out.
#[tokio::test]
async fn a_full_server_answers_again_after_the_limit() {
    let address = server().await;
    let mut holders = Vec::with_capacity(CAP);
    for _ in 0..CAP {
        holders.push(TcpStream::connect(address).await.unwrap());
    }
    for holder in &holders {
        assert_closed(holder, "holder").await;
    }
    let reply = tokio::time::timeout(GUARD, send(address, request("GET", address, &[])))
        .await
        .expect("an answer after the holders are gone");
    assert_eq!(reply.status, 200, "{reply:?}");
}
