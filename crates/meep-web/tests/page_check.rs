//! Meep's side of the page check (spec 010 FR-040, D207; spec 002 T161; `local-access.md`, "Page check"). Raw
//! HTTP over a real socket, as in the other server tests. What the script does with the answer is tested in
//! `page_check.test.mjs`, which runs it in Node against stand-ins for a browser.
//!
//! Every value here is made up, or random and made by the test. No failing test prints a secret.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(not(target_os = "macos"))]

mod support;

use axum::routing::get;
use axum::{Extension, Router};
use hmac::{Hmac, KeyInit, Mac};
use meep_web::page_check::PageCheck;
use sha2::Sha256;
use std::collections::HashSet;
use support::{
    Ask, Meep, assert_refused, launch, launch_pages, the_refusal, with_body, with_cookies,
    with_target,
};

const NUMBER: &str = "000102030405060708090a0b0c0d0e0f";

/// The script's question as a browser sends it.
fn question(meep: &Meep, query: &str) -> Ask {
    let target = meep.target(&format!("page-check{query}"));
    let lines = [
        "Sec-Fetch-Site: same-origin",
        "Sec-Fetch-Mode: same-origin",
        "Sec-Fetch-Dest: empty",
    ];
    let lines = lines.map(str::to_string).to_vec();
    Ask {
        lines,
        ..with_target(meep.ask("GET"), target)
    }
}

fn number_query(number: &str) -> String {
    format!("?number={number}")
}

/// HMAC-SHA-256 over `label`, the address and the number, written out from the contract.
fn proof_by_the_rule(meep: &Meep, key: &str, label: &str) -> String {
    let key: Vec<u8> = (0..key.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&key[at..at + 2], 16).unwrap())
        .collect();
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&key).unwrap();
    mac.update(format!("{label} {} {NUMBER}", meep.address).as_bytes());
    let proof = mac.finalize().into_bytes();
    proof.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// FR-040 (breaks: another key, label, address or number is signed; the answer has another form): the proof is
/// the one the page can check with the key it holds.
#[tokio::test]
async fn the_answer_is_the_proof_under_the_key_of_the_page() {
    let meep = launch(&mut HashSet::new()).await;
    let reply = meep.send(&question(&meep, &number_query(NUMBER))).await;
    assert_eq!(reply.status, 200);
    let kind = reply.header("content-type");
    assert_eq!(kind, Some("text/plain; charset=utf-8"));
    let key = &meep.browser.page_key;
    assert!(reply.body_text() == proof_by_the_rule(&meep, key, "meep-page-proof-v1"));
    assert!(reply.body_text() != proof_by_the_rule(&meep, key, "meep-launch-proof-v1"));
}

/// SEC-08 (breaks: the two proofs share a key): the launch file's key proves nothing to a page.
#[tokio::test]
async fn the_key_is_not_the_launch_files_and_is_new_at_every_launch() {
    let mut used = HashSet::new();
    let (first, next) = (launch(&mut used).await, launch(&mut used).await);
    assert!(first.browser.page_key != first.file.proof_key);
    assert!(first.browser.page_key != first.browser.form_token);
    assert!(first.browser.page_key != next.browser.page_key);
}

/// Only 32 lowercase hex digits are a number (breaks: whatever a request holds is signed).
#[tokio::test]
async fn another_query_gets_no_proof() {
    let meep = launch(&mut HashSet::new()).await;
    let upper = number_query(&NUMBER.to_uppercase());
    let longer = number_query(&format!("{NUMBER}0"));
    let second = number_query(&format!("{NUMBER}&a=1"));
    for query in ["", "?", "?number=", &upper, &longer, &second] {
        let reply = meep.send(&question(&meep, query)).await;
        assert_eq!((reply.status, reply.body.len()), (400, 0), "{query}");
    }
}

/// FOUND-11, FR-021 (breaks: the two addresses stand in front of the guard): without the cookie neither answers,
/// and a question as a change needs the form token.
#[tokio::test]
async fn nothing_answers_without_the_cookie() {
    let meep = launch(&mut HashSet::new()).await;
    for target in ["page_check.js", "page-check?number=00"] {
        let ask = with_target(meep.ask("GET"), meep.target(target));
        assert_refused(&meep, &with_cookies(ask, Vec::new()), target).await;
    }
    let change = with_target(meep.ask("POST"), meep.target("page-check"));
    let change = with_body(change, format!("number={NUMBER}"));
    assert_refused(&meep, &change, "a change without the form token").await;
}

/// SEC-05 (breaks: a browser that heeds `nosniff` does not run the script; the text of it is another).
#[tokio::test]
async fn the_script_comes_from_meep_as_a_script() {
    let meep = launch(&mut HashSet::new()).await;
    let ask = with_target(meep.ask("GET"), meep.target("page_check.js"));
    let reply = meep.send(&ask).await;
    assert_eq!(reply.status, 200);
    let kind = reply.header("content-type");
    assert_eq!(kind, Some("text/javascript; charset=utf-8"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert!(reply.body_text() == include_str!("../src/page_check.js"));
}

/// FOUND-11 (breaks: the page gets no key, or another one than the answer uses; the key shows in Debug): a page
/// gets the key for its script, and a request without the cookie gets neither the page nor the key.
#[tokio::test]
async fn a_page_gets_the_key_and_only_a_request_with_the_cookie_gets_the_page() {
    let shown = |Extension(check): Extension<PageCheck>| async move {
        ([("x-debug", format!("{check:?}"))], check.key_text())
    };
    let pages = Router::new().route("/", get(shown));
    let meep = launch_pages(&mut HashSet::new(), pages).await;
    let reply = meep.send(&meep.ask("GET")).await;
    let given = reply.body_text();
    assert!(given == meep.browser.page_key, "this session's own");
    let debug = reply.header("x-debug").unwrap();
    assert!(debug.contains("PageCheck") && !debug.contains(&given));
    let no_cookie = with_cookies(meep.ask("GET"), Vec::new());
    assert_refused(&meep, &no_cookie, "no cookie").await;
    assert!(!the_refusal(&meep, "GET").await.contains(&given));
}
