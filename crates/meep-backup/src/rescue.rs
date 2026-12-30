//! Writing a rescue backup (spec 002 T105, T142; FR-028, FR-030, FR-031, FR-038, CHK024; FOUND-03): every
//! record of a damaged store that decrypts and passes its integrity checks, what could not be read, and the
//! old change log as an unverified archive.
//!
//! In order: the archive is built in memory and its size checked; an existing rescue backup with the same
//! content ends it there; then it is written, verified and published exactly as an ordinary backup is
//! (`writer::write_verify_publish`). Two things differ on purpose. Nothing is recorded, because a damaged
//! store is never written to (FR-029). And nothing is deleted but the `.partial` this call made, so stale
//! partials are not swept here.
//!
//! Only a record that positively cannot be read is left out, and then it is listed. Any other failure ends
//! the backup, so a full disk or a locked file can never make a rescue backup smaller.

use crate::archive::{Built, RescueParts, build_rescue_within};
use crate::fragment::json_bytes;
use crate::layout::{self, BackupFileName};
use crate::manifest::{
    FORMAT_VERSION, Manifest, RecordWarning, UnreadRecord, Warning, read_source_manifest,
};
use crate::readme::render_rescue;
use crate::rescue_text;
use crate::size::SizeLimits;
use crate::time_text;
use crate::verify::verify_file;
use crate::writer::{
    BackupOutcome, Class, classify, io_failed, made_messages, note_publish, write_verify_publish,
};
use meep_core::change_log::ChainHash;
use meep_core::clock::Clock;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, LogHead, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::messages::MessageId;
use meep_core::ports::{Envelope, Record};
use meep_core::rescue::{OldHistory, RescueSource, Unread, UnreadReason};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::Path;
use time::{OffsetDateTime, UtcOffset};

/// How a rescue backup ended when nothing failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescueOutcome {
    /// A new file is in place.
    Made(BackupOutcome),
    /// The folder already holds a whole rescue backup of exactly this content, so none was made (FR-030).
    AlreadyThere { file_name: String },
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
    let built = build(
        source,
        fragments,
        &time_text::read_me(as_of, offset),
        limits,
    )?;
    if let Some(file_name) = same_content_in(target_dir, &built.manifest, fragments)? {
        return Ok(RescueOutcome::AlreadyThere { file_name });
    }

    let name = BackupFileName::rescue_at(as_of);
    let file_name = name.file_name();
    let (manifest, moved) = write_verify_publish(
        &built.bytes,
        fragments,
        &target_dir.join(name.partial_name()),
        &target_dir.join(&file_name),
    )?;
    let mut diagnostics = Vec::new();
    note_publish(&moved, &mut diagnostics);
    Ok(RescueOutcome::Made(BackupOutcome {
        file_name,
        as_of,
        record_count: manifest.features.iter().map(|f| f.record_count).sum(),
        key_destroyed_skipped: 0,
        messages: made_messages(&time_text::on_screen(as_of, offset), built.fullness),
        diagnostics,
    }))
}

/// The archive in memory. A record a feature finds it cannot read after all is left out, listed, and the
/// archive built again without it; each round drops one more record, so this ends.
fn build(
    source: &dyn RescueSource,
    fragments: &[&dyn BackupFragment],
    as_of: &str,
    limits: &SizeLimits,
) -> Result<Built, Error> {
    let mut readable = Readable::of(source);
    loop {
        match build_once(&readable, fragments, as_of, limits) {
            Err(Error::Unreadable { id }) if readable.drop_record(id) => {}
            Err(e) => {
                return Err(match classify(&e) {
                    Class::AsIs => e,
                    Class::LeftOut | Class::Failed => Error::BackupFailed { cause: e.cause() },
                });
            }
            Ok(built) => return Ok(built),
        }
    }
}

fn build_once(
    readable: &Readable<'_>,
    fragments: &[&dyn BackupFragment],
    as_of: &str,
    limits: &SizeLimits,
) -> Result<Built, Error> {
    let mut ordered: Vec<&&dyn BackupFragment> = fragments.iter().collect();
    ordered.sort_by(|a, b| a.fragment_id().cmp(b.fragment_id()));
    let sections: Vec<String> = ordered.iter().map(|f| f.readme_section()).collect();
    let unread = readable.unread();
    let readme = render_rescue(
        &FORMAT_VERSION.to_string(),
        as_of,
        &sections,
        &rescue_text::read_me_items(&unread),
    )?;
    let parts = RescueParts {
        unread: unread.iter().map(listed).collect(),
        record_warnings: readable.record_warnings(),
        warning: Warning {
            message_id: MessageId::RestoreRescueWarning.as_str().to_string(),
            unreadable: rescue_text::left_out(&unread),
        },
        history: json_bytes(&HistoryFile {
            verified: false,
            history: readable.source.old_history(),
        })?,
    };
    build_rescue_within(readable, fragments, &readme, parts, limits)
}

/// `unverified-history/change-log.json`. It says itself that nothing vouches for it (FR-031), also when the
/// history was the part that did verify.
#[derive(Serialize)]
struct HistoryFile<'a> {
    verified: bool,
    #[serde(flatten)]
    history: &'a OldHistory,
}

fn listed(unread: &Unread) -> UnreadRecord {
    UnreadRecord {
        record_id: unread.record_id.map(|id| id.to_string()),
        address: unread.address.as_ref().map(|a| a.as_str().to_string()),
        reason: unread.reason.as_str().to_string(),
    }
}

/// The name of a rescue backup in `target_dir` with the content `manifest` describes. Only one that verifies
/// whole counts: a damaged or foreign file is no reason not to make a good one.
fn same_content_in(
    target_dir: &Path,
    manifest: &Manifest,
    fragments: &[&dyn BackupFragment],
) -> Result<Option<String>, Error> {
    let wanted = content_hash(manifest)?;
    for entry in fs::read_dir(target_dir).map_err(|e| io_failed(e.kind()))? {
        let entry = entry.map_err(|e| io_failed(e.kind()))?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let ours = BackupFileName::parse_rescue(&name).is_some()
            && entry.file_type().is_ok_and(|t| t.is_file());
        if ours && holds(&entry.path(), &wanted, fragments) {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

/// Whether the file at `path` has the content `wanted` and verifies. The manifest alone is read first, so a
/// folder of large, different rescue backups costs little.
fn holds(path: &Path, wanted: &str, fragments: &[&dyn BackupFragment]) -> bool {
    let same = File::open(path)
        .ok()
        .and_then(|mut file| read_source_manifest(&mut file).ok())
        .and_then(|found| content_hash(&found).ok())
        .is_some_and(|hash| hash == wanted);
    same && verify_file(path, fragments).is_ok()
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

/// The source without the records a feature could not read from it.
struct Readable<'a> {
    source: &'a dyn RescueSource,
    dropped: BTreeSet<RecordId>,
}

impl<'a> Readable<'a> {
    fn of(source: &'a dyn RescueSource) -> Readable<'a> {
        Readable {
            source,
            dropped: BTreeSet::new(),
        }
    }

    /// Leave `id` out; `false` when it is not a record this still lists, so leaving it out changes nothing.
    fn drop_record(&mut self, id: RecordId) -> bool {
        self.source.list(None).iter().any(|e| e.id == id) && self.dropped.insert(id)
    }

    /// What the source could not read and what was dropped since, in a fixed order, so the same damage always
    /// gives the same content.
    fn unread(&self) -> Vec<Unread> {
        let mut all = self.source.unread().to_vec();
        let listed = self.source.list(None);
        all.extend(
            listed
                .into_iter()
                .filter(|e| self.dropped.contains(&e.id))
                .map(|e| Unread {
                    record_id: Some(e.id),
                    address: Some(e.address),
                    reason: UnreadReason::Unreadable,
                }),
        );
        all.sort_by_key(|u| (u.reason, u.record_id));
        all
    }

    fn record_warnings(&self) -> Vec<RecordWarning> {
        let mut kept: Vec<_> = self.source.warnings().to_vec();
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
