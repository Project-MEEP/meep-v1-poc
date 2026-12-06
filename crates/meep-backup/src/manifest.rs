//! `manifest.json`: its members, its schema and the rules for reading it (contracts/
//! backup-archive-format.md; FR-039, CHK042, FOUND-10). A greater major version, of the format or
//! of a fragment, is refused and nothing is guessed; a greater minor is read and members it does
//! not know are ignored (owner decision D127-A for fragments). A manifest that does not read is
//! damaged (owner decision D91-B).

use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion};
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The archive format this version of Meep writes and reads.
pub const FORMAT_VERSION: FormatVersion = FormatVersion::new(1, 0);

/// The archive's manifest. The structs do not deny unknown members, so a newer minor version
/// reads (FR-039).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Manifest {
    /// `major.minor`, for example `"1.0"`.
    #[schemars(pattern(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$"))]
    pub format_version: String,
    /// The moment of the snapshot, RFC 3339 in UTC.
    pub as_of: String,
    pub kind: Kind,
    /// The account ID a restore adopts (R9, FR-032).
    pub account_id: String,
    /// The change-log head at `as_of` (FOUND-10). Required in an owner backup; absent in a rescue
    /// backup, whose old history is not verified (7e, D131).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_log_head: Option<Head>,
    pub features: Vec<Feature>,
    /// Every other entry of the archive, in archive order.
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    OwnerBackup,
    RescueBackup,
}

/// The last change-log entry: its `seq` and full hash, 64 lowercase hex characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Head {
    pub seq: u64,
    #[schemars(pattern(r"^[0-9a-f]{64}$"))]
    pub hash: String,
}

/// One feature's fragment: its version and how many records its data holds (CHK042).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Feature {
    pub fragment_id: String,
    #[schemars(pattern(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$"))]
    pub fragment_version: String,
    pub record_count: u64,
}

/// One entry of the archive: its path, its size in bytes and the SHA-256 of its content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    #[schemars(pattern(r"^[0-9a-f]{64}$"))]
    pub sha256: String,
}

/// The JSON Schema of `manifest.json`, draft 2020-12, set explicitly because schemars may change
/// its default (FR-036).
pub fn manifest_schema() -> Value {
    SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<Manifest>()
        .to_value()
}

/// Stub until S2: parses the JSON only; no version or member checks.
pub fn read_manifest(bytes: &[u8]) -> Result<Manifest, Error> {
    serde_json::from_slice(bytes).map_err(|_| Error::BackupDamaged)
}

/// Stub until S2: checks nothing.
pub fn check_fragment_versions(
    _manifest: &Manifest,
    _fragments: &[&dyn BackupFragment],
) -> Result<(), Error> {
    Ok(())
}

/// Stub until S2: reads nothing.
pub fn read_archive_manifest(_archive: &[u8]) -> Result<Manifest, Error> {
    Err(Error::BackupDamaged)
}
