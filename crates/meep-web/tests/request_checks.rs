//! The request checks in front of every route (spec 002 T110 part, T114 part; FR-021, SEC-05,
//! D203; SHELL work order F7, F8, N2.1). Every refusal is status 403 and byte-identical to one
//! reference refusal, apart from hyper's `Date` header. Every request here carries this launch's
//! random part, cookie and (for a change) form token unless the test is about their absence, so the
//! rule under test is the one that refuses it. `session.rs` has the tests of those three.
//!
//! Raw HTTP over a real socket, not tower `oneshot`: see `support/mod.rs`. macOS is left out
//! because Meep does not bind there (D203, Q7; `binding.rs` has the macOS test).
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use support::{
    Ask, DUMMY_BODY, Meep, Reply, exchange_raw, launch, origin, request, request_with_host, send,
};

/// A server for one test, and its reference refusal (`Host: localhost:<port>`).
async fn server() -> (Meep, Reply) {
    let meep = launch(&mut HashSet::new()).await;
    let host = format!("localhost:{}", meep.address.port());
    let raw = request_with_host("GET", &meep, Some(&host), &[]);
    let reference = send(meep.address, raw).await;
    assert_eq!(reference.status, 403);
    (meep, reference)
}

/// `reply` is the one refusal: 403, the same headers and the same body as the reference.
fn assert_refused(reply: &Reply, reference: &Reply) {
    assert_eq!(reply.status, 403, "{reply:?}");
    assert_eq!(reply.stable_headers(), reference.stable_headers());
    assert_eq!(reply.body, reference.body);
    assert!(!reply.body_text().contains(DUMMY_BODY));
}

fn assert_accepted(reply: &Reply) {
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.body_text(), DUMMY_BODY);
}

/// A GET with the given `Host` line (or none) is the one refusal.
async fn assert_host_refused(host: impl FnOnce(SocketAddrV4) -> Option<String>) {
    let (meep, reference) = server().await;
    let host = host(meep.address);
    let raw = request_with_host("GET", &meep, host.as_deref(), &[]);
    let reply = send(meep.address, raw).await;
    assert_refused(&reply, &reference);
}

/// A request with this launch's `Host` and the given extra header lines is the one refusal.
async fn assert_headers_refused(method: &str, extra: impl FnOnce(SocketAddrV4) -> Vec<String>) {
    let (meep, reference) = server().await;
    let lines = extra(meep.address);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let reply = send(meep.address, request(method, &meep, &lines)).await;
    assert_refused(&reply, &reference);
}

/// `Sec-Fetch-Site: same-origin` and the exact `Origin`, so that a state-changing method (OPTIONS,
/// CONNECT) passes the fetch-metadata check and only the rule under test can refuse it.
fn same_origin_lines(address: SocketAddrV4) -> String {
    format!(
        "Sec-Fetch-Site: same-origin\r\nOrigin: {}\r\n",
        origin(address)
    )
}

/// The refusal body is the English `request-refused` text.
#[tokio::test]
async fn the_refusal_is_403_with_the_request_refused_text() {
    let (_, reference) = server().await;
    assert_eq!(
        reference.body_text(),
        "Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies."
    );
}

#[tokio::test]
async fn host_localhost_with_the_port_is_refused() {
    assert_host_refused(|a| Some(format!("localhost:{}", a.port()))).await;
}

#[tokio::test]
async fn host_127_0_0_1_with_the_port_is_refused() {
    assert_host_refused(|a| Some(format!("127.0.0.1:{}", a.port()))).await;
}

#[tokio::test]
async fn host_ipv6_loopback_with_the_port_is_refused() {
    assert_host_refused(|a| Some(format!("[::1]:{}", a.port()))).await;
}

#[tokio::test]
async fn host_another_127_address_with_the_port_is_refused() {
    assert_host_refused(|a| {
        let other = Ipv4Addr::from(u32::from(*a.ip()) ^ 1);
        Some(format!("{other}:{}", a.port()))
    })
    .await;
}

#[tokio::test]
async fn host_right_ip_wrong_port_is_refused() {
    assert_host_refused(|a| Some(format!("{}:{}", a.ip(), a.port().wrapping_add(1).max(1)))).await;
}

#[tokio::test]
async fn host_without_a_port_is_refused() {
    assert_host_refused(|a| Some(a.ip().to_string())).await;
}

#[tokio::test]
async fn host_with_a_trailing_dot_is_refused() {
    assert_host_refused(|a| Some(format!("{}.:{}", a.ip(), a.port()))).await;
}

#[tokio::test]
async fn host_with_a_space_inside_is_refused() {
    assert_host_refused(|a| Some(format!("{} :{}", a.ip(), a.port()))).await;
}

#[tokio::test]
async fn missing_host_is_refused() {
    assert_host_refused(|_| None).await;
}

#[tokio::test]
async fn repeated_host_is_refused() {
    assert_headers_refused("GET", |a| vec![format!("Host: {a}")]).await;
}

#[tokio::test]
async fn http_1_0_without_host_is_refused() {
    let (meep, reference) = server().await;
    let raw = format!(
        "GET {} HTTP/1.0\r\nCookie: {}\r\n\r\n",
        meep.target(""),
        meep.cookie()
    );
    let reply = send(meep.address, raw).await;
    assert_refused(&reply, &reference);
}

/// Absolute-form in the request line is what a client sends to a proxy (N2.1).
#[tokio::test]
async fn absolute_form_target_is_refused() {
    let (meep, reference) = server().await;
    let ask = Ask {
        target: format!("http://{}{}", meep.address, meep.target("")),
        ..meep.ask("GET")
    };
    let reply = meep.send(&ask).await;
    assert_refused(&reply, &reference);
}

/// The path check refuses this one and the next as well; the rule by itself has a unit test in
/// `src/guard.rs`.
#[tokio::test]
async fn asterisk_form_target_is_refused() {
    let (meep, reference) = server().await;
    let address = meep.address;
    let raw = format!(
        "OPTIONS * HTTP/1.1\r\nHost: {address}\r\n{}Connection: close\r\n\r\n",
        same_origin_lines(address)
    );
    let reply = send(address, raw).await;
    assert_refused(&reply, &reference);
}

#[tokio::test]
async fn authority_form_target_is_refused() {
    let (meep, reference) = server().await;
    let address = meep.address;
    let raw = format!(
        "CONNECT {address} HTTP/1.1\r\nHost: {address}\r\n{}Connection: close\r\n\r\n",
        same_origin_lines(address)
    );
    let reply = send(address, raw).await;
    assert_refused(&reply, &reference);
}

#[tokio::test]
async fn via_header_is_refused() {
    assert_headers_refused("GET", |_| vec!["Via: 1.1 proxy".into()]).await;
}

#[tokio::test]
async fn forwarded_header_is_refused() {
    assert_headers_refused("GET", |_| vec!["Forwarded: for=192.0.2.1".into()]).await;
}

#[tokio::test]
async fn x_forwarded_for_header_is_refused() {
    assert_headers_refused("GET", |_| vec!["X-Forwarded-For: 192.0.2.1".into()]).await;
}

#[tokio::test]
async fn x_forwarded_host_header_is_refused() {
    assert_headers_refused("GET", |_| vec!["X-Forwarded-Host: example.test".into()]).await;
}

#[tokio::test]
async fn upgrade_websocket_is_refused() {
    assert_headers_refused("GET", |_| vec!["Upgrade: websocket".into()]).await;
}

#[tokio::test]
async fn service_worker_script_request_is_refused() {
    assert_headers_refused("GET", |_| vec!["Service-Worker: script".into()]).await;
}

#[tokio::test]
async fn origin_null_is_refused() {
    assert_headers_refused("GET", |_| vec!["Origin: null".into()]).await;
}

#[tokio::test]
async fn foreign_origin_is_refused() {
    assert_headers_refused("GET", |_| vec!["Origin: http://example.test".into()]).await;
}

#[tokio::test]
async fn repeated_origin_is_refused() {
    assert_headers_refused("GET", |a| {
        vec![
            format!("Origin: {}", origin(a)),
            format!("Origin: {}", origin(a)),
        ]
    })
    .await;
}

#[tokio::test]
async fn repeated_sec_fetch_site_is_refused() {
    assert_headers_refused("GET", |_| {
        vec!["Sec-Fetch-Site: none".into(), "Sec-Fetch-Site: none".into()]
    })
    .await;
}

#[tokio::test]
async fn sec_fetch_site_cross_site_is_refused() {
    assert_headers_refused("GET", |_| vec!["Sec-Fetch-Site: cross-site".into()]).await;
}

#[tokio::test]
async fn sec_fetch_site_same_site_is_refused() {
    assert_headers_refused("GET", |_| vec!["Sec-Fetch-Site: same-site".into()]).await;
}

#[tokio::test]
async fn post_with_neither_sec_fetch_site_nor_origin_is_refused() {
    assert_headers_refused("POST", |_| Vec::new()).await;
}

#[tokio::test]
async fn post_with_no_sec_fetch_site_and_a_foreign_origin_is_refused() {
    assert_headers_refused("POST", |_| vec!["Origin: http://example.test".into()]).await;
}

#[tokio::test]
async fn get_with_the_exact_host_and_nothing_else_is_accepted() {
    let meep = launch(&mut HashSet::new()).await;
    assert_accepted(&send(meep.address, request("GET", &meep, &[])).await);
}

#[tokio::test]
async fn get_with_sec_fetch_site_none_is_accepted() {
    let meep = launch(&mut HashSet::new()).await;
    let raw = request("GET", &meep, &["Sec-Fetch-Site: none"]);
    assert_accepted(&send(meep.address, raw).await);
}

#[tokio::test]
async fn post_with_sec_fetch_site_same_origin_and_the_exact_origin_is_accepted() {
    let meep = launch(&mut HashSet::new()).await;
    let origin = format!("Origin: {}", origin(meep.address));
    let lines = ["Sec-Fetch-Site: same-origin", origin.as_str()];
    assert_accepted(&send(meep.address, request("POST", &meep, &lines)).await);
}

#[tokio::test]
async fn post_with_the_exact_origin_and_no_sec_fetch_site_is_accepted() {
    let meep = launch(&mut HashSet::new()).await;
    let origin = format!("Origin: {}", origin(meep.address));
    let raw = request("POST", &meep, &[origin.as_str()]);
    assert_accepted(&send(meep.address, raw).await);
}

/// L1 (independent security review of S1, 2026-12-13): a local program can send
/// `Sec-Fetch-Site: none`, so that header alone never lets a change through. The same request with
/// the form token is accepted, so the token is what was missing.
#[tokio::test]
async fn a_change_without_the_form_token_is_refused_even_with_sec_fetch_site_none() {
    let (meep, reference) = server().await;
    let with_token = Ask {
        lines: vec!["Sec-Fetch-Site: none".into()],
        ..meep.ask("POST")
    };
    let without_token = Ask {
        body: "note=synthetic".into(),
        ..with_token.clone()
    };
    assert_refused(&meep.send(&without_token).await, &reference);
    assert_accepted(&meep.send(&with_token).await);
}

/// The HTTP/2 connection preface (RFC 9113 section 3.4) followed by an empty SETTINGS frame. An
/// HTTP/2 server would answer with its own SETTINGS frame (length, type 0x4); Meep serves HTTP/1
/// only, so whatever comes back is not HTTP/2 and carries no route's answer.
#[tokio::test]
async fn http2_prior_knowledge_preface_is_not_served_as_http2() {
    let address = launch(&mut HashSet::new()).await.address;
    let mut raw = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec();
    raw.extend_from_slice(&[0, 0, 0, 0x4, 0, 0, 0, 0, 0]);
    let received = exchange_raw(SocketAddr::V4(address), raw)
        .await
        .unwrap_or_default();
    let is_http2_settings = received.len() >= 9 && received[3] == 0x4;
    assert!(!is_http2_settings, "answered as HTTP/2: {received:?}");
    assert!(
        received.is_empty() || received.starts_with(b"HTTP/1."),
        "{:?}",
        String::from_utf8_lossy(&received)
    );
    assert!(!String::from_utf8_lossy(&received).contains(DUMMY_BODY));
}
