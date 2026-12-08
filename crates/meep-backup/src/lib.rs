//! Owner backup and restore (spec 002).
//!
//! Wave 7a builds the archive in memory and reads its manifest (contracts/backup-archive-format.md;
//! FR-016, FR-036, FR-039, FR-041, FOUND-05, FOUND-10). It depends only on `meep-core`: the store
//! reaches it through the `Snapshot` port, and each feature through `BackupFragment` (FOUND-01).
//! Wave 7b1 adds the last-backup message and the as-of time text (FR-044, D99-A).
#![forbid(unsafe_code)]

mod archive;
mod fragment;
mod ledger;
pub mod manifest;
pub mod readme;
pub mod time_text;

pub use archive::build_archive;
pub use ledger::last_backup_message;
pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
