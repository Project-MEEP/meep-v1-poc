//! No network-client crate is in the dependency tree (spec 002 T112; FR-027, EGRESS-01). The ban
//! list is read from `deny.toml` and checked against every package in `Cargo.lock`; both files are
//! only read. The feature bans in `deny.toml` (hyper's and hyper-util's client side) are not
//! visible in the lock file; the `deps` CI job (cargo-deny) checks those.
//!
//! The second half of T112, that Meep makes no outbound connection when started, waits for S2:
//! in S1 `main` starts nothing (SHELL work order, D203).
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

const WORKSPACE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(name: &str) -> String {
    std::fs::read_to_string(format!("{WORKSPACE}/{name}")).expect(name)
}

/// The value of `key = "value"` when `line` starts with that key (after any `{`).
fn quoted_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let line = line.trim_start_matches(['{', ' ', '\t']);
    let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    let rest = rest.trim_start().strip_prefix('"')?;
    rest.split_once('"').map(|(value, _)| value)
}

/// The crate names in the `deny = [ ... ]` list of the `[bans]` table.
fn banned_crates(deny_toml: &str) -> BTreeSet<String> {
    let mut table = "";
    let mut in_list = false;
    let mut banned = BTreeSet::new();
    for line in deny_toml.lines().map(str::trim) {
        if line.starts_with('[') && !in_list {
            table = line;
            continue;
        }
        if table == "[bans]" && line.starts_with("deny") && line.ends_with('[') {
            in_list = true;
            continue;
        }
        if in_list {
            if line.starts_with(']') {
                in_list = false;
            } else if let Some(name) = quoted_value(line, "crate") {
                banned.insert(name.to_string());
            }
        }
    }
    banned
}

/// Every package name in `Cargo.lock`.
fn locked_crates(lock: &str) -> BTreeSet<String> {
    lock.lines()
        .filter_map(|line| quoted_value(line, "name"))
        .map(str::to_string)
        .collect()
}

#[test]
fn no_banned_network_client_crate_is_in_the_lock_file() {
    let banned = banned_crates(&read("deny.toml"));
    // A check that cannot run fails (PL-56): an unreadable or empty ban list is a failure.
    for expected in ["reqwest", "ureq", "hyper-tls", "isahc", "curl", "surf"] {
        assert!(
            banned.contains(expected),
            "{expected} missing from the parsed ban list"
        );
    }
    let locked = locked_crates(&read("Cargo.lock"));
    assert!(locked.contains("meep-web"), "Cargo.lock was not parsed");
    let found: Vec<&String> = banned.intersection(&locked).collect();
    assert!(
        found.is_empty(),
        "banned network-client crates in Cargo.lock: {found:?}"
    );
}

/// The parser finds a banned crate when one is in a lock file, so the test above can fail.
#[test]
fn a_banned_crate_in_a_lock_file_is_found() {
    let banned = banned_crates("[bans]\ndeny = [\n  { crate = \"reqwest\" },\n]\n");
    let locked = locked_crates("[[package]]\nname = \"reqwest\"\nversion = \"0.12.0\"\n");
    assert_eq!(banned.intersection(&locked).count(), 1);
}
