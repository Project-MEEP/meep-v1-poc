//! Assembling the owner backup archive in memory (T088; FR-016, FR-036, FR-041, FOUND-02,
//! FOUND-05, FOUND-10, PLAN-21): one zip, entries in a fixed order, deflate, no encryption, no
//! archive comment, every entry dated `as_of`. Writing it to disk is wave 7b's (FR-043).

use crate::entry::Limits;
use crate::fragment::{collect, json_bytes};
use crate::history_file::{self, CarriedHistory};
use crate::layout;
use crate::manifest::{
    FORMAT_VERSION, Feature, FileEntry, Head, Kind, LeftOut, Manifest, RecordWarnings, Rescue,
    Warning, manifest_schema, rescue_manifest_schema, schema_of,
};
use crate::size::{Fullness, SizeLimits};
use meep_core::clock::to_rfc3339;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Snapshot};
use schemars::JsonSchema;
use serde::Serialize;
use std::io::{Cursor, Write};
use time::{OffsetDateTime, UtcOffset};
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
/// `schema/store.schema.json`, `schema/<fragment_id>.schema.json` by fragment ID, and the old history the store
/// keeps from a rescue restore, when it does (FR-031).
pub fn build_archive(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    readme: &str,
) -> Result<Vec<u8>, Error> {
    let readme = OwnerReadMe {
        plain: readme,
        with_old_history: readme,
    };
    build_archive_within(snapshot, fragments, readme, &SizeLimits::REAL)
        .map(|owner| owner.built.bytes)
}

/// An archive and how full it is against the size limits.
pub(crate) struct Built {
    pub(crate) bytes: Vec<u8>,
    pub(crate) fullness: Fullness,
    pub(crate) manifest: Manifest,
}

/// An owner backup's read-me, without and with the paragraph on old history. Which of the two it is depends on
/// whether the old history has entries, known only once it is read.
#[derive(Clone, Copy)]
pub(crate) struct OwnerReadMe<'a> {
    pub(crate) plain: &'a str,
    pub(crate) with_old_history: &'a str,
}

/// An owner backup's archive, and what it carries of an old history, when its store keeps one.
pub(crate) struct OwnerBuilt {
    pub(crate) built: Built,
    pub(crate) old_history: Option<CarriedHistory>,
}

/// What makes an archive an owner backup or a rescue backup.
enum Nature {
    Owner(OwnerParts),
    Rescue(RescueParts),
}

/// What only an owner backup holds.
struct OwnerParts {
    /// The head of the history the backup belongs to (FOUND-10).
    head: Head,
    /// The bytes of `unverified-history/change-log.json`, when the store keeps an old history.
    history: Option<Vec<u8>>,
}

/// What only a rescue backup holds (FR-030, FR-031).
pub(crate) struct RescueParts {
    pub(crate) left_out: Vec<LeftOut>,
    pub(crate) record_warnings: RecordWarnings,
    pub(crate) warning: Warning,
    /// The bytes of `unverified-history/change-log.json`.
    pub(crate) history: Vec<u8>,
}

/// `build_archive` under `limits`: refused with `BackupTooLarge` before any entry is compressed, when the
/// largest data part or the entries together are over their limit (issue #177). The old history is never left out
/// to make it fit (owner, 2026-12-31).
pub(crate) fn build_archive_within(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    readme: OwnerReadMe<'_>,
    limits: &SizeLimits,
) -> Result<OwnerBuilt, Error> {
    let head = snapshot.log_head().ok_or(Error::BackupBuildRefused)?;
    let head = Head {
        seq: head.seq,
        hash: head.hash.to_hex(),
    };
    let planned = |readme: &str, history| {
        let head = head.clone();
        let nature = Nature::Owner(OwnerParts { head, history });
        plan(snapshot, fragments, readme, nature)
    };
    let with_history = match snapshot.old_archive(limits.data) {
        Ok(None) => {
            return Ok(OwnerBuilt {
                built: pack(planned(readme.plain, None)?, limits)?,
                old_history: None,
            });
        }
        Ok(Some(kept)) => {
            let text = if kept.archive.entries.is_empty() {
                readme.plain
            } else {
                readme.with_old_history
            };
            history_file::of_archive(&kept)
                .and_then(|history| pack(planned(text, Some(history))?, limits))
                .map(|built| OwnerBuilt {
                    built,
                    old_history: Some(CarriedHistory::of(&kept)),
                })
        }
        Err(e) => Err(e),
    };
    match with_history {
        Err(Error::BackupTooLarge { .. }) => {
            let records_fit = judge_size(&planned(readme.plain, None)?.entries, limits).is_ok();
            Err(Error::BackupTooLarge { records_fit })
        }
        built => built,
    }
}

/// A rescue backup's archive: as `build_archive_within`, with no head, the manifest's `rescue` section, and
/// the old history as its last entry.
pub(crate) fn build_rescue_within(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    readme: &str,
    parts: RescueParts,
    limits: &SizeLimits,
) -> Result<Built, Error> {
    pack(
        plan(snapshot, fragments, readme, Nature::Rescue(parts))?,
        limits,
    )
}

/// An archive's content, before its size is judged and anything is compressed.
struct Plan {
    as_of: OffsetDateTime,
    manifest: Manifest,
    /// Every entry in archive order, the manifest too.
    entries: Vec<(String, Vec<u8>)>,
}

fn plan(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    readme: &str,
    nature: Nature,
) -> Result<Plan, Error> {
    let as_of = snapshot.as_of().to_offset(UtcOffset::UTC);
    let account_id = snapshot.account_id().to_string();
    let collected = collect(snapshot, fragments)?;

    let store = StoreData {
        account_id: account_id.clone(),
        format_version: FORMAT_VERSION.to_string(),
    };
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        (layout::README.to_string(), readme.as_bytes().to_vec()),
        (layout::STORE_DATA_PATH.to_string(), json_bytes(&store)?),
    ];
    for fragment in &collected {
        entries.push((layout::data_path(&fragment.id), fragment.data.clone()));
    }
    entries.push((
        layout::MANIFEST_SCHEMA.to_string(),
        json_bytes(&match &nature {
            Nature::Owner(_) => manifest_schema(),
            Nature::Rescue(_) => rescue_manifest_schema(),
        })?,
    ));
    entries.push((
        layout::STORE_SCHEMA.to_string(),
        json_bytes(&schema_of::<StoreData>())?,
    ));
    for fragment in &collected {
        entries.push((layout::schema_path(&fragment.id), fragment.schema.clone()));
    }

    let (kind, change_log_head, rescue) = match nature {
        Nature::Owner(parts) => {
            let history = parts.history;
            entries.extend(history.map(|bytes| (layout::HISTORY.to_string(), bytes)));
            (Kind::OwnerBackup, Some(parts.head), None)
        }
        Nature::Rescue(parts) => {
            entries.push((layout::HISTORY.to_string(), parts.history));
            let rescue = Rescue {
                record_count: collected.iter().map(|f| f.record_count).sum(),
                left_out: parts.left_out,
                record_warnings: parts.record_warnings,
                warning: parts.warning,
            };
            (Kind::RescueBackup, None, Some(rescue))
        }
    };

    let manifest = Manifest {
        format_version: FORMAT_VERSION.to_string(),
        as_of: to_rfc3339(as_of).map_err(|_| Error::BackupBuildRefused)?,
        kind,
        account_id,
        change_log_head,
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
        rescue,
    };
    entries.insert(1, (layout::MANIFEST.to_string(), json_bytes(&manifest)?));
    Ok(Plan {
        as_of,
        manifest,
        entries,
    })
}

/// The archive of `plan`, unless it is over `limits`.
fn pack(plan: Plan, limits: &SizeLimits) -> Result<Built, Error> {
    let Plan {
        as_of,
        manifest,
        entries,
    } = plan;
    let fullness = judge_size(&entries, limits)?;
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
    Ok(Built {
        bytes: cursor.into_inner(),
        fullness,
        manifest,
    })
}

/// The largest data part and the whole, as the reader counts them (uncompressed), against `limits`; and
/// every other entry against the reader's own limit for it. Whether the records alone would fit is for the caller
/// to say.
fn judge_size(entries: &[(String, Vec<u8>)], limits: &SizeLimits) -> Result<Fullness, Error> {
    let size = |bytes: &Vec<u8>| u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let part = entries
        .iter()
        .filter(|(path, _)| layout::has_data_limit(path))
        .map(|(_, bytes)| size(bytes))
        .max()
        .unwrap_or(0);
    let whole = entries
        .iter()
        .fold(0u64, |sum, (_, bytes)| sum.saturating_add(size(bytes)));
    let small_one_over = entries.iter().any(|(path, bytes)| {
        !layout::has_data_limit(path) && size(bytes) > Limits::D159.for_path(path)
    });
    if small_one_over {
        return Err(Error::BackupTooLarge { records_fit: false });
    }
    let too_large = Error::BackupTooLarge { records_fit: false };
    limits.judge(part, whole).map_err(|_| too_large)
}

/// An entry's path, size and the SHA-256 of its content (`layout::sha256_hex`).
fn file_entry(path: &str, bytes: &[u8]) -> FileEntry {
    FileEntry {
        path: path.to_string(),
        size: bytes.len() as u64,
        sha256: layout::sha256_hex(bytes),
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
