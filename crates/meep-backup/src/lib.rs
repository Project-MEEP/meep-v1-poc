//! Owner backup and restore (spec 002).
//!
//! Wave 7a builds the archive in memory and reads its manifest (contracts/backup-archive-format.md;
//! FR-016, FR-036, FR-039, FR-041, FOUND-05, FOUND-10). It depends only on `meep-core`: the store
//! reaches it through the `Snapshot` port, and each feature through `BackupFragment` (FOUND-01).
#![forbid(unsafe_code)]

pub mod manifest;

pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};

use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Snapshot};

/// Stub until S2: builds nothing.
pub fn build_archive(
    _snapshot: &dyn Snapshot,
    _fragments: &[&dyn BackupFragment],
    _readme: &str,
) -> Result<Vec<u8>, Error> {
    Err(Error::BackupBuildRefused)
}
