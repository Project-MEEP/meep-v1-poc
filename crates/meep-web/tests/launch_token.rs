//! The exchange of the one-time launch token for the session, at the server (spec 002 T138, token
//! part; FR-052, FOUND-11, D203, SEC-08; SHELL work order F9, F13). Raw HTTP over a real socket, as
//! `support/mod.rs` explains; macOS is left out because Meep does not bind there. The token's time
//! and the race for it have unit tests in `src/launch.rs` too.
//!
//! A test starts from the exchange as Chrome and Edge send it (`Meep::sign_in`) and changes the one
//! thing it is about. No assertion prints a request, an answer or a secret.
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_web::guard::Guard;
use meep_web::launch::testing::{Carried, carried};
use meep_web::launch::{Exchange, TokenEnd};
use meep_web::random::SECRET_BYTES;
use meep_web::session::Session;
use meep_web::session::testing::{SignedIn, signed_in};
use std::collections::{BTreeSet, HashSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use support::{
    Ask, DUMMY_BODY, Meep, Reply, answer, assert_refused, in_chunks, launch, launch_at, near_miss,
    origin, the_refusal, with_body, with_cookies, with_line, with_lines, with_method, with_target,
    without_date,
};
use tokio::task::JoinSet;

async fn server() -> Meep {
    launch(&mut HashSet::new()).await
}

/// `ask` gets this launch's session.
async fn assert_signed_in(meep: &Meep, ask: &Ask, what: &str) -> Reply {
    let reply = meep.send(ask).await;
    assert_eq!(reply.status, 200, "{what}");
    let given = reply.header("set-cookie");
    assert!(
        given == Some(meep.browser.set_cookie.as_str()),
        "{what}: not this launch's cookie"
    );
    reply
}

/// The random part of an address `/<random>/`, without its slashes.
fn random_part(path: &str) -> &str {
    path.trim_matches('/')
}

/// The text between `before` and `after`, which must each frame it exactly once.
fn between<'a>(text: &'a str, before: &str, after: &str) -> &'a str {
    let mut parts = text.split(before);
    let (_, rest) = (parts.next(), parts.next().expect("the text before it"));
    assert!(parts.next().is_none(), "{before} stands there twice");
    rest.split(after).next().expect("the text after it")
}

// The exchange and its answer.

/// The whole way in, with nothing taken from anywhere but the launch file and Meep's answers: the
/// exchange, then the address the page moves on to, with the cookie the answer set.
#[tokio::test]
async fn a_valid_token_opens_the_start_page() {
    let meep = server().await;
    let reply = assert_signed_in(&meep, &meep.sign_in(), "the exchange").await;
    let page = reply.body_text();
    let start = between(&page, "content=\"0; url=", "\"").to_string();
    let cookie = reply.header("set-cookie").unwrap().split(';').next();
    let first = Ask {
        method: "GET".into(),
        target: start,
        cookies: vec![cookie.unwrap().as_bytes().to_vec()],
        lines: vec![
            "Sec-Fetch-Site: same-origin".into(),
            format!("Referer: {}{}", origin(meep.address), meep.file.path),
        ],
        body: String::new(),
        ..meep.sign_in()
    };
    let opened = meep.send(&first).await;
    assert_eq!(opened.status, 200);
    assert_eq!(opened.body_text(), DUMMY_BODY);
}

/// FOUND-11 and SEC-08: a page and no redirect, with a refresh of 0 seconds and a link to the start
/// page, and no script. It holds nothing that opens anything but that address.
#[tokio::test]
async fn the_answer_is_a_page_that_moves_on() {
    let meep = server().await;
    let reply = assert_signed_in(&meep, &meep.sign_in(), "the exchange").await;
    let page = reply.body_text();
    let start = &meep.browser.address_prefix;
    assert!(between(&page, "http-equiv=\"refresh\" content=\"", "\"") == format!("0; url={start}"));
    assert!(between(&page, "href=\"", "\"") == start);
    assert!(!page.to_ascii_lowercase().contains("script"));
    for (secret, what) in [
        (meep.file.token.as_str(), "the launch token"),
        (random_part(&meep.file.path), "the launch address"),
        (meep.browser.form_token.as_str(), "the form token"),
        (meep.file.proof_key.as_str(), "the proof's key"),
    ] {
        assert!(!page.contains(secret), "the page shows {what}");
    }
    let cookie = reply.header("set-cookie").unwrap();
    let digits = between(cookie, "meep_session=", ";");
    assert!(!page.contains(digits), "the page shows the cookie");
}

/// Every header of the answer, by name, so that no `Location`, no `Access-Control-*` header and no
/// second cookie can come with it; and the contract's four with their values.
#[tokio::test]
async fn the_answer_has_these_headers_and_no_other() {
    let meep = server().await;
    let reply = assert_signed_in(&meep, &meep.sign_in(), "the exchange").await;
    let mut names: Vec<&str> = reply.headers.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "cache-control",
            "connection",
            "content-length",
            "content-security-policy",
            "content-type",
            "date",
            "referrer-policy",
            "set-cookie",
            "x-content-type-options",
        ]
    );
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        (
            "content-security-policy",
            "default-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
        ),
        ("referrer-policy", "same-origin"),
        ("content-type", "text/html; charset=utf-8"),
    ] {
        assert_eq!(reply.header(name), Some(value), "{name}");
    }
}

/// The rules let the launch file's request say less than Chrome and Edge do, or come from Meep's own
/// origin. A cookie changes nothing: one from an earlier launch may still be there.
#[tokio::test]
async fn what_the_launch_file_may_send() {
    let own_origin = |meep: &Meep| format!("Origin: {}", origin(meep.address));
    for (lines, what) in [
        (&["Origin: null"][..], "no Sec-Fetch-Site"),
        (&["Sec-Fetch-Site: cross-site"][..], "no Origin"),
        (&["Origin: null", "Sec-Fetch-Site: none"][..], "none"),
    ] {
        let meep = server().await;
        assert_signed_in(&meep, &with_lines(meep.sign_in(), lines), what).await;
    }
    let meep = server().await;
    let own = with_lines(meep.sign_in(), &[&own_origin(&meep)]);
    assert_signed_in(&meep, &own, "Meep's own origin").await;
    let meep = server().await;
    let old_cookie = vec![b"meep_session=synthetic".to_vec()];
    let ask = with_cookies(meep.sign_in(), old_cookie);
    assert_signed_in(&meep, &ask, "an old cookie").await;
    let meep = server().await;
    assert_signed_in(&meep, &in_chunks(meep.sign_in()), "in chunks").await;
}

// The token.

#[tokio::test]
async fn a_reused_token_is_refused() {
    let meep = server().await;
    assert_signed_in(&meep, &meep.sign_in(), "the first time").await;
    for _ in 0..2 {
        assert_refused(&meep, &meep.sign_in(), "used before").await;
    }
}

/// Everything that is not exactly the form with the token is refused, and uses nothing up: the right
/// form is good afterwards. A form over the size limit is not a case here: it has more in it than the
/// token, so this address refuses it for that already. `session.rs` tests the limits of the reader
/// that both share.
#[tokio::test]
async fn a_wrong_token_is_refused() {
    let meep = server().await;
    let token = meep.file.token.clone();
    let right = format!("token={token}");
    for (body, what) in [
        (String::new(), "no body"),
        ("token=".to_string(), "an empty token"),
        (format!("token={}", near_miss(&token)), "one digit wrong"),
        (format!("token={}", &token[1..]), "one digit less"),
        (format!("{right}0"), "one digit more"),
        (format!("{right}\r\n"), "a line end after it"),
        (format!("token= {token}"), "a space before it"),
        (token.clone(), "no field name"),
        (format!("form_{right}"), "another field"),
        (format!("Token={token}"), "the name in capitals"),
        (format!("{right}&a=1"), "a second field"),
        (format!("a=1&{right}"), "a field before it"),
        (format!("{right}&{right}"), "the token twice"),
        (
            format!("token={}", random_part(&meep.file.path)),
            "the random part",
        ),
        (
            format!("token={}", meep.browser.form_token),
            "the form token",
        ),
    ] {
        assert_refused(&meep, &with_body(meep.sign_in(), body), what).await;
    }
    assert_signed_in(&meep, &meep.sign_in(), "the right one afterwards").await;
}

/// A Meep whose launch is `after_launch` old, on a clock that only the test moves.
async fn server_after(after_launch: Duration) -> (Meep, Arc<AtomicU64>) {
    let passed = Arc::new(AtomicU64::new(0));
    let (start, shown) = (Instant::now(), Arc::clone(&passed));
    let clock = move || start + Duration::from_millis(shown.load(Ordering::SeqCst));
    let meep = launch_at(&mut HashSet::new(), clock).await;
    let milliseconds = u64::try_from(after_launch.as_millis()).unwrap();
    passed.store(milliseconds, Ordering::SeqCst);
    (meep, passed)
}

/// FR-052. The last millisecond is good, the 60th second is not. A token that came too late stays
/// dead, also on a clock that goes back.
#[tokio::test]
async fn a_token_older_than_60_seconds_is_refused() {
    let (meep, _) = server_after(Duration::from_millis(59_999)).await;
    assert_signed_in(&meep, &meep.sign_in(), "59.999 seconds").await;
    for seconds in [60, 61, 3600] {
        let (meep, passed) = server_after(Duration::from_secs(seconds)).await;
        assert_refused(&meep, &meep.sign_in(), "too late").await;
        passed.store(0, Ordering::SeqCst);
        assert_refused(&meep, &meep.sign_in(), "dead for good").await;
    }
}

/// After a retire the right form gets the one refusal, like a used or an old one. A retire after the
/// exchange takes nothing back: the session still opens its pages.
#[tokio::test]
async fn a_retired_launch_signs_nobody_in() {
    let meep = server().await;
    assert_eq!(meep.exchange.retire(), TokenEnd::NoExchange);
    for _ in 0..2 {
        assert_refused(&meep, &meep.sign_in(), "retired").await;
    }
    let meep = server().await;
    assert_signed_in(&meep, &meep.sign_in(), "the exchange").await;
    assert_eq!(meep.exchange.retire(), TokenEnd::Exchanged);
    assert_eq!(meep.send(&meep.ask("GET")).await.status, 200);
}

/// A request that is on its way when the exchange is retired: Meep has all of it but the last byte of
/// the token. The last byte brings the one refusal. (Nothing shows from outside how far the guard had
/// got; `src/launch.rs` tests a retire between its steps.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_retire_ends_a_request_on_its_way() {
    let meep = server().await;
    let refusal = the_refusal(&meep, "POST").await;
    let (asked, address) = (meep.sign_in().raw(), meep.address);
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
    let received = received.await.expect("the client task");
    assert!(without_date(&received) == refusal, "not the one refusal");
}

/// F9: the same exchange eight times at once, on a server with several threads. One gets the
/// session, the others get the one refusal.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_at_once_give_one_session() {
    let mut used = HashSet::new();
    for _ in 0..20 {
        let meep = launch(&mut used).await;
        let refusal = the_refusal(&meep, "POST").await;
        let mut asked = JoinSet::new();
        for _ in 0..8 {
            let meep = meep.clone();
            asked.spawn(async move { answer(&meep, &meep.sign_in()).await });
        }
        let answers = asked.join_all().await;
        let refused = answers.iter().filter(|a| **a == refusal).count();
        let signed_in = answers
            .iter()
            .filter(|a| a.starts_with("HTTP/1.1 200 ") && a.contains(&meep.browser.set_cookie))
            .count();
        assert_eq!((signed_in, refused), (1, 7));
    }
}

#[tokio::test]
async fn a_token_of_one_launch_fails_on_the_next() {
    let mut used = HashSet::new();
    let first = launch(&mut used).await;
    let next = launch(&mut used).await;
    let old_token = with_body(next.sign_in(), first.sign_in().body);
    assert_refused(&next, &old_token, "the token").await;
    let old_address = with_target(next.sign_in(), first.file.path.clone());
    assert_refused(&next, &old_address, "the address").await;
    assert_signed_in(&next, &next.sign_in(), "its own").await;
}

/// F5 and SEC-08: the launch address has a random part of its own, of full length like the token.
#[tokio::test]
async fn the_launch_has_secrets_of_its_own() {
    let meep = server().await;
    let secrets = secrets_of(&meep.file, &meep.browser);
    for secret in &secrets {
        assert_eq!(secret.len(), 2 * SECRET_BYTES);
        assert!(secret.bytes().all(|b| b"0123456789abcdef".contains(&b)));
    }
    let different: BTreeSet<&String> = secrets.iter().collect();
    assert_eq!(different.len(), secrets.len(), "two secrets are the same");
}

// The request.

/// POST only, with everything else right. No other method uses the token up.
#[tokio::test]
async fn a_get_is_refused() {
    let meep = server().await;
    for method in [
        "GET", "HEAD", "OPTIONS", "PUT", "PATCH", "DELETE", "MADEUP", "post",
    ] {
        let ask = with_method(meep.sign_in(), method);
        assert_refused(&meep, &ask, method).await;
    }
    assert_signed_in(&meep, &meep.sign_in(), "the POST").await;
}

/// FR-052: a token in an address would stay in the browser's history. An address with a query is
/// not the launch address, whatever else is right. What stands behind a `#` is cut off by the HTTP
/// library before Meep sees it: a token there counts for nothing, and it does not spoil a right form.
#[tokio::test]
async fn a_token_in_the_address_is_refused() {
    let meep = server().await;
    let (path, token) = (&meep.file.path, &meep.file.token);
    let in_query = format!("{path}?token={token}");
    let no_body = with_body(meep.sign_in(), String::new());
    for (ask, what) in [
        (with_target(no_body.clone(), in_query.clone()), "a POST"),
        (
            with_method(with_target(no_body, in_query.clone()), "GET"),
            "a GET",
        ),
        (with_target(meep.sign_in(), in_query), "and in the form"),
        (
            with_target(meep.sign_in(), format!("{path}?")),
            "an empty query",
        ),
        (
            with_target(meep.sign_in(), format!("{path}{token}")),
            "in the path",
        ),
        (
            with_target(
                with_body(meep.sign_in(), String::new()),
                format!("{path}#token={token}"),
            ),
            "behind a #",
        ),
    ] {
        assert_refused(&meep, &ask, what).await;
    }
    let cut_off = with_target(meep.sign_in(), format!("{path}#x"));
    assert_signed_in(&meep, &cut_off, "in the form, with a # in the address").await;
}

/// The launch file's request, with the right token, is good at the launch address alone: not at one
/// that looks like it, and not at a page's.
#[tokio::test]
async fn the_exemption_holds_on_no_other_route() {
    let meep = server().await;
    let random = random_part(&meep.file.path);
    for (target, what) in [
        ("/".to_string(), "no random part"),
        (format!("/{random}"), "no slash after it"),
        (format!("/{random}/more"), "a page under it"),
        (format!("/{random}//"), "two slashes after it"),
        (format!("//{random}/"), "two slashes before it"),
        (format!("/x/{random}/"), "further down"),
        (format!("/{}/", near_miss(random)), "one digit wrong"),
        (format!("/{}/", &random[1..]), "one digit less"),
        (meep.target(""), "the start page"),
        (meep.target("weak"), "another page"),
        (meep.target("missing"), "no page"),
    ] {
        assert_refused(&meep, &with_target(meep.sign_in(), target), what).await;
    }
    assert_signed_in(&meep, &meep.sign_in(), "the launch address").await;
}

/// Each part of the exemption by itself, at a page's address and with everything else a page asks
/// for. And the session's own request is worth nothing at the launch address.
#[tokio::test]
async fn a_page_is_exempt_from_nothing() {
    let meep = server().await;
    for method in ["GET", "POST"] {
        let ask = || meep.ask(method);
        let null = with_lines(ask(), &["Origin: null"]);
        assert_refused(&meep, &null, "Origin null").await;
        let cross_site = with_line(ask(), "Sec-Fetch-Site: cross-site");
        assert_refused(&meep, &cross_site, "cross-site").await;
        let no_cookie = with_cookies(ask(), vec![]);
        assert_refused(&meep, &no_cookie, "no cookie").await;
        let at_launch = with_target(ask(), meep.file.path.clone());
        assert_refused(&meep, &at_launch, "at the launch address").await;
        let reply = meep.send(&ask()).await;
        assert_eq!(reply.status, 200, "unchanged");
    }
}

/// The exemption is from three checks. Every other one holds at the launch address too, and what it
/// refuses uses nothing up. For `Expect: 100-continue` the one refusal also means that no
/// `100 Continue` came before it, which would show that the address was right.
#[tokio::test]
async fn every_other_check_holds_at_the_launch_address() {
    let meep = server().await;
    let ask = || meep.sign_in();
    let with_host = |host: Option<String>| Ask { host, ..ask() };
    let port = meep.address.port();
    let absolute = format!("{}{}", origin(meep.address), meep.file.path);
    let own_host = format!("Host: {}", meep.address);
    let mut causes = vec![
        (with_host(None), "no Host"),
        (with_host(Some(format!("localhost:{port}"))), "localhost"),
        (with_host(Some(format!("127.0.0.1:{port}"))), "127.0.0.1"),
        (with_host(Some(meep.address.ip().to_string())), "no port"),
        (with_target(ask(), absolute), "absolute-form"),
        (
            with_lines(ask(), &["Origin: http://example.test"]),
            "a foreign Origin",
        ),
        (
            with_lines(
                ask(),
                &["Origin: http://example.test", "Sec-Fetch-Site: cross-site"],
            ),
            "a foreign Origin, cross-site",
        ),
        (
            with_lines(ask(), &["Origin: null", "Sec-Fetch-Site: same-site"]),
            "same-site",
        ),
        (with_lines(ask(), &[]), "neither Origin nor Sec-Fetch-Site"),
    ];
    for line in [
        own_host.as_str(),
        "Via: 1.1 proxy",
        "Forwarded: for=192.0.2.1",
        "X-Forwarded-For: 192.0.2.1",
        "Upgrade: websocket",
        "Service-Worker: script",
        "Expect: 100-continue",
        "Expect: made-up",
        "Origin: null",
        "Sec-Fetch-Site: cross-site",
    ] {
        causes.push((with_line(ask(), line), "one line more"));
    }
    for (number, (ask, what)) in causes.iter().enumerate() {
        assert_refused(&meep, ask, &format!("cause {number}, {what}")).await;
    }
    assert_signed_in(&meep, &ask(), "without any of them").await;
}

/// A script's form names a character set and a form element's does not; both are the same form. No
/// other media type is, and one that is refused uses nothing up: the same launch still signs in.
#[tokio::test]
async fn only_a_plain_form_is_taken() {
    let meep = server().await;
    for content_type in [
        None,
        Some(""),
        Some("text/plain"),
        Some("application/json"),
        Some("multipart/form-data; boundary=x"),
        Some("application/x-www-form-urlencoded-x"),
        Some("text/plain; application/x-www-form-urlencoded"),
    ] {
        let ask = Ask {
            content_type,
            ..meep.sign_in()
        };
        let what = content_type.unwrap_or("no content type");
        assert_refused(&meep, &ask, what).await;
    }
    let twice = "Content-Type: application/x-www-form-urlencoded";
    assert_refused(&meep, &with_line(meep.sign_in(), twice), "named twice").await;
    assert_signed_in(&meep, &meep.sign_in(), "a plain form afterwards").await;
    for content_type in [
        "application/x-www-form-urlencoded;charset=UTF-8",
        "Application/X-WWW-Form-Urlencoded ; charset=utf-8",
    ] {
        let meep = server().await;
        let ask = Ask {
            content_type: Some(content_type),
            ..meep.sign_in()
        };
        assert_signed_in(&meep, &ask, content_type).await;
    }
}

/// A refused exchange gives no cookie and says nothing to other origins. `assert_refused` compares
/// whole answers; this one names the two headers that would do harm, for each kind of refusal.
#[tokio::test]
async fn a_refused_exchange_gives_nothing() {
    let meep = server().await;
    let wrong = with_body(meep.sign_in(), "token=synthetic".into());
    let get = with_method(meep.sign_in(), "GET");
    let options = with_method(meep.sign_in(), "OPTIONS");
    for ask in [wrong.clone(), get, options] {
        assert_gives_nothing(&meep.send(&ask).await);
    }
    assert_signed_in(&meep, &meep.sign_in(), "the exchange").await;
    for ask in [meep.sign_in(), wrong] {
        assert_gives_nothing(&meep.send(&ask).await);
    }
}

fn assert_gives_nothing(reply: &Reply) {
    assert_eq!(reply.status, 403);
    for (name, _) in &reply.headers {
        assert!(name != "set-cookie" && !name.starts_with("access-control-"));
    }
}

// Nothing in a log.

/// Where the child process of the next test writes this launch's secrets. Its presence makes the
/// child the child.
const SECRETS_FILE: &str = "MEEP_TEST_SECRETS_FILE";

/// The number of the check that the child process makes.
const NUMBER: &str = "00112233445566778899aabbccddeeff";

/// SEC-08 and FR-052: the token, both random parts, the proof's key, the number, the proof, the
/// request target and the `Referer` are in no log, error text or panic text. The test starts itself
/// once more as a program of its own, which makes the start-up check, signs in, is refused and opens
/// a page. Then one of its threads panics, printing the types that hold the secrets. Nothing in the
/// program's two outputs holds one. The program itself does not crash: a release build ends at a
/// panic, and what the operating system keeps of a crashed program is not looked at. (The typed log,
/// LOG-01, is not built yet.)
#[tokio::test]
async fn nothing_secret_is_in_a_log_or_an_error() {
    const NAME: &str = "nothing_secret_is_in_a_log_or_an_error";
    if let Some(file) = std::env::var_os(SECRETS_FILE) {
        return sign_in_and_panic(file.as_ref()).await;
    }
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("secrets");
    let ran = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(SECRETS_FILE, &file)
        .output()
        .expect("the child starts");
    assert!(ran.status.success(), "the child failed");
    let secrets = std::fs::read_to_string(&file).expect("the child wrote its secrets");
    let written = [ran.stdout, ran.stderr].concat();
    let written = String::from_utf8_lossy(&written);
    assert!(written.contains("synthetic panic: Exchange(..)"));
    let secrets: Vec<&str> = secrets.lines().collect();
    assert_eq!(secrets.len(), 13, "six of each launch, and the proof");
    for secret in secrets {
        assert_eq!(secret.len(), 2 * SECRET_BYTES);
        assert!(!written.contains(secret), "a secret was written");
    }
    assert!(!written.contains(NUMBER), "the number was written");
}

/// The six secrets of one launch, each without what frames it.
fn secrets_of(file: &Carried, browser: &SignedIn) -> Vec<String> {
    [
        random_part(&file.path),
        &file.token,
        &file.proof_key,
        random_part(&browser.address_prefix),
        between(&browser.set_cookie, "meep_session=", ";"),
        &browser.form_token,
    ]
    .map(str::to_string)
    .to_vec()
}

async fn sign_in_and_panic(file: &std::path::Path) {
    let meep = server().await;
    // The panic prints these, so their secrets must stay out of it as well.
    let (exchange, pass) = Exchange::begin().unwrap();
    let session = Session::generate().unwrap();
    let served = secrets_of(&meep.file, &meep.browser);
    let printed = secrets_of(&carried(&pass), &signed_in(&session));
    let proven = meep.send(&meep.check(NUMBER)).await;
    assert_eq!(proven.status, 200);
    let proof = vec![proven.body_text()];
    std::fs::write(file, [served, printed, proof].concat().join("\n")).unwrap();
    let from_launch = format!("Referer: {}{}", origin(meep.address), meep.file.path);
    let from_page = format!("Referer: {}{}", origin(meep.address), meep.target(""));
    assert_signed_in(&meep, &meep.sign_in(), "the exchange").await;
    assert_refused(&meep, &meep.sign_in(), "a second time").await;
    assert_refused(&meep, &meep.check(NUMBER), "a late check").await;
    for referer in [&from_launch, &from_page] {
        let opened = meep.send(&with_line(meep.ask("GET"), referer)).await;
        assert_eq!(opened.status, 200);
        let missing = with_target(meep.ask("GET"), meep.target("missing"));
        let missing = meep.send(&with_line(missing, referer)).await;
        assert_eq!(missing.status, 404);
        let refused = with_line(with_cookies(meep.ask("GET"), vec![]), referer);
        assert_refused(&meep, &refused, "no cookie").await;
    }
    let panicking = std::thread::spawn(move || {
        let shown = format!("{exchange:?} {pass:?}");
        let guard = Guard::new(meep.address, session, Arc::new(exchange));
        panic!("synthetic panic: {shown} {guard:?}");
    });
    assert!(panicking.join().is_err(), "the panic came");
}
