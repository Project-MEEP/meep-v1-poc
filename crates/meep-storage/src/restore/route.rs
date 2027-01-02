//! `route()`, the one routing function of a restore (WDP-7c Revision 5 section 3; Revision 5.1 V5;
//! Revision 5.2 D3; build criteria R1, R4, R5): a pure decision table, with no I/O. Every start
//! (and from 7c2b2, prepare's pre-flight and the recovery-key path) asks it, and nothing else
//! decides what a restore left on disk means. It is the tier 1 rule set of the design: the rows
//! are data (`TABLE`), tried in order, the first match wins, and the last row is functional
//! escalation, so no input falls through.
//!
//! The rows, in order (V5 as amended by D3 and R4):
//! 1. `TooNew`: a record from a newer Meep refuses (N21).
//! 2. `Unreadable`: a record that cannot be read refuses (D1, V3 a).
//! 3. `OtherComputer`: a record below Done from another computer refuses (D157 b), unless this
//!    computer adopted it by recovery key (Y2), which row 6 covers.
//! 4. `DoneElsewhere`: a Done record from another computer opens normally, untouched (D3, V4).
//! 5. `Contradicted`: below Done, evidence that contradicts the phase refuses, before the key path
//!    (R4): in a rollback phase, an old file not proven by hash in the store folder or in
//!    `restore.old/`, or an unidentified file where the rollback would put it back (W1, N7, W5); in
//!    Committed, a store file missing from the store folder.
//! 6. `KeyPath`: below Done, no computer id, an unavailable keychain, or another id on an adopted
//!    record asks for the recovery key of the store the phase routes to (Y3).
//! 7. `RollBack`: Prepared, Staged, Swapping or RollingBack, with the old store proven.
//! 8. `RollForward`: Committed, with the store folder holding the store files (presence only: Z7).
//! 9. `FinishDone`: Done, with the store folder holding the store files.
//! 10. `Stranded`: no record, and a restore folder holding ANY store file the store folder lacks,
//!     refuses and names the folder, `restore.old/` first (N2, R5).
//! 11. `Stray`: no record, and a restore folder otherwise: left alone, the store opens (Rev 3 R7).
//! 12. `Normal`: no record: open normally.
//! 13. `Escalation`: anything else refuses as inconsistent (V5; a Done record whose store is not in
//!     the store folder is the input that reaches it).
//!
//! Each acting row (7 to 9) also checks its own evidence, so the table stays safe if rows move.

use super::observe::{DirFile, Observed, OldFile, StagedFile, StoreFiles};
use super::record::{Phase, RecordRead, RestoreRecord};
use crate::keychain::ComputerId;
use meep_core::errors::RestoreFolder;

/// The computer id start-up read from this computer's keychain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputerIdRead {
    Found(ComputerId),
    Missing,
}

/// Whether the keychain could be asked at all (D27-A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeychainState {
    Available,
    Unavailable,
}

/// Which store's recovery key the key path asks for (Y3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Old,
    New,
}

/// What a start does with what a restore left (Revision 5 section 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    OpenNormally,
    LeaveStrayFolder { folder: RestoreFolder },
    RefuseOldStranded { folder: RestoreFolder },
    RefuseRecordUnreadable,
    RefuseTooNew,
    RefuseOtherComputer,
    RefuseInconsistent,
    AskRecoveryKey(Which),
    RollBack,
    RollForward,
    FinishDone,
}

impl Action {
    /// The actions that change the store folder, after which lower generations may be swept (D2).
    /// Adoption on the key path acts too, once the key is proven (7c2b3), not on the asking.
    pub fn acts(&self) -> bool {
        matches!(
            self,
            Action::RollBack | Action::RollForward | Action::FinishDone
        )
    }
}

/// The rows of the table, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Row {
    TooNew,
    Unreadable,
    OtherComputer,
    DoneElsewhere,
    Contradicted,
    KeyPath,
    RollBack,
    RollForward,
    FinishDone,
    Stranded,
    Stray,
    Normal,
    Escalation,
}

impl Row {
    pub const ALL: [Row; 13] = [
        Row::TooNew,
        Row::Unreadable,
        Row::OtherComputer,
        Row::DoneElsewhere,
        Row::Contradicted,
        Row::KeyPath,
        Row::RollBack,
        Row::RollForward,
        Row::FinishDone,
        Row::Stranded,
        Row::Stray,
        Row::Normal,
        Row::Escalation,
    ];
}

/// The four inputs of one decision.
struct Inputs<'a> {
    record: &'a RecordRead,
    observed: &'a Observed,
    computer: ComputerIdRead,
    keychain: KeychainState,
}

impl Inputs<'_> {
    fn valid(&self) -> Option<&RestoreRecord> {
        match self.record {
            RecordRead::Valid(r) => Some(r),
            _ => None,
        }
    }

    fn below_done(&self) -> Option<&RestoreRecord> {
        self.valid().filter(|r| r.phase != Phase::Done)
    }

    /// A readable id that is not the record's.
    fn elsewhere(&self, record: &RestoreRecord) -> bool {
        matches!(self.computer, ComputerIdRead::Found(id) if id != record.computer_id)
    }
}

struct Rule {
    row: Row,
    when: fn(&Inputs<'_>) -> Option<Action>,
}

const fn rule(row: Row, when: fn(&Inputs<'_>) -> Option<Action>) -> Rule {
    Rule { row, when }
}

/// The decision table (V5, D3, R4), first match wins.
const TABLE: &[Rule] = &[
    rule(Row::TooNew, |i| {
        matches!(i.record, RecordRead::TooNew).then_some(Action::RefuseTooNew)
    }),
    rule(Row::Unreadable, |i| {
        matches!(i.record, RecordRead::Unreadable).then_some(Action::RefuseRecordUnreadable)
    }),
    rule(Row::OtherComputer, |i| {
        let r = i.below_done()?;
        (i.elsewhere(r) && !r.adopted_by_recovery_key).then_some(Action::RefuseOtherComputer)
    }),
    rule(Row::DoneElsewhere, |i| {
        let r = i.valid()?;
        (r.phase == Phase::Done && i.elsewhere(r)).then_some(Action::OpenNormally)
    }),
    rule(Row::Contradicted, |i| {
        let r = i.below_done()?;
        (!evidence_holds(r.phase, i.observed)).then_some(Action::RefuseInconsistent)
    }),
    rule(Row::KeyPath, |i| {
        let r = i.below_done()?;
        let cannot_tell = i.computer == ComputerIdRead::Missing
            || i.keychain == KeychainState::Unavailable
            || i.elsewhere(r);
        if cannot_tell {
            which(r.phase).map(Action::AskRecoveryKey)
        } else {
            None
        }
    }),
    rule(Row::RollBack, |i| {
        let r = i.valid()?;
        (rolls_back(r.phase) && old_store_proven(i.observed)).then_some(Action::RollBack)
    }),
    rule(Row::RollForward, |i| {
        let r = i.valid()?;
        (r.phase == Phase::Committed && store_in_dir(i.observed)).then_some(Action::RollForward)
    }),
    rule(Row::FinishDone, |i| {
        let r = i.valid()?;
        (r.phase == Phase::Done && store_in_dir(i.observed)).then_some(Action::FinishDone)
    }),
    rule(Row::Stranded, |i| {
        if !matches!(i.record, RecordRead::None) {
            return None;
        }
        stranded(i.observed).map(|folder| Action::RefuseOldStranded { folder })
    }),
    rule(Row::Stray, |i| {
        if !matches!(i.record, RecordRead::None) {
            return None;
        }
        stray(i.observed).map(|folder| Action::LeaveStrayFolder { folder })
    }),
    rule(Row::Normal, |i| {
        matches!(i.record, RecordRead::None).then_some(Action::OpenNormally)
    }),
    rule(Row::Escalation, |_| Some(Action::RefuseInconsistent)),
];

fn rolls_back(phase: Phase) -> bool {
    matches!(
        phase,
        Phase::Prepared | Phase::Staged | Phase::Swapping | Phase::RollingBack
    )
}

/// The store the recovery key must open: the old one for a rollback, the new one forward (Y3).
pub(crate) fn which(phase: Phase) -> Option<Which> {
    match phase {
        Phase::Prepared | Phase::Staged | Phase::Swapping | Phase::RollingBack => Some(Which::Old),
        Phase::Committed => Some(Which::New),
        Phase::Done => None,
    }
}

/// The evidence a phase below Done needs before anything is asked or done.
fn evidence_holds(phase: Phase, observed: &Observed) -> bool {
    match phase {
        Phase::Prepared | Phase::Staged | Phase::Swapping | Phase::RollingBack => {
            old_store_proven(observed)
        }
        Phase::Committed => store_in_dir(observed),
        Phase::Done => true,
    }
}

/// W1 with W5 and N7: each old file is proven by its hash in the store folder or in
/// `restore.old/`, and nothing unidentified stands where the rollback would act. A damaged store's log
/// is one of those files when the record names it (D197). Staging holds only what the restore made,
/// deleted by fixed names (N12, Z9), so it is no evidence here.
fn old_store_proven(observed: &Observed) -> bool {
    let aside = observed.old.unwrap_or(StoreFiles {
        db: OldFile::Absent,
        keys: OldFile::Absent,
    });
    old_file_proven(observed.dir.db, aside.db)
        && old_file_proven(observed.dir.keys, aside.keys)
        && observed
            .log
            .is_none_or(|log| old_file_proven(log.dir, log.old))
}

fn old_file_proven(in_dir: DirFile, aside: OldFile) -> bool {
    matches!(
        (in_dir, aside),
        // Never moved; or both names on one file (W5).
        (DirFile::Old, OldFile::Absent | OldFile::Old)
            // Moved aside; the new file in its place is deleted by its staged hash (N7).
            | (DirFile::Absent | DirFile::New, OldFile::Old)
    )
}

/// The store folder holds both store files (presence only, Z7).
fn store_in_dir(observed: &Observed) -> bool {
    observed.dir.db != DirFile::Absent && observed.dir.keys != DirFile::Absent
}

fn lacks(observed: &Observed, db: bool, keys: bool) -> bool {
    (db && observed.dir.db == DirFile::Absent) || (keys && observed.dir.keys == DirFile::Absent)
}

/// R5: the first restore folder holding any store file the store folder lacks.
fn stranded(observed: &Observed) -> Option<RestoreFolder> {
    if let Some(f) = observed.old
        && lacks(observed, f.db != OldFile::Absent, f.keys != OldFile::Absent)
    {
        return Some(RestoreFolder::Old);
    }
    if let Some(f) = observed.staging
        && lacks(
            observed,
            f.db != StagedFile::Absent,
            f.keys != StagedFile::Absent,
        )
    {
        return Some(RestoreFolder::Staging);
    }
    None
}

/// The first restore folder there.
fn stray(observed: &Observed) -> Option<RestoreFolder> {
    if observed.old.is_some() {
        Some(RestoreFolder::Old)
    } else if observed.staging.is_some() {
        Some(RestoreFolder::Staging)
    } else {
        None
    }
}

/// The first row that matches, and its action. `None` only if the table lost its last row; the
/// completeness test proves it has not (R1).
pub fn first_match(
    record: &RecordRead,
    observed: &Observed,
    computer: ComputerIdRead,
    keychain: KeychainState,
) -> Option<(Row, Action)> {
    let inputs = Inputs {
        record,
        observed,
        computer,
        keychain,
    };
    TABLE
        .iter()
        .find_map(|rule| (rule.when)(&inputs).map(|action| (rule.row, action)))
}

/// What a start does (Revision 5 section 3). If no row matched, which the completeness test rules
/// out, it refuses: product code may not panic (ERR-01), and a refusal touches nothing.
pub fn route(
    record: &RecordRead,
    observed: &Observed,
    computer: ComputerIdRead,
    keychain: KeychainState,
) -> Action {
    first_match(record, observed, computer, keychain)
        .map_or(Action::RefuseInconsistent, |(_, action)| action)
}
