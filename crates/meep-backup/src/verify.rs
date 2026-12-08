//! Reading an owner backup back and checking it (spec 002 T091, T094, T097; FR-017, FR-039,
//! FR-043, FOUND-06 item 3). One check, `check_archive`, serves two callers that report its
//! faults differently:
//! - the writer (`verify_file`, `verify_bytes`) calls every fault `BackupFailed`, because a file
//!   it just wrote must be perfect;
//! - a restore (`restore_check`) calls a broken archive `BackupDamaged` and a newer one
//!   `BackupTooNew` (owner decision D91-B), and reports a fragment this Meep does not know as a
//!   problem by name (FR-019) instead of failing.

use crate::entry::{self, Limits};
use crate::manifest::{Manifest, check_fragment_versions, read_archive_manifest_within};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::BackupFragment;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::Path;

/// The store's own data file is `data/store.json`; every other `data/<id>.json` is a fragment's.
const STORE_DATA: &str = "store";

/// What `check_archive` found wrong with an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The archive is damaged or incomplete: no readable manifest, a missing or unlisted entry, a
    /// size or SHA-256 that does not match, an empty read-me, or data a fragment cannot count.
    Damaged,
    /// The format, or one of the fragments, has a greater major version (FR-039).
    TooNew,
}

/// One fragment the manifest lists, in manifest order.
pub(crate) enum Entry {
    /// A fragment this Meep knows, with its data read and counted.
    Known { id: String, data: Value },
    /// A fragment this Meep does not know, named by its id (FR-019).
    Unknown(String),
}

/// A checked archive: its manifest and each fragment it lists, known or not, in manifest order.
pub(crate) struct Checked {
    pub(crate) manifest: Manifest,
    pub(crate) entries: Vec<Entry>,
}

/// Read the file at `path` from disk and verify it (`verify_bytes`).
pub fn verify_file(path: &Path, fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    let bytes = std::fs::read(path).map_err(|e| Error::BackupFailed {
        cause: Cause::Io(e.kind()),
    })?;
    verify_bytes(&bytes, fragments)
}

/// Check an archive the writer made, as the writer must see it: any fault, an unknown fragment
/// included, is `BackupFailed` (D91-B keeps `BackupDamaged` for a restore).
pub fn verify_bytes(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    let failed = || Error::BackupFailed { cause: Cause::None };
    let checked = check_archive(bytes, fragments).map_err(|_| failed())?;
    if checked
        .entries
        .iter()
        .any(|e| matches!(e, Entry::Unknown(_)))
    {
        return Err(failed());
    }
    Ok(checked.manifest)
}

/// The one archive check (T091, T097):
/// - it opens as a zip, and its manifest reads (`read_archive_manifest`), with no newer format;
/// - every entry the manifest lists is there, once, with the recorded size and SHA-256;
/// - no entry is unlisted, except `manifest.json` itself;
/// - `READ-ME-FIRST.txt` is there and not empty;
/// - each fragment is listed once in `features`, and every fragment data file (`data/<id>.json`, other than the
///   store's own `data/store.json`) belongs to a listed fragment, so no data is carried that nothing checks;
/// - no known fragment has a newer major version (`check_fragment_versions`);
/// - each known fragment's data reads as JSON and, counted the fragment's own way, holds the
///   manifest's record count.
///
/// A fragment the manifest lists that no given fragment knows is returned as `Entry::Unknown`, in
/// its manifest place, not as a fault, so a restore can name it (FR-019).
///
/// Sizes are claims made by the archive, so nothing is allocated on them (D159, `entry`): every entry and
/// the total are within `Limits::D159` before anything is read, and each read stops one byte past its size.
pub(crate) fn check_archive(
    bytes: &[u8],
    fragments: &[&dyn BackupFragment],
) -> Result<Checked, Fault> {
    check_archive_within(bytes, fragments, &Limits::D159)
}

/// `check_archive` under `limits`; tests use small ones, so each limit can be shown to decide on its own.
pub(crate) fn check_archive_within(
    bytes: &[u8],
    fragments: &[&dyn BackupFragment],
    limits: &Limits,
) -> Result<Checked, Fault> {
    let (manifest, manifest_size) =
        read_archive_manifest_within(bytes, limits).map_err(|e| match e {
            Error::BackupTooNew => Fault::TooNew,
            _ => Fault::Damaged,
        })?;
    check_fragment_versions(&manifest, fragments).map_err(|e| match e {
        Error::BackupTooNew => Fault::TooNew,
        _ => Fault::Damaged,
    })?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Fault::Damaged)?;

    let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    if listed.len() != manifest.files.len() {
        return Err(Fault::Damaged);
    }
    for name in zip.file_names() {
        let name = name.map_err(|_| Fault::Damaged)?;
        if name != "manifest.json" && !listed.contains(name.as_ref()) {
            return Err(Fault::Damaged);
        }
    }
    // D159: the declared sizes together, the manifest's included, fit the total before anything is read.
    if !entry::within_total(
        manifest
            .files
            .iter()
            .map(|f| f.size)
            .chain(std::iter::once(manifest_size)),
        limits,
    ) {
        return Err(Fault::Damaged);
    }
    // Each entry is read once. Fragment data is kept from this pass, so it is never read again.
    let mut kept: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for file in &manifest.files {
        let content =
            entry::read_listed(&mut zip, &file.path, file.size, limits).ok_or(Fault::Damaged)?;
        if hex(&content) != file.sha256 {
            return Err(Fault::Damaged);
        }
        if file.path == "READ-ME-FIRST.txt" && content.is_empty() {
            return Err(Fault::Damaged);
        }
        if file.path.starts_with("data/") {
            kept.insert(file.path.as_str(), content);
        }
    }
    if !listed.contains("READ-ME-FIRST.txt") {
        return Err(Fault::Damaged);
    }
    // Before any data is loaded: a repeated fragment would be read and kept again for each listing, and a data
    // file with no fragment listed would be carried but never checked (review of #139).
    let mut ids = BTreeSet::new();
    for feature in &manifest.features {
        if !ids.insert(feature.fragment_id.as_str()) {
            return Err(Fault::Damaged);
        }
    }
    for path in &listed {
        if let Some(id) = path
            .strip_prefix("data/")
            .and_then(|p| p.strip_suffix(".json"))
            && id != STORE_DATA
            && !ids.contains(id)
        {
            return Err(Fault::Damaged);
        }
    }
    let mut entries = Vec::new();
    for feature in &manifest.features {
        let Some(fragment) = fragments
            .iter()
            .find(|f| f.fragment_id() == feature.fragment_id)
        else {
            entries.push(Entry::Unknown(feature.fragment_id.clone()));
            continue;
        };
        let path = format!("data/{}.json", feature.fragment_id);
        let content = kept.remove(path.as_str()).ok_or(Fault::Damaged)?;
        let value: Value = serde_json::from_slice(&content).map_err(|_| Fault::Damaged)?;
        if fragment.record_count(&value) != Some(feature.record_count) {
            return Err(Fault::Damaged);
        }
        entries.push(Entry::Known {
            id: feature.fragment_id.clone(),
            data: value,
        });
    }
    Ok(Checked { manifest, entries })
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! D159: each limit decides on its own. The limits are set one byte under a real archive's sizes, so
    //! only the limit named can refuse it (each has a fail-side break). Synthetic values only.
    use super::{Fault, check_archive_within};
    use crate::build_archive;
    use crate::entry::Limits;
    use crate::manifest::read_archive_manifest;
    use meep_core::address::Address;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::fragment::BackupFragment;
    use meep_core::ports::{ChangeLog, Provenance, RecordStore};
    use meep_core::testing::{FakeStore, SampleFragment};
    use std::sync::Arc;

    fn archive() -> (Vec<u8>, [SampleFragment; 2]) {
        let clock = Arc::new(FixedClock::new(
            parse_rfc3339("2026-11-22T08:00:00Z").unwrap(),
        ));
        let store = FakeStore::new(clock);
        for address in [
            "Alpha.Meep.Sample.Notes.Item",
            "Alpha.Meep.Sample.Tasks.Item",
        ] {
            store
                .register_address(Address::parse(address).unwrap())
                .unwrap();
        }
        store
            .save(
                "Alpha.Meep.Sample.Notes.Item",
                b"synthetic note".to_vec(),
                Provenance::Entered,
                vec![],
            )
            .unwrap();
        let fragments = [SampleFragment::notes(), SampleFragment::tasks()];
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        let bytes = build_archive(&store.snapshot(), &refs, "Synthetic read-me.\n").unwrap();
        (bytes, fragments)
    }

    /// The archive's sizes: the read-me, the largest data file, the manifest, and the total.
    fn sizes(bytes: &[u8]) -> (u64, u64, u64, u64) {
        let manifest = read_archive_manifest(bytes).unwrap();
        let file = |pred: &dyn Fn(&str) -> bool| {
            manifest
                .files
                .iter()
                .filter(|f| pred(&f.path))
                .map(|f| f.size)
                .max()
                .unwrap()
        };
        let readme = file(&|p| p == "READ-ME-FIRST.txt");
        let data = file(&|p| p.starts_with("data/"));
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let manifest_size = zip.by_name("manifest.json").unwrap().size();
        let total = manifest.files.iter().map(|f| f.size).sum::<u64>() + manifest_size;
        (readme, data, manifest_size, total)
    }

    fn check(bytes: &[u8], fragments: &[SampleFragment; 2], limits: &Limits) -> Result<(), Fault> {
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        check_archive_within(bytes, &refs, limits).map(|_| ())
    }

    /// Exact sizes as limits pass: every limit is "at most", not "below".
    #[test]
    fn an_archive_exactly_at_every_limit_passes() {
        let (bytes, fragments) = archive();
        let (readme, data, manifest, total) = sizes(&bytes);
        let exact = Limits {
            readme,
            schema: Limits::D159.schema,
            manifest,
            data,
            total,
        };
        assert_eq!(check(&bytes, &fragments, &exact), Ok(()));
        assert_eq!(check(&bytes, &fragments, &Limits::D159), Ok(()));
    }

    /// D159 (break: the per-entry limit removed): a read-me one byte over its limit is refused.
    #[test]
    fn a_readme_over_its_limit_is_refused() {
        let (bytes, fragments) = archive();
        let (readme, ..) = sizes(&bytes);
        let limits = Limits {
            readme: readme - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D159 (break: the per-entry limit removed): a data file one byte over its limit is refused.
    #[test]
    fn a_data_file_over_its_limit_is_refused() {
        let (bytes, fragments) = archive();
        let (_, data, ..) = sizes(&bytes);
        let limits = Limits {
            data: data - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D159 (break: the manifest's limit removed): a manifest one byte over its limit is refused.
    #[test]
    fn a_manifest_over_its_limit_is_refused() {
        let (bytes, fragments) = archive();
        let (_, _, manifest, _) = sizes(&bytes);
        let limits = Limits {
            manifest: manifest - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D159 (break: the total not checked): every entry within its own limit, but together one byte over the
    /// total, is refused before anything is read.
    #[test]
    fn entries_together_over_the_total_are_refused() {
        let (bytes, fragments) = archive();
        let (.., total) = sizes(&bytes);
        let limits = Limits {
            total: total - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }
}
