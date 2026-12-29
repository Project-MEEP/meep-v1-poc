//! The launch file's page and the start-up check it makes (spec 002 T138, T139; FR-052, FOUND-11,
//! SEC-08; SHELL work order slice 8).
//!
//! Two kinds of test, and they prove different things:
//! - **The check at the server** is asked over a real socket, as `support/mod.rs` explains, through
//!   Meep's own guard. The expected proof is calculated here from the contract's words.
//! - **The page** is read as text here. The tests show that the markup sends nothing and that the
//!   owner's texts stand in it. Of the script they check the wording only.
//!
//! What the script does is tested in `launch_page.test.mjs`, which runs it in Node against stand-ins
//! for a browser. **No browser is in either,** so these rules wait for the run in real browsers (SHELL
//! S2 slice 11), which has to show each of them:
//! 1. The number is fresh and has 128 bits. The check goes out without credentials, and a redirect
//!    ends it.
//! 2. Only status 200, the agreed media type and exactly 64 bytes of lowercase hex are compared. A
//!    byte order mark, a line end, one byte more or less, or another type is no proof.
//! 3. The comparison is the HMAC under this launch's key, for this address and this number.
//! 4. An answer that is late or never ends is given up after one limit, on the monotonic clock, also
//!    when the timer comes late.
//! 5. The token is sent only after that, once, in a form that is exactly `token=<token>`.
//! 6. The key is never sent.
//! 7. Every failure, one in the set-up included, shows the owner's warning, and never a blank page.
//!    Where the warning shows, nothing was sent and nothing arrives later.
//! 8. Nothing of the answer is shown or run, and nothing is loaded from elsewhere.
//! 9. With JavaScript on, the text for JavaScript that is off goes away.
//! 10. After the sign-in no launch file is in the tab's history, so Back does not lead to it. Only a
//!     browser that declines the replace keeps it there.
//!
//! macOS is left out because Meep does not launch there. No assertion prints a request, an answer or a
//! secret.
#![cfg(not(target_os = "macos"))]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use hmac::{Hmac, KeyInit, Mac};
use meep_web::launch::TokenEnd;
use sha2::Sha256;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use support::{
    Ask, Meep, Reply, answer, answer_when_retired_on_its_way, assert_refused, in_chunks, launch,
    launch_at, origin, the_refusal, with_body, with_cookies, with_line, with_lines, with_method,
    with_target,
};

/// Made-up numbers of the right form: 128 bits as 32 lowercase hex digits.
const NUMBER: &str = "000102030405060708090a0b0c0d0e0f";
const OTHER_NUMBER: &str = "f00102030405060708090a0b0c0d0e0f";

async fn server() -> Meep {
    launch(&mut HashSet::new()).await
}

/// The bytes that `digits` stand for.
fn from_hex(digits: &str) -> Vec<u8> {
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap())
        .collect()
}

/// The proof as `local-access.md` ("Start-up check") says it: HMAC-SHA-256 under the key the launch
/// file carries, over the label, the address with its port and the number, with a space between them.
fn proof_by_the_rule(meep: &Meep, number: &str) -> String {
    let key = from_hex(&meep.file.proof_key);
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&key).unwrap();
    let (ip, port) = (meep.address.ip(), meep.address.port());
    mac.update(format!("meep-launch-proof-v1 {ip}:{port} {number}").as_bytes());
    let proof = mac.finalize().into_bytes();
    proof.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `ask` gets the valid proof for `number`.
async fn assert_proven(meep: &Meep, ask: &Ask, number: &str, what: &str) -> Reply {
    let reply = meep.send(ask).await;
    assert_eq!(reply.status, 200, "{what}");
    assert!(
        reply.body_text() == proof_by_the_rule(meep, number),
        "{what}: not the proof"
    );
    reply
}

async fn assert_signs_in(meep: &Meep, what: &str) {
    let reply = meep.send(&meep.sign_in()).await;
    assert_eq!(reply.status, 200, "{what}");
    assert!(reply.header("set-cookie").is_some(), "{what}: no cookie");
}

// The check at the server.

/// Each number gets its own proof, as often as it is asked for, and nothing is used up: the token is
/// good afterwards.
#[tokio::test]
async fn the_answer_is_the_proof_for_the_number() {
    let meep = server().await;
    for number in [NUMBER, OTHER_NUMBER, NUMBER] {
        assert_proven(&meep, &meep.check(number), number, "a check").await;
    }
    let in_chunks = in_chunks(meep.check(NUMBER));
    assert_proven(&meep, &in_chunks, NUMBER, "in chunks").await;
    assert_signs_in(&meep, "after the checks").await;
}

/// Every header of the proof, by name: no cookie, no `Location`, and of the `Access-Control-*`
/// headers the one that SEC-08 allows, with its exact value. The body holds the proof only
/// (`assert_proven` compares all of it).
#[tokio::test]
async fn the_proof_has_these_headers_and_no_other() {
    let meep = server().await;
    let reply = assert_proven(&meep, &meep.check(NUMBER), NUMBER, "a check").await;
    let mut names: Vec<&str> = reply.headers.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "access-control-allow-origin",
            "cache-control",
            "connection",
            "content-length",
            "content-security-policy",
            "content-type",
            "date",
            "referrer-policy",
            "x-content-type-options",
        ]
    );
    for (name, value) in [
        ("access-control-allow-origin", "null"),
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        (
            "content-security-policy",
            "default-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
        ),
        ("referrer-policy", "same-origin"),
        ("content-type", "text/plain; charset=utf-8"),
    ] {
        assert_eq!(reply.header(name), Some(value), "{name}");
    }
}

/// SEC-05 and SEC-08: a valid proof has the CORS header and no other answer has any: not a page, one
/// that asks for it, the router's 404, a refusal here or elsewhere, a check that comes too late, and
/// not the exchange.
#[tokio::test]
async fn only_the_proof_route_has_the_cors_header() {
    let meep = server().await;
    let proof = meep.send(&meep.check(NUMBER)).await;
    assert_eq!(cors_headers(&proof), ["access-control-allow-origin"]);
    let page = |page: &str| with_target(meep.ask("GET"), meep.target(page));
    for (ask, status, what) in [
        (page(""), 200, "a page"),
        (page("weak"), 200, "a page that sets the header"),
        (page("missing"), 404, "no page"),
        (meep.ask("POST"), 200, "a change"),
        (with_cookies(meep.ask("GET"), vec![]), 403, "no cookie"),
        (
            with_target(meep.check(NUMBER), meep.target("")),
            403,
            "a check at a page's address",
        ),
        (meep.check("synthetic"), 403, "a wrong number"),
        (with_method(meep.check(NUMBER), "GET"), 403, "a GET"),
        (with_method(meep.check(NUMBER), "OPTIONS"), 403, "OPTIONS"),
        (
            with_body(meep.sign_in(), "token=synthetic".into()),
            403,
            "a wrong token",
        ),
        (meep.sign_in(), 200, "the exchange"),
        (meep.sign_in(), 403, "a reused token"),
        (meep.check(NUMBER), 403, "a check after the exchange"),
    ] {
        let reply = meep.send(&ask).await;
        assert_eq!(reply.status, status, "{what}");
        assert!(cors_headers(&reply).is_empty(), "{what}: a CORS header");
    }
}

fn cors_headers(reply: &Reply) -> Vec<&str> {
    let names = reply.headers.iter().map(|(name, _)| name.as_str());
    names
        .filter(|name| name.starts_with("access-control-"))
        .collect()
}

/// SEC-08: the number is exactly 32 lowercase hex digits, alone in its form. Any other form gets the
/// one refusal, and uses nothing up.
#[tokio::test]
async fn a_number_of_the_wrong_form_is_refused() {
    let meep = server().await;
    let right = format!("number={NUMBER}");
    let token = &meep.sign_in().body;
    for (body, what) in [
        (String::new(), "no body"),
        ("number=".to_string(), "an empty number"),
        (NUMBER.to_string(), "no field name"),
        (format!("number={}", &NUMBER[1..]), "one digit less"),
        (format!("{right}0"), "one digit more"),
        (
            format!("number={}", NUMBER.to_uppercase()),
            "capital digits",
        ),
        (format!("number={}g", &NUMBER[1..]), "not a digit"),
        (format!("{right}\r\n"), "a line end after it"),
        (format!("Number={NUMBER}"), "the name in capitals"),
        (format!("{right}&{right}"), "the number twice"),
        (format!("{right}&a=1"), "a second field"),
        (format!("a=1&{right}"), "a field before it"),
        (format!("{right}&{token}"), "both forms, the number first"),
        (format!("{token}&{right}"), "both forms, the token first"),
    ] {
        assert_refused(&meep, &with_body(meep.check(NUMBER), body), what).await;
    }
    assert_proven(&meep, &meep.check(NUMBER), NUMBER, "the right form").await;
    assert_signs_in(&meep, "after the refusals").await;
}

/// SEC-08: the check ends with the token. After the exchange the address gives the one refusal.
#[tokio::test]
async fn the_check_is_refused_after_the_exchange() {
    let meep = server().await;
    assert_proven(&meep, &meep.check(NUMBER), NUMBER, "before it").await;
    assert_signs_in(&meep, "the exchange").await;
    for number in [NUMBER, OTHER_NUMBER] {
        assert_refused(&meep, &meep.check(number), "after the exchange").await;
    }
}

/// The last millisecond is good, the 60th second is not. A check that came too late ends the token
/// too, and both stay dead, also on a clock that goes back.
#[tokio::test]
async fn the_check_is_refused_after_60_seconds() {
    let passed = Arc::new(AtomicU64::new(0));
    let (start, shown) = (Instant::now(), Arc::clone(&passed));
    let clock = move || start + Duration::from_millis(shown.load(Ordering::SeqCst));
    let meep = launch_at(&mut HashSet::new(), clock).await;
    passed.store(59_999, Ordering::SeqCst);
    assert_proven(&meep, &meep.check(NUMBER), NUMBER, "59.999 seconds").await;
    passed.store(60_000, Ordering::SeqCst);
    assert_refused(&meep, &meep.check(NUMBER), "60 seconds").await;
    passed.store(0, Ordering::SeqCst);
    assert_refused(&meep, &meep.check(NUMBER), "dead for good").await;
    assert_refused(&meep, &meep.sign_in(), "and the token with it").await;
}

/// A retire ends the check with the token. A retire after the exchange does not bring it back.
#[tokio::test]
async fn the_check_is_refused_after_a_retire() {
    let meep = server().await;
    assert_proven(&meep, &meep.check(NUMBER), NUMBER, "before it").await;
    assert_eq!(meep.exchange.retire(), TokenEnd::NoExchange);
    for number in [NUMBER, OTHER_NUMBER] {
        assert_refused(&meep, &meep.check(number), "retired").await;
    }
    let meep = server().await;
    assert_signs_in(&meep, "the exchange").await;
    assert_eq!(meep.exchange.retire(), TokenEnd::Exchanged);
    assert_refused(&meep, &meep.check(NUMBER), "used, then retired").await;
}

/// A check that is on its way when the exchange is retired gets the one refusal and no proof. (Nothing
/// shows from outside how far the guard had got; `src/launch.rs` tests a retire between its steps.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_retire_ends_a_check_on_its_way() {
    let meep = server().await;
    let refusal = the_refusal(&meep, "POST").await;
    let received = answer_when_retired_on_its_way(&meep, &meep.check(NUMBER)).await;
    assert!(received == refusal, "not the one refusal");
}

/// The exemption for the launch file is as narrow for the check as for the exchange: every other
/// check of the request holds, only POST is taken, and only a plain form.
#[tokio::test]
async fn every_other_rule_holds_for_the_check() {
    let meep = server().await;
    let ask = || meep.check(NUMBER);
    let port = meep.address.port();
    let absolute = format!("{}{}", origin(meep.address), meep.file.path);
    let own_host = format!("Host: {}", meep.address);
    let mut causes = vec![
        (
            Ask {
                host: None,
                ..ask()
            },
            "no Host",
        ),
        (
            Ask {
                host: Some(format!("localhost:{port}")),
                ..ask()
            },
            "localhost",
        ),
        (with_target(ask(), absolute), "absolute-form"),
        (
            with_target(ask(), format!("{}?number={NUMBER}", meep.file.path)),
            "a query",
        ),
        (
            with_lines(
                ask(),
                &["Origin: http://example.test", "Sec-Fetch-Site: cross-site"],
            ),
            "a foreign Origin",
        ),
        (
            with_lines(ask(), &["Origin: null", "Sec-Fetch-Site: same-site"]),
            "same-site",
        ),
        (with_lines(ask(), &[]), "neither Origin nor Sec-Fetch-Site"),
        (
            Ask {
                content_type: Some("application/json"),
                ..ask()
            },
            "not a form",
        ),
        (
            Ask {
                content_type: None,
                ..ask()
            },
            "no content type",
        ),
    ];
    for line in [
        own_host.as_str(),
        "Via: 1.1 proxy",
        "Forwarded: for=192.0.2.1",
        "X-Forwarded-For: 192.0.2.1",
        "Upgrade: websocket",
        "Service-Worker: script",
        "Expect: 100-continue",
        "Origin: null",
        "Sec-Fetch-Site: cross-site",
    ] {
        causes.push((with_line(ask(), line), "one line more"));
    }
    for method in ["GET", "HEAD", "OPTIONS", "PUT", "DELETE", "MADEUP"] {
        causes.push((with_method(ask(), method), method));
    }
    // What a browser would send ahead of a request that is not a plain form.
    let preflight = Ask {
        body: String::new(),
        ..with_line(
            with_method(ask(), "OPTIONS"),
            "Access-Control-Request-Method: POST",
        )
    };
    causes.push((preflight, "a preflight"));
    for (number, (ask, what)) in causes.iter().enumerate() {
        assert_refused(&meep, ask, &format!("cause {number}, {what}")).await;
    }
    assert_proven(&meep, &ask(), NUMBER, "without any of them").await;
}

/// The launch address has a random part of its own, and neither opens what the other does: a check
/// is good at the launch address alone, and the session's request is worth nothing there.
#[tokio::test]
async fn the_check_is_answered_at_the_launch_address_only() {
    let meep = server().await;
    assert!(meep.file.path != meep.browser.address_prefix);
    let launch_path = meep.file.path.trim_matches('/');
    for (target, what) in [
        ("/".to_string(), "no random part"),
        (format!("/{launch_path}"), "no slash after it"),
        (format!("/{launch_path}/more"), "a page under it"),
        (meep.target(""), "the start page"),
        (meep.target("missing"), "no page"),
    ] {
        assert_refused(&meep, &with_target(meep.check(NUMBER), target), what).await;
    }
    let with_session = with_cookies(meep.check(NUMBER), vec![meep.cookie().into_bytes()]);
    let at_page = with_target(with_session, meep.target(""));
    assert_refused(&meep, &at_page, "at the start page, with the cookie").await;
    let session_at_launch = with_target(meep.ask("POST"), meep.file.path.clone());
    assert_refused(&meep, &session_at_launch, "the session's form").await;
}

/// A second launch has another key: what the one answers is no proof of the other, so an old launch
/// file cannot take another Meep for its own.
#[tokio::test]
async fn a_proof_is_good_for_one_launch() {
    let mut used = HashSet::new();
    let (first, next) = (launch(&mut used).await, launch(&mut used).await);
    let answer = assert_proven(&next, &next.check(NUMBER), NUMBER, "its own").await;
    assert!(first.file.proof_key != next.file.proof_key, "one key twice");
    assert!(answer.body_text() != proof_by_the_rule(&first, NUMBER));
    let old_address = with_target(next.check(NUMBER), first.file.path.clone());
    assert_refused(&next, &old_address, "the first one's address").await;
}

/// The refusal of a check is the one refusal, and it says nothing to other origins and sets nothing.
#[tokio::test]
async fn a_refused_check_gives_nothing() {
    let meep = server().await;
    let refusal = the_refusal(&meep, "POST").await;
    let refused = answer(&meep, &meep.check("synthetic")).await;
    assert!(refused == refusal, "not the one refusal");
    let refused = refused.to_ascii_lowercase();
    assert!(!refused.contains("access-control-") && !refused.contains("set-cookie"));
}

// The page, read as text.

/// The page's markup and its script, each without the other.
struct Page {
    markup: String,
    script: String,
}

impl Page {
    fn of(meep: &Meep) -> Self {
        let (before, rest) = meep.page.split_once("<script").expect("a script");
        let (tag, rest) = rest.split_once('>').expect("the end of its tag");
        let (script, after) = rest.split_once("</script>").expect("its end");
        assert!(!after.contains("<script"), "a second script");
        Self {
            markup: format!("{before}<script{tag}></script>{after}"),
            script: collapsed(script),
        }
    }

    /// The script says this, and says it once.
    fn says(&self, code: &str) {
        assert_eq!(
            self.script.matches(code).count(),
            1,
            "in the script: {code}"
        );
    }
}

/// `text` with one space for every run of spaces and line ends.
fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The paragraphs of the page: everything it could show.
const NEEDS_JAVASCRIPT: &str = "<p id=\"launch-needs-javascript\">Meep needs JavaScript to open. \
    Turn it on in your browser, then open Meep again.</p>";
const CHECK_FAILED: &str = "<p id=\"launch-check-failed\" role=\"alert\" hidden>This page could not \
    confirm that it reached Meep, so it stopped and did not sign you in. Close this page and open \
    Meep again. If this keeps happening, your browser may be sending pages through another computer \
    (a proxy). Ask someone who looks after this computer.</p>";

/// The whole markup, word for word, for this launch. So it carries this launch's values and no
/// others, shows the owner's text for JavaScript that is off, keeps the other text hidden, and has
/// nothing else: no form, no link, no button, and nothing that a browser loads or follows by itself.
#[tokio::test]
async fn javascript_off_shows_what_to_do() {
    let meep = server().await;
    let expected = format!(
        "<!doctype html> <html lang=\"en\"> <meta charset=\"utf-8\"> <title>Meep</title> \
         {NEEDS_JAVASCRIPT} {CHECK_FAILED} \
         <script data-host=\"{}\" data-path=\"{}\" data-token=\"{}\" data-proof-key=\"{}\"></script> \
         </html>",
        meep.address, meep.file.path, meep.file.token, meep.file.proof_key
    );
    assert!(collapsed(&Page::of(&meep).markup) == expected);
}

/// The script holds nothing of the launch, and it has no way but these to send, load, run, show or
/// keep something: one request, one form, one second page made here, and two texts that are there
/// already.
#[tokio::test]
async fn the_page_loads_nothing_from_elsewhere() {
    let mut used = HashSet::new();
    let (first, next) = (launch(&mut used).await, launch(&mut used).await);
    let page = Page::of(&first);
    assert!(page.script == Page::of(&next).script, "it differs");
    for once in [
        "fetch(",
        "form.submit()",
        "document.forms[0].submit()",
        "location.replace(",
        " + form.outerHTML + ",
        "http://",
        "createElement(\"form\")",
        "createElement(\"input\")",
    ] {
        page.says(once);
    }
    assert_eq!(page.script.matches("createElement").count(), 2);
    assert_eq!(page.script.matches(".submit()").count(), 2);
    assert_eq!(page.script.matches("location").count(), 1);
    assert_eq!(page.script.matches("window").count(), 2);
    assert_eq!(page.script.matches("window.stop();").count(), 2);
    assert_eq!(page.script.matches("outerHTML").count(), 1, "read, not set");
    for never in [
        "https:",
        "import(",
        "eval",
        "Function(",
        "innerHTML",
        "insertAdjacent",
        "textContent",
        "innerText",
        "document.write",
        "setAttribute",
        "XMLHttpRequest",
        "sendBeacon",
        "WebSocket",
        "EventSource",
        "Worker",
        "history.",
        "open(",
        "postMessage",
        "Storage",
        "cookie",
        "console",
    ] {
        assert!(!page.script.contains(never), "the script says {never}");
    }
}

/// SEC-08: a fresh number of 128 bits, sent as the check's form, without credentials and without
/// following a redirect.
#[tokio::test]
async fn the_check_is_sent_as_the_rules_say() {
    let page = Page::of(&server().await);
    for code in [
        "const addressOf = (launch) => \"http://\" + launch.host + launch.path;",
        "const number = toHex(crypto.getRandomValues(new Uint8Array(16)));",
        "const answer = await fetch(addressOf(launch), { method: \"POST\", \
         headers: { \"Content-Type\": \"application/x-www-form-urlencoded\" }, \
         body: \"number=\" + number, credentials: \"omit\", redirect: \"error\", \
         cache: \"no-store\", referrerPolicy: \"no-referrer\", signal, });",
    ] {
        page.says(code);
    }
}

/// SEC-08: the token leaves only after a valid proof. The script compares the answer with the proof
/// for its own number, by the browser's own HMAC, and only a plain yes sends the token.
#[tokio::test]
async fn a_wrong_proof_sends_no_token() {
    let page = Page::of(&server().await);
    for code in [
        "if (!/^[0-9a-f]{64}$/.test(proof)) { return false; }",
        "const algorithm = { name: \"HMAC\", hash: \"SHA-256\" };",
        "const message = \"meep-launch-proof-v1 \" + launch.host + \" \" + number;",
        "return crypto.subtle.verify( \"HMAC\", key, fromHex(proof), \
         new TextEncoder().encode(message));",
        "const reached = await reachedMeep(launch); \
         if (reached === true) { sendToken(launch); return; }",
    ] {
        page.says(code);
    }
    assert_eq!(page.script.matches("sendToken").count(), 2, "made and used");
    assert_eq!(page.script.matches("return true").count(), 0);
}

/// `local-access.md`, "Start-up check": a proof has status 200, the one media type, and a body of
/// exactly 64 bytes, each a lowercase hex digit. The script counts the bytes as they come and turns
/// each into one character, so that no decoder can drop some of them (a byte order mark) first.
#[tokio::test]
async fn only_an_answer_of_the_exact_form_is_compared() {
    let page = Page::of(&server().await);
    for code in [
        "const proofLength = 64;",
        "const proofType = \"text/plain; charset=utf-8\";",
        "answer.status === 200 && answer.headers.get(\"Content-Type\") === proofType;",
        "const bytes = new Uint8Array(proofLength);",
        "if (done) { return String.fromCharCode(...bytes.subarray(0, length)); }",
        "if (length + value.length > proofLength) { throw new Error(\"not a proof\"); }",
        "bytes.set(value, length); length += value.length;",
        "if (!hasProofForm) { return false; }",
        "return isProofOf(launch, number, await readProof(answer));",
    ] {
        page.says(code);
    }
    assert!(!page.script.contains("TextDecoder"));
    assert!(!page.script.contains(".text()"));
}

/// The media type that the script asks for is the one that Meep's own answer has.
#[tokio::test]
async fn the_page_asks_for_the_type_that_meep_sends() {
    let meep = server().await;
    let answer = assert_proven(&meep, &meep.check(NUMBER), NUMBER, "a check").await;
    let sent = answer.header("content-type").expect("a content type");
    Page::of(&meep).says(&format!("const proofType = \"{sent}\";"));
    assert_eq!(answer.body.len(), 64);
}

/// SEC-08: a late answer is no proof. One constant holds the limit. It is one for the whole check, the
/// comparison included: the first to end decides, the check or the timer. The time is read on the
/// monotonic clock afterwards, because a timer may come late.
#[tokio::test]
async fn a_late_answer_is_given_up() {
    let page = Page::of(&server().await);
    for code in [
        "const waitMilliseconds = 10000;",
        "const reachedMeep = async (launch) => { \
         const deadline = performance.now() + waitMilliseconds;",
        "timer = setTimeout(() => resolve(false), waitMilliseconds);",
        "const isProven = await Promise.race([askForProof(launch, stop.signal), tooLate]); \
         return isProven && performance.now() < deadline;",
        "finally { clearTimeout(timer); stop.abort(); }",
    ] {
        page.says(code);
    }
    assert_eq!(page.script.matches("10000").count(), 1);
    assert_eq!(page.script.matches("waitMilliseconds").count(), 3);
    assert!(!page.script.contains("Date"), "a clock that can be set");
}

/// SEC-08: whatever fails, the set-up included, ends in the owner's warning and sends nothing. So
/// everything that can fail stands inside the one `try`, and nothing but a sent token skips the
/// warning.
#[tokio::test]
async fn every_failure_shows_the_warning() {
    let page = Page::of(&server().await);
    page.says(
        "const openMeep = async () => { try { \
         const launch = { ...document.currentScript.dataset }; \
         const reached = await reachedMeep(launch); \
         if (reached === true) { sendToken(launch); return; } \
         } catch { \
         // Whatever failed, no token was sent. \
         } stopWithWarning(); };",
    );
    page.says(
        "const stopWithWarning = () => { show(\"launch-check-failed\", true); window.stop(); };",
    );
    assert!(
        page.script
            .ends_with("show(\"launch-needs-javascript\", false); openMeep();")
    );
}

/// SEC-08: the key is used to check the proof and for nothing else, and the browser is told not to
/// give it out again.
#[tokio::test]
async fn the_proof_key_is_never_sent() {
    let page = Page::of(&server().await);
    page.says(
        "const key = await crypto.subtle.importKey( \"raw\", fromHex(launch.proofKey), algorithm, \
         false, [\"verify\"]);",
    );
    page.says("proofKey");
    page.says("const launch = { ...document.currentScript.dataset };");
}

/// The exchange's form is exactly `token=<token>`: one hidden field, and no button with a name. The
/// second page holds that form and nothing else that could send or load.
#[tokio::test]
async fn the_form_sends_exactly_the_token() {
    let page = Page::of(&server().await);
    page.says(
        "const tokenForm = (launch) => { const field = document.createElement(\"input\"); \
         field.type = \"hidden\"; field.name = \"token\"; field.value = launch.token; \
         const form = document.createElement(\"form\"); form.method = \"post\"; \
         form.action = addressOf(launch); form.append(field); return form; };",
    );
    page.says(
        "const page = \"<!doctype html><title>Meep</title>\" + form.outerHTML + \
         \"<script>document.forms[0].submit();<\\/script>\";",
    );
    page.says("launch.token");
}

/// Owner, 2026-12-28 ("Yes, normal pattern"): the page takes itself out of the browser's history. The
/// timer for a browser that declines is set only after `replace` has returned. It first stops a page
/// change that is still on its way, and sends nothing once more than 2 seconds have passed.
#[tokio::test]
async fn the_page_leaves_the_history() {
    let page = Page::of(&server().await);
    for code in [
        "const directSendMilliseconds = 1000;",
        "const directSendLimitMilliseconds = 2000;",
        "const startedAt = performance.now(); \
         location.replace(URL.createObjectURL(new Blob([page], { type: \"text/html\" }))); \
         // Only now: a replace that throws at once ends in the warning, and no timer may send after \
         that. \
         setTimeout(() => sendDirectly(form, startedAt), directSendMilliseconds); };",
        "const sendDirectly = (form, startedAt) => { try { \
         window.stop(); document.body.append(form); \
         // Right before the submit, so that everything above counts. \
         if (performance.now() - startedAt <= directSendLimitMilliseconds) { \
         form.submit(); return; } \
         } catch { \
         // The form was not sent. \
         } stopWithWarning(); };",
    ] {
        page.says(code);
    }
    assert_eq!(page.script.matches("sendDirectly").count(), 2);
}

/// With JavaScript on, the text for the other case goes first of all. While the check runs the page
/// shows nothing.
#[tokio::test]
async fn the_texts_are_shown_and_hidden_not_written() {
    let page = Page::of(&server().await);
    page.says("const show = (id, visible) => { document.getElementById(id).hidden = !visible; };");
    page.says("show(\"launch-needs-javascript\", false); openMeep();");
    assert_eq!(page.script.matches("show(").count(), 2);
}

/// The written launch file is this page, readable by its user only (slice 6 tests how it is written).
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn the_launch_file_holds_the_page() {
    use meep_storage::lock::{self, LockOutcome};
    use meep_web::launch::Exchange;
    use meep_web::launch::testing::carried;
    use meep_web::launch_page::write_launch_page;
    use std::net::SocketAddrV4;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("store");
    std::fs::create_dir(&store).unwrap();
    let LockOutcome::Acquired(lock) = lock::acquire(&store) else {
        panic!("the store lock was not taken");
    };
    let (_exchange, pass) = Exchange::begin().unwrap();
    let carried = carried(&pass);
    let address: SocketAddrV4 = "127.1.2.3:4567".parse().unwrap();
    let written = write_launch_page(&lock, &root.path().join("launch"), pass, address).unwrap();
    let path = written.file.path();
    let page = std::fs::read_to_string(path).unwrap();
    for (value, what) in [
        ("127.1.2.3:4567", "the address"),
        (carried.path.as_str(), "the path"),
        (carried.token.as_str(), "the token"),
        (carried.proof_key.as_str(), "the key"),
    ] {
        assert_eq!(page.matches(value).count(), 1, "{what}");
    }
    assert!(!page.contains("[["), "a place without its value");
    #[cfg(windows)]
    assert!(meep_durable::judge_new_file(&std::fs::File::open(path).unwrap()).unwrap());
    #[cfg(unix)]
    let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    #[cfg(unix)]
    assert_eq!(mode, 0o600);
}
