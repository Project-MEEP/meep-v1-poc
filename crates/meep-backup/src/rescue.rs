//! Writing a rescue backup (spec 002 T105, T142; FR-028, FR-030, FR-031, FR-038, CHK024; FOUND-03): every
//! record of a damaged store that decrypts and passes its integrity checks, what is not in it or could not be
//! checked, and the old change log as an unverified archive.
//!
//! In order: the archive is built in memory and its size checked; an existing rescue backup with the same
//! content ends it there; otherwise it is written, verified and published exactly as an ordinary backup is
//! (`writer::write_verify_publish`: under a `.partial` name, owner-only where the platform has that), then read
//! back under its final name. A failure that may have left a file in the folder, and one known to have left none,
//! are told apart (`writer::not_finished`). Nothing is recorded, because a damaged store is never written to
//! (FR-029).
//!
//! A rescue deletes nothing that it finds. What stopped backups left is reported and stays, whatever it is: when
//! data is damaged, any file may be the last good copy, and a tidy folder is worth less than that. Its own
//! partial file it removes by name, which leaves the small gap of known issue RESCUE-06. A name that is taken is
//! passed over for the next free one (`free_name`).
//!
//! Only a record that positively cannot be read is left out, and then it is told. Any other failure ends
//! the backup, so a full disk or a locked file can never make a rescue backup smaller. The records come
//! first: a history too large for the archive, or with a row that no store can hold, is left out, and told, rather
//! than stop them.

use crate::archive::{Built, RescueParts, build_rescue_within};
use crate::fragment::has_unnamed_record;
use crate::fragment::json_bytes;
use crate::history_check;
use crate::history_file;
use crate::layout::{self, BackupFileName};
use crate::manifest::{
    self, FORMAT_VERSION, LeftOut, Manifest, RecordWarning, RecordWarnings, Warning,
    read_source_manifest,
};
use crate::named_file::names_no_file;
use crate::readme::render_rescue;
use crate::rescue_text::{self, Reason};
use crate::size::SizeLimits;
use crate::time_text;
use crate::verify::{check_finished_rescue, verify_file};
use crate::writer::{
    Class, classify, io_failed, made_messages, not_finished, note_kept, note_publish, noted,
    write_verify_publish,
};
use meep_core::change_log::ChainHash;
use meep_core::clock::{Clock, parse_rfc3339};
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, LogHead, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::log::{DiagnosticCode, Entry};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Envelope, Record};
use meep_core::rescue::{
    KeptArchive, Missing, OLD_ROW_LIMIT, OldArchive, OldEntries, OldHistory, RescueSource, Unread,
    UnreadRecord,
};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, DirEntry, File};
use std::io;
use std::path::Path;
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
    /// `unreadable`; then, from 80 percent of a size limit on, `backup-nearly-too-large`. Otherwise
    /// `rescue-backup-already-there` with `file` and `unreadable`.
    pub messages: Vec<OwnerMessage>,
    /// As `BackupOutcome::diagnostics`.
    pub diagnostics: Vec<DiagnosticCode>,
}

/// How much of the old history is in the backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryKept {
    /// All of it, as found.
    Whole,
    /// What could be read of it.
    Part,
    /// None: it is over the size limit, or has a row that no store can hold (`OLD_ROW_LIMIT`).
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
    let done = write_steps(source, fragments, clock, target_dir, limits);
    noted(source, done, |outcome| match outcome {
        RescueOutcome::Made(rescued) | RescueOutcome::AlreadyThere(rescued) => &rescued.diagnostics,
    })
}

fn write_steps(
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
        OLD_ROW_LIMIT,
    )?;
    let folder = entries_of(target_dir)?;
    let mut diagnostics = Vec::new();
    if rescue.unnamed {
        diagnostics.push(DiagnosticCode::BACKUP_ADDRESS_UNNAMED);
    }
    if folder.iter().any(is_leftover) {
        note_kept(&mut diagnostics);
    }
    let wanted = content_hash(&rescue.built.manifest)?;
    if let Some((file, as_of)) = same_content_in(&folder, &wanted, fragments) {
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

    let name = free_name(target_dir, as_of)?;
    let file = name.file_name();
    let in_place = target_dir.join(&file);
    let partial = target_dir.join(name.partial_name());
    let moved = write_verify_publish(&rescue.built, fragments, &partial, &in_place)?;
    // Told only of a file that was read back under its final name. Anything else there stays.
    check_finished_rescue(&in_place, fragments, &rescue.built).map_err(|e| {
        // The naming may have kept the partial name too.
        not_finished(e, names_no_file(&in_place) && names_no_file(&partial))
    })?;
    note_publish(&moved, &mut diagnostics);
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
    /// A record the backup holds, not one left out, is at an address no fragment names.
    unnamed: bool,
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
        diagnostics: Vec<DiagnosticCode>,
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
/// so this ends. A history with a row over `row_limit` bytes is given up from the start.
fn build(
    source: &dyn RescueSource,
    fragments: &[&dyn BackupFragment],
    as_of: &str,
    limits: &SizeLimits,
    row_limit: u64,
) -> Result<Rescue, Error> {
    let mut readable = Readable::of(source, row_limit);
    loop {
        match build_once(&readable, fragments, as_of, limits) {
            Err(Error::Unreadable { id }) if readable.drop_record(id) => {}
            Err(Error::BackupTooLarge { .. }) if readable.drop_history() => {}
            Err(e) => {
                return Err(match classify(&e) {
                    Class::AsIs => e,
                    Class::LeftOut | Class::Failed => Error::BackupFailed { cause: e.cause() },
                });
            }
            Ok(mut rescue) => {
                rescue.unnamed = has_unnamed_record(&readable, fragments);
                return Ok(rescue);
            }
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
        unnamed: false,
    })
}

/// `reason` as the manifest lists it.
fn left_out(reason: Reason<'_>) -> Result<LeftOut, Error> {
    let records = match reason {
        Reason::Unreadable(records) => records.iter().map(in_manifest).collect(),
        _ => Vec::new(),
    };
    Ok(LeftOut {
        reason: reason.omission().code().to_string(),
        count: reason.omission().count(),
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

fn entries_of(folder: &Path) -> Result<Vec<DirEntry>, Error> {
    fs::read_dir(folder)
        .and_then(Iterator::collect)
        .map_err(|e: io::Error| io_failed(e.kind()))
}

/// Whether `entry` has the name of an unfinished backup of either kind. Its name alone, because nothing is done
/// to it.
fn is_leftover(entry: &DirEntry) -> bool {
    entry.file_name().to_str().is_some_and(|name| {
        BackupFileName::parse_partial(name).is_some()
            || BackupFileName::parse_rescue_partial(name).is_some()
    })
}

/// The first name for a rescue backup of `as_of` that nothing in `target_dir` has, nor its partial name. A link
/// takes a name too, wherever it leads. Only a choice: creating and publishing the file still never replace
/// one, so a name taken since then is an error, and the next try finds another.
fn free_name(target_dir: &Path, as_of: OffsetDateTime) -> Result<BackupFileName, Error> {
    let mut name = BackupFileName::rescue_at(as_of);
    while is_taken(&target_dir.join(name.file_name()))?
        || is_taken(&target_dir.join(name.partial_name()))?
    {
        name = name.one_more();
    }
    Ok(name)
}

fn is_taken(path: &Path) -> Result<bool, Error> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io_failed(e.kind())),
    }
}

/// The name and moment of a rescue backup in `folder` whose content hash is `wanted`. Only a regular file that
/// verifies whole counts: a damaged or foreign file is no reason not to make a good one, and what a link leads
/// to can go without it.
fn same_content_in(
    folder: &[DirEntry],
    wanted: &str,
    fragments: &[&dyn BackupFragment],
) -> Option<(String, OffsetDateTime)> {
    folder.iter().find_map(|entry| {
        let name = regular_file_name(entry)?;
        BackupFileName::parse_rescue(&name)?;
        let found = whole_with(&entry.path(), wanted, fragments)?;
        Some((name, parse_rfc3339(&found.as_of).ok()?))
    })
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
/// synchroniser, can put another file or a link at `path`. So only `verify_file` decides, from its one handle:
/// what the file is, and the manifest.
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
    row_limit: u64,
}

impl<'a> Readable<'a> {
    /// With a row over `row_limit` bytes the written file would fail its own check, and no record would be rescued.
    fn of(source: &'a dyn RescueSource, row_limit: u64) -> Readable<'a> {
        let fits = match source.old_history() {
            OldHistory::Read(history) => history_check::fits_rows(history, row_limit),
            OldHistory::TooLarge { .. } => true,
        };
        Readable {
            source,
            dropped: BTreeSet::new(),
            history_dropped: !fits,
            row_limit,
        }
    }

    /// Leave `id` out; `false` when it is not a record this still lists, so leaving it out changes nothing.
    fn drop_record(&mut self, id: RecordId) -> bool {
        self.source.list(None).iter().any(|e| e.id == id) && self.dropped.insert(id)
    }

    /// Leave the history out; `false` when it is out already.
    fn drop_history(&mut self) -> bool {
        let held = matches!(self.source.old_history(), OldHistory::Read(_));
        let dropped = held && !self.history_dropped;
        self.history_dropped = true;
        dropped
    }

    /// How much of the history is kept, and its file.
    fn history(&self) -> Result<(HistoryKept, Vec<u8>), Error> {
        match self.source.old_history() {
            OldHistory::Read(history) if !self.history_dropped => {
                let kept = if history.read_to_end {
                    HistoryKept::Whole
                } else {
                    HistoryKept::Part
                };
                Ok((kept, history_file::of_damaged(history)?))
            }
            OldHistory::Read(OldEntries {
                earlier: OldArchive { imports, .. },
                ..
            })
            | OldHistory::TooLarge { imports } => {
                let file = history_file::of_too_large(imports, self.row_limit)?;
                Ok((HistoryKept::TooLarge, file))
            }
        }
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

    fn old_archive(&self, limit: u64) -> Result<Option<KeptArchive>, Error> {
        self.source.old_archive(limit)
    }

    fn note(&self, entry: Entry) {
        self.source.note(entry);
    }
}

#[cfg(test)]
#[path = "../tests/support/rescue_source.rs"]
mod rescue_source;
#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod support;

#[cfg(test)]
mod tests {
    //! What another program does to a file between two looks at it. Synthetic values only.
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::rescue_source::{Damaged, entry, import};
    use super::support;
    use super::{
        HistoryKept, RescueOutcome, build, content_hash, whole_with, whole_with_after, write_rescue,
    };
    use crate::history_check::{entry_size, read_within};
    use crate::layout;
    #[cfg(windows)]
    use crate::named_file::marks;
    use crate::size::SizeLimits;
    use crate::writer::meanwhile;
    use crate::{build_archive, read_archive_manifest};
    use meep_core::address::Address;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::errors::{Cause, Error};
    use meep_core::fragment::BackupFragment;
    use meep_core::ports::{ChangeLog, Provenance, RecordStore};
    use meep_core::rescue::OldImport;
    use meep_core::testing::{FakeStore, SampleFragment};
    use serde_json::{Value, json};
    use std::fs;
    use std::io;
    use std::path::Path;
    use std::sync::Arc;
    use tempfile::TempDir;

    const NAME: &str = "meep-rescue-backup-20261122T080000Z.zip";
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

    /// A history with a row that no store can hold is left out as one that is too large, and the file then passes the
    /// check under the same limit. (Breaks: the history kept, so that no backup is made; a measure that is not the
    /// check's; an import over the limit kept as it is.)
    #[test]
    fn a_row_that_no_store_can_hold_never_stops_the_records() {
        let mut source = Damaged::with_notes(1);
        source.keep(Vec::new());
        let (notes, tasks) = support::fragments();
        let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
        let largest = entry_size(&entry(0));
        let (known, unknown) = (json!([import(0, 0)]), json!([OldImport::unknown(0)]));
        for (row_limit, kept, imports) in [
            (largest, HistoryKept::Whole, &known),
            (largest - 1, HistoryKept::TooLarge, &known),
            // Too little for the two times of the import.
            (39, HistoryKept::TooLarge, &unknown),
        ] {
            let rescue = build(&source, &fragments, "", &SizeLimits::REAL, row_limit).unwrap();
            assert_eq!(rescue.history, kept, "{row_limit}");
            assert_eq!(rescue.record_count(), 1, "{row_limit}");
            let entries = support::entries(&rescue.built.bytes);
            let (_, file) = entries.iter().find(|(n, _)| n == layout::HISTORY).unwrap();
            let read = read_within(file.as_slice(), row_limit, &mut |_| ());
            assert_eq!(read.map(|read| read.found.kept), Some(kept), "{row_limit}");
            let file: Value = serde_json::from_slice(file).unwrap();
            assert_eq!(&file["imports"], imports, "{row_limit}");
        }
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

    /// Break: links followed when the file is verified. The bytes are the wanted ones, but they go when the file
    /// the link leads to goes.
    #[test]
    fn a_file_replaced_by_a_link_to_the_same_bytes_is_not_there() {
        let notes = SampleFragment::notes();
        let fragments: [&dyn BackupFragment; 1] = [&notes];
        let (bytes, wanted) = backup(&notes);
        let dir = tempfile::tempdir().unwrap();
        let (path, aside) = (dir.path().join("backup.zip"), dir.path().join("aside"));
        fs::write(&path, &bytes).unwrap();
        let swap = || {
            fs::rename(&path, &aside).unwrap();
            link(&aside, &path).unwrap();
        };
        assert!(whole_with_after(&path, &wanted, &fragments, swap).is_none());
        assert!(
            fs::read(&path).unwrap() == bytes,
            "the link still leads there"
        );
    }

    #[cfg(unix)]
    fn link(to: &Path, at: &Path) -> io::Result<()> {
        std::os::unix::fs::symlink(to, at)
    }

    /// Needs developer mode or an administrator, as the build machines have.
    #[cfg(windows)]
    fn link(to: &Path, at: &Path) -> io::Result<()> {
        std::os::windows::fs::symlink_file(to, at)
    }

    fn rescue_into(folder: &Path) -> Result<RescueOutcome, Error> {
        let source = Damaged::with_notes(2);
        let (notes, tasks) = support::fragments();
        write_rescue(&source, &[&notes, &tasks], &source.clock, folder)
    }

    /// Rescue two notes while another program puts `other` in the partial file's place at `point`: the rescue
    /// has to fail. What is in the folder then, by name.
    fn swapped_at(point: &'static str, other: &[u8]) -> Vec<(String, Vec<u8>)> {
        let dir = tempfile::tempdir().unwrap();
        let (partial, sent) = (dir.path().join(format!("{NAME}.partial")), other.to_vec());
        meanwhile::at(point, move || {
            let incoming = partial.with_extension("incoming");
            fs::write(&incoming, sent).unwrap();
            fs::rename(incoming, partial).unwrap();
        });
        let result = rescue_into(dir.path());
        let kept = Err(Error::BackupUnconfirmed { cause: Cause::None });
        assert_eq!(result, kept, "{point}");
        fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap())
            .map(|e| {
                let name = e.file_name().into_string().unwrap();
                (name, fs::read(e.path()).unwrap())
            })
            .collect()
    }

    /// Another whole rescue backup, of three notes.
    fn another() -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let source = Damaged::with_notes(3);
        let (notes, tasks) = support::fragments();
        let _ = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
        fs::read(dir.path().join(NAME)).unwrap()
    }

    /// Breaks: whatever verifies at the partial name published and told with this rescue's time and count; the
    /// file that is not this rescue's removed, or told as "no backup file was made" although it stays.
    #[test]
    fn a_file_put_in_the_partials_place_is_not_published_and_stays() {
        for other in [another(), b"synthetic".to_vec()] {
            let left = swapped_at("backup.partial.written", &other);
            assert!(left == [(format!("{NAME}.partial"), other)]);
        }
    }

    /// Break: the partial file of a rescue removed, as an ordinary backup removes its own, because it was changed
    /// or cannot be read; "no backup file was made" said of it.
    #[test]
    fn a_partial_file_that_does_not_read_back_stays() {
        for act in spoilings() {
            let dir = tempfile::tempdir().unwrap();
            let partial = dir.path().join(format!("{NAME}.partial"));
            let held = std::rc::Rc::new(std::cell::RefCell::new(None));
            let (path, keep) = (partial.clone(), std::rc::Rc::clone(&held));
            meanwhile::at("backup.partial.written", move || {
                *keep.borrow_mut() = Some(act(&path));
            });
            let source = Damaged::with_notes(2);
            let (notes, tasks) = support::fragments();
            let result = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path());
            assert!(
                matches!(result, Err(Error::BackupUnconfirmed { .. })),
                "{result:?}"
            );
            assert!(held.take().is_some(), "the file was spoiled");
            assert!(partial.is_file());
        }
    }

    /// What another program does to a file, by the handle it keeps: cut it or, on Windows, not share its reading.
    fn spoilings() -> Vec<fn(&Path) -> fs::File> {
        vec![
            |path| {
                let file = fs::OpenOptions::new().write(true).open(path).unwrap();
                file.set_len(10).unwrap();
                file
            },
            #[cfg(windows)]
            |path| {
                use std::os::windows::fs::OpenOptionsExt;
                // winnt.h: FILE_SHARE_WRITE and FILE_SHARE_DELETE, so that it could be removed.
                let mut options = fs::OpenOptions::new();
                options.read(true).share_mode(0x2 | 0x4).open(path).unwrap()
            },
        ]
    }

    /// Break: the finished file not read back, so the other backup is told with this rescue's time and count.
    #[test]
    fn a_file_that_took_the_final_name_is_not_told_as_this_one_and_stays() {
        let other = another();
        let left = swapped_at("backup.verified", &other);
        assert!(left == [(NAME.to_string(), other)]);
    }

    /// The two times a rescue reads its file back: the last point before each, and the name it reads.
    fn read_backs() -> [(&'static str, String); 2] {
        [
            ("backup.partial.written", format!("{NAME}.partial")),
            ("backup.published", NAME.to_string()),
        ]
    }

    /// Rescue into `folder` in a new temporary folder while another program does `act` to the path of the file
    /// that is read back after `point`.
    fn rescued_while(
        point: &'static str,
        name: &str,
        act: impl FnOnce(&Path) + 'static,
    ) -> (TempDir, Result<RescueOutcome, Error>) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let path = folder.join(name);
        meanwhile::at(point, move || act(&path));
        let result = rescue_into(&folder);
        (dir, result)
    }

    /// Breaks: "not found" believed although the folder itself is away, as on a drive that was removed; the partial
    /// file's or the finished file's read-back told as "no backup file was made".
    #[test]
    fn a_file_whose_folder_is_away_is_not_confirmed() {
        for (point, name) in read_backs() {
            let (dir, result) = rescued_while(point, &name, |path| {
                let folder = path.parent().unwrap();
                fs::rename(folder, folder.with_file_name("moved")).unwrap();
            });
            let cause = Cause::Io(io::ErrorKind::NotFound);
            let unconfirmed = Err(Error::BackupUnconfirmed { cause });
            assert_eq!(result, unconfirmed, "{point}");
            assert!(dir.path().join("moved").join(&name).is_file(), "{point}");
        }
    }

    /// Break: a verified partial file told as "no backup file was made" when the drive goes before the naming, so
    /// that it cannot be removed either.
    #[test]
    fn a_verified_file_that_goes_away_before_its_naming_is_not_confirmed() {
        let name = format!("{NAME}.partial");
        let (dir, result) = rescued_while("backup.publish", &name, |path| {
            let folder = path.parent().unwrap();
            fs::rename(folder, folder.with_file_name("moved")).unwrap();
        });
        let cause = Cause::Io(io::ErrorKind::NotFound);
        assert_eq!(result, Err(Error::BackupUnconfirmed { cause }));
        assert!(dir.path().join("moved").join(&name).is_file());
    }

    /// Break: "no backup file was made" said although the partial file could not be removed, whichever step failed.
    #[test]
    fn a_failure_whose_partial_file_cannot_be_removed_is_not_confirmed() {
        for step in meanwhile::STEPS {
            let dir = tempfile::tempdir().unwrap();
            let partial = dir.path().join(format!("{NAME}.partial"));
            let held = std::rc::Rc::new(std::cell::RefCell::new(None));
            let (path, keep) = (partial.clone(), std::rc::Rc::clone(&held));
            meanwhile::failing_at(step, io::ErrorKind::StorageFull, move || {
                *keep.borrow_mut() = Some(meanwhile::held(&path));
            });
            let result = rescue_into(dir.path());
            assert!(held.take().is_some(), "{step}: held until now");
            if cfg!(unix) && !partial.exists() {
                return; // root
            }
            let cause = Cause::Io(io::ErrorKind::StorageFull);
            assert_eq!(result, Err(Error::BackupUnconfirmed { cause }), "{step}");
            assert!(partial.is_file(), "{step}");
        }
    }

    /// Break: a failure told as "may still be in the folder" although the partial file was removed.
    #[test]
    fn a_failure_that_leaves_nothing_did_not_finish() {
        for step in meanwhile::STEPS {
            let dir = tempfile::tempdir().unwrap();
            meanwhile::failing_at(step, io::ErrorKind::StorageFull, || ());
            let cause = Cause::Io(io::ErrorKind::StorageFull);
            let result = rescue_into(dir.path());
            assert_eq!(result, Err(Error::BackupFailed { cause }), "{step}");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0, "{step}");
        }
    }

    /// Break: only the finished name looked at after the naming, so a partial file that could not be removed is
    /// told as "no backup file was made".
    #[test]
    fn a_finished_file_that_goes_while_the_partial_file_stays_is_not_confirmed() {
        let held = std::rc::Rc::new(std::cell::RefCell::new(None));
        let keep = std::rc::Rc::clone(&held);
        let (dir, result) = rescued_while("backup.published", NAME, move |path| {
            fs::remove_file(path).unwrap();
            let partial = path.with_file_name(format!("{NAME}.partial"));
            *keep.borrow_mut() = Some(meanwhile::held(&partial));
        });
        assert!(held.take().is_some(), "held until now");
        let folder = dir.path().join("folder");
        if cfg!(unix) && fs::read_dir(&folder).unwrap().count() == 0 {
            return; // root
        }
        let cause = Cause::Io(io::ErrorKind::NotFound);
        assert_eq!(result, Err(Error::BackupUnconfirmed { cause }));
        assert!(folder.join(format!("{NAME}.partial")).is_file());
        assert!(!folder.join(NAME).exists());
    }

    /// Break: a failed naming told as "may still be in the folder" although neither name has a file: the partial
    /// file was removed, by this rescue or by another program before, and the final name has a folder or nothing.
    #[test]
    fn a_failed_naming_that_leaves_no_file_did_not_finish() {
        let folder: fn(&Path) = |path| fs::create_dir(path.with_file_name(NAME)).unwrap();
        let removed: fn(&Path) = |path| fs::remove_file(path).unwrap();
        for (act, kind, left) in [
            (folder, io::ErrorKind::AlreadyExists, 1),
            (removed, io::ErrorKind::NotFound, 0),
        ] {
            let name = format!("{NAME}.partial");
            let (dir, result) = rescued_while("backup.publish", &name, act);
            let cause = Cause::Io(kind);
            assert_eq!(result, Err(Error::BackupFailed { cause }), "{kind}");
            let folder = dir.path().join("folder");
            assert!(!folder.join(&name).exists(), "{kind}");
            assert_eq!(fs::read_dir(&folder).unwrap().count(), left, "{kind}");
        }
    }

    /// Break: a file at the final name that does not match taken for another program's: it may be this rescue's,
    /// damaged, and "the name is taken" is no proof either, since a network drive can say it of its own work.
    #[test]
    fn a_failed_naming_beside_a_file_that_does_not_match_is_not_confirmed() {
        let damaged: fn(&Path) = |path| {
            let named = path.with_file_name(NAME);
            fs::hard_link(path, &named).unwrap();
            let file = fs::OpenOptions::new().write(true).open(named).unwrap();
            file.set_len(10).unwrap();
        };
        let another: fn(&Path) = |path| fs::write(path.with_file_name(NAME), b"synthetic").unwrap();
        for (case, act) in [("damaged", damaged), ("another", another)] {
            let name = format!("{NAME}.partial");
            let (dir, result) = rescued_while("backup.publish", &name, act);
            let cause = Cause::Io(io::ErrorKind::AlreadyExists);
            assert_eq!(result, Err(Error::BackupUnconfirmed { cause }), "{case}");
            let folder = dir.path().join("folder");
            assert!(folder.join(NAME).is_file(), "{case}: it stays");
            assert!(!folder.join(&name).exists(), "{case}");
        }
    }

    /// Break: "no backup file was made" said although the drive named the file and still reported a failure, as a
    /// network drive can when it repeats a request. Here the name is made just before, so the naming fails.
    #[test]
    fn a_failed_naming_that_did_name_the_file_is_not_confirmed() {
        let name = format!("{NAME}.partial");
        let (dir, result) = rescued_while("backup.publish", &name, |path| {
            fs::hard_link(path, path.with_file_name(NAME)).unwrap();
        });
        let cause = Cause::Io(io::ErrorKind::AlreadyExists);
        assert_eq!(result, Err(Error::BackupUnconfirmed { cause }));
        let folder = dir.path().join("folder");
        assert!(folder.join(NAME).is_file(), "the backup stays");
        assert!(!folder.join(&name).exists());
    }

    /// Break: a file that may not be opened told as "no backup file was made". Root may open any file, so then
    /// there is nothing to see.
    #[cfg(unix)]
    #[test]
    fn a_file_that_may_not_be_opened_is_not_confirmed_and_stays() {
        use std::os::unix::fs::PermissionsExt;
        for (point, name) in read_backs() {
            let (dir, result) = rescued_while(point, &name, |path| {
                fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
            });
            let path = dir.path().join("folder").join(&name);
            if fs::File::open(&path).is_ok() {
                return;
            }
            let cause = Cause::Io(io::ErrorKind::PermissionDenied);
            let unconfirmed = Err(Error::BackupUnconfirmed { cause });
            assert_eq!(result, unconfirmed, "{point}");
            assert!(path.is_file(), "{point}");
        }
    }

    /// Another program that holds the file while the rescue runs, by what `hold` opens.
    #[cfg(windows)]
    fn not_confirmed_while_held(hold: fn(&Path) -> fs::File) {
        use std::cell::RefCell;
        use std::rc::Rc;
        for (point, name) in read_backs() {
            let held = Rc::new(RefCell::new(None));
            let keep = Rc::clone(&held);
            let (dir, result) = rescued_while(point, &name, move |path| {
                *keep.borrow_mut() = Some(hold(path));
            });
            assert!(held.take().is_some(), "{point}: held until now");
            // Which kind Windows gives here is the standard library's choice.
            assert!(
                matches!(
                    result,
                    Err(Error::BackupUnconfirmed {
                        cause: Cause::Io(_)
                    })
                ),
                "{point}: {result:?}"
            );
            let path = dir.path().join("folder").join(&name);
            assert!(path.is_file(), "{point}");
        }
    }

    /// Break: a file that a scanner holds told as "no backup file was made".
    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_holds_is_not_confirmed_and_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        not_confirmed_while_held(|path| {
            let mut alone = fs::OpenOptions::new();
            alone.read(true).share_mode(0).open(path).unwrap()
        });
    }

    /// Break: a file that opens but cannot be read told as "no backup file was made".
    #[cfg(windows)]
    #[test]
    fn a_file_whose_bytes_another_program_locks_is_not_confirmed_and_stays() {
        not_confirmed_while_held(|path| {
            let file = fs::File::open(path).unwrap();
            file.lock().unwrap();
            file
        });
    }

    /// Break: a file known to be gone, or a name known to be something else's, told as "may still be in the
    /// folder". A folder and a link that leads nowhere fail to open or to be read, as a held file does.
    #[test]
    fn a_name_known_to_have_no_file_is_a_backup_that_did_not_finish() {
        let acts: [fn(&Path); 3] = [
            |path| fs::remove_file(path).unwrap(),
            |path| {
                fs::remove_file(path).unwrap();
                fs::create_dir(path).unwrap();
            },
            |path| {
                fs::remove_file(path).unwrap();
                link(&path.with_extension("nowhere"), path).unwrap();
            },
        ];
        for (point, name) in read_backs() {
            for (index, act) in acts.into_iter().enumerate() {
                let (_dir, result) = rescued_while(point, &name, act);
                assert!(
                    matches!(result, Err(Error::BackupFailed { .. })),
                    "{point}, {index}: {result:?}"
                );
            }
        }
    }

    /// Rescue while another program does `act` to the finished file and a synchroniser marks it: `marks` are found
    /// before and after it is read back. Also how many of them no look found.
    #[cfg(windows)]
    fn finished_while_marked(
        marks: [u32; 2],
        act: impl FnOnce(&Path) + 'static,
    ) -> (TempDir, Result<RescueOutcome, Error>, usize) {
        let (dir, result) = rescued_while("backup.published", NAME, move |path| {
            act(path);
            marks::at_next_looks(&marks);
        });
        (dir, result, marks::not_found())
    }

    /// Owner decision of 2026-12-31, break: a good rescue backup that a synchroniser marked told as "could not
    /// confirm".
    #[cfg(windows)]
    #[test]
    fn a_marked_finished_file_that_reads_back_right_is_a_backup() {
        const MARK: u32 = marks::REPARSE_POINT;
        for found in [[0, MARK], [MARK, MARK], [MARK, MARK | marks::PINNED]] {
            let (dir, result, not_found) = finished_while_marked(found, |_| ());
            assert!(
                matches!(result, Ok(RescueOutcome::Made(_))),
                "{found:x?}: {result:?}"
            );
            assert_eq!(not_found, 0, "{found:x?}");
            assert!(dir.path().join("folder").join(NAME).is_file());
        }
    }

    /// Breaks: a placeholder whose content is elsewhere taken for a backup; its attributes looked at only after the
    /// read, which can fetch the content, or only before it.
    #[cfg(windows)]
    #[test]
    fn a_placeholder_without_its_content_is_not_confirmed_and_stays() {
        const MARK: u32 = marks::REPARSE_POINT;
        for elsewhere in [marks::OFFLINE, marks::RECALL_ON_DATA_ACCESS] {
            for found in [[MARK | elsewhere, MARK], [MARK, MARK | elsewhere]] {
                let (dir, result, not_found) = finished_while_marked(found, |_| ());
                let cause = Cause::Io(io::ErrorKind::Unsupported);
                let unconfirmed = Err(Error::BackupUnconfirmed { cause });
                assert_eq!(result, unconfirmed, "{found:x?}");
                assert_eq!(not_found, 0, "{found:x?}");
                assert!(dir.path().join("folder").join(NAME).is_file());
            }
        }
    }

    /// Break: a mark that makes up for a file that is shorter, cannot be read or is another backup. Every byte is
    /// held to the written one in `verify`'s own test.
    #[cfg(windows)]
    #[test]
    fn a_marked_finished_file_that_does_not_read_back_is_not_confirmed_and_stays() {
        type Act = Box<dyn FnOnce(&Path) -> Option<fs::File>>;
        let other = another();
        let replaced: Act = Box::new(move |path| {
            fs::remove_file(path).unwrap();
            fs::write(path, other).unwrap();
            None
        });
        let spoiled = spoilings()
            .into_iter()
            .map(|spoil| -> Act { Box::new(move |path| Some(spoil(path))) });
        for (index, act) in spoiled.chain([replaced]).enumerate() {
            let held = std::rc::Rc::new(std::cell::RefCell::new(None));
            let keep = std::rc::Rc::clone(&held);
            let (dir, result, _) = finished_while_marked([marks::REPARSE_POINT; 2], move |path| {
                *keep.borrow_mut() = act(path);
            });
            assert!(
                matches!(result, Err(Error::BackupUnconfirmed { .. })),
                "{index}: {result:?}"
            );
            drop(held.take());
            assert!(dir.path().join("folder").join(NAME).is_file(), "{index}");
        }
    }

    /// Break: a real mark believed without content. A Unix socket is a reparse point that is no link, and empty.
    #[cfg(windows)]
    #[test]
    fn a_socket_at_the_final_name_is_not_confirmed() {
        use socket2::{Domain, SockAddr, Socket, Type};
        let (_dir, result) = rescued_while("backup.published", NAME, |path| {
            fs::remove_file(path).unwrap();
            let socket = Socket::new(Domain::UNIX, Type::STREAM, None).unwrap();
            socket.bind(&SockAddr::unix(path).unwrap()).unwrap();
        });
        assert!(
            matches!(result, Err(Error::BackupUnconfirmed { .. })),
            "{result:?}"
        );
    }

    /// Break: a link at the final name taken for the backup because it leads to the very file that was written.
    #[test]
    fn a_link_to_the_finished_file_is_refused() {
        let (dir, result) = rescued_while("backup.published", NAME, |path| {
            let aside = path.parent().unwrap().with_file_name("aside");
            fs::rename(path, &aside).unwrap();
            link(&aside, path).unwrap();
        });
        assert!(
            matches!(result, Err(Error::BackupFailed { .. })),
            "{result:?}"
        );
        assert!(dir.path().join("aside").is_file());
    }

    /// As above, for a junction, which leads to a folder and needs no rights.
    #[cfg(windows)]
    #[test]
    fn a_junction_at_the_final_name_is_refused() {
        let (_dir, result) = rescued_while("backup.published", NAME, |path| {
            let target = path.parent().unwrap().with_file_name("target");
            fs::create_dir(&target).unwrap();
            fs::remove_file(path).unwrap();
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(path)
                .arg(&target)
                .output()
                .unwrap();
            assert!(made.status.success());
        });
        assert!(
            matches!(result, Err(Error::BackupFailed { .. })),
            "{result:?}"
        );
    }

    /// Break: the rule for the finished file used before the naming. A marked partial file is kept and not named.
    #[cfg(windows)]
    #[test]
    fn a_marked_partial_file_is_not_confirmed_and_stays() {
        let name = format!("{NAME}.partial");
        let (dir, result) = rescued_while("backup.partial.written", &name, |_| {
            marks::at_next_looks(&[marks::REPARSE_POINT]);
        });
        assert_eq!(marks::not_found(), 0);
        let cause = Cause::Io(io::ErrorKind::Unsupported);
        assert_eq!(result, Err(Error::BackupUnconfirmed { cause }));
        let folder = dir.path().join("folder");
        assert!(folder.join(&name).is_file());
        assert!(!folder.join(NAME).exists());
    }

    /// Break: the rule for the finished file used for a file that was there before: a marked one is no reason not to
    /// make another.
    #[cfg(windows)]
    #[test]
    fn a_marked_file_does_not_count_as_already_there() {
        let notes = SampleFragment::notes();
        let fragments: [&dyn BackupFragment; 1] = [&notes];
        let (bytes, wanted) = backup(&notes);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.zip");
        fs::write(&path, &bytes).unwrap();
        marks::at_next_looks(&[marks::REPARSE_POINT]);
        assert!(whole_with(&path, &wanted, &fragments).is_none());
        assert_eq!(marks::not_found(), 0);
        assert!(whole_with(&path, &wanted, &fragments).is_some());
    }

    /// Break: a folder that is away before anything was written told as "may still be in the folder".
    #[test]
    fn a_folder_that_is_not_there_is_a_backup_that_did_not_finish() {
        let dir = tempfile::tempdir().unwrap();
        let cause = Cause::Io(io::ErrorKind::NotFound);
        let result = rescue_into(&dir.path().join("away"));
        assert_eq!(result, Err(Error::BackupFailed { cause }));
    }
}
