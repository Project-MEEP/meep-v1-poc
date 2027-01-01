//! Owner backup and restore (spec 002).
//!
//! Wave 7a builds the archive in memory and reads its manifest (contracts/backup-archive-format.md;
//! FR-016, FR-036, FR-039, FR-041, FOUND-05, FOUND-10). It depends only on `meep-core`: the store
//! reaches it through the `Snapshot` port, and each feature through `BackupFragment` (FOUND-01).
//! Wave 7b1 adds the last-backup message and the as-of time text (FR-044, D99-A); 7b2b1 the
//! read-me; 7b2b2 the writer and its verification (FR-043, T091).
#![forbid(unsafe_code)]

mod archive;
pub mod codes;
mod entry;
pub mod format_docs;
mod fragment;
mod history_check;
mod history_file;
mod later_backup;
mod layout;
mod ledger;
pub mod manifest;
mod named_file;
pub mod readme;
pub mod rescue;
mod rescue_check;
mod rescue_text;
pub mod restore_check;
pub mod restore_compare;
pub mod restore_import;
mod size;
mod source;
pub mod time_text;
pub mod verify;
pub mod writer;

pub use archive::build_archive;
pub use history_check::HistoryFound;
pub use history_file::CarriedHistory;
pub use ledger::last_backup_message;
pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
#[cfg(feature = "failpoints")]
pub use rescue::write_rescue_within;
pub use rescue::{HistoryKept, RescueOutcome, Rescued, write_rescue};
pub use rescue_check::RescueReport;
pub use rescue_text::Omission;
#[cfg(feature = "failpoints")]
pub use size::SizeLimits;
#[cfg(feature = "failpoints")]
pub use writer::write_backup_within;
pub use writer::{BackupOutcome, write_backup};

/// The test-only marker the release check looks for (FOUND-07): present only with `failpoints`.
#[cfg(feature = "failpoints")]
#[used]
static FAILPOINTS_MARKER: &str = "MEEP_TEST_FEATURE_BACKUP_FAILPOINTS";

/// The test-only features of meep-backup compiled in, as `crate/feature`, for the start-up guard in
/// meep-storage (FOUND-07 item 3, D13c; review F33). Empty in a product build.
pub fn compiled_test_features() -> Vec<&'static str> {
    if cfg!(feature = "failpoints") {
        vec!["meep-backup/failpoints"]
    } else {
        Vec::new()
    }
}
