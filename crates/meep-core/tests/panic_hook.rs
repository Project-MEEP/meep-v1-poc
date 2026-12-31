//! ERR-01 item 1: the panic hook writes a fixed code and a source location, never the payload,
//! and never a path outside the repository (a dependency's path holds the OS user name).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::log::{DiagnosticCode, Place};
use meep_core::panic_hook::install;
use std::sync::Mutex;

const PANIC_CODE: &str = DiagnosticCode::PANIC.as_str();

static SEEN: Mutex<Vec<Place>> = Mutex::new(Vec::new());

fn sink(place: &Place) {
    SEEN.lock().unwrap().push(place.clone());
}

/// A crash line without its time.
fn describe_location(location: Option<(&str, u32)>) -> String {
    format!("{PANIC_CODE} {}", Place::of(location).as_str())
}

fn describe(file: &str, line: u32) -> String {
    describe_location(Some((file, line)))
}

#[test]
fn the_hook_gives_the_place_and_never_the_panic_message() {
    install(sink);
    let at = line!() + 2;
    let _ = std::panic::catch_unwind(|| {
        panic!("owner-content-canary-4711");
    });
    let seen = SEEN.lock().unwrap();
    let place = format!("crates/meep-core/tests/panic_hook.rs:{at}");
    assert_eq!(seen.iter().map(Place::as_str).collect::<Vec<_>>(), [place]);
}

#[test]
fn a_workspace_path_is_kept_with_either_slash() {
    assert_eq!(
        describe("crates/meep-core/src/clock.rs", 40),
        "E-PANIC crates/meep-core/src/clock.rs:40"
    );
    assert_eq!(
        describe(r"crates\meep-core\src\clock.rs", 40),
        "E-PANIC crates/meep-core/src/clock.rs:40"
    );
    assert_eq!(
        describe("tests/acceptance/src/main.rs", 3),
        "E-PANIC tests/acceptance/src/main.rs:3"
    );
}

#[test]
fn an_absolute_path_is_never_shown_even_inside_the_workspace() {
    let line = describe(
        r"C:\Users\bob\Project-MEEP\crates\meep-core\src\clock.rs",
        9,
    );
    assert_eq!(line, "E-PANIC <dep>");
    assert!(!line.contains("bob"));
}

#[test]
fn a_dependency_path_is_never_shown() {
    for file in [
        r"C:\Users\bob\.cargo\registry\src\index.crates.io-1234\serde-1.0.0\src\lib.rs",
        "/home/bob/.cargo/registry/src/index.crates.io-1234/serde-1.0.0/src/lib.rs",
        "/rustc/0123abcd/library/core/src/option.rs",
    ] {
        let line = describe(file, 77);
        assert_eq!(line, "E-PANIC <dep>", "{file}");
        assert!(!line.contains("bob") && !line.contains("77"), "{line}");
    }
}

/// Codex finding (P1): only a path that STARTS with the repository directory is kept; an
/// ancestor named `tests` or `crates` higher up an absolute path must not count.
#[test]
fn an_ancestor_named_tests_or_crates_does_not_make_a_path_repository_relative() {
    for file in [
        "/srv/tests/alice/.cargo/registry/src/index.crates.io-1234/serde-1.0.0/src/lib.rs",
        "/home/alice/crates/mine/.cargo/registry/src/x/serde-1.0.0/src/lib.rs",
        r"C:\Users\alice\tests\proj\crates\meep-core\src\clock.rs",
    ] {
        let line = describe(file, 5);
        assert_eq!(line, "E-PANIC <dep>", "{file}");
        assert!(!line.contains("alice"), "{line}");
    }
}

/// 1315#S9.1: an absolute Unix path to the workspace holds the user name and is never shown.
#[test]
fn an_absolute_unix_workspace_path_is_never_shown() {
    let line = describe("/home/bob/meep-v1-poc/crates/meep-core/src/clock.rs", 9);
    assert_eq!(line, format!("{PANIC_CODE} <dep>"));
    assert!(!line.contains("bob"), "{line}");
}

/// 1315#S9.1: a Windows toolchain path holds the user name and is never shown.
#[test]
fn a_windows_toolchain_path_is_never_shown() {
    let line = describe(
        r"C:\Users\bob\.rustup\toolchains\stable-x86_64-pc-windows-msvc\lib\rustlib\src\rust\library\core\src\option.rs",
        9,
    );
    assert_eq!(line, format!("{PANIC_CODE} <dep>"));
    assert!(!line.contains("bob"), "{line}");
}

/// 2026-11-27 1415#S1.1: a panic with no location is reported as a dependency panic.
#[test]
fn a_panic_without_location_is_dep() {
    assert_eq!(describe_location(None), format!("{PANIC_CODE} <dep>"));
}

/// A place is read back from the plain boot log, which anyone can write to, so only the text that a
/// panic's own location gives is one.
#[test]
fn only_a_place_that_meep_writes_is_found() {
    for text in [
        "<dep>",
        "crates/meep-core/src/clock.rs:40",
        "tests/a_b.rs:1",
    ] {
        let found = Place::find(text).unwrap();
        assert_eq!(found.as_str(), text);
    }
    let long = format!("crates/{}.rs:1", "a".repeat(200));
    for text in [
        "",
        "<dep>:1",
        "crates/meep-core/src/clock.rs",
        "crates/meep-core/src/clock.rs:",
        "crates/meep-core/src/clock.rs:040",
        "crates/meep-core/src/clock.rs:+4",
        "crates/meep-core/src/clock.rs:4294967296",
        "crates/meep-core/src/clock.rs:40 ",
        r"crates\meep-core\src\clock.rs:40",
        "crates/bob smith.rs:1",
        "crates/bob@example.com:1",
        "crates/../../home/bob/x.rs:1",
        "crates//home/bob/x.rs:1",
        "crates/Mu\u{0308}ller.rs:1",
        "/home/bob/crates/x.rs:1",
        "C:/Users/bob/crates/x.rs:1",
        long.as_str(),
    ] {
        assert_eq!(Place::find(text), None, "{text:?}");
    }
}
