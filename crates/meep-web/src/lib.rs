//! Meep's web layer: the foundation (spec 002) and the screens (specs 010 and 001). `program.rs` is the whole
//! program, which `main` does not call yet. Its pages are the setup page (`first_run.rs`) and the start page
//! (`start_page.rs`). The page of the technical log (`ui/log.rs`) is not among them yet.
#![forbid(unsafe_code)]

pub mod address;
pub mod first_run;
pub mod guard;
pub mod headers;
pub mod i18n;
pub mod launch;
pub mod launch_file;
mod launch_folders;
pub mod launch_page;
mod launch_proof;
pub mod message_page;
pub mod opener;
pub mod page_check;
pub mod program;
pub mod random;
pub mod refusal;
mod script;
mod second_start;
pub mod server;
pub mod session;
mod show_request;
pub mod start;
pub mod start_failure;
pub mod start_page;
pub mod store_dir;
pub mod sync_folder;
pub mod ui;

/// The test-only marker the release check looks for (FOUND-07): present only with `testing`, the
/// same name and marker as meep-core's.
#[cfg(feature = "testing")]
#[used]
static TESTING_MARKER: &str = "MEEP_TEST_FEATURE_TESTING";

#[cfg(all(feature = "testing", not(debug_assertions)))]
compile_error!("the test-only feature `testing` is never in a release build (FOUND-07)");

/// The marker of the browser trial (`src/bin/browser_trial.rs`), for the same check.
#[cfg(feature = "browser-trial")]
#[used]
static BROWSER_TRIAL_MARKER: &str = "MEEP_TEST_FEATURE_BROWSER_TRIAL";

#[cfg(all(feature = "browser-trial", not(debug_assertions)))]
compile_error!("the test-only feature `browser-trial` is never in a release build (FOUND-07)");
