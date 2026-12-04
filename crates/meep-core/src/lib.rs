//! Domain types and ports for the foundation (spec 002). No I/O.
#![forbid(unsafe_code)]

pub mod address;
pub mod alias;
pub mod change_log;
pub mod clock;
pub mod detail;
pub mod envelope;
pub mod errors;
pub mod failpoint;
pub mod fragment;
pub mod ids;
pub mod messages;
pub mod panic_hook;
pub mod ports;
#[cfg(feature = "testing")]
pub mod testing;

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
