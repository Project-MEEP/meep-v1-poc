//! `unverified-history/change-log.json` (contracts/backup-archive-format.md; FR-031), written into a backup. Reading
//! it is `history_check`'s.

use crate::fragment::json_bytes;
use meep_core::errors::Error;
use meep_core::rescue::{KeptArchive, OldEntries, OldEntry, OldImport};
use serde::Serialize;

/// The file's members. It says itself that nothing vouches for it (FR-031), also when the history was the part
/// that did verify.
#[derive(Serialize)]
struct HistoryFile<'a> {
    verified: bool,
    /// `true` when the history was too large, so the file holds no entry.
    too_large: bool,
    read_to_end: bool,
    imports: &'a [OldImport],
    entries: &'a [OldEntry],
    earlier_archive: &'a [OldEntry],
}

/// What of the old, unverified history an owner backup carries is no longer as it was imported (FR-031). It is
/// all told in the file too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarriedHistory {
    /// What the store knew of an import is gone or contradicts itself.
    pub import_lost: bool,
    /// The entries that the backup marks as from an unknown import.
    pub entries_of_unknown: u64,
    /// The entries that came with an import and are no longer there. Of an unknown import nobody can tell.
    pub entries_missing: u64,
}

impl CarriedHistory {
    pub(crate) fn of(kept: &KeptArchive) -> CarriedHistory {
        let imports = &kept.archive.imports;
        let unknown = imports.iter().filter(|import| import.is_unknown());
        let missing = imports
            .iter()
            .filter_map(|import| import.entry_count?.checked_sub(import.held));
        CarriedHistory {
            import_lost: !kept.read_to_end,
            entries_of_unknown: unknown
                .map(|import| import.held)
                .fold(0, u64::saturating_add),
            entries_missing: missing.fold(0, u64::saturating_add),
        }
    }

    /// Whether `backup-old-history-unknown` is true: an import is lost, and the backup marks entries for it.
    pub(crate) fn marks_a_part_as_unknown(&self) -> bool {
        self.import_lost && self.entries_of_unknown > 0
    }
}

/// The file of a damaged store's history.
pub(crate) fn of_damaged(history: &OldEntries) -> Result<Vec<u8>, Error> {
    json_bytes(&HistoryFile {
        verified: false,
        too_large: false,
        read_to_end: history.read_to_end,
        imports: &history.earlier.imports,
        entries: &history.entries,
        earlier_archive: &history.earlier.entries,
    })
}

/// The file of a damaged store whose history was too large: no entry, and the earlier `imports` say so of
/// themselves.
pub(crate) fn of_too_large(imports: &[OldImport]) -> Result<Vec<u8>, Error> {
    let emptied = |import: &OldImport| OldImport {
        held: 0,
        ..import.clone()
    };
    let imports: Vec<OldImport> = imports.iter().map(emptied).collect();
    json_bytes(&HistoryFile {
        verified: false,
        too_large: true,
        read_to_end: false,
        imports: &imports,
        entries: &[],
        earlier_archive: &[],
    })
}

/// The file of a sound store that keeps `kept`. Its own change log is not in it: a backup of a sound store
/// does not hold that.
pub(crate) fn of_archive(kept: &KeptArchive) -> Result<Vec<u8>, Error> {
    json_bytes(&HistoryFile {
        verified: false,
        too_large: false,
        read_to_end: kept.read_to_end,
        imports: &kept.archive.imports,
        entries: &[],
        earlier_archive: &kept.archive.entries,
    })
}
