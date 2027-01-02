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

use axum::body::Bytes;
use axum::routing::any;
use axum::{Extension, Router};
use meep_web::guard::{FORM_READ_TIMEOUT, Guard, Launch, MAX_FORM_BYTES};
use meep_web::launch::Exchange;
use meep_web::random::SECRET_BYTES;
use meep_web::session::testing::signed_in;
use meep_web::session::{COOKIE_NAME, FORM_TOKEN_FIELD, FormToken, Session};
use std::collections::{BTreeSet, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::{
    Ask, DUMMY_BODY, Meep, assert_refused, exchange_until_closed, in_chunks, launch, launch_pages,
    near_miss, the_refusal, with_body, with_cookies, with_line, with_target, without_date,
};

async fn assert_accepted(meep: &Meep, ask: &Ask, what: &str) {
    let reply = meep.send(ask).await;
    assert_eq!(reply.status, 200, "{what}");
    assert_eq!(reply.body_text(), DUMMY_BODY, "{what}");
}

async fn server() -> Meep {
    launch(&mut HashSet::new()).await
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
    let encoded_digit = format!("%{:02X}", random.as_bytes()[0]);
    for (target, what) in [
        ("/".to_string(), "no random part"),
        (format!("/{}/", near_miss(&random)), "one digit wrong"),
        (format!("/{half}/"), "half of it"),
        (format!("/{random}0/"), "one digit more"),
        (format!("//{random}/"), "a slash before it"),
        (format!("/x/{random}/"), "further down"),
        (format!("/{random}?/"), "the slash in the query"),
        (format!("/{random}%2F"), "the slash encoded"),
        (format!("/./{random}/"), "a dot before it"),
        (format!("/x/../{random}/"), "dots before it"),
        (format!("/%2e/{random}/"), "an encoded dot before it"),
        (
            format!("/{encoded_digit}{}/", &random[1..]),
            "one digit encoded",
        ),
    ] {
        assert_refused(&meep, &with_target(meep.ask("GET"), target), what).await;
    }
}

/// Under the random part a path is taken as it stands too: nothing is decoded and no dots are
/// followed, so each of these is an address that no page has.
#[tokio::test]
async fn dots_and_percent_signs_lead_to_no_page() {
    let meep = server().await;
    let back = format!("../{}/", random_part(&meep));
    for page in [
        "..",
        "../",
        "./",
        "/",
        "%2e%2e/",
        "%2F",
        "%77eak",
        "x/../weak",
        &back,
    ] {
        let reply = meep
            .send(&with_target(meep.ask("GET"), meep.target(page)))
            .await;
        assert_eq!(reply.status, 404);
        assert!(reply.body.is_empty(), "a page answered");
    }
}

/// The guard stands in front of the routing, so a refusal shows nothing of the page whose address
/// was asked for. Behind it, the refused POST to a page that has only a GET would carry that page's
/// `Allow` header.
#[tokio::test]
async fn a_refusal_shows_nothing_of_the_page() {
    let meep = server().await;
    for method in ["GET", "HEAD", "POST", "DELETE"] {
        for page in ["", "weak", "missing"] {
            let ask = with_target(meep.ask(method), meep.target(page));
            let no_cookie = with_cookies(ask.clone(), vec![]);
            assert_refused(&meep, &no_cookie, "no cookie").await;
            if method == "POST" || method == "DELETE" {
                let no_token = with_body(ask, "note=1".into());
                assert_refused(&meep, &no_token, "no form token").await;
            }
        }
    }
}

/// Behind the guard a page's own answers are what the router makes them: a HEAD has the GET's head
/// and no body, and a method the page does not have gets the router's 405.
#[tokio::test]
async fn an_accepted_request_is_routed_as_usual() {
    let meep = server().await;
    let get = meep.send(&meep.ask("GET")).await;
    let head = meep.send(&meep.ask("HEAD")).await;
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    assert_eq!(head.stable_headers(), get.stable_headers());
    let weak = with_target(meep.ask("POST"), meep.target("weak"));
    let reply = meep.send(&weak).await;
    assert_eq!(reply.status, 405);
    assert_eq!(reply.header("allow"), Some("GET,HEAD"));
}

/// Pages may bring a fallback of their own; it stays under the random part and behind the guard.
#[tokio::test]
async fn the_pages_own_fallback_works_behind_the_guard() {
    let pages = Router::new().fallback(|| async { DUMMY_BODY });
    let meep = launch_pages(&mut HashSet::new(), pages).await;
    for page in ["", "missing", "missing/further"] {
        let ask = with_target(meep.ask("GET"), meep.target(page));
        assert_accepted(&meep, &ask, "the fallback").await;
        let no_cookie = with_cookies(ask, vec![]);
        assert_refused(&meep, &no_cookie, "no cookie").await;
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
    let expected = BTreeSet::from(["HttpOnly", "SameSite=Strict", "Secure", path.as_str()]);
    let given: BTreeSet<&str> = parts.collect();
    // No values in a failure's output: the path is a secret.
    assert!(given == expected, "the attributes differ");
}

/// FR-052: only the exchange issues the cookie (`launch_token.rs`), never an ordinary answer.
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

/// A form without a `Content-Length` is checked like any other. The cut between the two chunks
/// falls inside the token.
#[tokio::test]
async fn a_form_in_chunks_is_checked() {
    let meep = server().await;
    let right = in_chunks(meep.ask("POST"));
    assert_accepted(&meep, &right, "the right token").await;
    let near = form(&near_miss(&meep.browser.form_token));
    let wrong = with_body(right.clone(), near);
    assert_refused(&meep, &wrong, "one digit wrong").await;
    let none = with_body(right, "note=synthetic".into());
    assert_refused(&meep, &none, "no token").await;
}

/// The content type is not checked: the same bytes count under another media type and under none,
/// and neither spares a form the token.
#[tokio::test]
async fn the_content_type_changes_nothing() {
    let meep = server().await;
    for content_type in [Some("text/plain"), Some("application/json"), None] {
        let what = content_type.unwrap_or("no content type");
        let right = Ask {
            content_type,
            ..meep.ask("POST")
        };
        assert_accepted(&meep, &right, what).await;
        let none = with_body(right, "note=synthetic".into());
        assert_refused(&meep, &none, what).await;
    }
}

/// `Expect: 100-continue` asks for an answer between the head and the body. Meep refuses it in the
/// head: a `100 Continue` before some refusals and not before others would show which head was right.
/// Any other value is refused too.
#[tokio::test]
async fn an_expect_header_is_refused() {
    let meep = server().await;
    for (ask, what) in [
        (meep.ask("GET"), "a GET"),
        (meep.ask("POST"), "all else right"),
        (with_body(meep.ask("POST"), form("x")), "a wrong token"),
        (with_cookies(meep.ask("POST"), vec![]), "no cookie"),
    ] {
        for expect in ["Expect: 100-continue", "Expect: made-up"] {
            assert_refused(&meep, &with_line(ask.clone(), expect), what).await;
        }
    }
}

/// A refusal ends the connection, whatever the client asks for: a request sent right behind the
/// refused one gets no answer. Nor does one inside the refused one's body, but that case does not
/// show the close: the HTTP library drops a body that has already arrived, so it holds without the
/// close too.
#[tokio::test]
async fn nothing_after_a_refusal_is_answered() {
    let meep = server().await;
    let refusal = the_refusal(&meep, "GET").await;
    let good = meep.ask("GET").raw();
    let open = |ask: Ask| Ask {
        close: false,
        ..ask
    };
    let no_cookie = open(with_cookies(meep.ask("GET"), vec![]));
    let no_token = open(with_body(meep.ask("POST"), "note=1".into()));
    let hidden = String::from_utf8(good.clone()).unwrap();
    let inside = open(with_body(with_cookies(meep.ask("POST"), vec![]), hidden));
    for (raw, what) in [
        ([no_cookie.raw(), good.clone()].concat(), "after a head"),
        ([no_token.raw(), good].concat(), "after a body"),
        (inside.raw(), "inside a body"),
    ] {
        let answer = without_date(&exchange_until_closed(meep.address, raw).await);
        assert!(answer == refusal, "{what}: more than the one refusal");
    }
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

/// The page gets the form as it was sent; a body the guard did not check never reaches it. The page
/// says in a header how many bytes it got, because the answer to a HEAD has no body to show them.
#[tokio::test]
async fn a_page_gets_a_checked_form_and_no_other_body() {
    let echo = |body: Bytes| async move { ([("x-got", body.len().to_string())], body) };
    let pages = Router::new().route("/echo", any(echo));
    let meep = launch_pages(&mut HashSet::new(), pages).await;
    let sent = format!("{}&note=a+%C3%A9", meep.token_field());
    let post = with_body(
        with_target(meep.ask("POST"), meep.target("echo")),
        sent.clone(),
    );
    let reply = meep.send(&post).await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("x-got"), Some(sent.len().to_string().as_str()));
    assert!(reply.body_text() == sent, "the form as it was sent");
    for method in ["GET", "HEAD"] {
        let ask = with_target(meep.ask(method), meep.target("echo"));
        let ask = with_body(ask, "note=1".into());
        for ask in [ask.clone(), in_chunks(ask)] {
            let reply = meep.send(&ask).await;
            assert_eq!(reply.status, 200);
            assert_eq!(reply.header("x-got"), Some("0"), "{method}");
        }
    }
}

/// FOUND-11 (breaks: the guard gives the page no token, or another session's; the cookie is not asked for
/// first; the token shows in Debug): a page gets this session's form token for its own form, and a request
/// without the cookie gets neither the page nor the token. What the page gave is taken with the cookie only.
#[tokio::test]
async fn a_page_gets_the_form_token_and_only_a_request_with_the_cookie_gets_the_page() {
    let shown = |Extension(token): Extension<FormToken>| async move {
        (
            [("x-debug", format!("{token:?}"))],
            token.field_value().to_owned(),
        )
    };
    let mut used = HashSet::new();
    let meep = launch_pages(&mut used, Router::new().route("/", any(shown))).await;
    let other = launch_pages(&mut used, Router::new().route("/", any(shown))).await;
    let reply = meep.send(&meep.ask("GET")).await;
    let given = reply.body_text();
    assert!(given == meep.browser.form_token, "this session's own");
    assert!(
        reply
            .headers
            .iter()
            .all(|(_, value)| !value.contains(&given))
    );
    let no_cookie = with_cookies(meep.ask("GET"), Vec::new());
    assert_refused(&meep, &no_cookie, "no cookie").await;
    assert!(!the_refusal(&meep, "GET").await.contains(&given));

    let change = with_body(meep.ask("POST"), form(&given));
    assert_eq!(meep.send(&change).await.status, 200);
    let no_cookie = with_cookies(change.clone(), Vec::new());
    assert_refused(&meep, &no_cookie, "the token without the cookie").await;
    let wrong_cookie = with_cookies(change, vec![cookie(&near_miss(&cookie_value(&meep)))]);
    assert_refused(&meep, &wrong_cookie, "the token with a wrong cookie").await;
    let elsewhere = with_body(other.ask("POST"), form(&given));
    assert_refused(&other, &elsewhere, "the token of another session").await;
}

// All of them.

/// Every cause gets the same bytes, whether the head, the cookie, the token or the size is wrong,
/// and whether or not the client wants to keep the connection. A refused HEAD is compared with a
/// refused HEAD.
#[tokio::test]
async fn every_refusal_is_byte_identical() {
    let meep = server().await;
    let bare = format!("/{}", random_part(&meep));
    for method in ["GET", "HEAD"] {
        let ask = || meep.ask(method);
        let causes = [
            (
                "a missing Host",
                Ask {
                    host: None,
                    ..ask()
                },
            ),
            (
                "a foreign Origin",
                with_line(ask(), "Origin: http://example.test"),
            ),
            ("an Expect", with_line(ask(), "Expect: 100-continue")),
            ("a wrong path", with_target(ask(), "/x/".into())),
            ("a near-miss path", with_target(ask(), bare.clone())),
            ("no path at all", with_target(ask(), "*".into())),
            ("no cookie", with_cookies(ask(), vec![])),
            ("a wrong cookie", with_cookies(ask(), vec![cookie("x")])),
        ];
        for (cause, ask) in causes {
            assert_refused(&meep, &ask, cause).await;
            let kept = Ask {
                close: false,
                ..ask
            };
            assert_refused(&meep, &kept, cause).await;
        }
    }
    let over = form_of(&meep, MAX_FORM_BYTES + 1);
    let ask = || meep.ask("POST");
    let causes = [
        ("no form token", with_body(ask(), "a=1".into())),
        ("a wrong form token", with_body(ask(), form("x"))),
        ("a form that is too large", with_body(ask(), over)),
    ];
    for (cause, ask) in causes {
        assert_refused(&meep, &ask, cause).await;
        let kept = Ask {
            close: false,
            ..ask
        };
        assert_refused(&meep, &kept, cause).await;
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

/// F5: four separate secrets of full length, in digits that need no other spelling anywhere.
#[tokio::test]
async fn the_secrets_of_a_session_differ() {
    let meep = server().await;
    let secrets = [
        random_part(&meep),
        cookie_value(&meep),
        meep.browser.form_token.clone(),
        meep.browser.page_key.clone(),
    ];
    for secret in &secrets {
        assert_eq!(secret.len(), 2 * SECRET_BYTES);
        assert!(secret.bytes().all(|b| b"0123456789abcdef".contains(&b)));
    }
    let different: HashSet<&String> = secrets.iter().collect();
    assert_eq!(different.len(), 4, "two secrets are the same");
}

/// SEC-07: what a log or an error could print of the types that hold the secrets. `Guarded` has no
/// `Debug` at all, because a router's shows its addresses.
#[test]
fn no_secret_shows_in_debug() {
    let address = SocketAddrV4::new(Ipv4Addr::new(127, 1, 2, 3), 4567);
    let session = Session::generate().unwrap();
    let browser = signed_in(&session);
    let shown_session = format!("{session:?} {session:#?}");
    let exchange = || Arc::new(Exchange::begin().unwrap().0);
    let launch = Launch::new(address, session, exchange());
    let other = Session::generate().unwrap();
    let other_browser = signed_in(&other);
    let guard = Guard::new(address, other, exchange());
    let shown = format!("{shown_session} {launch:?} {guard:?}");
    assert!(shown.contains("Session"), "the types were printed");
    for browser in [browser, other_browser] {
        let cookie = browser.set_cookie.split(['=', ';']).nth(1).unwrap();
        for secret in [
            browser.address_prefix.trim_matches('/'),
            cookie,
            &browser.form_token,
            &browser.page_key,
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
    assert_accepted(&meep, &in_chunks(full), "at the limit, in chunks").await;
    let over = with_body(meep.ask("POST"), form_of(&meep, MAX_FORM_BYTES + 1));
    assert_refused(&meep, &over, "one byte over").await;
    assert_refused(&meep, &in_chunks(over), "one byte over, in chunks").await;
}

/// Only a server that never cuts the body off reaches this.
const GUARD: Duration = Duration::from_secs(40);

/// How long the slow client waits for an answer between two bytes.
const BETWEEN_BYTES: Duration = Duration::from_millis(500);

/// How a dripped request ended.
struct CutOff {
    received: Vec<u8>,
    took: Duration,
    /// The bytes the client had not sent yet.
    unsent: usize,
}

/// Sends all of `raw` but its last `held_back` bytes at once, then one byte at a time, until the
/// server ends the connection.
fn drip(address: SocketAddrV4, raw: &[u8], held_back: usize) -> CutOff {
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
            Ok(0) => break,
            Ok(n) => received.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                // Still no answer: one more byte. A failed write shows in the next read.
                if let Some(byte) = slowly.next() {
                    let _ = stream.write_all(&[*byte]);
                }
            }
            // The server closed while a byte was on its way.
            Err(_) => break,
        }
    }
    CutOff {
        received,
        took: started.elapsed(),
        unsent: slowly.len(),
    }
}

/// The same bytes sent at once are accepted, so nothing but the time is wrong with the slow ones. A
/// byte comes every half second, so a limit on the pause between bytes would not end this; and the
/// request is still incomplete when it is refused, so it is not the end of the body that brings the
/// answer. The test shows that the refusal does not come before the limit, not how soon after it.
/// The time is the real one: the test takes at least ten seconds.
#[tokio::test]
async fn a_slow_body_is_cut_off() {
    assert_eq!(FORM_READ_TIMEOUT, Duration::from_secs(10));
    let meep = server().await;
    let refusal = the_refusal(&meep, "POST").await;
    let ask = with_body(meep.ask("POST"), form_of(&meep, 1024));
    assert_accepted(&meep, &ask, "the same bytes at once").await;
    let (address, raw) = (meep.address, ask.raw());
    let end = tokio::task::spawn_blocking(move || drip(address, &raw, 512))
        .await
        .expect("the slow client");
    assert!(!end.received.is_empty(), "the body was not cut off");
    assert!(without_date(&end.received) == refusal, "not the refusal");
    assert!(end.unsent > 0, "the whole body was sent");
    assert!(end.took >= FORM_READ_TIMEOUT, "after {:?}", end.took);
}
