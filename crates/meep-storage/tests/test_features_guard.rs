//! The start-up guard against test-only features outside tests (spec 002 T026; FOUND-07 item 3,
//! owner decision D13). The guard is tested through `check` with an injected `BuildProfile`:
//! tests cannot set or remove the test variable in-process (edition 2024 makes `set_var`
//! unsafe, and unsafe code is forbidden).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_storage::store::{DbKey, Store};
use meep_storage::test_features::{ALLOW_VAR, BuildProfile, check};

fn profile(release: bool, test_features: &[&'static str], allow_var: bool) -> BuildProfile {
    BuildProfile {
        release,
        test_features: test_features.to_vec(),
        allow_var,
    }
}

const STORAGE_TEST_FEATURES: [&str; 3] = [
    "meep-storage/plaintext-test-store",
    "meep-storage/in-memory-key-store",
    "meep-storage/failpoints",
];
const CORE_TEST_FEATURES: [&str; 4] = [
    "meep-core/testing",
    "meep-core/failpoints",
    "meep-durable/probe",
    "meep-backup/failpoints",
];

/// D13a: with no test-only feature compiled in, the guard passes, release or not, variable or not.
#[test]
fn a_build_without_test_features_passes() {
    for release in [false, true] {
        for allow_var in [false, true] {
            assert_eq!(check(&profile(release, &[], allow_var)), Ok(()));
        }
    }
}

/// FOUND-07 item 3: a test-only feature in a release build is refused, even with the variable.
#[test]
fn a_release_build_with_any_test_feature_is_refused() {
    for feature in STORAGE_TEST_FEATURES
        .iter()
        .chain(CORE_TEST_FEATURES.iter())
    {
        for allow_var in [false, true] {
            assert_eq!(
                check(&profile(true, &[feature], allow_var)),
                Err(Error::TestBuildRefused),
                "{feature}"
            );
        }
    }
}

/// FOUND-07 item 3: a debug build with a test-only feature is refused without the variable.
#[test]
fn a_debug_build_with_a_test_feature_and_no_variable_is_refused() {
    for feature in STORAGE_TEST_FEATURES
        .iter()
        .chain(CORE_TEST_FEATURES.iter())
    {
        assert_eq!(
            check(&profile(false, &[feature], false)),
            Err(Error::TestBuildRefused),
            "{feature}"
        );
    }
}

/// The test configuration: a debug build with the variable set passes.
#[test]
fn a_debug_build_with_the_variable_passes() {
    let all: Vec<&'static str> = STORAGE_TEST_FEATURES
        .iter()
        .chain(CORE_TEST_FEATURES.iter())
        .copied()
        .collect();
    assert_eq!(check(&profile(false, &all, true)), Ok(()));
}

/// D13b: the refusal has its own permanent code and the generic `internal-error` message.
#[test]
fn the_refusal_has_its_code_and_the_internal_error_message() {
    let e = check(&profile(
        true,
        &["meep-storage/plaintext-test-store"],
        false,
    ))
    .unwrap_err();
    assert_eq!(e.diagnostic_code(), "E-BUILD-TEST-FEATURES");
    let m = e.message().unwrap();
    assert_eq!(m.id, MessageId::InternalError);
    assert_eq!(m.args, vec![("code", "E-BUILD-TEST-FEATURES".to_string())]);
}

/// The variable is exactly `MEEP_ALLOW_TEST_FEATURES` (FOUND-07 item 3).
#[test]
fn the_test_variable_is_named_as_recorded() {
    assert_eq!(ALLOW_VAR, "MEEP_ALLOW_TEST_FEATURES");
}

/// `BuildProfile::current` reports this build: release or debug, and exactly the test-only
/// features of this crate that are compiled in, plus meep-core's (D13c).
#[test]
fn the_current_profile_matches_this_build() {
    let p = BuildProfile::current();
    assert_eq!(p.release, !cfg!(debug_assertions));
    let compiled = [
        cfg!(feature = "plaintext-test-store"),
        cfg!(feature = "in-memory-key-store"),
        cfg!(feature = "failpoints"),
    ];
    for (feature, on) in STORAGE_TEST_FEATURES.iter().zip(compiled) {
        assert_eq!(p.test_features.contains(feature), on, "{feature}");
    }
    for feature in meep_core::compiled_test_features() {
        assert!(p.test_features.contains(&feature), "{feature}");
    }
    assert_eq!(
        p.allow_var,
        std::env::var_os(ALLOW_VAR).is_some_and(|v| v == "1")
    );
}

/// D13a: when this run's own profile would be refused, `Store::create` refuses before it writes
/// anything. When the profile passes (no test feature, or the variable is set as CI sets it),
/// there is nothing to refuse and the test only checks that the store is created.
#[test]
fn store_create_follows_the_current_profile() {
    let dir = tempfile::tempdir().unwrap();
    let clock = FixedClock::new(parse_rfc3339("2026-11-29T22:00:00Z").unwrap());
    let result = Store::create(dir.path(), &DbKey::from_bytes([7; 32]), &clock);
    match check(&BuildProfile::current()) {
        Ok(()) => assert!(result.is_ok()),
        Err(refused) => {
            assert_eq!(result.err(), Some(refused));
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }
}

/// FOUND-07 item 3, review F33 (break: the probe left out of `current`): a test build of storage compiles
/// meep-durable's flush probe in (a dev-dependency), and the guard sees it, as every test-only feature.
#[test]
fn the_flush_probe_is_registered_with_the_guard() {
    assert!(
        BuildProfile::current()
            .test_features
            .contains(&"meep-durable/probe")
    );
}
