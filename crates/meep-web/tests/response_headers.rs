//! The four security headers on every response, refusals and the router's own 404 included, and
//! never a CORS header (spec 002 T111 headers part, T147; FR-021, FR-057, SEC-05 item 3 as
//! amended by D203's clause table). The one answer with a CORS header, a valid proof, is tested in
//! `launch_page.rs` (SEC-08). Raw HTTP over a real socket, not tower `oneshot`: see
//! `support/mod.rs`.
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::collections::HashSet;
use support::{Ask, Meep, Reply, launch, request_with_host, send, with_body, with_method};

const EXPECTED: [(&str, &str); 4] = [
    ("cache-control", "no-store"),
    ("x-content-type-options", "nosniff"),
    (
        "content-security-policy",
        "default-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
    ),
    ("referrer-policy", "same-origin"),
];

/// Each of the four headers once, with its exact value, and no `Access-Control-*` header.
fn assert_security_headers(reply: &Reply) {
    for (name, value) in EXPECTED {
        let values: Vec<&str> = reply
            .headers
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(values, [value], "{name} in {reply:?}");
    }
    assert!(
        !reply
            .headers
            .iter()
            .any(|(n, _)| n.starts_with("access-control-")),
        "{reply:?}"
    );
}

/// The accepted GET of `page`.
fn get_page(meep: &Meep, page: &str) -> Ask {
    Ask {
        target: meep.target(page),
        ..meep.ask("GET")
    }
}

#[tokio::test]
async fn an_accepted_response_has_the_four_headers_and_no_cors_header() {
    let meep = launch(&mut HashSet::new()).await;
    let reply = meep.send(&meep.ask("GET")).await;
    assert_eq!(reply.status, 200);
    assert_security_headers(&reply);
}

#[tokio::test]
async fn a_refusal_has_the_four_headers_and_no_cors_header() {
    let meep = launch(&mut HashSet::new()).await;
    let raw = request_with_host("GET", &meep, Some("localhost"), &[]);
    let reply = send(meep.address, raw).await;
    assert_eq!(reply.status, 403);
    assert_security_headers(&reply);
}

#[tokio::test]
async fn the_routers_own_404_has_the_four_headers_and_no_cors_header() {
    let meep = launch(&mut HashSet::new()).await;
    let reply = meep.send(&get_page(&meep, "missing")).await;
    assert_eq!(reply.status, 404);
    assert_security_headers(&reply);
}

/// A route that sends weaker cache, referrer and CORS headers cannot keep them: the outer layer
/// replaces the first two and removes the CORS header.
#[tokio::test]
async fn an_inner_route_cannot_weaken_the_headers_or_add_cors() {
    let meep = launch(&mut HashSet::new()).await;
    let reply = meep.send(&get_page(&meep, "weak")).await;
    assert_eq!(reply.status, 200);
    assert_security_headers(&reply);
}

/// The refusal never redirects and never echoes the address, the `Host` or the path.
#[tokio::test]
async fn the_refusal_has_no_location_and_never_shows_the_address() {
    let meep = launch(&mut HashSet::new()).await;
    let address = meep.address;
    let wrong_port = address.port().wrapping_add(1).max(1);
    let ask = Ask {
        host: Some(format!("{}:{wrong_port}", address.ip())),
        ..get_page(&meep, "echo-me")
    };
    let reply = meep.send(&ask).await;
    assert_eq!(reply.status, 403);
    assert!(reply.header("location").is_none());
    let text = reply.body_text();
    assert!(!text.contains(&address.ip().to_string()));
    assert!(!text.contains(&address.port().to_string()));
    assert!(!text.contains("echo-me"));
    let head: String = reply
        .headers
        .iter()
        .map(|(n, v)| format!("{n}:{v}\n"))
        .collect();
    assert!(!head.contains(&address.ip().to_string()));
    assert!(!head.contains("echo-me"));
}

/// Made-up number of the right form for the start-up check: 128 bits as 32 lowercase hex digits.
const NUMBER: &str = "000102030405060708090a0b0c0d0e0f";

/// One `Cache-Control: no-store` and no `Location`: the answer is not kept and leads nowhere else.
fn assert_no_store_and_no_redirect(reply: &Reply, status: u16, what: &str) {
    assert_eq!(reply.status, status, "{what}");
    let values: Vec<&str> = reply
        .headers
        .iter()
        .filter(|(n, _)| n == "cache-control")
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(values, ["no-store"], "{what}");
    assert!(reply.header("location").is_none(), "{what}: a redirect");
}

/// T147, the routes that exist today. Meep's own routes are the launch address's two answers (the
/// start-up check and the exchange, both given by the guard) and the refusals it gives there; no page
/// returns record data yet (`main` starts nothing). The answers that the tests above and in
/// `launch_page.rs` and `launch_token.rs` do not look at: each refusal at the launch address, and the
/// exchange and the check, in the order a launch file makes them. The exchange "moves on" with a page
/// and a refresh, never with a redirect status.
#[tokio::test]
async fn every_answer_at_the_launch_address_is_no_store() {
    let meep = launch(&mut HashSet::new()).await;
    let wrong = with_body(meep.sign_in(), "token=synthetic".to_string());
    let get = with_method(meep.sign_in(), "GET");
    let options = with_method(meep.sign_in(), "OPTIONS");
    for (ask, what) in [
        (&wrong, "a wrong token"),
        (&get, "a GET"),
        (&options, "an OPTIONS"),
    ] {
        assert_no_store_and_no_redirect(&meep.send(ask).await, 403, what);
    }
    let check = meep.send(&meep.check(NUMBER)).await;
    assert_no_store_and_no_redirect(&check, 200, "the start-up check");
    let exchange = meep.send(&meep.sign_in()).await;
    assert_no_store_and_no_redirect(&exchange, 200, "the exchange");
    let reused = meep.send(&meep.sign_in()).await;
    assert_no_store_and_no_redirect(&reused, 403, "a reused token");
    let late_check = meep.send(&meep.check(NUMBER)).await;
    assert_no_store_and_no_redirect(&late_check, 403, "a check after the exchange");
}
