//! Build criterion R8 in code (owner decisions D164, D166; accepted risk AR-01): until reading a supplied
//! archive streams (`restore_check::STREAMING`), no product code outside the check itself may call
//! `check_backup` or `restore_preview`, so the in-memory peak is never reachable from a real restore.

// ERR-01: tests may unwrap and expect.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_backup::restore_check::STREAMING;
use std::path::{Path, PathBuf};

/// The calls R8 forbids in product code while `STREAMING` is false.
const GUARDED: [&str; 2] = ["check_backup(", "restore_preview("];

/// Where they may appear: the check's own module, and the archive check it builds on.
const ALLOWED: [&str; 2] = [
    "crates/meep-backup/src/restore_check.rs",
    "crates/meep-backup/src/verify.rs",
];

fn product_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            product_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every call to a guarded function in a product source file of the workspace, outside the allowed
/// files, as `path: line`. Comment lines do not count.
fn guarded_calls(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for krate in std::fs::read_dir(root.join("crates")).unwrap() {
        let src = krate.unwrap().path().join("src");
        if src.is_dir() {
            product_sources(&src, &mut files);
        }
    }
    let mut found = Vec::new();
    for file in files {
        let relative = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if ALLOWED.contains(&relative.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            if GUARDED.iter().any(|g| code.contains(g)) {
                found.push(format!("{relative}:{}", n + 1));
            }
        }
    }
    found
}

/// R8 (break: a planted call in product code): while the archive check does not stream, nothing in
/// product code calls it, so no real restore can reach its in-memory peak (AR-01).
#[test]
fn no_product_code_calls_the_archive_check_before_it_streams() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().unwrap();
    let calls = guarded_calls(&root);
    assert!(
        STREAMING || calls.is_empty(),
        "R8: product code calls the archive check before it streams: {calls:?}"
    );
}
