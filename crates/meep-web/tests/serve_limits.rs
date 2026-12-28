//! The serve limits (#243, review item I7, F4): a cap on simultaneous connections together with a
//! time limit for reading a request's head. Slow or idle connections must not keep the owner's
//! browser out. Short times are handed in so that the tests are quick; the cap is the real
//! `MAX_CONNECTIONS`. No test sleeps as proof: each waits for the event (the server closing a
//! connection, a reply arriving) under a generous guard that only fails a broken server.
//!
//! macOS is left out because Meep does not bind there (D203, Q7; `binding.rs`).
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_web::server::{Limits, MAX_CONNECTIONS};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};
use support::{DUMMY_BODY, launch_with, request, send};
use tokio::net::TcpStream;

/// The header timeout the tests hand in: long enough to be no race on a slow runner, short enough
/// to keep each test under a second or two.
const SHORT: Duration = Duration::from_millis(600);

/// Only a broken server reaches this: the longest any test waits for an event.
const GUARD: Duration = Duration::from_secs(20);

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

/// `until_closed` under the guard; a server that never closes fails the test here.
async fn assert_closed(stream: &TcpStream, what: &str) -> Vec<u8> {
    let received = tokio::time::timeout(GUARD, until_closed(stream))
        .await
        .unwrap_or_else(|_| panic!("{what}: the server did not close the connection"));
    assert!(
        !String::from_utf8_lossy(&received).contains(DUMMY_BODY),
        "{what}: a route answered"
    );
    received
}

/// A client that connects and never sends a byte is cut off after the header limit.
#[tokio::test]
async fn a_silent_connection_is_closed_after_the_header_limit() {
    let address = server().await;
    let stream = TcpStream::connect(address).await.unwrap();
    assert_closed(&stream, "silent client").await;
}

/// A client that sends its head one byte at a time, never finishing it, is cut off too: the
/// limit is a deadline for the whole head, not a pause between bytes. Each byte comes sooner
/// than the limit, so only a deadline for the whole head ends this connection.
#[tokio::test]
async fn a_head_sent_byte_by_byte_is_cut_off() {
    let address = server().await;
    let stream = TcpStream::connect(address).await.unwrap();
    let head = format!("GET / HTTP/1.1\r\nHost: {address}\r\nX-Slow: ");
    let mut pending: Vec<u8> = head.into_bytes();
    pending.extend(std::iter::repeat_n(b'a', 100_000));
    let drip = async {
        // The pace of the drip (one byte per tick) is the client's behaviour, not a proof.
        let mut tick = tokio::time::interval(SHORT / 12);
        for byte in pending {
            tick.tick().await;
            loop {
                stream.writable().await.unwrap();
                match stream.try_write(&[byte]) {
                    Ok(_) => break,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(_) => return, // the server closed: the write failed
                }
            }
        }
    };
    let watch = assert_closed(&stream, "byte-by-byte client");
    // The server closing ends `watch`; the drip alone would run for minutes.
    tokio::select! {
        _ = drip => {}
        _ = watch => {}
    }
    // A closed connection is seen by the drip (write fails) or by the watch (end of stream); a
    // server that never closes lets neither finish, and the guard in `watch` fails the test.
}

/// A kept-alive connection that has had its answer and then goes quiet is closed: the wait for
/// the next head is timed like the first.
#[tokio::test]
async fn an_idle_kept_connection_is_closed() {
    let address = server().await;
    let stream = TcpStream::connect(address).await.unwrap();
    let raw = request("GET", address, &[]).replace("Connection: close\r\n", "");
    let mut sent = 0;
    while sent < raw.len() {
        stream.writable().await.unwrap();
        match stream.try_write(&raw.as_bytes()[sent..]) {
            Ok(n) => sent += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            Err(e) => panic!("write: {e}"),
        }
    }
    // Read the whole answer (it ends with the dummy body), then stay silent.
    let mut answer = Vec::new();
    let mut chunk = [0u8; 1024];
    tokio::time::timeout(GUARD, async {
        while !String::from_utf8_lossy(&answer).contains(DUMMY_BODY) {
            stream.readable().await.unwrap();
            match stream.try_read(&mut chunk) {
                Ok(0) => panic!("closed before the answer"),
                Ok(n) => answer.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => panic!("read: {e}"),
            }
        }
    })
    .await
    .expect("the answer to a good request");
    assert!(String::from_utf8_lossy(&answer).starts_with("HTTP/1.1 200"));
    assert_closed(&stream, "idle kept connection").await;
}

/// With every slot held by a silent connection, one more connection waits (it is neither served
/// nor refused) until the holders time out; then a good request is answered. Without the cap the
/// good request would be answered at once, long before the holders time out.
#[tokio::test]
async fn connections_beyond_the_cap_wait() {
    let address = server().await;
    let mut holders = Vec::with_capacity(MAX_CONNECTIONS);
    for _ in 0..MAX_CONNECTIONS {
        holders.push(TcpStream::connect(address).await.unwrap());
    }
    let asked = Instant::now();
    let reply = tokio::time::timeout(GUARD, send(address, request("GET", address, &[])))
        .await
        .expect("the good request is answered once the holders time out");
    let waited = asked.elapsed();
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.body_text(), DUMMY_BODY);
    // The holders were connected before `asked`, so the first slot cannot free up sooner than the
    // limit less the time to open them; half the limit leaves a wide margin.
    assert!(
        waited >= SHORT / 2,
        "answered after {waited:?}: the cap did not hold the request back"
    );
    // The holders were cut off, not served.
    for holder in &holders {
        assert_closed(holder, "holder").await;
    }
}

/// A server whose slots were all taken by silent connections answers again after they time out.
#[tokio::test]
async fn a_full_server_answers_again_after_the_limit() {
    let address = server().await;
    let mut holders = Vec::with_capacity(MAX_CONNECTIONS);
    for _ in 0..MAX_CONNECTIONS {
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
