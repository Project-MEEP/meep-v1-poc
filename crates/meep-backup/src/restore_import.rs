//! The restore's one import pass (spec 002 T093, T097; directive 7c2b Q1; WDP-7c R6 as restated, DL32;
//! the streaming design, conditions a and b). `StreamingImport` implements meep-core's `RestoreImport`
//! over the one archive check: each known fragment's data is checked against its own rules and handed to
//! the staged store's sink as the check reads it, and the whole-file SHA-256 prepare compares with the
//! preview's comes from that same read. Nothing is read twice, and nothing is held whole: one fragment's
//! parsed data at a time, as the preview (accepted risk AR-01, revision 2), plus one print per record
//! for R7 (`restore_compare`).
//!
//! A source that fails at any point of the pass is `BackupUnreadable`, damage `BackupDamaged`, and a
//! fragment whose data breaks its own rules `BackupDamaged`; prepare's transaction then keeps nothing
//! (DL34, condition b).

use crate::fragment::refuse_unwritable_ids;
use crate::history_check::{HistoryFound, Part};
use crate::layout;
use crate::manifest::Manifest;
use crate::rescue::HistoryKept;
use crate::restore_check::restore_error;
use crate::restore_compare::{PrintingSink, Prints, compare_staged};
use crate::source::ArchiveSource;
use crate::verify::{ArchiveVisitor, Entry, check_archive};
use meep_core::clock::{parse_rfc3339, to_rfc3339};
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Problem, RestoreSink, Snapshot};
use meep_core::ids::AccountId;
use meep_core::rescue::{OldEntry, OldImport};
use meep_core::restore::{Imported, OldHistorySink, RescueNotice, RestoreImport};
use serde_json::Value;
use std::collections::BTreeMap;

/// One archive, read once into a restore's staged store (directive 7c2b Q1).
pub struct StreamingImport<'a> {
    source: &'a mut dyn ArchiveSource,
    fragments: &'a [&'a dyn BackupFragment],
    /// View A of the last import, and the backup's account: what R7 compares the staged store with.
    expected: Prints,
    account: Option<AccountId>,
}

impl<'a> StreamingImport<'a> {
    /// The import of the archive in `source`, read with the fragments this Meep knows: the same ones
    /// the preview checked.
    pub fn new(
        source: &'a mut dyn ArchiveSource,
        fragments: &'a [&'a dyn BackupFragment],
    ) -> StreamingImport<'a> {
        StreamingImport {
            source,
            fragments,
            expected: Prints::new(),
            account: None,
        }
    }
}

/// The import's visitor: each known fragment's data is checked against its own rules, its unknown
/// members kept as warnings (XDL11), and applied to the sink. The first failure stops the applying; the
/// check still reads the archive to its end, so a failure of the source itself is still seen.
struct Apply<'s> {
    sink: &'s dyn RestoreSink,
    old_history: OldHistory<'s>,
    failed: Option<Error>,
    warnings: BTreeMap<String, Vec<Problem>>,
}

impl ArchiveVisitor for Apply<'_> {
    fn fragment(&mut self, fragment: &dyn BackupFragment, data: Value) {
        if self.failed.is_some() {
            return;
        }
        self.warnings.insert(
            fragment.fragment_id().to_string(),
            fragment.unknown_members(&data),
        );
        if !fragment.validate(&data).is_empty() {
            self.failed = Some(Error::BackupDamaged);
            return;
        }
        if let Err(e) = fragment.apply(&data, self.sink) {
            self.failed = Some(e);
        }
    }

    fn old_history(&mut self, manifest: &Manifest, part: Part) {
        if self.failed.is_none() {
            self.failed = self.old_history.take(manifest, part).err();
        }
    }
}

/// The old history on its way to the staged store (FR-031): the file gives the imports, then the damaged store's own
/// entries, which become one more import, then the entries of the imports before it.
struct OldHistory<'s> {
    sink: &'s dyn OldHistorySink,
    /// How many entries of each earlier import are still to come.
    held: Vec<u64>,
    /// The import whose entries are coming now, from 0.
    current: usize,
}

impl OldHistory<'_> {
    fn take(&mut self, manifest: &Manifest, part: Part) -> Result<(), Error> {
        match part {
            Part::Import(import) => {
                self.held.push(import.held);
                self.sink.import(&import)
            }
            Part::Own(entry) => {
                let (source_as_of, imported_at) = self.moments(manifest)?;
                let entry = OldEntry {
                    source_as_of: Some(source_as_of.into()),
                    imported_at: Some(imported_at.into()),
                    ..entry
                };
                self.sink.entry(number(self.held.len())?, entry)
            }
            Part::Earlier(entry) => {
                while self.held.get(self.current) == Some(&0) {
                    self.current += 1;
                }
                let held = self
                    .held
                    .get_mut(self.current)
                    .ok_or(Error::BackupDamaged)?;
                *held -= 1;
                self.sink.entry(number(self.current)?, entry)
            }
        }
    }

    /// The import of the damaged store's own entries, also when there is none.
    fn finish(&self, manifest: &Manifest, found: &HistoryFound) -> Result<(), Error> {
        let (source_as_of, imported_at) = self.moments(manifest)?;
        self.sink.import(&OldImport {
            source_as_of: Some(source_as_of),
            imported_at: Some(imported_at),
            read_to_end: Some(found.kept == HistoryKept::Whole),
            too_large: Some(found.kept == HistoryKept::TooLarge),
            entry_count: Some(found.entries),
            held: found.entries,
        })
    }

    /// When the damaged store was read, and when it is imported.
    fn moments(&self, manifest: &Manifest) -> Result<(String, String), Error> {
        let source_as_of = parse_rfc3339(&manifest.as_of).map_err(|_| Error::BackupDamaged)?;
        let text = |at| to_rfc3339(at).map_err(|_| Error::BackupDamaged);
        Ok((text(source_as_of)?, text(self.sink.imported_at())?))
    }
}

/// An import's number, from 1, by its place, from 0.
fn number(place: usize) -> Result<u64, Error> {
    let place = u64::try_from(place).ok();
    place
        .and_then(|place| place.checked_add(1))
        .ok_or(Error::BackupDamaged)
}

impl RestoreImport for StreamingImport<'_> {
    fn import(
        &mut self,
        sink: &dyn RestoreSink,
        old_history: &dyn OldHistorySink,
    ) -> Result<Imported, Error> {
        refuse_unwritable_ids(self.fragments)?;
        let printing = PrintingSink::wrapping(sink);
        let mut apply = Apply {
            sink: &printing,
            old_history: OldHistory {
                sink: old_history,
                held: Vec::new(),
                current: 0,
            },
            failed: None,
            warnings: BTreeMap::new(),
        };
        let checked =
            check_archive(self.source, self.fragments, &mut apply).map_err(restore_error)?;
        if let Some(e) = apply.failed {
            return Err(e);
        }
        // The preview refused an unknown fragment or bad store data; meeting them here means this is not the
        // archive it checked.
        let refused_before = checked
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Unknown(_)));
        if refused_before {
            return Err(Error::BackupDamaged);
        }
        if let Some(rescue) = &checked.rescue {
            apply
                .old_history
                .finish(&checked.manifest, &rescue.history)?;
        }
        let store = checked.store.map_err(|_| Error::BackupDamaged)?;
        let archive_sha256 =
            layout::sha256_from_hex(&checked.file_sha256).ok_or(Error::BackupDamaged)?;
        let mut warnings = checked.warnings;
        for entry in &checked.entries {
            if let Entry::Known { id } = entry {
                warnings.extend(apply.warnings.remove(id).unwrap_or_default());
            }
        }
        self.expected = printing.into_prints();
        self.account = Some(store.account_id);
        Ok(Imported {
            archive_sha256,
            store,
            warnings,
            rescue: checked.rescue.map(|rescue| RescueNotice {
                warning: rescue.message(),
                unread: rescue.unread,
            }),
        })
    }

    fn compare(&self, staged: &dyn Snapshot) -> Result<(), Error> {
        // Asked before any import: a programmer error, refused as one.
        let Some(account) = self.account else {
            return Err(Error::BackupBuildRefused);
        };
        compare_staged(staged, self.fragments, &self.expected, account)
    }
}
