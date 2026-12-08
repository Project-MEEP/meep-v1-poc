//! The start-up guard against test-only features outside tests (spec 002 T027; FOUND-07 item 3,
//! owner decision D13). `Store::create` and `Store::open` call it before they touch any file, so
//! a build with a test-only feature opens nothing unless it is a debug build run with the test
//! variable. It fails closed with `Error::TestBuildRefused` and prints nothing (D13a).

use meep_core::errors::Error;

/// The explicit test variable; only the value `1` allows a debug build with test-only features.
pub const ALLOW_VAR: &str = "MEEP_ALLOW_TEST_FEATURES";

/// The build facts the guard decides on. `current()` reads this build; tests inject their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildProfile {
    /// A release build (`debug_assertions` off).
    pub release: bool,
    /// The test-only cargo features compiled in, as `crate/feature`.
    pub test_features: Vec<&'static str>,
    /// `MEEP_ALLOW_TEST_FEATURES` is set to `1`.
    pub allow_var: bool,
}

impl BuildProfile {
    /// This build: its profile, the test-only features of meep-storage, meep-core, meep-durable and
    /// (where linked) meep-backup that are compiled in (D13c; review F33), and the test variable.
    pub fn current() -> BuildProfile {
        let mut test_features = meep_core::compiled_test_features();
        test_features.extend(meep_durable::compiled_test_features());
        #[cfg(feature = "failpoints")]
        test_features.extend(meep_backup::compiled_test_features());
        if cfg!(feature = "plaintext-test-store") {
            test_features.push("meep-storage/plaintext-test-store");
        }
        if cfg!(feature = "in-memory-key-store") {
            test_features.push("meep-storage/in-memory-key-store");
        }
        if cfg!(feature = "failpoints") {
            test_features.push("meep-storage/failpoints");
        }
        BuildProfile {
            release: !cfg!(debug_assertions),
            test_features,
            allow_var: std::env::var_os(ALLOW_VAR).is_some_and(|v| v == "1"),
        }
    }
}

/// Refuse a build that has a test-only feature compiled in, unless it is a debug build run with
/// the test variable. A release build is always refused, whatever the variable says.
pub fn check(profile: &BuildProfile) -> Result<(), Error> {
    if profile.test_features.is_empty() || (!profile.release && profile.allow_var) {
        Ok(())
    } else {
        Err(Error::TestBuildRefused)
    }
}
