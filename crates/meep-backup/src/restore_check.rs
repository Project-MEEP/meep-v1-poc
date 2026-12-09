//! Checking an owner backup before a restore, writing nothing (spec 002 T094, T097, T143, T159;
//! FR-017, FR-019, FR-039; PLAN-23; WDP-7c, Revision 2, waves 7c1 and 7c2a). Every problem is
//! collected first; a restore that finds any is refused whole and nothing is written. The preview
//! also compares the backup's history with the live store's (FOUND-10, D153). The store-changing
//! half of the restore is wave 7c2b.

use crate::layout::STORE_DATA;
use crate::manifest::Manifest;
use crate::verify::{Entry, Fault, check_archive};
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Problem, Snapshot};
use meep_core::ids::AccountId;
use meep_core::messages::{MessageId, OwnerMessage};
use std::io::{Cursor, Read, Seek, SeekFrom};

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
/// - store data that fails its checks is a problem named under `store` (WDP-7c N1);
/// - a fragment this Meep does not know is a problem named by its id (FR-019);
/// - each known fragment's data is checked against its own rules (`validate`), which include the
///   shared address checker for every address it holds.
pub fn check_backup(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Checked, Error> {
    check_once(bytes, fragments).map(|found| found.checked)
}

/// What one archive check found, read for a restore (R6): the result, and the manifest and warnings
/// of that same check, so nothing reads or parses the archive again.
struct Found {
    checked: Checked,
    manifest: Manifest,
    warnings: Vec<Problem>,
}

/// The archive check, once, read as a restore reads it (`check_backup`).
fn check_once(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Found, Error> {
    let checked = check_archive(bytes, fragments).map_err(|fault| match fault {
        Fault::Damaged => Error::BackupDamaged,
        Fault::TooNew => Error::BackupTooNew,
    })?;
    // The store's own data first, where the archive holds it, then one pass in manifest order,
    // known and unknown fragments together (FR-017).
    let mut all: Vec<(String, Vec<Problem>)> = Vec::new();
    if let Err(store_problems) = &checked.store {
        all.push((STORE_DATA.to_string(), store_problems.clone()));
    }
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
    Ok(Found {
        checked: if all.is_empty() {
            Checked::Ready
        } else {
            Checked::Refused(limit(all))
        },
        manifest: checked.manifest,
        warnings: checked.warnings,
    })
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
/// log entry other than the first. Each clause can decide alone. A snapshot with no log head is a
/// broken store, never an empty one, so it needs "Replace everything" (D152; WDP-7c N2).
pub fn store_is_empty(snapshot: &dyn Snapshot) -> bool {
    snapshot.list(None).is_empty()
        && snapshot.left_out() == 0
        && snapshot.log_head().is_some_and(|head| head.seq == 0)
}

/// How a backup's history compares with the live store's, shown before the owner confirms (FOUND-10,
/// T159; owner decision D153).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum History {
    /// The live store is empty, so nothing would be lost: no comparison is shown.
    Empty,
    /// The backup holds the live store's history up to its head.
    Same,
    /// The live store has this many entries after the backup's head.
    Back(u64),
    /// A different account, a different entry at the backup's head, or a backup head past the live
    /// one. A rescue backup, which records no head, reads this way too (7c2a Q9).
    CannotCompare,
}

impl History {
    /// The comparison's text (D153), or `None` for an empty store, which shows none.
    pub fn message(&self) -> Option<OwnerMessage> {
        let (id, args) = match self {
            History::Empty => return None,
            History::Same => (MessageId::RestoreSameHistory, Vec::new()),
            History::Back(count) => (
                MessageId::RestoreGoesBack,
                vec![("count", count.to_string())],
            ),
            History::CannotCompare => (MessageId::RestoreCannotCompare, Vec::new()),
        };
        Some(OwnerMessage { id, args })
    }
}

/// Compare `manifest`'s recorded head with the live store (WDP-7c R5, item 12): "back" and "same"
/// need the same account and the backup's head entry in the live log. The live log's stored hash
/// is trusted, as verified at open and checked at every write (DL35; 7c2a Q5). A read that fails is
/// its error, so the preview is refused, never shown as "cannot compare" (D152; 7c2a Q4).
pub fn history(snapshot: &dyn Snapshot, manifest: &Manifest) -> Result<History, Error> {
    if store_is_empty(snapshot) {
        return Ok(History::Empty);
    }
    let (Some(backup), Some(live)) = (&manifest.change_log_head, snapshot.log_head()) else {
        return Ok(History::CannotCompare);
    };
    let same_account = manifest.account_id.parse::<AccountId>().ok() == Some(snapshot.account_id());
    let same_entry =
        snapshot.log_hash_at(backup.seq)?.map(|h| h.to_hex()) == Some(backup.hash.clone());
    if !same_account || !same_entry {
        return Ok(History::CannotCompare);
    }
    Ok(match live.seq.saturating_sub(backup.seq) {
        0 => History::Same,
        n => History::Back(n),
    })
}

/// What a restore of this backup into this store would do, before anything is confirmed or
/// written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The backup checked out, or the problems that refuse it.
    pub checked: Checked,
    /// The store holds data, so the restore needs "Replace everything" (FR-017).
    pub needs_replace_everything: bool,
    /// How the backup's history compares with the live store's (T159); `None` when the check
    /// refused the backup, which is never compared (7c2a Q2).
    pub history: Option<History>,
    /// What the backup holds that this Meep cannot restore, each a named warning (`STOREVAL-06`,
    /// WDP-7c N1f). They do not refuse the restore, which still needs the typed confirmation; empty
    /// when there are none.
    pub warnings: Vec<Problem>,
}

/// Preview a restore: read `source` once, check it once, and from that one check say whether it
/// can be restored, how its history compares, and whether the live store is empty (R6). Writes
/// nothing.
pub fn restore_preview(
    snapshot: &dyn Snapshot,
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
) -> Result<Preview, Error> {
    let bytes = read_whole(source)?;
    let found = check_once(&bytes, fragments)?;
    let history = match &found.checked {
        Checked::Ready => Some(history(snapshot, &found.manifest)?),
        Checked::Refused(_) => None,
    };
    Ok(Preview {
        checked: found.checked,
        needs_replace_everything: !store_is_empty(snapshot),
        history,
        warnings: found.warnings,
    })
}

/// Where a supplied archive is read from (Executive Coordination's streaming review, 2026-12-08): a
/// file, which knows its length, or an in-memory test double. `restore_preview` takes one now, so its
/// signature does not change again when reading streams; until then the source is read whole
/// (`read_whole`), held in memory up to the D159 limits under R8 (`STREAMING`).
pub trait ArchiveSource: Read + Seek {
    /// The source's length in bytes.
    fn byte_len(&self) -> std::io::Result<u64>;
}

impl ArchiveSource for std::fs::File {
    fn byte_len(&self) -> std::io::Result<u64> {
        self.metadata().map(|m| m.len())
    }
}

/// The in-memory test double.
impl ArchiveSource for Cursor<Vec<u8>> {
    fn byte_len(&self) -> std::io::Result<u64> {
        u64::try_from(self.get_ref().len()).map_err(std::io::Error::other)
    }
}

/// The whole source from its start: exactly its length, the read stopping one byte past it. A source
/// that cannot be read, or reads longer or shorter than its length, is `BackupDamaged` (D91-B). The
/// whole source is held in memory, so a length over D159's archive total is refused before a byte is
/// read, as the check refuses entries over that total (`BackupDamaged`; 7c2a prototype ruling).
fn read_whole(source: &mut dyn ArchiveSource) -> Result<Vec<u8>, Error> {
    let len = source.byte_len().map_err(|_| Error::BackupDamaged)?;
    if len > crate::entry::Limits::D159.total {
        return Err(Error::BackupDamaged);
    }
    source
        .seek(SeekFrom::Start(0))
        .map_err(|_| Error::BackupDamaged)?;
    let mut bytes = Vec::new();
    Read::take(&mut *source, len.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| Error::BackupDamaged)?;
    if u64::try_from(bytes.len()).ok() != Some(len) {
        return Err(Error::BackupDamaged);
    }
    Ok(bytes)
}
