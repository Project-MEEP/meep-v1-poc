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
mod fragment;
mod ledger;
pub mod manifest;
pub mod readme;
pub mod restore_check;
pub mod time_text;
pub mod verify;
pub mod writer;

pub use archive::build_archive;
pub use ledger::last_backup_message;
pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
pub use writer::{BackupOutcome, write_backup};
