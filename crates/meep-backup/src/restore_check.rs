//! Checking an owner backup before a restore, writing nothing (spec 002 T094, T097, T143; FR-017,
//! FR-019, FR-039; PLAN-23; WDP-7c, Revision 2, wave 7c1). Every problem is collected first; a
//! restore that finds any is refused whole and nothing is written. The store-changing half of
//! the restore is wave 7c2.

use crate::verify::{Entry, Fault, check_archive};
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Problem, Snapshot};
use meep_core::messages::{MessageId, OwnerMessage};

/// Whether reading a supplied archive streams its entries (verify while streaming, keep only known
/// data, parse per entry). Until it does, the check holds entries in memory up to the D159 limits
/// (accepted risk AR-01), so no production restore path may call it: build criterion R8, enforced by
/// `tests/r8_guard.rs` (owner decisions D164, D166). The streaming item sets this to `true` and
/// lifts the guard in the same change.
pub const STREAMING: bool = false;

/// The most problems a refusal lists; the rest are counted (FR-017, CHK033).
pub const PROBLEM_LIMIT: usize = 100;

/// The rule id for a fragment this Meep does not know: reported by name, never dropped (FR-019).
pub const UNKNOWN_FRAGMENT: &str = "RESTORE-FRAGMENT-UNKNOWN";

/// Every problem found, grouped by fragment in manifest order, at most `PROBLEM_LIMIT` listed in
/// all; `more` counts the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemReport {
    pub groups: Vec<(String, Vec<Problem>)>,
    pub more: u64,
}

impl ProblemReport {
    /// How many problems were found, listed or not.
    pub fn total(&self) -> u64 {
        let listed: usize = self.groups.iter().map(|(_, p)| p.len()).sum();
        u64::try_from(listed)
            .unwrap_or(u64::MAX)
            .saturating_add(self.more)
    }

    /// `restore-refused` with `problems`: each listed problem as `fragment: RULE at location`,
    /// separated by "; ", and `+N` for the ones not listed. Rule ids and field paths only, never
    /// the data itself (the `Problem` contract).
    pub fn message(&self) -> OwnerMessage {
        let mut parts: Vec<String> = self
            .groups
            .iter()
            .flat_map(|(fragment, problems)| {
                problems
                    .iter()
                    .map(move |p| format!("{fragment}: {} at {}", p.rule_id, p.location))
            })
            .collect();
        if self.more > 0 {
            parts.push(format!("+{}", self.more));
        }
        OwnerMessage {
            id: MessageId::RestoreRefused,
            args: vec![("problems", parts.join("; "))],
        }
    }
}

/// What checking a backup found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    /// Nothing wrong: the backup can be restored.
    Ready,
    /// The restore is refused whole, listing every problem (FR-017).
    Refused(ProblemReport),
}

/// Check a backup for a restore, reading everything and writing nothing:
/// - a damaged or incomplete archive is `Err(BackupDamaged)` (D91-B);
/// - a newer format or fragment major version is `Err(BackupTooNew)` (FR-039);
/// - a fragment this Meep does not know is a problem named by its id (FR-019);
/// - each known fragment's data is checked against its own rules (`validate`), which include the
///   shared address checker for every address it holds.
pub fn check_backup(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Checked, Error> {
    let checked = check_archive(bytes, fragments).map_err(|fault| match fault {
        Fault::Damaged => Error::BackupDamaged,
        Fault::TooNew => Error::BackupTooNew,
    })?;
    // One pass in manifest order, known and unknown fragments together (FR-017).
    let mut all: Vec<(String, Vec<Problem>)> = Vec::new();
    for entry in &checked.entries {
        let (id, problems) = match entry {
            Entry::Unknown(id) => (
                id,
                vec![Problem {
                    rule_id: UNKNOWN_FRAGMENT.to_string(),
                    location: id.clone(),
                }],
            ),
            Entry::Known { id, data } => {
                let Some(fragment) = fragments.iter().find(|f| f.fragment_id() == id) else {
                    continue;
                };
                (id, fragment.validate(data))
            }
        };
        if !problems.is_empty() {
            all.push((id.clone(), problems));
        }
    }
    if all.is_empty() {
        return Ok(Checked::Ready);
    }
    Ok(Checked::Refused(limit(all)))
}

/// Keep the first `PROBLEM_LIMIT` problems, in group order, and count the rest.
fn limit(all: Vec<(String, Vec<Problem>)>) -> ProblemReport {
    let mut room = PROBLEM_LIMIT;
    let mut more: u64 = 0;
    let mut groups = Vec::new();
    for (id, problems) in all {
        let take = problems.len().min(room);
        room -= take;
        more = more.saturating_add(u64::try_from(problems.len() - take).unwrap_or(u64::MAX));
        if take > 0 {
            groups.push((id, problems.into_iter().take(take).collect()));
        }
    }
    ProblemReport { groups, more }
}

/// Whether a store is "empty" for a restore (FR-017, T143): no records, none left out, and no
/// log entry other than the first. Each clause can decide alone: in a real store any record has
/// a log entry after the first, but the test fake's log has no first entry of its own, so a
/// fake with one record has head seq 0 and only the record list says it is not empty.
pub fn store_is_empty(snapshot: &dyn Snapshot) -> bool {
    snapshot.list(None).is_empty()
        && snapshot.left_out() == 0
        && snapshot.log_head().is_none_or(|head| head.seq == 0)
}

/// What a restore of this backup into this store would do, before anything is confirmed or
/// written. The history comparison (FOUND-10, T159) comes with wave 7c2a.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The backup checked out, or the problems that refuse it.
    pub checked: Checked,
    /// The store holds data, so the restore needs "Replace everything" (FR-017).
    pub needs_replace_everything: bool,
}

/// Preview a restore: check the backup and whether the live store is empty. Writes nothing.
pub fn restore_preview(
    snapshot: &dyn Snapshot,
    bytes: &[u8],
    fragments: &[&dyn BackupFragment],
) -> Result<Preview, Error> {
    Ok(Preview {
        checked: check_backup(bytes, fragments)?,
        needs_replace_everything: !store_is_empty(snapshot),
    })
}
