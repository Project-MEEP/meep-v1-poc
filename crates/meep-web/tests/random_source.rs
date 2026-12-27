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

/// Generators that are not the operating system's: none may appear, not even in `random.rs`.
const OTHER_GENERATORS: [&str; 5] = [
    "ThreadRng",
    "thread_rng",
    "StdRng",
    "SmallRng",
    "rand::random",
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

#[test]
fn production_uses_the_system_source() {
    let mut files = Vec::new();
    rust_files(Path::new(SRC), &mut files);
    assert!(files.len() > 3, "the sources were found");
    for file in files {
        let code = code_of(&file);
        let is_random = file.file_name().is_some_and(|name| name == "random.rs");
        if is_random {
            assert!(code.contains("SysRng"), "random.rs uses SysRng");
            for name in OTHER_GENERATORS {
                assert!(!code.contains(name), "random.rs names {name}");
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
