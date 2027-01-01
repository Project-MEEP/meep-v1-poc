//! Collecting every fragment from one snapshot (T088; FR-036, FR-041, FOUND-01): its data, its
//! schema, its version and its record count, in fragment-ID order.

use crate::layout;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion, Snapshot};
use meep_core::ids::RecordId;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

/// One fragment as it goes into the archive.
pub(crate) struct Collected {
    pub(crate) id: String,
    pub(crate) version: FormatVersion,
    pub(crate) record_count: u64,
    pub(crate) data: Vec<u8>,
    pub(crate) schema: Vec<u8>,
}

/// Export every fragment from `snapshot`. A duplicate, reserved or malformed ID, or data the
/// fragment's own count or ids cannot read, or a count that disagrees with its ids, is a programmer
/// error (`BackupBuildRefused`). Every record the snapshot lists (less any `key_destroyed`, empty
/// since D152 B) must be claimed by exactly one fragment, by id: a record no fragment claimed, a
/// record claimed twice, and an id the snapshot does not list each count once, and any count
/// refuses the backup with `BackupRecordsUnclaimed`. Checking ids, not totals, means a record left
/// out and another claimed twice cannot cancel, so no record is ever left out of a backup silently
/// (owner decision D152; no-silent-skip audit, DL27; Codex P1 on #143).
///
/// Data over its fragment's own limit is `BackupTooLarge`: the reader would refuse it.
///
/// With `Addresses::Enforced` (an owner backup), after those counts, no two fragments may name the same address, and every listed
/// record must be at an address some fragment names: a restore registers each address once and refuses a record
/// at any other (T154, FOUND-13), so a backup that breaks either could be made and never restored, and is
/// refused (`BackupBuildRefused`) instead. A rescue backup is `Addresses::Kept`: it is the owner's only copy of
/// a store that cannot be read, a Meep that names the address can still read it, and refusing it would lose every
/// record.
pub(crate) fn collect(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    addresses: Addresses,
) -> Result<Vec<Collected>, Error> {
    let mut by_id = BTreeMap::new();
    for fragment in fragments {
        let id = fragment.fragment_id();
        if !valid_id(id) || by_id.insert(id, *fragment).is_some() {
            return Err(Error::BackupBuildRefused);
        }
    }
    let mut claims: BTreeMap<RecordId, u64> = BTreeMap::new();
    let collected: Vec<Collected> = by_id
        .into_iter()
        .map(|(id, fragment)| {
            let data = fragment.export(snapshot)?;
            let record_count = fragment
                .record_count(&data)
                .ok_or(Error::BackupBuildRefused)?;
            let ids = fragment
                .record_ids(&data)
                .ok_or(Error::BackupBuildRefused)?;
            if u64::try_from(ids.len()).ok() != Some(record_count) {
                return Err(Error::BackupBuildRefused);
            }
            for record in ids {
                *claims.entry(record).or_insert(0) += 1;
            }
            let data = json_bytes(&data)?;
            if u64::try_from(data.len()).map_or(true, |size| size > fragment.data_limit()) {
                return Err(Error::BackupTooLarge { records_fit: false });
            }
            Ok(Collected {
                id: id.to_string(),
                version: fragment.fragment_version(),
                record_count,
                data,
                schema: json_bytes(&fragment.schema())?,
            })
        })
        .collect::<Result<_, Error>>()?;
    let count = unclaimed(snapshot, &claims);
    if count != 0 {
        return Err(Error::BackupRecordsUnclaimed { count });
    }
    if let Addresses::Enforced = addresses {
        named_addresses(fragments)?;
        if has_unnamed_record(snapshot, fragments) {
            return Err(Error::BackupBuildRefused);
        }
    }
    Ok(collected)
}

/// Whether the snapshot lists a record (its key not destroyed) at an address no fragment names, compared ignoring
/// case (T154, FOUND-13).
pub(crate) fn has_unnamed_record(
    snapshot: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
) -> bool {
    let named: BTreeSet<String> = fragments
        .iter()
        .flat_map(|f| f.addresses())
        .map(|a| a.as_str().to_ascii_lowercase())
        .collect();
    let destroyed = snapshot.key_destroyed();
    snapshot
        .list(None)
        .iter()
        .filter(|e| !destroyed.contains(&e.id))
        .any(|e| !named.contains(&e.address.as_str().to_ascii_lowercase()))
}

/// Whether `collect` holds a backup to what a restore accepts (T154).
#[derive(Clone, Copy)]
pub(crate) enum Addresses {
    Enforced,
    Kept,
}

/// Every address the fragments name, lowercased as the registry compares them; an address named twice, by one
/// fragment or two, is `BackupBuildRefused`.
fn named_addresses(fragments: &[&dyn BackupFragment]) -> Result<BTreeSet<String>, Error> {
    let mut named = BTreeSet::new();
    for address in fragments.iter().flat_map(|f| f.addresses()) {
        if !named.insert(address.as_str().to_ascii_lowercase()) {
            return Err(Error::BackupBuildRefused);
        }
    }
    Ok(named)
}

/// How far `claims` is from every expected record claimed exactly once: each expected record with
/// no claim, each claim beyond the first, and each claim of a record that is not expected, count
/// once. Expected are the records the snapshot lists, less any `key_destroyed`.
fn unclaimed(snapshot: &dyn Snapshot, claims: &BTreeMap<RecordId, u64>) -> u64 {
    let destroyed = snapshot.key_destroyed();
    let expected: BTreeMap<RecordId, ()> = snapshot
        .list(None)
        .into_iter()
        .filter(|e| !destroyed.contains(&e.id))
        .map(|e| (e.id, ()))
        .collect();
    let missing = expected
        .keys()
        .filter(|id| !claims.contains_key(id))
        .count() as u64;
    let extra: u64 = claims
        .iter()
        .map(|(id, n)| if expected.contains_key(id) { n - 1 } else { *n })
        .sum();
    missing + extra
}

/// A reader's use of the writer's id rule: a fragment whose id the writer would refuse (`valid_id`,
/// reserved ids included) is refused with the writer's error, before anything is read or applied
/// (FRAG-01).
pub(crate) fn refuse_unwritable_ids(fragments: &[&dyn BackupFragment]) -> Result<(), Error> {
    if fragments.iter().all(|f| valid_id(f.fragment_id())) {
        Ok(())
    } else {
        Err(Error::BackupBuildRefused)
    }
}

/// `^[a-z][a-z0-9-]*$`, and not an id whose entries would collide with the envelope's own
/// (`layout::is_reserved_id`: `store`, `manifest`).
fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    first
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !layout::is_reserved_id(id)
}

pub(crate) fn json_bytes(value: &impl serde::Serialize) -> Result<Vec<u8>, Error> {
    serde_json::to_vec_pretty(value).map_err(|_| Error::BackupBuildRefused)
}

/// How large JSON is. It counts what is written to it and keeps none of it.
#[derive(Default)]
pub(crate) struct JsonSize {
    pub(crate) bytes: u64,
    pub(crate) line_breaks: u64,
}

impl io::Write for JsonSize {
    fn write(&mut self, json: &[u8]) -> io::Result<usize> {
        let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        let line_breaks = json.iter().filter(|byte| **byte == b'\n').count();
        self.bytes = self.bytes.saturating_add(count(json.len()));
        self.line_breaks = self.line_breaks.saturating_add(count(line_breaks));
        Ok(json.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The size of `json_bytes(value)`, which is not built for it. JSON Meep makes itself always writes; no size stands
/// for none.
pub(crate) fn json_size(value: &impl serde::Serialize) -> JsonSize {
    let mut size = JsonSize::default();
    match serde_json::to_writer_pretty(&mut size, value) {
        Ok(()) => size,
        Err(_) => JsonSize::default(),
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{json_bytes, json_size};
    use serde_json::json;

    /// (Breaks: the size of the compact form; an escaped line break in a text counted as a line.)
    #[test]
    fn the_size_is_that_of_the_bytes() {
        let value =
            json!({"a": ["line\nbreak", {"b": null}, 1.5], "p\u{e9}ch\u{e9}": {}, "\u{1}": []});
        let bytes = json_bytes(&value).unwrap();
        let size = json_size(&value);
        assert_eq!(size.bytes, bytes.len() as u64);
        let lines = std::str::from_utf8(&bytes).unwrap().lines().count();
        assert_eq!(size.line_breaks + 1, lines as u64);
    }
}
