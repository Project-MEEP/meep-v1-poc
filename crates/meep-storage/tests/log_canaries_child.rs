//! Canaries in standard output, standard error and a panic (spec 002 T134, T160; FR-050, ERR-01 item 1).
//! The scenario of `log_canaries.rs` runs in a process of its own, with the product's panic hook, and ends
//! in a panic whose message holds every canary while the store is open. Nothing it wrote, and nothing in
//! the store it left, holds a canary. A second process, with no hook and canaries written on purpose, shows
//! the scan finds them on each stream. The test starts child processes and stands alone for that reason, as
//! `wal_open_crash.rs` does. Synthetic values only.
#![cfg(all(feature = "failpoints", any(windows, target_os = "linux")))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/canary_kit.rs"]
mod canary;
#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use canary::{CREDENTIAL, FAMILY, GIVEN, Needles, STREET, Seen};
use meep_storage::crash_line;
use std::io::{Read, Write};
use std::panic::catch_unwind;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const NAME: &str = "nothing_reaches_standard_output_standard_error_or_a_panic";
const MODE: &str = "MEEP_TEST_CANARY_MODE";
const ROOT: &str = "MEEP_TEST_CANARY_ROOT";
/// The canaries the clean child made, one to a line, beside the store folder.
const LIST: &str = "canaries.txt";
const MORE_THAN_A_PIPE: usize = 256 * 1024;

fn read_all(mut stream: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        all
    })
}

fn child(mode: &str, root: &Path) -> Output {
    let mut process = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", NAME, "--nocapture"])
        .env(MODE, mode)
        .env(ROOT, root)
        .env("RUST_BACKTRACE", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Both streams are read while the child runs: one that writes more than a pipe holds would wait for a reader,
    // be stopped at the limit, and its output would never be searched.
    let stdout = read_all(process.stdout.take().unwrap());
    let stderr = read_all(process.stderr.take().unwrap());
    let end = Instant::now() + Duration::from_secs(300);
    while process.try_wait().unwrap().is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = process.kill();
    let output = Output {
        status: process.wait().unwrap(),
        stdout: stdout.join().unwrap(),
        stderr: stderr.join().unwrap(),
    };
    let told = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && told.contains("1 passed"),
        "{mode}: {told}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

/// What a child does, in its own process.
fn in_child(mode: &str, root: &Path) {
    match mode {
        "clean" => {
            crash_line::install();
            let seen = canary::run(root);
            std::fs::write(root.join(LIST), seen.canaries.join("\n")).unwrap();
            let dir = root.join(canary::USER).join("store");
            let keys = kit::LogKeys::at(&root.join("keychain.json"));
            let records = canary::open_store(&dir, &keys, &canary::later_clock());
            let message = seen.canaries.join(" | ");
            assert!(catch_unwind(|| panic!("{message}")).is_err());
            drop(records);
            println!("{} files read", seen.files.len());
        }
        _ => {
            // More than a pipe holds, on both streams.
            println!("{}", "x".repeat(MORE_THAN_A_PIPE));
            eprintln!("{}", "x".repeat(MORE_THAN_A_PIPE));
            println!("{GIVEN}");
            let wide: Vec<u8> = STREET.encode_utf16().flat_map(u16::to_le_bytes).collect();
            std::io::stdout().write_all(&wide).unwrap();
            eprintln!("{CREDENTIAL}");
            assert!(catch_unwind(|| panic!("{FAMILY}")).is_err());
        }
    }
}

#[test]
fn nothing_reaches_standard_output_standard_error_or_a_panic() {
    if let Ok(mode) = std::env::var(MODE) {
        let root = std::env::var(ROOT).unwrap();
        in_child(&mode, Path::new(&root));
        return;
    }
    // The control: no hook, and canaries written on purpose, are found on the right stream.
    let loud = tempfile::tempdir().unwrap();
    let output = child("loud", loud.path());
    let needles = Needles::of(&CANARIES.map(str::to_owned));
    let said = needles.hits(&output.stdout);
    let errors = needles.hits(&output.stderr);
    assert!(
        said.iter()
            .any(|h| h.starts_with(GIVEN) && h.ends_with("UTF-8"))
    );
    assert!(
        said.iter()
            .any(|h| h.starts_with(STREET) && h.ends_with("UTF-16 LE"))
    );
    assert!(errors.iter().any(|h| h.starts_with(CREDENTIAL)));
    assert!(
        errors.iter().any(|h| h.starts_with(FAMILY)),
        "the default hook prints a message"
    );

    // The scenario with the product's hook.
    let root = tempfile::tempdir().unwrap();
    let output = child("clean", root.path());
    let list = std::fs::read_to_string(root.path().join(LIST)).unwrap();
    let mut seen = Seen {
        canaries: list.lines().map(str::to_owned).collect(),
        ..Seen::default()
    };
    assert!(seen.canaries.len() >= 9);
    assert!(!output.stdout.is_empty());
    seen.stream("standard output", &output.stdout);
    seen.stream("standard error", &output.stderr);
    let dir = root.path().join(canary::USER).join("store");
    seen.folder(&dir, "after the panic");
    let keys = kit::LogKeys::at(&root.path().join("keychain.json"));
    let logged = canary::read_logs(&mut seen, &dir, &keys, &canary::later_clock());
    let on_stderr = String::from_utf8_lossy(&output.stderr).contains("E-PANIC");
    assert!(
        logged || on_stderr,
        "the panic left its fixed line somewhere"
    );
    assert_eq!(seen.leaks(), Vec::<String>::new());
}

const CANARIES: [&str; 4] = [GIVEN, STREET, CREDENTIAL, FAMILY];
