//! `manifest.json`: its members, its schema and the rules for reading it (contracts/
//! backup-archive-format.md; FR-039, CHK042, FOUND-10). A greater major version, of the format or
//! of a fragment, is refused and nothing is guessed; a greater minor is read and members it does
//! not know are ignored (owner decision D127-A for fragments). A manifest that does not read is
//! damaged (owner decision D91-B).

use crate::entry::{self, Drained, Limits, Zip};
use crate::layout;
use crate::source::{ArchiveSource, Watch, Watched};
use meep_core::change_log::ChainHash;
use meep_core::clock::parse_rfc3339;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion};
use meep_core::ids::AccountId;
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Cursor;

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
    /// Required in a rescue backup, and only there (FR-030).
    /// Not in `manifest_schema`, which goes into owner backups; `rescue_manifest_schema` has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub rescue: Option<Rescue>,
}

/// What a rescue backup says of itself (FR-030, FOUND-03): what it holds, what it could not, and the
/// warning. Ids, addresses, rule ids and counts only, never a record's content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rescue {
    /// The records in the backup: the features' counts together.
    pub record_count: u64,
    /// Everything that is not in the backup, or that could not be checked, one item a reason.
    pub left_out: Vec<LeftOut>,
    /// The rules that records in the backup break; each record is kept as it was stored (FR-053).
    pub record_warnings: RecordWarnings,
    pub warning: Warning,
}

/// The warning an import repeats: an owner message by its catalog id, whose wording is the catalog's alone,
/// and what fills its `unreadable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Warning {
    pub message_id: String,
    pub unreadable: String,
}

/// What is not in a rescue backup for one reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeftOut {
    /// `unreadable`, `missing`, `missing-not-checked`, `damaged-part`, `history-part` or
    /// `history-too-large`. A newer minor version may add a reason, so any text reads.
    pub reason: String,
    /// How many records, always the true total; absent when nothing can say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    /// The records, as far as they can be named and as many as fit; `count` says how many there are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<UnreadRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnreadRecord {
    pub record_id: String,
    /// Where the record belongs, which says its feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordWarnings {
    /// How many warnings there are, always the true total.
    pub count: u64,
    /// As many as fit.
    pub records: Vec<RecordWarning>,
}

/// A record in the backup that breaks a rule its feature checks now, by rule id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordWarning {
    pub record_id: String,
    pub rule_id: String,
}

/// A rescue backup's manifest as its schema describes it: an owner backup's members and `rescue`.
#[derive(JsonSchema)]
#[schemars(rename = "Manifest")]
#[allow(dead_code, reason = "a shape for the schema, never built")]
struct RescueManifest {
    #[serde(flatten)]
    manifest: Manifest,
    rescue: Rescue,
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

/// The JSON Schema of an owner backup's `manifest.json`, draft 2020-12, set explicitly because schemars may
/// change its default (FR-036).
pub fn manifest_schema() -> Value {
    schema_of::<Manifest>()
}

/// The JSON Schema of a rescue backup's `manifest.json`.
pub(crate) fn rescue_manifest_schema() -> Value {
    schema_of::<RescueManifest>()
}

/// The one way Meep makes a schema.
pub(crate) fn schema_of<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

/// Read and check a manifest at the format level (FR-039). The version is read before anything
/// else, because a manifest of a newer major need not parse as this one: `BackupTooNew` for a
/// greater major format version, `BackupDamaged` for anything that does not read as this version
/// writes it (owner decision D91-B). Fragment versions are `check_fragment_versions`'.
pub fn read_manifest(bytes: &[u8]) -> Result<Manifest, Error> {
    read_known(bytes).map(|read| read.manifest)
}

/// A manifest, and whether it has members that this Meep does not know.
struct Known {
    manifest: Manifest,
    unknown_members: bool,
}

fn read_known(bytes: &[u8]) -> Result<Known, Error> {
    let raw: Value = serde_json::from_slice(bytes).map_err(|_| Error::BackupDamaged)?;
    let version = raw
        .get("format_version")
        .and_then(Value::as_str)
        .and_then(FormatVersion::parse)
        .ok_or(Error::BackupDamaged)?;
    if !FORMAT_VERSION.can_read(version) {
        return Err(Error::BackupTooNew);
    }
    let manifest = Manifest::deserialize(&raw).map_err(|_| Error::BackupDamaged)?;
    check_members(&manifest)?;
    let known = serde_json::to_value(&manifest).map_err(|_| Error::BackupDamaged)?;
    Ok(Known {
        unknown_members: has_more(&raw, &known),
        manifest,
    })
}

/// Whether `raw` has a member, at any depth, that `known`, which was read from it, lacks. Null says nothing.
fn has_more(raw: &Value, known: &Value) -> bool {
    match (raw, known) {
        (Value::Object(raw), Value::Object(known)) => {
            raw.iter().any(|(name, value)| match known.get(name) {
                Some(known) => has_more(value, known),
                None => !value.is_null(),
            })
        }
        (Value::Array(raw), Value::Array(known)) => raw
            .iter()
            .zip(known)
            .any(|(raw, known)| has_more(raw, known)),
        _ => false,
    }
}

/// Whether a newer Meep wrote the backup, one whose format this Meep still reads (FR-039).
pub(crate) fn is_newer(manifest: &Manifest) -> bool {
    FormatVersion::parse(&manifest.format_version).is_some_and(|v| v > FORMAT_VERSION)
}

/// Check each listed fragment's version against the fragment this Meep registered under the same
/// ID (CHK042, T144): a greater major is `BackupTooNew`, and an older version or a greater minor
/// of the same major is read (owner decision D127-A: the format's own rule, FR-039). A fragment
/// this Meep does not know is left for the restore to report by name (7c, T094).
pub fn check_fragment_versions(
    manifest: &Manifest,
    fragments: &[&dyn BackupFragment],
) -> Result<(), Error> {
    for feature in &manifest.features {
        let written =
            FormatVersion::parse(&feature.fragment_version).ok_or(Error::BackupDamaged)?;
        let too_new = fragments.iter().any(|f| {
            f.fragment_id() == feature.fragment_id && !f.fragment_version().can_read(written)
        });
        if too_new {
            return Err(Error::BackupTooNew);
        }
    }
    Ok(())
}

/// The manifest of a whole archive the caller holds, read with `read_manifest`. An archive that does not open
/// as a zip (`entry::open`, D159 and D168), has no `manifest.json`, or has one over its limit, is damaged.
/// Checking every entry against its recorded size and SHA-256 is the writer's verification (7b, T084) and
/// the restore's first step (7c, T097), both in `verify`.
pub fn read_archive_manifest(archive: &[u8]) -> Result<Manifest, Error> {
    read_source_manifest(&mut Cursor::new(archive))
}

/// `read_archive_manifest` from any source, a file included. Nothing but the ZIP's directory and the
/// manifest is read.
pub(crate) fn read_source_manifest(source: &mut dyn ArchiveSource) -> Result<Manifest, Error> {
    let watch = Watch::default();
    let len = source.byte_len().map_err(|_| Error::BackupDamaged)?;
    let mut zip = entry::open(Watched::new(source, &watch), len, &Limits::D159)
        .map_err(|_| Error::BackupDamaged)?;
    read_zip_manifest(&mut zip, &Limits::D159).map(|read| read.manifest)
}

/// An opened archive's manifest, and what was read of it.
pub(crate) struct ZipManifest {
    pub(crate) manifest: Manifest,
    pub(crate) unknown_members: bool,
    pub(crate) drained: Drained,
}

/// The manifest of an opened archive under `limits`, and what was read: its size and SHA-256, so the check
/// can prove its one in-order read of the same entry gives the same bytes (R6 as restated). Reading goes
/// through `entry`, so the manifest is refused whole when it is over its limit or longer than the ZIP says,
/// never parsed from a prefix that happens to be valid JSON (Codex P2 on #119; D159).
pub(crate) fn read_zip_manifest(zip: &mut Zip<'_>, limits: &Limits) -> Result<ZipManifest, Error> {
    let bytes = entry::read_manifest(zip, limits).ok_or(Error::BackupDamaged)?;
    let drained = Drained {
        size: u64::try_from(bytes.len()).map_err(|_| Error::BackupDamaged)?,
        sha256: layout::sha256_hex(&bytes),
    };
    let Known {
        manifest,
        unknown_members,
    } = read_known(&bytes)?;
    Ok(ZipManifest {
        manifest,
        unknown_members,
        drained,
    })
}

fn check_members(manifest: &Manifest) -> Result<(), Error> {
    let hex = |text: &str| ChainHash::from_hex(text).is_some();
    // An owner backup names its history's head; a rescue backup claims none and says what it is instead.
    let kind = match (&manifest.kind, &manifest.change_log_head, &manifest.rescue) {
        (Kind::OwnerBackup, Some(head), None) => hex(&head.hash),
        (Kind::RescueBackup, None, Some(rescue)) => {
            let held = manifest
                .features
                .iter()
                .try_fold(0u64, |sum, f| sum.checked_add(f.record_count));
            held == Some(rescue.record_count)
        }
        _ => false,
    };
    let readable = parse_rfc3339(&manifest.as_of).is_ok()
        && manifest.account_id.parse::<AccountId>().is_ok()
        && kind
        && manifest
            .files
            .iter()
            .all(|f| layout::is_sha256_hex(&f.sha256))
        && manifest
            .features
            .iter()
            .all(|f| FormatVersion::parse(&f.fragment_version).is_some());
    if readable {
        Ok(())
    } else {
        Err(Error::BackupDamaged)
    }
}
