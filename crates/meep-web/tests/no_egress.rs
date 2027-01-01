//! No network-client crate is in the dependency tree (spec 002 T112; FR-027, EGRESS-01). The ban
//! list is read from `deny.toml` and checked against every package in `Cargo.lock`; both files are
//! only read. The feature bans in `deny.toml` (hyper's and hyper-util's client side) are not
//! visible in the lock file; the `deps` CI job (cargo-deny) checks those.
//!
//! The second half of T112, that Meep makes no outbound connection when started, is a check of the
//! source, not a run: see `no_client_socket_is_in_the_source` for what it proves and what it does not.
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

/// Every `.rs` file under `dir`.
fn rust_files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a source folder") {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// The program's own code: without comments, each line up to its `//`, and without its test modules, each from
/// its `mod name {` after `#[cfg(test)]` to the `}` at the start of a line. What follows a `//` inside a string is
/// not seen.
fn program_code(text: &str) -> String {
    let (mut code, mut test_only, mut in_tests) = (String::new(), false, false);
    for line in text.lines() {
        if in_tests {
            in_tests = line != "}";
        } else if test_only && line.starts_with("mod ") && line.ends_with('{') {
            in_tests = true;
        } else {
            code.push_str(line.split("//").next().unwrap_or(""));
            code.push('\n');
        }
        test_only = line == "#[cfg(test)]" || (test_only && line.starts_with("#["));
    }
    code
}

/// T112, second half (FR-027, EGRESS-01). **What this proves:** in the program code of every crate of
/// the workspace no type or call that can make an outbound connection or look up a name is named
/// (std's `TcpStream`, `UdpSocket`, `ToSocketAddrs` and the like, tokio's too), and the only sockets
/// that are created, `TcpListener::bind` and the Windows `Socket::new`, are in `address.rs`, which binds
/// `127.x.y.z` only (`pick_address`), so a start opens nothing but that listener. The dependency test
/// above cannot see this: `std::net` is not a package.
///
/// **What it does not prove:** that a dependency makes no connection (the ban list and cargo-deny
/// check the named client packages only), that no child process does (`opener` starts the owner's
/// browser on a local file; the browser is not Meep), or anything about a run. A run-time proof,
/// a started Meep in a child process behind a listener that must stay silent, needs the whole start
/// (store, key, launch folder) and would show less: a connection to another address is not seen by a
/// listener that the connection never reaches. So there is no such test.
#[test]
fn no_client_socket_is_in_the_source() {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(format!("{WORKSPACE}/crates")).expect("the crates folder") {
        let src = entry.expect("a crate folder").path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    // A check that cannot run fails (PL-56).
    assert!(
        files.iter().any(|f| f.ends_with("meep-web/src/address.rs")),
        "address.rs was not found among {} files",
        files.len()
    );
    let client = [
        "TcpStream",
        "UdpSocket",
        "TcpSocket",
        "UnixStream",
        "connect_timeout",
        "lookup_host",
        "to_socket_addrs",
        "ToSocketAddrs",
    ];
    let creators = ["TcpListener::bind", "Socket::new", "from_std"];
    let mut listener_files = Vec::new();
    for file in &files {
        let code = program_code(&std::fs::read_to_string(file).expect("a source file"));
        for name in client {
            assert!(!code.contains(name), "{} names {name}", file.display());
        }
        if creators.iter().any(|name| code.contains(name)) {
            listener_files.push(file.clone());
        }
    }
    assert_eq!(
        listener_files.len(),
        1,
        "sockets are created in: {listener_files:?}"
    );
    assert!(listener_files[0].ends_with("meep-web/src/address.rs"));
    let address = program_code(&std::fs::read_to_string(&listener_files[0]).unwrap());
    assert!(address.contains("0x7F00_0000 | host"), "not loopback only");
}

/// The scan finds a client type in program code, and not in a comment or a test module.
#[test]
fn the_scan_sees_a_client_type_in_program_code_only() {
    assert!(program_code("fn a() { TcpStream::connect(x); }").contains("TcpStream"));
    assert!(!program_code("// TcpStream\nfn a() {}").contains("TcpStream"));
    let around = "#[cfg(test)]\nmod other;\nfn a() {}\n#[cfg(test)]\n#[allow(x)]\nmod t {\n    TcpStream\n}\nfn b() {}\n";
    let code = program_code(around);
    assert!(code.contains("fn a()") && code.contains("fn b()") && !code.contains("TcpStream"));
}
