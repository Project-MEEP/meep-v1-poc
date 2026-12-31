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
use crate::layout;
use crate::restore_check::{rescue_problems, restore_error};
use crate::restore_compare::{PrintingSink, Prints, compare_staged};
use crate::source::ArchiveSource;
use crate::verify::{Entry, FragmentVisitor, check_archive};
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Problem, RestoreSink, Snapshot};
use meep_core::ids::AccountId;
use meep_core::restore::{Imported, RestoreImport};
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
    failed: Option<Error>,
    warnings: BTreeMap<String, Vec<Problem>>,
}

impl FragmentVisitor for Apply<'_> {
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
}

impl RestoreImport for StreamingImport<'_> {
    fn import(&mut self, sink: &dyn RestoreSink) -> Result<Imported, Error> {
        refuse_unwritable_ids(self.fragments)?;
        let printing = PrintingSink::wrapping(sink);
        let mut apply = Apply {
            sink: &printing,
            failed: None,
            warnings: BTreeMap::new(),
        };
        let checked =
            check_archive(self.source, self.fragments, &mut apply).map_err(restore_error)?;
        if let Some(e) = apply.failed {
            return Err(e);
        }
        // The preview refused an unknown fragment, bad store data or a rescue backup; meeting them here
        // means this is not the archive it checked.
        let refused_before = checked
            .entries
            .iter()
            .any(|e| matches!(e, Entry::Unknown(_)))
            || !rescue_problems(&checked.manifest, &checked.old_history).is_empty();
        if refused_before {
            return Err(Error::BackupDamaged);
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
