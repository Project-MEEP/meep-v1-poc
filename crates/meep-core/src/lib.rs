//! Domain types and ports for the foundation (spec 002). No I/O.
#![forbid(unsafe_code)]

pub mod address;
pub mod alias;
pub mod change_log;
pub mod clock;
pub mod detail;
pub mod envelope;
pub mod errors;
pub mod events;
pub mod failpoint;
pub mod fragment;
pub mod ids;
pub mod log;
pub mod messages;
pub mod panic_hook;
pub mod ports;
pub mod rescue;
pub mod restore;
#[cfg(feature = "testing")]
pub mod testing;
pub mod text;
pub mod time_text;
pub mod ui;
pub mod validation_state;

/// Test-only markers the release check looks for (FOUND-07, ERR-01 item 9). Each is present only
/// with its feature.
#[cfg(feature = "testing")]
#[used]
static TESTING_MARKER: &str = "MEEP_TEST_FEATURE_TESTING";
#[cfg(feature = "failpoints")]
#[used]
static FAILPOINTS_MARKER: &str = "MEEP_TEST_FEATURE_FAILPOINTS";

/// The test-only cargo features of meep-core that are compiled in, as `crate/feature`, for the
/// start-up guard in meep-storage (FOUND-07 item 3, D13c). Empty in a product build.
pub fn compiled_test_features() -> Vec<&'static str> {
    let mut features = Vec::new();
    if cfg!(feature = "testing") {
        features.push("meep-core/testing");
    }
    if cfg!(feature = "failpoints") {
        features.push("meep-core/failpoints");
    }
    features
}
