//! Writing a rescue backup (spec 002 T105, T142; FR-028, FR-030, FR-031, FR-038, CHK024; FOUND-03): every
//! record of a damaged store that decrypts and passes its integrity checks, what is not in it or could not be
//! checked, and the old change log as an unverified archive.
//!
//! In order: the archive is built in memory and its size checked; an existing rescue backup with the same
//! content ends it there; otherwise it is written, verified and published exactly as an ordinary backup is
//! (`writer::write_verify_publish`: under a `.partial` name, owner-only where the platform has that). Nothing
//! is recorded, because a damaged store is never written to (FR-029). Only once a good file is in place are
//! leftovers of stopped backups removed (`sweep`).
//!
//! Only a record that positively cannot be read is left out, and then it is told. Any other failure ends
//! the backup, so a full disk or a locked file can never make a rescue backup smaller. The records come
//! first: a history too large for the archive is left out, and told, rather than stop them.

use crate::archive::{Built, RescueParts, build_rescue_within};
use crate::cut_short;
use crate::fragment::json_bytes;
use crate::layout::{self, BackupFileName};
use crate::manifest::{
    self, FORMAT_VERSION, LeftOut, Manifest, RecordWarning, RecordWarnings, Warning,
    read_source_manifest,
};
use crate::readme::render_rescue;
use crate::rescue_text::{self, Reason};
use crate::size::SizeLimits;
use crate::time_text;
use crate::verify::verify_file;
use crate::writer::{
    Class, classify, io_failed, made_messages, note_kept, note_publish, point, write_verify_publish,
};
use meep_core::change_log::ChainHash;
use meep_core::clock::{Clock, parse_rfc3339};
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, LogHead, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Envelope, Record};
use meep_core::rescue::{Missing, OldEntries, OldHistory, RescueSource, Unread, UnreadRecord};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, DirEntry, File};
use std::io;
use std::path::{Path, PathBuf};
use time::{OffsetDateTime, UtcOffset};

/// The most room a list of records takes in the manifest, whose own limit is 16 MiB (D159). There are two
/// lists, and each says its true total.
const LIST_BYTES: usize = 4 * 1024 * 1024;

/// How a rescue backup ended when nothing failed. Not a `BackupOutcome`: a rescue is hardly ever everything,
/// so what it holds and what it does not is part of the answer, and the caller has to show it.
#[must_use = "the owner has to be told what the backup does not hold"]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescueOutcome {
    /// A new file is in place.
    Made(Rescued),
    /// The folder already holds a whole rescue backup of exactly this content, so none was made (FR-030).
    AlreadyThere(Rescued),
}

/// A rescue backup in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rescued {
    pub file_name: String,
    /// The moment the file shows (FR-041).
    pub as_of: OffsetDateTime,
    /// The records in it.
    pub record_count: u64,
    /// The records that are there but could not be read.
    pub unreadable: u64,
    pub missing: Missing,
    /// Whether part of the data file is damaged, so records may be lost that nothing names.
    pub damaged_part: bool,
    /// How many warnings its records have (FR-053).
    pub record_warnings: u64,
    pub history: HistoryKept,
    /// For a new file: `backup-not-encrypted-warning`; `rescue-backup-made` with `count`, `time` and
    /// `unreadable`; then, from half of a size limit on, `backup-nearly-too-large`. Otherwise
    /// `rescue-backup-already-there` with `file` and `unreadable`.
    pub messages: Vec<OwnerMessage>,
    /// Codes from `crate::codes`, as `BackupOutcome::diagnostics`.
    pub diagnostics: Vec<&'static str>,
}

/// How much of the old history is in the backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryKept {
    /// All of it, as found.
    Whole,
    /// What could be read of it.
    Part,
    /// None: it is over the size limit.
    TooLarge,
}

/// Write a rescue backup of `source` into `target_dir`. `source` must come from a store that was opened
/// read-only because of damage; any other is a programmer error (`BackupBuildRefused`).
pub fn write_rescue(
    source: &dyn RescueSource,
    fragments: &[&dyn BackupFragment],
    clock: &dyn Clock,
    target_dir: &Path,
) -> Result<RescueOutcome, Error> {
    write_within(source, fragments, clock, target_dir, &SizeLimits::REAL)
}

/// `write_rescue` under other size limits, as `write_backup_within` (FOUND-07: only with `failpoints`).
#[cfg(feature = "failpoints")]
pub fn write_rescue_within(
    source: &dyn RescueSource,
    fragments: &[&dyn BackupFragment],
    clock: &dyn Clock,
    target_dir: &Path,
    limits: SizeLimits,
) -> Result<RescueOutcome, Error> {
    write_within(source, fragments, clock, target_dir, &limits)
}

fn write_within(
    source: &dyn RescueSource,
    fragments: &[&dyn BackupFragment],
    clock: &dyn Clock,
    target_dir: &Path,
    limits: &SizeLimits,
) -> Result<RescueOutcome, Error> {
    if !source.opened_read_only_for_damage() {
        return Err(Error::BackupBuildRefused);
    }
    let as_of = source.as_of().to_offset(UtcOffset::UTC);
    let offset = clock.offset_at(as_of);
    let rescue = build(
        source,
        fragments,
        &time_text::read_me(as_of, offset),
        limits,
    )?;
    let wanted = content_hash(&rescue.built.manifest)?;
    let mut diagnostics = Vec::new();
    if let Some((file, as_of)) = same_content_in(target_dir, &wanted, fragments)? {
        sweep(target_dir, &file, fragments, &mut diagnostics);
        let message = rescue.message(
            MessageId::RescueBackupAlreadyThere,
            vec![("file", file.clone())],
        );
        return Ok(RescueOutcome::AlreadyThere(rescue.outcome(
            file,
            as_of,
            vec![message],
            diagnostics,
        )));
    }

    let name = BackupFileName::rescue_at(as_of);
    let file = name.file_name();
    let (_, moved) = write_verify_publish(
        &rescue.built.bytes,
        fragments,
        &target_dir.join(name.partial_name()),
        &target_dir.join(&file),
    )?;
    // From here the backup counts as made; an injected error is ignored, as in the ordinary writer.
    let _ = point("rescue.sweep");
    note_publish(&moved, &mut diagnostics);
    sweep(target_dir, &file, fragments, &mut diagnostics);
    let made = rescue.message(
        MessageId::RescueBackupMade,
        vec![
            ("count", rescue.record_count().to_string()),
            ("time", time_text::on_screen(as_of, offset)),
        ],
    );
    let messages = made_messages(made, rescue.built.fullness);
    Ok(RescueOutcome::Made(rescue.outcome(
        file,
        as_of,
        messages,
        diagnostics,
    )))
}

/// A rescue backup in memory, with what is told about it.
struct Rescue {
    built: Built,
    unread: Unread,
    history: HistoryKept,
    record_warnings: u64,
}

impl Rescue {
    fn record_count(&self) -> u64 {
        self.built
            .manifest
            .features
            .iter()
            .map(|f| f.record_count)
            .sum()
    }

    /// The message `id` with `args` and what is not in the backup.
    fn message(&self, id: MessageId, mut args: Vec<(&'static str, String)>) -> OwnerMessage {
        let reasons = rescue_text::reasons(&self.unread, self.history);
        args.push(("unreadable", rescue_text::phrase(&reasons)));
        OwnerMessage { id, args }
    }

    fn outcome(
        self,
        file_name: String,
        as_of: OffsetDateTime,
        messages: Vec<OwnerMessage>,
        diagnostics: Vec<&'static str>,
    ) -> Rescued {
        Rescued {
            file_name,
            as_of,
            record_count: self.record_count(),
            unreadable: total(&self.unread.records),
            missing: self.unread.missing,
            damaged_part: self.unread.damaged_part,
            record_warnings: self.record_warnings,
            history: self.history,
            messages,
            diagnostics,
        }
    }
}

/// The archive in memory. Two things are given up on the way, and both are told: a record a feature finds it
/// cannot read after all, and a history that does not fit beside the records. Each round gives up one more,
/// so this ends.
fn build(
    source: &dyn RescueSource,
    fragments: &[&dyn BackupFragment],
    as_of: &str,
    limits: &SizeLimits,
) -> Result<Rescue, Error> {
    let mut readable = Readable::of(source);
    loop {
        match build_once(&readable, fragments, as_of, limits) {
            Err(Error::Unreadable { id }) if readable.drop_record(id) => {}
            Err(Error::BackupTooLarge) if readable.drop_history() => {}
            Err(e) => {
                return Err(match classify(&e) {
                    Class::AsIs => e,
                    Class::LeftOut | Class::Failed => Error::BackupFailed { cause: e.cause() },
                });
            }
            Ok(rescue) => return Ok(rescue),
        }
    }
}

fn build_once(
    readable: &Readable<'_>,
    fragments: &[&dyn BackupFragment],
    as_of: &str,
    limits: &SizeLimits,
) -> Result<Rescue, Error> {
    let mut ordered: Vec<&&dyn BackupFragment> = fragments.iter().collect();
    ordered.sort_by(|a, b| a.fragment_id().cmp(b.fragment_id()));
    let sections: Vec<String> = ordered.iter().map(|f| f.readme_section()).collect();
    let unread = readable.unread();
    let (history, history_bytes) = readable.history()?;
    let warnings = readable.record_warnings();
    let record_warnings = total(&warnings);
    let reasons = rescue_text::reasons(&unread, history);
    let readme = render_rescue(
        &FORMAT_VERSION.to_string(),
        as_of,
        &sections,
        &rescue_text::read_me_items(&reasons),
    )?;
    let parts = RescueParts {
        left_out: reasons
            .iter()
            .map(|reason| left_out(*reason))
            .collect::<Result<_, _>>()?,
        record_warnings: RecordWarnings {
            count: record_warnings,
            records: as_many_as_fit(warnings)?,
        },
        warning: Warning {
            message_id: MessageId::RestoreRescueWarning.as_str().to_string(),
            unreadable: rescue_text::phrase(&reasons),
        },
        history: history_bytes,
    };
    let built = build_rescue_within(readable, fragments, &readme, parts, limits)?;
    Ok(Rescue {
        built,
        unread,
        history,
        record_warnings,
    })
}

/// `reason` as the manifest lists it.
fn left_out(reason: Reason<'_>) -> Result<LeftOut, Error> {
    let records = match reason {
        Reason::Unreadable(records) => records.iter().map(in_manifest).collect(),
        _ => Vec::new(),
    };
    Ok(LeftOut {
        reason: reason.code().to_string(),
        count: reason.count(),
        records: as_many_as_fit(records)?,
    })
}

fn in_manifest(record: &UnreadRecord) -> manifest::UnreadRecord {
    manifest::UnreadRecord {
        record_id: record.record_id.to_string(),
        address: record.address.as_ref().map(|a| a.as_str().to_string()),
    }
}

/// The first of `items`, up to `LIST_BYTES` in the manifest.
fn as_many_as_fit<T: Serialize>(mut items: Vec<T>) -> Result<Vec<T>, Error> {
    /// The indentation and separators around one item.
    const AROUND: usize = 64;
    let mut used = 0;
    let mut fitting = 0;
    for item in &items {
        used += json_bytes(item)?.len() + AROUND;
        if used > LIST_BYTES {
            break;
        }
        fitting += 1;
    }
    items.truncate(fitting);
    Ok(items)
}

fn total<T>(items: &[T]) -> u64 {
    u64::try_from(items.len()).unwrap_or(u64::MAX)
}

/// `unverified-history/change-log.json`. It says itself that nothing vouches for it (FR-031), also when the
/// history was the part that did verify.
#[derive(Serialize)]
struct HistoryFile<'a> {
    verified: bool,
    /// `true` when the history was too large, so the file holds none of it.
    too_large: bool,
    #[serde(flatten)]
    entries: &'a OldEntries,
}

static NO_ENTRIES: OldEntries = OldEntries {
    read_to_end: false,
    entries: Vec::new(),
    earlier_archive: Vec::new(),
};

/// The name and moment of a rescue backup in `target_dir` whose content hash is `wanted`. Only one that
/// verifies whole counts: a damaged or foreign file is no reason not to make a good one.
fn same_content_in(
    target_dir: &Path,
    wanted: &str,
    fragments: &[&dyn BackupFragment],
) -> Result<Option<(String, OffsetDateTime)>, Error> {
    for entry in fs::read_dir(target_dir).map_err(|e| io_failed(e.kind()))? {
        let entry = entry.map_err(|e| io_failed(e.kind()))?;
        let Some(name) = regular_file_name(&entry) else {
            continue;
        };
        if BackupFileName::parse_rescue(&name).is_none() {
            continue;
        }
        if let Some(found) = whole_with(&entry.path(), wanted, fragments)
            && let Ok(as_of) = parse_rfc3339(&found.as_of)
        {
            return Ok(Some((name, as_of)));
        }
    }
    Ok(None)
}

/// The name of a regular file, never of a folder or a link (`DirEntry::file_type` follows none).
fn regular_file_name(entry: &DirEntry) -> Option<String> {
    let regular = entry.file_type().is_ok_and(|t| t.is_file());
    let name = entry.file_name().to_str().map(str::to_string);
    name.filter(|_| regular)
}

/// The manifest of the file at `path` when it verifies and its content hash is `wanted`. The manifest alone
/// is read first, so a folder of large, different backups costs little; it decides nothing but that.
fn whole_with(path: &Path, wanted: &str, fragments: &[&dyn BackupFragment]) -> Option<Manifest> {
    whole_with_after(path, wanted, fragments, || {})
}

/// `whole_with`, with `between` run between its two reads, where another program, such as a folder
/// synchroniser, can put another file at `path`. So what is judged is the manifest verification itself read.
fn whole_with_after(
    path: &Path,
    wanted: &str,
    fragments: &[&dyn BackupFragment],
    between: impl FnOnce(),
) -> Option<Manifest> {
    let holds = |manifest: &Manifest| content_hash(manifest).is_ok_and(|hash| hash == wanted);
    if !holds(&manifest_of(path)?) {
        return None;
    }
    between();
    verify_file(path, fragments).ok().filter(holds)
}

fn manifest_of(path: &Path) -> Option<Manifest> {
    read_source_manifest(&mut File::open(path).ok()?).ok()
}

/// Remove what stopped backups left in `target_dir`: files with exactly the `.partial` name Meep gives a
/// rescue or an ordinary backup, regular files only, never below the folder (D103-A's rule, D150). Unlike an
/// ordinary backup's sweep it runs only once a good file is in place, and it removes a file only when nothing
/// is lost with it (`is_spent`). From a store that is damaged now, a leftover may be the best copy there is, so
/// any other stays and is reported. `good` is the name of the file that was just made or found.
fn sweep(
    target_dir: &Path,
    good: &str,
    fragments: &[&dyn BackupFragment],
    diagnostics: &mut Vec<&'static str>,
) {
    let Ok(entries) = fs::read_dir(target_dir) else {
        note_kept(diagnostics);
        return;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            note_kept(diagnostics);
            continue;
        };
        let published = regular_file_name(&entry).and_then(|name| {
            BackupFileName::parse_rescue_partial(&name)
                .or_else(|| BackupFileName::parse_partial(&name))
        });
        let Some(published) = published else {
            continue;
        };
        let partial = entry.path();
        let whole = [
            target_dir.join(good),
            target_dir.join(published.file_name()),
        ];
        let spent = is_spent(&partial, &whole, fragments, || {});
        if !spent || fs::remove_file(&partial).is_err() {
            note_kept(diagnostics);
        }
    }
}

/// Whether nothing is lost with the leftover at `partial`: it is provably cut short, or it is whole and one of
/// the files in `whole` verifies now with the same content. A damaged leftover is neither, so it stays.
///
/// The leftover is judged last, after `between` and right before it is deleted, because the check of the other
/// file can take long. Files are deleted by name, so the moment after that cannot be closed.
fn is_spent(
    partial: &Path,
    whole: &[PathBuf],
    fragments: &[&dyn BackupFragment],
    between: impl FnOnce(),
) -> bool {
    if was_cut_short(partial).unwrap_or(false) {
        return true;
    }
    let Some(held) = manifest_of(partial).and_then(|m| content_hash(&m).ok()) else {
        return false;
    };
    let kept = whole
        .iter()
        .any(|path| whole_with(path, &held, fragments).is_some());
    between();
    kept && whole_with(partial, &held, fragments).is_some()
}

fn was_cut_short(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    cut_short::is_cut_short(&mut file, len)
}

/// The content hash two rescue backups of the same data share (CHK024): SHA-256 of the manifest, which holds
/// the SHA-256 of every part, without what only says when the backup was made: its `as_of`, and the read-me,
/// which prints it.
fn content_hash(manifest: &Manifest) -> Result<String, Error> {
    let mut timeless = manifest.clone();
    timeless.as_of.clear();
    timeless.files.retain(|f| f.path != layout::README);
    Ok(layout::sha256_hex(&json_bytes(&timeless)?))
}

/// The source without what had to be given up.
struct Readable<'a> {
    source: &'a dyn RescueSource,
    dropped: BTreeSet<RecordId>,
    history_dropped: bool,
}

impl<'a> Readable<'a> {
    fn of(source: &'a dyn RescueSource) -> Readable<'a> {
        Readable {
            source,
            dropped: BTreeSet::new(),
            history_dropped: false,
        }
    }

    /// Leave `id` out; `false` when it is not a record this still lists, so leaving it out changes nothing.
    fn drop_record(&mut self, id: RecordId) -> bool {
        self.source.list(None).iter().any(|e| e.id == id) && self.dropped.insert(id)
    }

    /// Leave the history out; `false` when it is out already.
    fn drop_history(&mut self) -> bool {
        let held = self.entries().is_some();
        self.history_dropped = true;
        held
    }

    /// The old entries, unless they are too large.
    fn entries(&self) -> Option<&'a OldEntries> {
        match self.source.old_history() {
            OldHistory::Read(entries) if !self.history_dropped => Some(entries),
            OldHistory::Read(_) | OldHistory::TooLarge => None,
        }
    }

    /// How much of the history is kept, and its file.
    fn history(&self) -> Result<(HistoryKept, Vec<u8>), Error> {
        let entries = self.entries();
        let kept = match entries {
            None => HistoryKept::TooLarge,
            Some(entries) if entries.read_to_end => HistoryKept::Whole,
            Some(_) => HistoryKept::Part,
        };
        let file = json_bytes(&HistoryFile {
            verified: false,
            too_large: entries.is_none(),
            entries: entries.unwrap_or(&NO_ENTRIES),
        })?;
        Ok((kept, file))
    }

    /// What the source could not read and what was dropped since, in a fixed order, so the same damage always
    /// gives the same content.
    fn unread(&self) -> Unread {
        let mut unread = self.source.unread().clone();
        let dropped = self.source.list(None).into_iter();
        unread
            .records
            .extend(
                dropped
                    .filter(|e| self.dropped.contains(&e.id))
                    .map(|e| UnreadRecord {
                        record_id: e.id,
                        address: Some(e.address),
                    }),
            );
        unread.records.sort_by_key(|r| r.record_id);
        unread
    }

    fn record_warnings(&self) -> Vec<RecordWarning> {
        let mut kept = self.source.warnings().to_vec();
        kept.retain(|(id, _)| !self.dropped.contains(id));
        kept.sort_unstable();
        kept.into_iter()
            .map(|(id, rule)| RecordWarning {
                record_id: id.to_string(),
                rule_id: rule.to_string(),
            })
            .collect()
    }
}

impl Snapshot for Readable<'_> {
    fn as_of(&self) -> OffsetDateTime {
        self.source.as_of()
    }

    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        let mut listed = self.source.list(address_prefix);
        listed.retain(|e| !self.dropped.contains(&e.id));
        listed
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        self.source.read(id)
    }

    fn account_id(&self) -> AccountId {
        self.source.account_id()
    }

    fn log_head(&self) -> Option<LogHead> {
        None
    }

    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        self.source.log_hash_at(seq)
    }

    fn left_out(&self) -> u64 {
        let dropped = u64::try_from(self.dropped.len()).unwrap_or(u64::MAX);
        self.source.left_out().saturating_add(dropped)
    }

    fn opened_read_only_for_damage(&self) -> bool {
        true
    }

    fn key_destroyed(&self) -> &[RecordId] {
        self.source.key_destroyed()
    }
}

#[cfg(test)]
mod tests {
    //! A file that another program replaces between two reads. Synthetic values only.
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{content_hash, is_spent, whole_with, whole_with_after};
    use crate::{build_archive, read_archive_manifest};
    use meep_core::address::Address;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::fragment::BackupFragment;
    use meep_core::ports::{ChangeLog, Provenance, RecordStore};
    use meep_core::testing::{FakeStore, SampleFragment};
    use std::fs;
    use std::sync::Arc;

    const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";

    /// A valid backup of one note, with its content hash. Each call makes another content.
    fn backup(notes: &SampleFragment) -> (Vec<u8>, String) {
        let at = parse_rfc3339("2026-11-22T08:00:00Z").unwrap();
        let store = FakeStore::new(Arc::new(FixedClock::new(at)));
        store
            .register_address(Address::parse(NOTES).unwrap())
            .unwrap();
        store
            .save(NOTES, b"synthetic".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let bytes = build_archive(&store.snapshot(), &[notes], "Synthetic read-me.\n").unwrap();
        let hash = content_hash(&read_archive_manifest(&bytes).unwrap()).unwrap();
        (bytes, hash)
    }

    /// Break: the first read's manifest believed once whatever is at the path verifies.
    #[test]
    fn a_file_replaced_between_the_reads_is_not_the_wanted_one() {
        let notes = SampleFragment::notes();
        let fragments: [&dyn BackupFragment; 1] = [&notes];
        let ((a, wanted), (b, other)) = (backup(&notes), backup(&notes));
        assert_ne!(wanted, other);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.zip");
        fs::write(&path, &a).unwrap();
        assert!(whole_with(&path, &wanted, &fragments).is_some());
        let swap = || fs::write(&path, &b).unwrap();
        assert!(whole_with_after(&path, &wanted, &fragments, swap).is_none());
        assert!(
            whole_with(&path, &other, &fragments).is_some(),
            "B is valid"
        );
    }

    /// Break: the leftover judged before the longer check of the other file, or by its manifest alone.
    #[test]
    fn a_leftover_replaced_while_the_other_file_is_checked_stays() {
        let notes = SampleFragment::notes();
        let fragments: [&dyn BackupFragment; 1] = [&notes];
        let ((a, _), (b, _)) = (backup(&notes), backup(&notes));
        let dir = tempfile::tempdir().unwrap();
        let (partial, whole) = (dir.path().join("a.partial"), [dir.path().join("a.zip")]);
        fs::write(&partial, &a).unwrap();
        fs::write(&whole[0], &a).unwrap();
        assert!(is_spent(&partial, &whole, &fragments, || {}));
        let swap = || fs::write(&partial, &b).unwrap();
        assert!(!is_spent(&partial, &whole, &fragments, swap));
    }
}
