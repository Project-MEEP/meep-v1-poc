//! Encrypted store, keys and change log (spec 002).
#![forbid(unsafe_code)]

pub mod boot_log;
pub mod crash_line;
pub mod damaged;
pub mod diagnostic;
pub mod holder;
pub mod keychain;
pub mod keys;
pub mod lock;
pub mod log_store;
pub mod missing_records;
mod old_log;
/// Test-only: editing a store outside Meep for the acceptance tests (D74-B, FOUND-07).
#[cfg(feature = "in-memory-key-store")]
pub mod outside_edit;
mod plain_file;
pub mod records;
pub mod recovery;
pub mod restore;
mod shred;
pub mod slots;
pub mod snapshot;
pub mod sql;
pub mod startup;
pub mod store;
pub mod test_features;
mod wal;
