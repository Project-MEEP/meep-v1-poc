//! The template engine stays pinned, and only the web part uses it (PLAN-07, owner 2027-01-01; spec 010
//! T002). `Cargo.lock` holds the version and the checksum of each package, and cargo refuses a download that
//! does not match. This test holds the lock file to the version the owner agreed to, so a newer one needs a
//! change here too, which is reviewed. Both files are only read.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

const WORKSPACE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const VERSION: &str = "0.16.1";

/// The engine and its own parts: the four packages the owner agreed to.
const ENGINE: [&str; 4] = ["askama", "askama_derive", "askama_macros", "askama_parser"];

/// The only packages that may use the engine, each with its manifest: the web part, and the trial of T001.
const USERS: [(&str, &str); 2] = [
    ("meep-web", "crates/meep-web/Cargo.toml"),
    ("meep-template-trial", "tests/template-trial/Cargo.toml"),
];

fn read(name: &str) -> String {
    std::fs::read_to_string(format!("{WORKSPACE}/{name}"))
        .expect(name)
        .replace("\r\n", "\n")
}

/// One `[[package]]` of a lock file.
struct Package<'a>(&'a str);

impl<'a> Package<'a> {
    fn value(&self, key: &str) -> Option<&'a str> {
        self.0.lines().find_map(|line| {
            line.strip_prefix(key)?
                .strip_prefix(" = \"")?
                .strip_suffix('"')
        })
    }

    fn name(&self) -> &'a str {
        self.value("name").expect("a package has a name")
    }

    fn is_engine(&self) -> bool {
        self.name().starts_with("askama")
    }

    /// Whether a dependency is a package of the engine. A line is `"name",` or `"name version",`.
    fn uses_engine(&self) -> bool {
        self.0
            .lines()
            .any(|line| line.trim_start().starts_with("\"askama"))
    }
}

fn packages(lock: &str) -> Vec<Package<'_>> {
    lock.split("[[package]]\n").skip(1).map(Package).collect()
}

/// The packages outside the engine that use it.
fn users(lock: &str) -> BTreeSet<&str> {
    packages(lock)
        .iter()
        .filter(|package| !package.is_engine() && package.uses_engine())
        .map(Package::name)
        .collect()
}

#[test]
fn the_lock_file_has_the_agreed_engine_with_checksums() {
    let lock = read("Cargo.lock");
    let engine: Vec<Package<'_>> = packages(&lock)
        .into_iter()
        .filter(Package::is_engine)
        .collect();
    let names: Vec<&str> = engine.iter().map(Package::name).collect();
    assert_eq!(names, ENGINE);
    for package in engine {
        let name = package.name();
        assert_eq!(package.value("version"), Some(VERSION), "{name}");
        let checksum = package.value("checksum").unwrap_or_default();
        assert_eq!(checksum.len(), 64, "{name} has no checksum");
    }
}

#[test]
fn only_the_web_part_uses_the_engine_and_pins_it_exactly() {
    let lock = read("Cargo.lock");
    let found = users(&lock);
    // A check that cannot run fails (PL-56).
    assert!(!found.is_empty(), "no user of the engine was found");
    let pin = format!("version = \"={VERSION}\"");
    for user in found {
        let manifest = USERS.iter().find(|(name, _)| *name == user);
        let (_, path) = manifest.unwrap_or_else(|| panic!("{user} may not use the engine"));
        let text = read(path);
        let declared: Vec<&str> = text.lines().filter(|l| l.starts_with("askama")).collect();
        assert!(!declared.is_empty(), "{path} does not declare the engine");
        for line in declared {
            assert!(line.contains(&pin), "{path} does not pin: {line}");
        }
    }
}

/// Another user is found in a lock file, so the test above can fail.
#[test]
fn another_user_of_the_engine_is_found() {
    let lock = "version = 4\n\n[[package]]\nname = \"askama\"\ndependencies = [\n \"askama_macros\",\n]\n\n\
                [[package]]\nname = \"meep-core\"\ndependencies = [\n \"askama_parser 0.16.1\",\n]\n\n\
                [[package]]\nname = \"meep-web\"\ndependencies = [\n \"axum\",\n]\n";
    assert_eq!(users(lock), BTreeSet::from(["meep-core"]));
}
