//! Build criterion R7 (WDP-7c, XDL11; FR-018, SC-004, DL20): before a restore reaches Staged, its staged
//! store is read back and re-exported, and both are compared with what the backup handed the restore,
//! record by record and by count. Any difference refuses the restore.
//!
//! Three views of the same records are compared, each keyed by record id, each record reduced to a
//! print (its address, provenance, both times and the SHA-256 of its content):
//! - **A**, expected: what the backup's own data handed the restore, printed by the `PrintingSink` that
//!   wraps the staged store's sink during the one import pass, so A costs no second parse (R6);
//! - **C**, stored: what the staged store holds, read through a snapshot of it;
//! - **B**, re-exported: the staged store exported again by every known fragment and applied into a
//!   collecting `PrintingSink` (FR-018's "re-exporting gives an equal backup").
//!
//! A against C catches a sink or storage write bug, A against B an export or apply asymmetry, and C
//! alone a record no fragment exports. `count` is the number of distinct record ids that differ in any
//! view, plus the rows the staged snapshot left out (R7 Q4; D152). Nothing here logs record content,
//! ids or addresses (SEC-05).

use meep_core::envelope::Provenance;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, RestoreSink, RestoredRecord, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::ports::Record;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use time::OffsetDateTime;

/// One record reduced to what a restore must keep (D154 a): its address, provenance, both times and a
/// hash of its content. Two prints are equal exactly when the records are equal for SC-004.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPrint {
    address: String,
    provenance: Provenance,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
    content: [u8; 32],
}

/// The prints of a set of records, by id.
pub type Prints = BTreeMap<RecordId, RecordPrint>;

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn print_restored(r: &RestoredRecord) -> RecordPrint {
    RecordPrint {
        address: r.address.as_str().to_string(),
        provenance: r.provenance,
        created_at: r.created_at,
        updated_at: r.updated_at,
        content: sha256(&r.content),
    }
}

fn print_stored(r: &Record) -> RecordPrint {
    RecordPrint {
        address: r.envelope.address.as_str().to_string(),
        provenance: r.envelope.provenance,
        created_at: r.envelope.created_at,
        updated_at: r.envelope.updated_at,
        content: sha256(&r.content),
    }
}

/// A sink that prints every record it passes on (view A), or only collects prints (view B). A record
/// is printed only after the inner sink accepted it, and an id given twice is `BackupDamaged`.
pub struct PrintingSink<'a> {
    inner: Option<&'a dyn RestoreSink>,
    prints: RefCell<Prints>,
}

impl<'a> PrintingSink<'a> {
    /// Prints each record, then hands it to `inner` (prepare's P5, view A).
    pub fn wrapping(inner: &'a dyn RestoreSink) -> PrintingSink<'a> {
        PrintingSink {
            inner: Some(inner),
            prints: RefCell::new(Prints::new()),
        }
    }

    /// Prints only (view B).
    pub fn collecting() -> PrintingSink<'static> {
        PrintingSink {
            inner: None,
            prints: RefCell::new(Prints::new()),
        }
    }

    pub fn into_prints(self) -> Prints {
        self.prints.into_inner()
    }
}

impl RestoreSink for PrintingSink<'_> {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error> {
        if self.prints.borrow().contains_key(&record.id) {
            return Err(Error::BackupDamaged);
        }
        let (id, print) = (record.id, print_restored(&record));
        if let Some(inner) = self.inner {
            inner.restore(record)?;
        }
        self.prints.borrow_mut().insert(id, print);
        Ok(())
    }
}

/// R7: compare the staged store (`staged`, a snapshot of it after P5's transaction and verify) with
/// `expected` (view A, from the `PrintingSink` that wrapped P5's sink). `account` is the backup's.
/// `Ok` only when the stored records (C) and the re-exported ones (B) are exactly `expected`, every
/// stored record is `account`'s, and nothing was left out. Otherwise `RestoreMismatch` with the number
/// of record ids that differ, each counted once, plus the rows left out. A read or export error is
/// returned as it is: the restore is refused either way.
pub fn compare_staged(
    staged: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    expected: &Prints,
    account: AccountId,
) -> Result<(), Error> {
    let mut differ: BTreeSet<RecordId> = BTreeSet::new();
    let mut stored = Prints::new();
    for envelope in staged.list(None) {
        if envelope.account_id != account {
            differ.extend([envelope.id]);
        }
        let record = staged.read(envelope.id)?;
        stored.insert(envelope.id, print_stored(&record));
    }
    differing(expected, &stored, &mut differ);
    let reexported = PrintingSink::collecting();
    for fragment in fragments {
        let data = fragment.export(staged)?;
        fragment.apply(&data, &reexported)?;
    }
    differing(expected, &reexported.into_prints(), &mut differ);
    let count = u64::try_from(differ.len())
        .unwrap_or(u64::MAX)
        .saturating_add(staged.left_out());
    if count != 0 {
        return Err(Error::RestoreMismatch { count });
    }
    Ok(())
}

/// Add to `differ` every id in one view and not the other, or in both with unequal prints.
fn differing(a: &Prints, b: &Prints, differ: &mut BTreeSet<RecordId>) {
    differ.extend(a.keys().filter(|id| !b.contains_key(id)));
    differ.extend(b.keys().filter(|id| !a.contains_key(id)));
    differ.extend(
        a.iter()
            .filter(|(id, p)| b.get(id).is_some_and(|q| q != *p))
            .map(|(id, _)| *id),
    );
}
