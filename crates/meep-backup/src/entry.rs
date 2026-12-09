//! Reading a backup archive's entries: the one place that does (owner decision D159; CWE-409, CWE-770; Codex
//! security review of #139). Every size an archive declares, in its manifest or in the ZIP's own headers, is
//! a claim made by a file someone supplied, so nothing is allocated on it:
//! - before anything is read, each declared size must be within the limit for its kind of entry, and the sizes
//!   together within the archive's total;
//! - the ZIP's own uncompressed size for an entry must equal the manifest's;
//! - every read stops one byte past the declared size, so an entry longer than its claim is refused, never read
//!   whole.
//!
//! The writer checks its own archive the same way, so it never makes a backup a restore would refuse.

use crate::layout;
use std::io::{Cursor, Read};

/// The size limits for an archive's entries, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    /// `READ-ME-FIRST.txt`.
    pub(crate) readme: u64,
    /// Each `schema/*.json`, and any other listed entry that is not data.
    pub(crate) schema: u64,
    /// `manifest.json`, which is not listed in itself.
    pub(crate) manifest: u64,
    /// Each `data/*.json`.
    pub(crate) data: u64,
    /// Every entry together, the manifest included.
    pub(crate) total: u64,
}

const MIB: u64 = 1024 * 1024;

impl Limits {
    /// Owner decision D159 (a).
    pub(crate) const D159: Limits = Limits {
        readme: MIB,
        schema: MIB,
        manifest: 16 * MIB,
        data: 1024 * MIB,
        total: 2048 * MIB,
    };

    /// The limit for the entry at `path`. A name outside the known kinds gets the smallest limit.
    pub(crate) fn for_path(&self, path: &str) -> u64 {
        match path {
            layout::README => self.readme,
            layout::MANIFEST => self.manifest,
            p if layout::is_data(p) => self.data,
            _ => self.schema,
        }
    }
}

pub(crate) type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

/// The manifest's bytes: within its limit, with the ZIP's own size for it equal to what is read. `None` when
/// it is missing, over its limit, or does not read (a bad CRC included).
pub(crate) fn read_manifest(zip: &mut Zip<'_>, limits: &Limits) -> Option<Vec<u8>> {
    let entry = zip.by_name(layout::MANIFEST).ok()?;
    let declared = entry.size();
    if declared > limits.manifest {
        return None;
    }
    read_at_most(entry, declared)
}

/// A listed entry's bytes, `declared` long, the size the manifest gives it. `None` when that size is over
/// the entry's limit, when the ZIP's own size for it disagrees, or when it does not read as exactly that many
/// bytes. The caller checks the total before reading anything (`within_total`).
pub(crate) fn read_listed(
    zip: &mut Zip<'_>,
    path: &str,
    declared: u64,
    limits: &Limits,
) -> Option<Vec<u8>> {
    if declared > limits.for_path(path) {
        return None;
    }
    let entry = zip.by_name(path).ok()?;
    if entry.size() != declared {
        return None;
    }
    read_at_most(entry, declared)
}

/// Whether `sizes` together fit the archive's total. An overflow does not fit.
pub(crate) fn within_total(sizes: impl IntoIterator<Item = u64>, limits: &Limits) -> bool {
    sizes
        .into_iter()
        .try_fold(0u64, u64::checked_add)
        .is_some_and(|sum| sum <= limits.total)
}

/// Read `entry`, stopping one byte past `size`, and keep it only if it is exactly `size` bytes.
fn read_at_most(entry: impl Read, size: u64) -> Option<Vec<u8>> {
    let mut content = Vec::new();
    entry
        .take(size.saturating_add(1))
        .read_to_end(&mut content)
        .ok()?;
    (u64::try_from(content.len()).ok() == Some(size)).then_some(content)
}
