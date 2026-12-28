//! The three secrets of a launch at the server: the random part of the address, the cookie and the
//! form token (spec 002 T110 and T111 parts; FR-021, FR-024, FR-052, D135-A, D203; SHELL work
//! order F4 to F6, F14), and the two limits on the form that carries the token. Raw HTTP over a
//! real socket, as `support/mod.rs` explains; macOS is left out because Meep does not bind there.
//!
//! No assertion prints a request or a secret.
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use axum::Router;
use axum::body::Bytes;
use axum::routing::any;
use meep_web::guard::{FORM_READ_TIMEOUT, Guard, Launch, MAX_FORM_BYTES};
use meep_web::random::SECRET_BYTES;
use meep_web::session::testing::signed_in;
use meep_web::session::{COOKIE_NAME, FORM_TOKEN_FIELD, Session};
use std::collections::{BTreeSet, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::time::{Duration, Instant};
use support::{Ask, DUMMY_BODY, Meep, exchange_raw, launch, launch_pages, parse};

/// What a refusal looks like on the wire, without the `Date` line hyper adds.
fn without_date(raw: &[u8]) -> String {
    let text = String::from_utf8(raw.to_vec()).expect("an answer in UTF-8");
    text.split_inclusive("\r\n")
        .filter(|line| !line.to_ascii_lowercase().starts_with("date:"))
        .collect()
}

async fn answer(meep: &Meep, ask: &Ask) -> String {
    let raw = exchange_raw(SocketAddr::V4(meep.address), ask.raw()).await;
    without_date(&raw.expect("an answer"))
}

/// The one refusal of this launch: what a wrong `Host` gets, a cause that has nothing to do with
/// the secrets.
async fn the_refusal(meep: &Meep) -> String {
    let ask = Ask {
        host: Some("localhost".into()),
        ..meep.ask("GET")
    };
    let refusal = answer(meep, &ask).await;
    assert!(refusal.starts_with("HTTP/1.1 403 "));
    refusal
}

/// `ask` gets the one refusal, byte for byte.
async fn assert_refused(meep: &Meep, ask: &Ask, what: &str) {
    let refusal = the_refusal(meep).await;
    assert!(
        answer(meep, ask).await == refusal,
        "{what}: not the one refusal"
    );
}

async fn assert_accepted(meep: &Meep, ask: &Ask, what: &str) {
    let reply = meep.send(ask).await;
    assert_eq!(reply.status, 200, "{what}");
    assert_eq!(reply.body_text(), DUMMY_BODY, "{what}");
}

async fn server() -> Meep {
    launch(&mut HashSet::new()).await
}

/// `secret` with its last digit changed: as near a miss as there is.
fn near_miss(secret: &str) -> String {
    let (start, last) = secret.split_at(secret.len() - 1);
    format!("{start}{}", if last == "0" { "1" } else { "0" })
}

fn cookie(value: &str) -> Vec<u8> {
    format!("{COOKIE_NAME}={value}").into_bytes()
}

fn form(token: &str) -> String {
    format!("{FORM_TOKEN_FIELD}={token}")
}

/// The cookie's value alone.
fn cookie_value(meep: &Meep) -> String {
    let pair = meep.cookie();
    pair.split_once('=').expect("a cookie").1.to_string()
}

/// The random part alone, without its slashes.
fn random_part(meep: &Meep) -> String {
    meep.browser.address_prefix.trim_matches('/').to_string()
}

fn with_target(ask: Ask, target: String) -> Ask {
    Ask { target, ..ask }
}

fn with_cookies(ask: Ask, cookies: Vec<Vec<u8>>) -> Ask {
    Ask { cookies, ..ask }
}

fn with_body(ask: Ask, body: String) -> Ask {
    Ask { body, ..ask }
}

// The path.

#[tokio::test]
async fn a_path_without_the_trailing_slash_is_refused() {
    let meep = server().await;
    let bare = format!("/{}", random_part(&meep));
    assert_refused(&meep, &with_target(meep.ask("GET"), bare), "no slash").await;
    assert_accepted(&meep, &meep.ask("GET"), "with the slash").await;
}

#[tokio::test]
async fn a_near_miss_path_is_refused() {
    let meep = server().await;
    let random = random_part(&meep);
    let half = &random[..random.len() / 2];
    for (target, what) in [
        ("/".to_string(), "no random part"),
        (format!("/{}/", near_miss(&random)), "one digit wrong"),
        (format!("/{half}/"), "half of it"),
        (format!("/{random}0/"), "one digit more"),
        (format!("//{random}/"), "a slash before it"),
        (format!("/x/{random}/"), "further down"),
        (format!("/{random}?/"), "the slash in the query"),
    ] {
        assert_refused(&meep, &with_target(meep.ask("GET"), target), what).await;
    }
}

// The cookie.

#[tokio::test]
async fn a_request_without_this_launchs_cookie_is_refused() {
    let meep = server().await;
    let right = cookie_value(&meep);
    for (cookies, what) in [
        (vec![], "no cookie"),
        (vec![cookie("")], "an empty cookie"),
        (vec![cookie(&near_miss(&right))], "one digit wrong"),
        (vec![cookie(&right[1..])], "one digit less"),
        (vec![cookie(&random_part(&meep))], "the random part"),
        (vec![cookie(&meep.browser.form_token)], "the form token"),
        (
            vec![format!("x{COOKIE_NAME}={right}").into_bytes()],
            "another name",
        ),
    ] {
        for method in ["GET", "POST"] {
            let ask = with_cookies(meep.ask(method), cookies.clone());
            assert_refused(&meep, &ask, what).await;
        }
    }
}

/// F4: another program on this computer can plant a cookie of the same name, and the browser then
/// sends both, in an order Meep does not choose. The owner still gets in.
#[tokio::test]
async fn a_shadow_cookie_does_not_refuse_the_owner() {
    let meep = server().await;
    let real = meep.cookie().into_bytes();
    let shadow = cookie("planted");
    let not_text = [cookie(""), vec![0xE9]].concat();
    let joined = |a: &[u8], b: &[u8]| [a, b"; ", b].concat();
    for (cookies, what) in [
        (vec![joined(&shadow, &real)], "shadow first"),
        (vec![joined(&real, &shadow)], "shadow last"),
        (vec![shadow.clone(), real.clone()], "on a line of its own"),
        (vec![joined(&not_text, &real)], "not text"),
    ] {
        assert_accepted(&meep, &with_cookies(meep.ask("GET"), cookies), what).await;
    }
}

/// FR-052 and D135-A: these attributes and no other, so no `Domain`, `Max-Age` or `Expires`.
#[tokio::test]
async fn the_cookie_has_every_attribute() {
    let browser = signed_in(&Session::generate().unwrap());
    let mut parts = browser.set_cookie.split("; ");
    let pair = parts.next().unwrap();
    let digits = pair.strip_prefix("meep_session=").expect("the name");
    assert_eq!(digits.len(), 2 * SECRET_BYTES);
    let path = format!("Path={}", browser.address_prefix);
    let expected = BTreeSet::from(["HttpOnly", "SameSite=Strict", path.as_str()]);
    let given: BTreeSet<&str> = parts.collect();
    // No values in a failure's output: the path is a secret.
    assert!(given == expected, "the attributes differ");
}

/// FR-052: only the exchange will issue the cookie, never an ordinary answer.
#[tokio::test]
async fn no_ordinary_page_sets_a_cookie() {
    let meep = server().await;
    let missing = with_target(meep.ask("GET"), meep.target("missing"));
    let refused = with_cookies(meep.ask("GET"), vec![]);
    for (ask, status) in [
        (meep.ask("GET"), 200),
        (meep.ask("HEAD"), 200),
        (meep.ask("POST"), 200),
        (missing, 404),
        (refused, 403),
    ] {
        let reply = meep.send(&ask).await;
        assert_eq!(reply.status, status);
        assert!(reply.header("set-cookie").is_none(), "status {status}");
    }
}

// The form token.

/// F6: Meep compares the form token with its own secret, not with the cookie the request brings.
#[tokio::test]
async fn a_matching_pair_of_made_up_tokens_is_refused() {
    let meep = server().await;
    let made_up = "ab".repeat(SECRET_BYTES);
    let pair = with_body(
        with_cookies(meep.ask("POST"), vec![cookie(&made_up)]),
        form(&made_up),
    );
    assert_refused(&meep, &pair, "a made-up pair").await;
    let echo = with_body(meep.ask("POST"), form(&cookie_value(&meep)));
    assert_refused(&meep, &echo, "the cookie as the form token").await;
}

#[tokio::test]
async fn a_change_with_a_wrong_form_token_is_refused() {
    let meep = server().await;
    let right = &meep.browser.form_token;
    let field = meep.token_field();
    for (body, what) in [
        (String::new(), "no body"),
        (form(""), "an empty token"),
        (form(&near_miss(right)), "one digit wrong"),
        (form(&right[1..]), "one digit less"),
        (form(&random_part(&meep)), "the random part"),
        (format!("x{field}"), "another field"),
        (format!("{field}&{}", form("x")), "a second, wrong token"),
        (format!("{field}&{field}"), "the token twice"),
    ] {
        assert_refused(&meep, &with_body(meep.ask("POST"), body), what).await;
    }
    let among_others = format!("note=synthetic&{field}&last=1");
    let ask = with_body(meep.ask("POST"), among_others);
    assert_accepted(&meep, &ask, "among other fields").await;
}

/// The token counts in the form only: an address ends up in the browser's history.
#[tokio::test]
async fn a_form_token_in_the_address_is_refused() {
    let meep = server().await;
    let target = meep.target(&format!("?{}", meep.token_field()));
    let ask = with_body(with_target(meep.ask("POST"), target), "note=1".into());
    assert_refused(&meep, &ask, "in the query").await;
}

/// A page that answers every method and says nothing about a form token. The guard asks for it all
/// the same, on a page's address and on one that no page has.
#[tokio::test]
async fn a_route_cannot_leave_the_form_token_out() {
    let pages = Router::new().route("/any", any(|| async { DUMMY_BODY }));
    let meep = launch_pages(&mut HashSet::new(), pages).await;
    for method in ["POST", "PUT", "PATCH", "DELETE", "OPTIONS", "MADEUP"] {
        let with_token = with_target(meep.ask(method), meep.target("any"));
        assert_accepted(&meep, &with_token, method).await;
        let without = with_body(with_token, "note=1".into());
        assert_refused(&meep, &without, method).await;
        let no_page = with_target(without, meep.target("missing"));
        assert_refused(&meep, &no_page, method).await;
    }
}

/// The page gets the form as it was sent; a body the guard did not check never reaches it.
#[tokio::test]
async fn a_page_gets_a_checked_form_and_no_other_body() {
    let pages = Router::new().route("/echo", any(|body: Bytes| async move { body }));
    let meep = launch_pages(&mut HashSet::new(), pages).await;
    let sent = format!("{}&note=a+%C3%A9", meep.token_field());
    let post = with_body(
        with_target(meep.ask("POST"), meep.target("echo")),
        sent.clone(),
    );
    let reply = meep.send(&post).await;
    assert_eq!(reply.status, 200);
    assert!(reply.body_text() == sent, "the form as it was sent");
    let get = with_body(
        with_target(meep.ask("GET"), meep.target("echo")),
        "note=1".into(),
    );
    let reply = meep.send(&get).await;
    assert_eq!(reply.status, 200);
    assert!(reply.body.is_empty(), "a GET's body reached the page");
}

// All of them.

/// Every cause gets the same bytes, whether the head, the cookie, the token or the size is wrong.
#[tokio::test]
async fn every_refusal_is_byte_identical() {
    let meep = server().await;
    let bare = format!("/{}", random_part(&meep));
    let large = format!("{}&note={}", meep.token_field(), "a".repeat(MAX_FORM_BYTES));
    let mut foreign = meep.ask("GET");
    foreign.lines.push("Origin: http://example.test".into());
    let mut no_host = meep.ask("GET");
    no_host.host = None;
    let causes = [
        ("a missing Host", no_host),
        ("a foreign Origin", foreign),
        ("a wrong path", with_target(meep.ask("GET"), "/x/".into())),
        ("a near-miss path", with_target(meep.ask("GET"), bare)),
        ("no cookie", with_cookies(meep.ask("GET"), vec![])),
        (
            "a wrong cookie",
            with_cookies(meep.ask("GET"), vec![cookie("x")]),
        ),
        ("no form token", with_body(meep.ask("POST"), "a=1".into())),
        ("a wrong form token", with_body(meep.ask("POST"), form("x"))),
        (
            "a form that is too large",
            with_body(meep.ask("POST"), large[..MAX_FORM_BYTES + 1].to_string()),
        ),
    ];
    for (cause, ask) in causes {
        assert_refused(&meep, &ask, cause).await;
    }
}

/// D135-A: a session ends with its launch. Each secret of an earlier launch fails by itself.
#[tokio::test]
async fn secrets_of_one_launch_fail_on_the_next() {
    let mut used = HashSet::new();
    let first = launch(&mut used).await;
    let next = launch(&mut used).await;
    let old_cookie = vec![first.cookie().into_bytes()];
    for (ask, what) in [
        (with_target(next.ask("POST"), first.target("")), "the path"),
        (with_cookies(next.ask("POST"), old_cookie), "the cookie"),
        (
            with_body(next.ask("POST"), first.token_field()),
            "the token",
        ),
    ] {
        assert_refused(&next, &ask, what).await;
    }
    assert_accepted(&next, &next.ask("POST"), "its own").await;
}

/// FR-024: tabs share the cookie, and no request uses anything up.
#[tokio::test]
async fn several_tabs_work() {
    let meep = server().await;
    let tab = |meep: Meep| async move {
        for method in ["GET", "POST", "GET", "POST"] {
            assert_accepted(&meep, &meep.ask(method), method).await;
        }
    };
    tokio::join!(tab(meep.clone()), tab(meep.clone()), tab(meep.clone()));
}

/// F5: three separate secrets of full length, in digits that need no other spelling anywhere.
#[tokio::test]
async fn the_three_secrets_differ() {
    let meep = server().await;
    let secrets = [
        random_part(&meep),
        cookie_value(&meep),
        meep.browser.form_token.clone(),
    ];
    for secret in &secrets {
        assert_eq!(secret.len(), 2 * SECRET_BYTES);
        assert!(secret.bytes().all(|b| b"0123456789abcdef".contains(&b)));
    }
    let different: HashSet<&String> = secrets.iter().collect();
    assert_eq!(different.len(), 3, "two secrets are the same");
}

/// SEC-07: what a log or an error could print of the types that hold the secrets. `Guarded` has no
/// `Debug` at all, because a router's shows its addresses.
#[test]
fn no_secret_shows_in_debug() {
    let address = SocketAddrV4::new(Ipv4Addr::new(127, 1, 2, 3), 4567);
    let session = Session::generate().unwrap();
    let browser = signed_in(&session);
    let shown_session = format!("{session:?} {session:#?}");
    let launch = Launch::new(address, session);
    let other = Session::generate().unwrap();
    let other_browser = signed_in(&other);
    let guard = Guard::new(address, other);
    let shown = format!("{shown_session} {launch:?} {guard:?}");
    assert!(shown.contains("Session"), "the types were printed");
    for browser in [browser, other_browser] {
        let cookie = browser.set_cookie.split(['=', ';']).nth(1).unwrap();
        for secret in [
            browser.address_prefix.trim_matches('/'),
            cookie,
            &browser.form_token,
        ] {
            assert_eq!(secret.len(), 2 * SECRET_BYTES);
            assert!(!shown.contains(secret), "a secret shows in Debug");
        }
    }
}

// The limits on the form.

/// A form with the right token, filled up to `length` bytes.
fn form_of(meep: &Meep, length: usize) -> String {
    let start = format!("{}&note=", meep.token_field());
    let fill = "a".repeat(length - start.len());
    start + &fill
}

/// One byte over the limit is refused although its token is right; the limit itself is accepted.
#[tokio::test]
async fn a_large_body_is_refused() {
    assert_eq!(MAX_FORM_BYTES, 16 * 1024);
    let meep = server().await;
    let full = with_body(meep.ask("POST"), form_of(&meep, MAX_FORM_BYTES));
    assert_accepted(&meep, &full, "at the limit").await;
    let over = with_body(meep.ask("POST"), form_of(&meep, MAX_FORM_BYTES + 1));
    assert_refused(&meep, &over, "one byte over").await;
}

/// Only a server that never cuts the body off reaches this.
const GUARD: Duration = Duration::from_secs(40);

/// How long the slow client waits for an answer between two bytes.
const BETWEEN_BYTES: Duration = Duration::from_millis(500);

/// Sends all of `raw` but its last `held_back` bytes at once, then one byte at a time, until the
/// server answers. Returns the answer and how long it took.
fn drip(address: SocketAddrV4, raw: &[u8], held_back: usize) -> (Vec<u8>, Duration) {
    let started = Instant::now();
    let mut stream = TcpStream::connect(address).expect("a connection to Meep");
    stream.set_read_timeout(Some(BETWEEN_BYTES)).unwrap();
    let (at_once, slowly) = raw.split_at(raw.len() - held_back);
    stream.write_all(at_once).unwrap();
    let mut slowly = slowly.iter();
    let mut received = Vec::new();
    let mut chunk = [0_u8; 4096];
    while started.elapsed() < GUARD {
        match stream.read(&mut chunk) {
            Ok(0) => return (received, started.elapsed()),
            Ok(n) => received.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                // Still no answer: one more byte. A failed write shows in the next read.
                if let Some(byte) = slowly.next() {
                    let _ = stream.write_all(&[*byte]);
                }
            }
            // The server closed while a byte was on its way.
            Err(_) => return (received, started.elapsed()),
        }
    }
    panic!("the server did not cut the body off");
}

/// The form's token is right and a byte comes every half second, so only a deadline for the whole
/// body ends this request. The time is the real one: the test takes ten seconds.
#[tokio::test]
async fn a_slow_body_is_cut_off() {
    assert_eq!(FORM_READ_TIMEOUT, Duration::from_secs(10));
    let meep = server().await;
    let refusal = the_refusal(&meep).await;
    let raw = with_body(meep.ask("POST"), form_of(&meep, 1024)).raw();
    let address = meep.address;
    let (received, took) = tokio::task::spawn_blocking(move || drip(address, &raw, 512))
        .await
        .expect("the slow client");
    assert_eq!(parse(&received).status, 403);
    assert!(without_date(&received) == refusal, "not the one refusal");
    assert!(took >= FORM_READ_TIMEOUT, "cut off after {took:?}");
}
