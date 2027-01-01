//! Checking an owner backup before a restore, writing nothing (spec 002 T094, T097, T143, T159;
//! FR-017, FR-019, FR-039; PLAN-23; WDP-7c, Revision 2, waves 7c1 and 7c2a; the streaming design).
//! Every problem is collected first; a restore that finds any is refused whole and nothing is written.
//! The preview also compares the backup's history with the live store's (FOUND-10, D153). The
//! store-changing half of the restore is wave 7c2b.
//!
//! The backup is read from its `ArchiveSource` as a stream, once, and each fragment's data is validated
//! as the check hands it over and then dropped, so the preview holds one fragment's parsed data at a time
//! (accepted risk AR-01, revision 2). Build criterion R8 is retired with it (owner decisions D164, D166).

use crate::fragment::refuse_unwritable_ids;
use crate::history_check::Part;
use crate::history_file::LaterHistory;
use crate::later_backup;
use crate::layout::{self, STORE_DATA};
use crate::manifest::{Kind, Manifest};
use crate::rescue_check::RescueReport;
use crate::size::SizeLimits;
pub use crate::source::ArchiveSource;
use crate::verify::{ArchiveVisitor, Entry, Fault, StoreData, check_archive};
use meep_core::change_log::Registry;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, Problem, RestoreSink, RestoredRecord, Snapshot};
use meep_core::ids::AccountId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::restore::{LiveHead, PreviewPin, RestoredFrom, live_account};
/// The one rule for an "empty" store, and the live store as it can be read, both shared with prepare
/// (FR-017, T143, D197).
pub use meep_core::restore::{LiveStore, store_is_empty};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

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

/// Check a backup for a restore, reading everything from `source` once and writing nothing:
/// - a damaged or incomplete archive is `Err(BackupDamaged)` (D91-B), and so is a rescue backup whose section,
///   records and old history do not agree (`rescue_check`);
/// - a newer format or fragment major version is `Err(BackupTooNew)` (FR-039), and so is a rescue backup to
///   whose old history a newer minor version added, because a restore would lose that part (FR-031);
/// - a source that fails while it is read, for example a removed drive, is `Err(BackupUnreadable)`
///   (D170 B3 a), and so is an archive another program saved again, not in the shape Meep writes (D185);
/// - store data that fails its checks is a problem named under `store` (WDP-7c N1);
/// - a fragment this Meep does not know is a problem named by its id (FR-019);
/// - each known fragment's data is checked against its own rules (`validate`), which include the
///   shared address checker for every address it holds;
/// - then, for each fragment whose data passes its own rules, every record at an address `registry` (the one
///   of the store restored into) does not know is a problem with the refusal's diagnostic code, listed in
///   the same list, so the restore is refused whole before anything is written (FOUND-13, FR-017, T154). A
///   fragment that breaks its own rules has its unknown addresses listed only after those are mended;
/// - a fragment whose `apply` fails on data that passed `validate` is that error.
pub fn check_backup(
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    registry: &Registry,
) -> Result<Checked, Error> {
    check_once(source, fragments, registry).map(|found| found.checked)
}

/// What one archive check found, read for a restore (R6): the result, and the manifest, store data,
/// warnings and whole-file SHA-256 of that same check, so nothing reads or parses the archive again.
struct Found {
    checked: Checked,
    manifest: Manifest,
    store: Option<StoreData>,
    warnings: Vec<Problem>,
    rescue: Option<RescueReport>,
    unknown_parts: bool,
    /// The size of the old history's file in a later owner backup; means nothing without old history.
    later_history: u64,
    file_sha256: String,
}

/// The preview's visitor: each known fragment's data is checked against its own rules (`validate`) as the
/// check hands it over, and only the problems and the warnings about members it does not know are kept
/// (XDL11); the data is dropped here.
struct Validate<'r> {
    /// At most `PROBLEM_LIMIT` for each fragment are kept; the rest are counted in `uncounted`. A fragment's
    /// `validate` returns its whole list first, so that list is held until it is cut here; the address
    /// problems are cut as they are found (`AddressProbe`).
    problems: BTreeMap<String, Vec<Problem>>,
    /// The problems beyond what `problems` holds, of all fragments.
    uncounted: u64,
    warnings: BTreeMap<String, Vec<Problem>>,
    later_history: LaterHistory,
    /// Asked about every record's address (FOUND-13).
    registry: &'r Registry,
    /// The first error `apply` gave on data that passed `validate`: the check is that error.
    failed: Option<Error>,
}

impl<'r> Validate<'r> {
    fn new(registry: &'r Registry) -> Validate<'r> {
        Validate {
            problems: BTreeMap::new(),
            uncounted: 0,
            warnings: BTreeMap::new(),
            later_history: LaterHistory::default(),
            registry,
            failed: None,
        }
    }

    /// Keep at most `PROBLEM_LIMIT` of `problems`, and count the rest.
    fn bounded(&mut self, mut problems: Vec<Problem>) -> Vec<Problem> {
        let held = problems.len().min(PROBLEM_LIMIT);
        let beyond = u64::try_from(problems.len() - held).unwrap_or(u64::MAX);
        self.uncounted = self.uncounted.saturating_add(beyond);
        problems.truncate(held);
        problems
    }

    /// Every record of `data` at an address `registry` does not know, found by handing the records to a sink
    /// that writes nothing. Asked only of data that passed its own rules: `apply` of data that did not is not
    /// defined. An error of `apply` on data that passed is kept, and is the answer of the check.
    fn unregistered(&mut self, fragment: &dyn BackupFragment, data: &Value) -> Vec<Problem> {
        let probe = AddressProbe::new(self.registry);
        if let Err(e) = fragment.apply(data, &probe)
            && self.failed.is_none()
        {
            self.failed = Some(e);
        }
        self.uncounted = self.uncounted.saturating_add(probe.skipped.get());
        probe.found.into_inner()
    }
}

/// The longest location a problem holds, in characters: an address has no length limit of its own
/// (`Address::parse`), and a hostile backup must not fill the list and the owner's message with it.
pub const LOCATION_LIMIT: usize = 120;

/// The beginning of `text` up to `LOCATION_LIMIT` characters, ended by `...` when it was cut, always on a
/// character boundary.
fn cut(text: &str) -> String {
    match text.char_indices().nth(LOCATION_LIMIT) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_string(),
    }
}

/// A restore sink that keeps nothing: it asks the registry about each record's address (FOUND-13) and
/// notes the ones it refuses, by address and code, never by content. At most `PROBLEM_LIMIT` are held; the
/// rest are counted.
struct AddressProbe<'r> {
    registry: &'r Registry,
    found: RefCell<Vec<Problem>>,
    skipped: Cell<u64>,
}

impl<'r> AddressProbe<'r> {
    fn new(registry: &'r Registry) -> AddressProbe<'r> {
        AddressProbe {
            registry,
            found: RefCell::new(Vec::new()),
            skipped: Cell::new(0),
        }
    }
}

impl RestoreSink for AddressProbe<'_> {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error> {
        let Err(refusal) = self.registry.check_address(&record.address) else {
            return Ok(());
        };
        let mut found = self.found.borrow_mut();
        if found.len() < PROBLEM_LIMIT {
            found.push(Problem {
                rule_id: refusal.diagnostic_code().to_string(),
                location: cut(record.address.as_str()),
            });
        } else {
            self.skipped.set(self.skipped.get().saturating_add(1));
        }
        Ok(())
    }
}

impl ArchiveVisitor for Validate<'_> {
    fn fragment(&mut self, fragment: &dyn BackupFragment, data: Value) {
        let id = fragment.fragment_id().to_string();
        self.warnings
            .insert(id.clone(), fragment.unknown_members(&data));
        let own = fragment.validate(&data);
        let problems = if own.is_empty() {
            self.unregistered(fragment, &data)
        } else {
            self.bounded(own)
        };
        self.problems.insert(id, problems);
    }

    fn old_history(&mut self, _: &Manifest, part: Part) {
        self.later_history.add(part);
    }
}

/// A restore's reading of an archive check's fault (D91-B, FR-039, D170 B3 a, D185): one mapping for
/// the preview and the import.
pub(crate) fn restore_error(fault: Fault) -> Error {
    match fault {
        Fault::Damaged => Error::BackupDamaged,
        Fault::TooNew => Error::BackupTooNew,
        Fault::Unreadable(_) | Fault::Foreign => Error::BackupUnreadable,
    }
}

/// The archive check, once, read as a restore reads it (`check_backup`).
fn check_once(
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    registry: &Registry,
) -> Result<Found, Error> {
    refuse_unwritable_ids(fragments)?;
    let mut validated = Validate::new(registry);
    let checked = check_archive(source, fragments, &mut validated).map_err(restore_error)?;
    if let Some(e) = validated.failed.take() {
        return Err(e);
    }
    let mut warnings = checked.warnings;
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
            Entry::Known { id } => {
                warnings.extend(validated.warnings.remove(id).unwrap_or_default());
                (id, validated.problems.remove(id).unwrap_or_default())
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
            Checked::Refused(limit(all, validated.uncounted))
        },
        manifest: checked.manifest,
        store: checked.store.ok(),
        warnings,
        rescue: checked.rescue,
        unknown_parts: checked.unknown_parts,
        later_history: validated.later_history.bytes(),
        file_sha256: checked.file_sha256,
    })
}

/// Keep the first `PROBLEM_LIMIT` problems, in group order, and count the rest, with `uncounted` the ones
/// the check never held.
fn limit(all: Vec<(String, Vec<Problem>)>, uncounted: u64) -> ProblemReport {
    let mut room = PROBLEM_LIMIT;
    let mut more: u64 = uncounted;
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
    /// The live store holds the data of another account than the backup's, so "Replace everything" is
    /// asked a second time (owner decision D167 C1 b). Told before any other reason below.
    OtherAccount,
    /// The same account, with a different entry at the backup's head, or a backup head past the live
    /// one. A rescue backup, which records no head, reads this way too (7c2a Q9).
    CannotCompare,
    /// The live store's data could not be read, so nothing can be said about how far back the backup
    /// goes (owner decision D197). Never `CannotCompare`: that text says the histories differ. Never said
    /// of a store known to be another account's, which is `OtherAccount`.
    LiveUnreadable,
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
            History::OtherAccount => (MessageId::RestoreOtherAccount, Vec::new()),
            History::CannotCompare => (MessageId::RestoreCannotCompare, Vec::new()),
            History::LiveUnreadable => (MessageId::RestoreLiveUnreadable, Vec::new()),
        };
        Some(OwnerMessage { id, args })
    }
}

/// Compare the backup, of the account `backup_account` and with the head `manifest` records, with the live
/// store (WDP-7c R5, item 12): "back" and "same" need the same account and the backup's head entry in the
/// live log. The accounts are compared before anything of the history is read, so neither a missing head
/// nor a damaged history hides another account (D167 C1 b). The live log's stored hash
/// is trusted, as verified at open and checked at every write (DL35; 7c2a Q5). A read that fails is
/// its error, never shown as "cannot compare" (D152; 7c2a Q4): the preview then says the live store
/// could not be read (D197, which amends Q4's refused preview).
pub fn history(
    snapshot: &dyn Snapshot,
    manifest: &Manifest,
    backup_account: AccountId,
) -> Result<History, Error> {
    let account = live_account(snapshot);
    if !account.holds_data() {
        return Ok(History::Empty);
    }
    if account.is_other_than(backup_account) {
        return Ok(History::OtherAccount);
    }
    let (Some(backup), Some(live)) = (&manifest.change_log_head, snapshot.log_head()) else {
        return Ok(History::CannotCompare);
    };
    let same_entry =
        snapshot.log_hash_at(backup.seq)?.map(|h| h.to_hex()) == Some(backup.hash.clone());
    if !same_entry {
        return Ok(History::CannotCompare);
    }
    Ok(match live.seq.saturating_sub(backup.seq) {
        0 => History::Same,
        n => History::Back(n),
    })
}

/// How the backup's history, of the account `backup_account`, compares with the live store's, and the head
/// prepare must find again. A store that cannot be read, or a history read that fails on one that opened,
/// is the same answer; another account is named in either case, since its header still names it.
fn compare(
    live: LiveStore<'_>,
    manifest: &Manifest,
    backup_account: AccountId,
) -> (History, LiveHead) {
    let known = match live {
        LiveStore::Read(snapshot) => history(snapshot, manifest, backup_account).ok(),
        LiveStore::Unreadable { .. } => live
            .account()
            .is_other_than(backup_account)
            .then_some(History::OtherAccount),
    };
    match known {
        Some(history) => (history, live.head(compared_at(manifest))),
        None => (History::LiveUnreadable, LiveHead::Unreadable),
    }
}

/// The log entry the two histories are compared at: the backup's head.
fn compared_at(manifest: &Manifest) -> Option<u64> {
    manifest.change_log_head.as_ref().map(|head| head.seq)
}

/// What a restore of this backup into this store would do, before anything is confirmed or
/// written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The backup checked out, or the problems that refuse it.
    pub checked: Checked,
    /// The store holds data, so the restore needs "Replace everything" (FR-017), typed twice when
    /// `history` is `OtherAccount` (D167 C1 b).
    pub needs_replace_everything: bool,
    /// How the backup's history compares with the live store's (T159); `None` when the check
    /// refused the backup, which is never compared (7c2a Q2).
    pub history: Option<History>,
    /// What the backup holds that this Meep cannot restore, each a named warning (`STOREVAL-06`,
    /// WDP-7c N1f). They do not refuse the restore, which still needs the typed confirmation; empty
    /// when there are none.
    pub warnings: Vec<Problem>,
    /// What a rescue backup holds and what it does not (FR-030), also when `checked` refuses it: its
    /// `message` is the warning every import repeats. `None` for an owner backup.
    pub rescue: Option<RescueReport>,
    /// The backup comes from a newer version of Meep and has an entry, or a member of its manifest, that this one
    /// does not know (FR-039). It can still be restored, without that part: see `unknown_parts_message`.
    pub unknown_parts: bool,
    /// The store this backup restores to would keep more old history than an ordinary backup can hold: it gains two
    /// times for each newly imported entry, so it can fit here and not there. The restore is not refused for it: see
    /// `later_backups_message`. Not asked of a backup that `checked` refuses.
    pub later_backups_too_large: bool,
    /// The SHA-256 of the whole backup file, taken in the same read as the check (R6 as restated, the
    /// streaming design section 5): prepare (7c2b) proves it reads the same bytes by taking it again.
    pub file_sha256: String,
    /// What prepare must find again (N11): this file's SHA-256, the live store's head and account (each, or
    /// that it could not be read), the backup's account and the known fragments' data size (D168's
    /// estimate). `None` when the check refused the backup, which can never be restored.
    pub pin: Option<PreviewPin>,
}

impl Preview {
    /// `restore-unknown-parts`, when the restore would leave something out (owner, 2026-12-31).
    pub fn unknown_parts_message(&self) -> Option<OwnerMessage> {
        self.unknown_parts.then(|| OwnerMessage {
            id: MessageId::RestoreUnknownParts,
            args: Vec::new(),
        })
    }

    /// `restore-later-backups-too-large`, before anything is replaced (owner, 2026-12-31).
    pub fn later_backups_message(&self) -> Option<OwnerMessage> {
        self.later_backups_too_large.then(|| OwnerMessage {
            id: MessageId::RestoreLaterBackupsTooLarge,
            args: Vec::new(),
        })
    }
}

/// Preview a restore: read `source` once, as a stream, check it once, and from that one check say
/// whether it can be restored, how its history compares, and whether the live store is empty (R6).
/// `live` is a snapshot of the live store, or `LiveStore::Unreadable` when none could be taken, with the
/// account its header names: damage never refuses the preview (owner decision D197). `registry` is the one of the
/// store restored into: each record at an address it does not know is a problem, as `check_backup` lists them
/// (FOUND-13, T154). Writes nothing.
pub fn restore_preview<'a>(
    live: impl Into<LiveStore<'a>>,
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    registry: &Registry,
) -> Result<Preview, Error> {
    preview_within(live.into(), source, fragments, &SizeLimits::REAL, registry)
}

/// `restore_preview` with other limits for later backups: the test seam for that check, so no test needs gigabytes
/// (FOUND-07: only with `failpoints`).
#[cfg(feature = "failpoints")]
pub fn restore_preview_within<'a>(
    live: impl Into<LiveStore<'a>>,
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    later: SizeLimits,
    registry: &Registry,
) -> Result<Preview, Error> {
    preview_within(live.into(), source, fragments, &later, registry)
}

/// The path and size of each entry that the preview of `source` expects in a later owner backup, so that a test can
/// say which one is wrong (FOUND-07: only with `failpoints`).
#[cfg(feature = "failpoints")]
pub fn later_backup_entries(
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    registry: &Registry,
) -> Result<Vec<(String, u64)>, Error> {
    let found = check_once(source, fragments, registry)?;
    later_backup::entry_sizes(&found.manifest, found.later_history, fragments)
}

fn preview_within(
    live: LiveStore<'_>,
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    later: &SizeLimits,
    registry: &Registry,
) -> Result<Preview, Error> {
    let found = check_once(source, fragments, registry)?;
    let compared = match (&found.checked, &found.store) {
        (Checked::Ready, Some(store)) => Some(compare(live, &found.manifest, store.account_id)),
        _ => None,
    };
    let pin = match (compared, &found.store) {
        (Some((_, head_seq)), Some(store)) => Some(PreviewPin {
            archive_sha256: layout::sha256_from_hex(&found.file_sha256)
                .ok_or(Error::BackupDamaged)?,
            head_seq,
            compared_at: compared_at(&found.manifest),
            live_account: live.account(),
            account_id: store.account_id,
            known_data_bytes: known_data_bytes(&found.manifest, fragments),
            restored_from: restored_from(&found.manifest),
        }),
        _ => None,
    };
    // An estimate never stops a restore. It fails when a feature's read-me section does not fill in, which also fails
    // every later backup, so the owner is warned.
    let later_backups_too_large = pin.is_some()
        && restored_from(&found.manifest).brings_old_history()
        && later_backup::is_too_large(&found.manifest, found.later_history, fragments, later)
            .unwrap_or(true);
    Ok(Preview {
        checked: found.checked,
        needs_replace_everything: live.account().holds_data(),
        history: compared.map(|(history, _)| history),
        warnings: found.warnings,
        rescue: found.rescue,
        unknown_parts: found.unknown_parts,
        later_backups_too_large,
        file_sha256: found.file_sha256,
        pin,
    })
}

fn restored_from(manifest: &Manifest) -> RestoredFrom {
    let old_history = manifest.files.iter().any(|f| f.path == layout::HISTORY);
    match manifest.kind {
        Kind::RescueBackup => RestoredFrom::RescueBackup,
        Kind::OwnerBackup if old_history => RestoredFrom::OwnerBackupWithOldHistory,
        Kind::OwnerBackup => RestoredFrom::OwnerBackup,
    }
}

/// The bytes of the known fragments' data and of the old history the manifest lists: what the staged store is built
/// from, so D168's free-space pre-flight takes it as the staged store's estimate (EXE review Q8).
fn known_data_bytes(manifest: &Manifest, fragments: &[&dyn BackupFragment]) -> u64 {
    manifest
        .files
        .iter()
        .filter(|f| {
            f.path == layout::HISTORY
                || layout::data_id(&f.path)
                    .is_some_and(|id| fragments.iter().any(|g| g.fragment_id() == id))
        })
        .fold(0u64, |sum, f| sum.saturating_add(f.size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use meep_core::address::Address;
    use meep_core::ids::RecordId;
    use meep_core::ports::Provenance;
    use time::OffsetDateTime;

    fn record() -> RestoredRecord {
        RestoredRecord {
            id: RecordId::new(),
            address: Address::parse("Alpha.Meep.Sample.Notes.Unknown").unwrap(),
            provenance: Provenance::Entered,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
            content: Vec::new(),
        }
    }

    /// FR-017 (break: the probe's own limit removed): a probe given many refused records holds at most
    /// `PROBLEM_LIMIT` and counts every other one.
    #[test]
    fn the_probe_holds_at_most_the_limit_and_counts_the_rest() {
        let registry = Registry::new();
        let probe = AddressProbe::new(&registry);
        for _ in 0..PROBLEM_LIMIT + 7 {
            probe.restore(record()).unwrap();
        }
        assert_eq!(probe.found.borrow().len(), PROBLEM_LIMIT);
        assert_eq!(probe.skipped.get(), 7);
    }
}
