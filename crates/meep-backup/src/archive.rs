//! Assembling the owner backup archive in memory (T088; FR-016, FR-036, FR-041, FOUND-02,
//! FOUND-05, FOUND-10, PLAN-21): one zip, entries in a fixed order, deflate, no encryption, no
//! archive comment, every entry dated `as_of`. Writing it to disk is wave 7b's (FR-043).

use crate::fragment::{collect, json_bytes};
use crate::manifest::{FORMAT_VERSION, Feature, FileEntry, Head, Kind, Manifest};
use meep_core::clock::to_rfc3339;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Snapshot};
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
use time::UtcOffset;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// `data/store.json`: the store-level data a restore needs.
#[derive(Serialize, JsonSchema)]
struct StoreData {
    /// The account ID a restore adopts (R9, FR-032).
    account_id: String,
    /// The archive format, `major.minor`.
    format_version: String,
}

/// Build the archive for `snapshot` with every fragment and the read-me text, all read from the
/// one snapshot (FR-041). Entry order: `READ-ME-FIRST.txt`, `manifest.json`, `data/store.json`,
/// `data/<fragment_id>.json` by fragment ID, `schema/manifest.schema.json`,
/// `schema/store.schema.json`, `schema/<fragment_id>.schema.json` by fragment ID.
pub fn build_archive(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    readme: &str,
) -> Result<Vec<u8>, Error> {
    let head = snapshot.log_head().ok_or(Error::BackupBuildRefused)?;
    let as_of = snapshot.as_of().to_offset(UtcOffset::UTC);
    let account_id = snapshot.account_id().to_string();
    let collected = collect(snapshot, fragments)?;

    let store = StoreData {
        account_id: account_id.clone(),
        format_version: FORMAT_VERSION.to_string(),
    };
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("READ-ME-FIRST.txt".to_string(), readme.as_bytes().to_vec()),
        ("data/store.json".to_string(), json_bytes(&store)?),
    ];
    for fragment in &collected {
        entries.push((format!("data/{}.json", fragment.id), fragment.data.clone()));
    }
    entries.push((
        "schema/manifest.schema.json".to_string(),
        json_bytes(&crate::manifest::manifest_schema())?,
    ));
    entries.push((
        "schema/store.schema.json".to_string(),
        json_bytes(&schema_of::<StoreData>())?,
    ));
    for fragment in &collected {
        entries.push((
            format!("schema/{}.schema.json", fragment.id),
            fragment.schema.clone(),
        ));
    }

    let manifest = Manifest {
        format_version: FORMAT_VERSION.to_string(),
        as_of: to_rfc3339(as_of).map_err(|_| Error::BackupBuildRefused)?,
        kind: Kind::OwnerBackup,
        account_id,
        change_log_head: Some(Head {
            seq: head.seq,
            hash: head.hash.to_hex(),
        }),
        features: collected
            .iter()
            .map(|f| Feature {
                fragment_id: f.id.clone(),
                fragment_version: f.version.to_string(),
                record_count: f.record_count,
            })
            .collect(),
        files: entries
            .iter()
            .map(|(path, bytes)| file_entry(path, bytes))
            .collect(),
    };
    entries.insert(1, ("manifest.json".to_string(), json_bytes(&manifest)?));

    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip_time(as_of)?);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in &entries {
        zip.start_file(path.as_str(), options)
            .map_err(|_| Error::BackupBuildRefused)?;
        zip.write_all(bytes)
            .map_err(|_| Error::BackupBuildRefused)?;
    }
    let cursor = zip.finish().map_err(|_| Error::BackupBuildRefused)?;
    Ok(cursor.into_inner())
}

fn schema_of<T: JsonSchema>() -> serde_json::Value {
    SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

/// An entry's path, size and the SHA-256 of its content (not of its compressed bytes), as
/// 64 lowercase hex characters, the form `ChainHash::to_hex` uses.
fn file_entry(path: &str, bytes: &[u8]) -> FileEntry {
    let sha256 = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    FileEntry {
        path: path.to_string(),
        size: bytes.len() as u64,
        sha256,
    }
}

/// The zip date and time of `as_of`, in UTC. Zip keeps even seconds only, from 1980 to 2107.
fn zip_time(as_of: time::OffsetDateTime) -> Result<DateTime, Error> {
    let year = u16::try_from(as_of.year()).map_err(|_| Error::BackupBuildRefused)?;
    DateTime::from_date_and_time(
        year,
        u8::from(as_of.month()),
        as_of.day(),
        as_of.hour(),
        as_of.minute(),
        as_of.second(),
    )
    .map_err(|_| Error::BackupBuildRefused)
}
