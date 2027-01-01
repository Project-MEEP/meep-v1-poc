//! `unverified-history/change-log.json` (contracts/backup-archive-format.md; FR-031), written into a backup. Reading
//! it is `history_check`'s.

use crate::fragment::{JsonSize, json_bytes, json_size};
use crate::history_check::{self, LONGEST_MOMENT, Part};
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_core::rescue::{KeptArchive, OldEntries, OldEntry, OldImport};
use serde::Serialize;
use serde_json::Value;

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
/// themselves. One over `row_limit` bytes, which no store can hold, is given as an import of which nothing is known.
pub(crate) fn of_too_large(imports: &[OldImport], row_limit: u64) -> Result<Vec<u8>, Error> {
    let emptied = |import: &OldImport| {
        if history_check::import_size(import) > row_limit {
            return OldImport::unknown(0);
        }
        OldImport {
            held: 0,
            ..import.clone()
        }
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

/// How large this file will be in an owner backup of the store that a restore makes: never less than it is then, and
/// more only by digits its times and counts do not have and by one import.
#[derive(Default)]
pub(crate) struct LaterHistory {
    lists: u64,
}

impl LaterHistory {
    /// Count `part` as a later backup writes it.
    pub(crate) fn add(&mut self, part: Part) {
        let size = match part {
            Part::Import(import) => size_in_list(&import),
            Part::Own(entry) => size_in_list(&OldEntry {
                source_as_of: Some(LONGEST_MOMENT.into()),
                imported_at: Some(LONGEST_MOMENT.into()),
                ..entry
            }),
            // What an archive never said is null in the store.
            Part::Earlier(entry) => size_in_list(&OldEntry {
                actor: entry.actor.or(Some(Value::Null)),
                outcome: entry.outcome.or(Some(Value::Null)),
                ..entry
            }),
        };
        self.lists = self.lists.saturating_add(size);
    }

    pub(crate) fn bytes(&self) -> u64 {
        let newest = OldImport {
            source_as_of: Some(LONGEST_MOMENT.to_string()),
            imported_at: Some(LONGEST_MOMENT.to_string()),
            read_to_end: Some(false),
            too_large: Some(false),
            entry_count: Some(u64::MAX),
            held: u64::MAX,
        };
        let without_lists = HistoryFile {
            verified: false,
            too_large: false,
            read_to_end: false,
            imports: &[newest],
            entries: &[],
            earlier_archive: &[],
        };
        json_size(&without_lists).bytes.saturating_add(self.lists)
    }
}

/// The size of `value` as an item of one of the file's lists: each line two steps further in, and the comma and line
/// break before it.
fn size_in_list(value: &impl Serialize) -> u64 {
    let JsonSize { bytes, line_breaks } = json_size(value);
    let lines = line_breaks.saturating_add(1);
    bytes
        .saturating_add(lines.saturating_mul(4))
        .saturating_add(2)
}
