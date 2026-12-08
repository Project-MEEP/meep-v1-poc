//! Collecting every fragment from one snapshot (T088; FR-036, FR-041, FOUND-01): its data, its
//! schema, its version and its record count, in fragment-ID order.

use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion, Snapshot};
use std::collections::BTreeMap;

/// Fragment IDs that would collide with the envelope's own entries (`data/store.json`,
/// `schema/manifest.schema.json`).
const RESERVED: [&str; 2] = ["store", "manifest"];

/// One fragment as it goes into the archive.
pub(crate) struct Collected {
    pub(crate) id: String,
    pub(crate) version: FormatVersion,
    pub(crate) record_count: u64,
    pub(crate) data: Vec<u8>,
    pub(crate) schema: Vec<u8>,
}

/// Export every fragment from `snapshot`. A duplicate, reserved or malformed ID, or data the
/// fragment's own count cannot read, is a programmer error (`BackupBuildRefused`). The fragments'
/// counts must together equal the records the snapshot lists (less any `key_destroyed`, empty
/// since D152 B): fewer means records no fragment claimed, more means a record claimed twice.
/// Either is refused, `BackupRecordsUnclaimed` with the difference, so no record is ever left out
/// of a backup silently (owner decision D152; no-silent-skip audit, DL27).
pub(crate) fn collect(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
) -> Result<Vec<Collected>, Error> {
    let mut by_id = BTreeMap::new();
    for fragment in fragments {
        let id = fragment.fragment_id();
        if !valid_id(id) || by_id.insert(id, *fragment).is_some() {
            return Err(Error::BackupBuildRefused);
        }
    }
    let collected: Vec<Collected> = by_id
        .into_iter()
        .map(|(id, fragment)| {
            let data = fragment.export(snapshot)?;
            let record_count = fragment
                .record_count(&data)
                .ok_or(Error::BackupBuildRefused)?;
            Ok(Collected {
                id: id.to_string(),
                version: fragment.fragment_version(),
                record_count,
                data: json_bytes(&data)?,
                schema: json_bytes(&fragment.schema())?,
            })
        })
        .collect::<Result<_, Error>>()?;
    let claimed = collected
        .iter()
        .try_fold(0u64, |sum, c| sum.checked_add(c.record_count))
        .ok_or(Error::BackupBuildRefused)?;
    let listed = u64::try_from(snapshot.list(None).len()).map_err(|_| Error::BackupBuildRefused)?;
    let destroyed =
        u64::try_from(snapshot.key_destroyed().len()).map_err(|_| Error::BackupBuildRefused)?;
    let expected = listed.saturating_sub(destroyed);
    if claimed != expected {
        return Err(Error::BackupRecordsUnclaimed {
            count: claimed.abs_diff(expected),
        });
    }
    Ok(collected)
}

/// `^[a-z][a-z0-9-]*$`, and not an envelope entry's name.
fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    first
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !RESERVED.contains(&id)
}

pub(crate) fn json_bytes(value: &impl serde::Serialize) -> Result<Vec<u8>, Error> {
    serde_json::to_vec_pretty(value).map_err(|_| Error::BackupBuildRefused)
}
