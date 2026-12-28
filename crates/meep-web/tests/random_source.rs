//! The operating system's random source is the only one the web part can use (spec 002 L2, I6;
//! SHELL work order N7, F5). A source-level check: `src/random.rs` is the only file that names
//! `rand`, it uses `SysRng`, and no other generator is named anywhere in the crate.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

const SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// Names that reach a random generator. Only `random.rs` may hold any of them.
const RAND_NAMES: [&str; 9] = [
    "rand::",
    "rand_core",
    "getrandom",
    "SysRng",
    "ThreadRng",
    "thread_rng",
    "StdRng",
    "OsRng",
    "SmallRng",
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// The code of a file without `//` comment lines, so a comment may explain what is forbidden.
fn code_of(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The only lines of `random.rs` (outside its tests) that may name `rand`, `SysRng`, `SysError` or
/// `TryRng`, as exact trimmed lines, and the bodies that must stay as they are (`PINNED`). This
/// checks spellings, not what runs: a call that reaches `rand` through a macro, a re-export or a
/// crate-level rename in `Cargo.toml` is not seen; the break list and the independent security
/// review cover what a text check cannot.
const ALLOWED_LINES: [&str; 4] = [
    "pub struct RandomError(SysError);",
    "use rand::TryRng;",
    "use rand::rngs::{SysError, SysRng};",
    "SysRng.try_fill_bytes(dst).map_err(RandomError)",
];

/// Bodies, whitespace collapsed, that must appear as written: the system source's whole impl, the
/// secret's `generate` and `generate_from`, and the one call that draws the address.
const PINNED: [(&str, &str); 4] = [
    (
        "random.rs",
        "impl Source for System { fn fill(&mut self, dst: &mut [u8]) -> Result<(), RandomError> { SysRng.try_fill_bytes(dst).map_err(RandomError) } }",
    ),
    (
        "random.rs",
        "pub fn generate() -> Result<Self, RandomError> { Self::generate_from(&mut System) }",
    ),
    (
        "random.rs",
        "let mut bytes = [0_u8; SECRET_BYTES]; source.fill(&mut bytes)?; Ok(Self(bytes))",
    ),
    ("address.rs", "bind_fresh_from(&mut System, used).await"),
];

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

const RAND_TOKENS: [&str; 4] = ["rand", "SysRng", "SysError", "TryRng"];

fn names_rand(line: &str) -> bool {
    // "random" and "RandomError" are this crate's own words; only the crate and its types count.
    let line = line.replace("random", "").replace("Random", "");
    RAND_TOKENS.iter().any(|token| line.contains(token))
}

#[test]
fn production_uses_the_system_source() {
    let mut files = Vec::new();
    rust_files(Path::new(SRC), &mut files);
    assert!(files.len() > 3, "the sources were found");
    for file in files {
        let code = code_of(&file);
        assert!(!code.contains("rand as"), "{} renames rand", file.display());
        for (name, body) in PINNED {
            if file.file_name().is_some_and(|f| f == name) {
                assert!(collapsed(&code).contains(body), "{name} lost: {body}");
            }
        }
        if file.file_name().is_some_and(|name| name == "random.rs") {
            let production = code.split("#[cfg(test)]").next().unwrap();
            for line in production.lines().map(str::trim) {
                if names_rand(line) {
                    assert!(
                        ALLOWED_LINES.contains(&line),
                        "random.rs names rand on a line that is not allowed: {line}"
                    );
                }
            }
            for allowed in ALLOWED_LINES {
                assert!(production.contains(allowed), "random.rs lost: {allowed}");
            }
        } else {
            for name in RAND_NAMES {
                assert!(!code.contains(name), "{} names {name}", file.display());
            }
        }
    }
}

#[test]
fn the_public_entry_takes_no_source() {
    let address = code_of(&Path::new(SRC).join("address.rs"));
    let entry = address
        .split("pub async fn bind_fresh(")
        .nth(1)
        .expect("the public entry exists");
    let parameters = entry.split(')').next().unwrap();
    assert!(!parameters.contains("source"), "bind_fresh takes a source");
}
