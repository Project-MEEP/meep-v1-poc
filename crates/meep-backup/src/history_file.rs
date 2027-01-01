//! `unverified-history/change-log.json` (contracts/backup-archive-format.md; FR-031): written into a backup, and
//! read back for a restore. Checking it is `history_check`'s.

use crate::fragment::json_bytes;
use meep_core::clock::to_rfc3339;
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_core::rescue::{KeptArchive, OldArchive, OldEntries, OldEntry, OldImport};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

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
    /// The unknown imports without an entry. Whether one ever had any, nobody can tell.
    pub unknown_without_entries: u64,
    /// The entries that came with an import and are no longer there. Of an unknown import nobody can tell.
    pub entries_missing: u64,
}

impl CarriedHistory {
    pub(crate) fn of(kept: &KeptArchive) -> CarriedHistory {
        let imports = &kept.archive.imports;
        let unknown = || imports.iter().filter(|import| import.is_unknown());
        let without_entries = unknown().filter(|import| import.held == 0).count();
        let missing = imports
            .iter()
            .filter_map(|import| import.entry_count?.checked_sub(import.held));
        CarriedHistory {
            import_lost: !kept.read_to_end,
            unknown_without_entries: u64::try_from(without_entries).unwrap_or(u64::MAX),
            entries_of_unknown: unknown()
                .map(|import| import.held)
                .fold(0, u64::saturating_add),
            entries_missing: missing.fold(0, u64::saturating_add),
        }
    }

    /// What the owner is told of it: that an import is lost, when the backup marks entries for it, and that entries
    /// are missing, also when an import is lost and no entry is left of it. Each is a fact of its own.
    pub(crate) fn messages(&self) -> impl Iterator<Item = MessageId> + use<> {
        let marks_a_part = self.import_lost && self.entries_of_unknown > 0;
        let unknown = marks_a_part.then_some(MessageId::BackupOldHistoryUnknown);
        let lost_whole = self.import_lost && self.unknown_without_entries > 0;
        let is_missing = self.entries_missing > 0 || lost_whole;
        let missing = is_missing.then_some(MessageId::BackupOldHistoryMissing);
        unknown.into_iter().chain(missing)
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

/// When a rescue backup's history was read, and when it is imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Import {
    /// The backup's `as_of`.
    pub source_as_of: OffsetDateTime,
    pub imported_at: OffsetDateTime,
}

/// The file's members, for a restore. A file without `imports` does not say what was imported when.
#[derive(Deserialize)]
struct ReadFile {
    too_large: bool,
    read_to_end: bool,
    imports: Option<Vec<OldImport>>,
    entries: Vec<OldEntry>,
    earlier_archive: Vec<OldEntry>,
}

/// What a restored store keeps of the history `file`, which has passed the archive check: the earlier imports
/// and, from a rescue backup, one more for the damaged store's own entries, also when there is none. `import` is
/// `None` for an owner backup, which has no such entries. Nothing calls this until the restore of a rescue backup
/// exists (T105).
pub fn old_archive_of(file: &[u8], import: Option<Import>) -> Result<OldArchive, Error> {
    let ReadFile {
        too_large,
        read_to_end,
        imports,
        mut entries,
        earlier_archive,
    } = serde_json::from_slice(file).map_err(|_| Error::BackupDamaged)?;
    let mut archive = OldArchive {
        imports: imports.unwrap_or_else(|| one_unknown(&earlier_archive)),
        entries: earlier_archive,
    };
    if let Some(import) = import {
        let text = |at| to_rfc3339(at).map_err(|_| Error::BackupDamaged);
        let (source_as_of, imported_at) = (text(import.source_as_of)?, text(import.imported_at)?);
        for entry in &mut entries {
            entry.source_as_of = Some(Value::from(source_as_of.as_str()));
            entry.imported_at = Some(Value::from(imported_at.as_str()));
        }
        let count = count(&entries);
        archive.imports.push(OldImport {
            source_as_of: Some(source_as_of),
            imported_at: Some(imported_at),
            read_to_end: Some(read_to_end),
            too_large: Some(too_large),
            entry_count: Some(count),
            held: count,
        });
        archive.entries.append(&mut entries);
    }
    // Entries of an owner backup would be left behind here.
    if !entries.is_empty() || !archive.is_sound() {
        return Err(Error::BackupDamaged);
    }
    Ok(archive)
}

/// The imports of `entries` that say nothing of them: one, of which nothing else is known.
fn one_unknown(entries: &[OldEntry]) -> Vec<OldImport> {
    match count(entries) {
        0 => Vec::new(),
        held => vec![OldImport::unknown(held)],
    }
}

fn count(entries: &[OldEntry]) -> u64 {
    u64::try_from(entries.len()).unwrap_or(u64::MAX)
}
