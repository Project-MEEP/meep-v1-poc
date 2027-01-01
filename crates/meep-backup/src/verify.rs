//! Reading an owner backup back and checking it (spec 002 T091, T094, T097; FR-017, FR-039,
//! FR-043, FOUND-06 item 3; the streaming design). One check, `check_archive`, serves two callers
//! that report its faults differently:
//! - the writer (`check_file`) takes no file with a fault, because a file it just wrote must be perfect. It is
//!   `BackupFailed` (`verify_file`, `verify_bytes`); one that could not be read, and one known to be wrong, are
//!   different answers (`NotVerified`);
//! - a restore (`restore_check`) calls a broken archive `BackupDamaged`, a newer one `BackupTooNew`
//!   (owner decision D91-B) and one whose source failed `BackupUnreadable` (D170 B3 a), and reports a
//!   fragment this Meep does not know as a problem by name (FR-019) instead of failing.
//!
//! The archive is read from its source, never from memory, once and in file order (`source`); each
//! entry goes through an `EntryReader` that hashes and counts it, and nothing is held whole. A known
//! fragment's data is parsed from that reader and handed, once its size, SHA-256 and record count are
//! the manifest's, to a `ArchiveVisitor`, which owns it from there: the check holds one fragment's
//! parsed data at a time (accepted risk AR-01, revision 2).

use crate::archive::Built;
use crate::entry::{self, Drained, EntryReader, Limits, Refusal, Zip};
use crate::history_check::{self, HistoryFile};
use crate::layout::{self, STORE_DATA, STORE_DATA_PATH};
use crate::manifest::{
    Feature, FileEntry, Kind as BackupKind, Manifest, ZipManifest, check_fragment_versions,
    is_newer, read_zip_manifest,
};
use crate::named_file;
use crate::rescue_check::{self, HeldRecords, RescueReport};
use crate::source::{ArchiveSource, Watch, Watched, WholeFile};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{BackupFragment, FormatVersion, Problem};
use meep_core::ids::{AccountId, RecordId};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Cursor, Read};
use std::path::Path;

/// The members `data/store.json` holds in this format (`StoreData`).
const STORE_MEMBERS: [&str; 2] = ["account_id", "format_version"];

/// The rules for `data/store.json` (WDP-7c N1; directive 7c2a Q1), named as NAMING.md names
/// validation rules (`<DOMAIN>VAL-NN`). Their texts are the owner's, Confirmed (D170), and are in
/// contracts/backup-archive-format.md.
const STORE_MISSING: &str = "STOREVAL-01";
const STORE_SHAPE: &str = "STOREVAL-02";
const STORE_ACCOUNT_MALFORMED: &str = "STOREVAL-03";
const STORE_ACCOUNT_OTHER: &str = "STOREVAL-04";
const STORE_FORMAT_OTHER: &str = "STOREVAL-05";
/// A warning, not a refusal: members this Meep does not know (N1f; D152, XDL11).
const STORE_UNKNOWN_MEMBERS: &str = "STOREVAL-06";

/// `data/store.json`, read and checked (WDP-7c N1, DL21). Its one definition is meep-core's, which the
/// restore's import port carries to prepare (directive 7c2b Q1).
pub use meep_core::restore::StoreData;

/// What `check_archive` found wrong with an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fault {
    /// The archive is damaged or incomplete: no readable manifest, a missing or unlisted entry, a
    /// size or SHA-256 that does not match, an empty read-me, data a fragment cannot count, or a
    /// file that is not in the shape and order Meep writes.
    Damaged,
    /// The format, or one of the fragments, has a greater major version (FR-039), or a newer Meep added to a
    /// rescue backup's old history (`rescue_check`).
    TooNew,
    /// A whole archive, but not in the shape and order Meep writes: another program saved it again. A
    /// restore names it with the unreadable outcome, whose text says to restore the original (D185).
    Foreign,
    /// The source itself failed while it was read, for example a removed drive (D170 B3 a): nothing read
    /// from it is used. The kind is content-free, for the writer's `Cause`.
    Unreadable(io::ErrorKind),
}

/// One fragment the manifest lists, in manifest order.
pub(crate) enum Entry {
    /// A fragment this Meep knows, its data read, counted and handed to the visitor.
    Known { id: String },
    /// A fragment this Meep does not know, named by its id (FR-019); its data was read and checked,
    /// and kept nowhere.
    Unknown(String),
}

/// What receives each known fragment's data during the check (the streaming design, 4.1 step 7; the
/// Strategy pattern): the restore preview validates it, and prepare (7c2b) will apply it to staging. The
/// data comes only after its entry's size, SHA-256 and record count are the manifest's, and the visitor
/// owns it from there, so the check holds no fragment's data past this call.
///
/// The old history is the one exception: it may be as large as a data file, so it is handed on as it is read, and
/// whoever keeps it must be able to drop it all when the check fails.
pub(crate) trait ArchiveVisitor {
    fn fragment(&mut self, fragment: &dyn BackupFragment, data: Value);

    fn old_history(&mut self, manifest: &Manifest, part: history_check::Part);
}

/// The writer's visitor: it keeps nothing, because the writer checks the archive, not the fragments' own
/// rules.
struct Discard;

impl ArchiveVisitor for Discard {
    fn fragment(&mut self, _: &dyn BackupFragment, _: Value) {}
    fn old_history(&mut self, _: &Manifest, _: history_check::Part) {}
}

/// A checked archive: its manifest, each fragment it lists, known or not, in manifest order, its
/// store data (WDP-7c N1), and the SHA-256 of the whole file, taken in the same read (R6 as restated).
pub(crate) struct Checked {
    pub(crate) manifest: Manifest,
    pub(crate) entries: Vec<Entry>,
    /// `data/store.json` when it passes N1a to N1e, otherwise every problem found in it
    /// (`STOREVAL-01` to `STOREVAL-05`), which a restore lists (FR-017).
    pub(crate) store: Result<StoreData, Vec<Problem>>,
    /// The store data's members this Meep does not know, as one named warning (`STOREVAL-06`, N1f);
    /// empty when there are none.
    pub(crate) warnings: Vec<Problem>,
    /// What a rescue backup holds and what it does not, checked; `None` for an owner backup.
    pub(crate) rescue: Option<RescueReport>,
    /// A newer Meep added an entry, or a member of the manifest, that this one does not know and a restore leaves
    /// out.
    pub(crate) unknown_parts: bool,
    /// The SHA-256 of the whole file, in `layout`'s hex form.
    pub(crate) file_sha256: String,
}

/// Verify the file at `path`, read from disk as a stream, never whole (the streaming design, 4.1 step 8). One open
/// handle decides, and only a regular file that still has the name afterwards passes, never a link
/// (`named_file`).
pub fn verify_file(path: &Path, fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    check_file(path, fragments, |_| true).map_err(NotVerified::failed)
}

/// Why a file does not pass as the backup it should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotVerified {
    /// This is known: the file is not whole, or something else or nothing has its name.
    Refused(Cause),
    /// Nothing is known against the file: it could not be opened or read, or it cannot be told what has its name.
    Unconfirmed(Cause),
}

impl NotVerified {
    pub(crate) fn cause(self) -> Cause {
        match self {
            NotVerified::Refused(cause) | NotVerified::Unconfirmed(cause) => cause,
        }
    }

    /// Either way, a file that is not a backup.
    fn failed(self) -> Error {
        Error::BackupFailed {
            cause: self.cause(),
        }
    }
}

/// `verify_file` of a file whose manifest is `wanted`, saying whether what stopped it is known to be wrong with
/// the file.
pub(crate) fn check_file(
    path: &Path,
    fragments: &[&dyn BackupFragment],
    wanted: impl FnOnce(&Manifest) -> bool,
) -> Result<Manifest, NotVerified> {
    check_open(opened(path)?, fragments, wanted, |file, _| {
        named_file::is_still_at(file, path)
    })
}

/// `check_file` of the finished file of a rescue backup, which has to hold what `built` does. A folder synchroniser
/// may have marked it since it was written (`named_file`). It then counts only when every byte is the one that was
/// written (owner decision of 2026-12-31) and its attributes, before the first read and after the last, did not say
/// that content is elsewhere. The SHA-256 is of exactly as many bytes as the file is long, so an equal one is also
/// the same size.
pub(crate) fn check_finished_rescue(
    path: &Path,
    fragments: &[&dyn BackupFragment],
    built: &Built,
) -> Result<(), NotVerified> {
    let file = opened(path)?;
    let all_here = named_file::is_all_here(&file);
    let same_manifest = |found: &Manifest| *found == built.manifest;
    check_open(file, fragments, same_manifest, |file, sha256| {
        let same_bytes = sha256.is_some_and(|read| read == layout::sha256_hex(&built.bytes));
        if all_here && same_bytes {
            named_file::is_still_at_marked(file, path)
        } else {
            named_file::is_still_at(file, path)
        }
    })
    .map(|_| ())
}

fn opened(path: &Path) -> Result<File, NotVerified> {
    named_file::open(path).map_err(|e| {
        let cause = Cause::Io(e.kind());
        if named_file::names_no_file(path) {
            NotVerified::Refused(cause)
        } else {
            NotVerified::Unconfirmed(cause)
        }
    })
}

/// `check_file` once the file is open. The manifest is compared before `still` counts, so another content is
/// known to be wrong even when it cannot be told what has the name. `still` is given the SHA-256 of the whole file
/// when it is the wanted one.
fn check_open<S: ArchiveSource>(
    mut source: S,
    fragments: &[&dyn BackupFragment],
    wanted: impl FnOnce(&Manifest) -> bool,
    still: impl FnOnce(&S, Option<&str>) -> io::Result<bool>,
) -> Result<Manifest, NotVerified> {
    let read = verify_source(&mut source, fragments).and_then(|whole| {
        if wanted(&whole.manifest) {
            Ok(whole)
        } else {
            Err(NotVerified::Refused(Cause::None))
        }
    });
    let sha256 = read.as_ref().ok().map(|whole| whole.sha256.as_str());
    let still = still(&source, sha256);
    judge(read, still).map(|whole| whole.manifest)
}

/// The answer from what was read and, asked afterwards, whether the name still means that file.
fn judge<T>(read: Result<T, NotVerified>, still: io::Result<bool>) -> Result<T, NotVerified> {
    match (read, still) {
        (Ok(whole), Ok(true)) => Ok(whole),
        (Ok(_), Ok(false)) => Err(NotVerified::Refused(Cause::None)),
        (Ok(_), Err(e)) => Err(NotVerified::Unconfirmed(Cause::Io(e.kind()))),
        // It could not be read, but it is not at the name any more either.
        (Err(NotVerified::Unconfirmed(cause)), Ok(false)) => Err(NotVerified::Refused(cause)),
        (Err(e), _) => Err(e),
    }
}

/// Verify an archive held in memory, as `verify_file` does a file (tests).
pub fn verify_bytes(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Manifest, Error> {
    verify_source(&mut Cursor::new(bytes), fragments)
        .map(|whole| whole.manifest)
        .map_err(NotVerified::failed)
}

/// An archive that passed as the writer must see it.
#[derive(Debug)]
struct Whole {
    manifest: Manifest,
    /// The SHA-256 of the whole file, in `layout`'s hex form.
    sha256: String,
}

/// Check an archive the writer made, as the writer must see it: any fault, an unknown fragment
/// included, refuses it (D91-B keeps `BackupDamaged` for a restore), but a source that failed leaves it
/// unconfirmed, with the kind of that failure as its cause. Store data that a restore would refuse or warn
/// about refuses it too, so a writer bug that wrote a bad `data/store.json` never makes a backup (WDP-7c N1).
fn verify_source(
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
) -> Result<Whole, NotVerified> {
    let refused = NotVerified::Refused(Cause::None);
    let checked = check_archive(source, fragments, &mut Discard).map_err(|fault| match fault {
        Fault::Unreadable(kind) => NotVerified::Unconfirmed(Cause::Io(kind)),
        Fault::Damaged | Fault::TooNew | Fault::Foreign => refused,
    })?;
    if checked
        .entries
        .iter()
        .any(|e| matches!(e, Entry::Unknown(_)))
    {
        return Err(refused);
    }
    if checked.store.is_err() || !checked.warnings.is_empty() {
        return Err(refused);
    }
    Ok(Whole {
        manifest: checked.manifest,
        sha256: checked.file_sha256,
    })
}

/// The one archive check (T091, T097):
/// - its length is within D159's total plus D168's archive overhead, and its end record within D168's entry
///   count, before the ZIP reader opens it (`entry::open`);
/// - its manifest reads (`read_zip_manifest`), with no newer format, and no known fragment has a newer
///   major version (`check_fragment_versions`);
/// - every entry the manifest lists is there, once; no entry is unlisted, except `manifest.json` itself;
/// - `READ-ME-FIRST.txt` is listed and not empty, and a rescue backup lists its old history (FR-031);
/// - each fragment is listed once in `features`, and every fragment data file (`data/<id>.json`, other than the
///   store's own `data/store.json`) belongs to a listed fragment, so no data is carried that nothing checks;
/// - then every entry is read once, in file order, with the recorded size and SHA-256 (`read_in_order`); each
///   known fragment's data reads as JSON and, counted the fragment's own way, holds the manifest's record
///   count, and goes to `visitor`;
/// - `data/store.json` is checked against Meep's own store data and the manifest (`check_store_data`, WDP-7c N1);
/// - a rescue backup holds each record once, and its reasons, records and old history agree, and the old history an
///   owner backup carries is one that Meep writes there (`rescue_check`);
/// - the file is read to its end and its SHA-256 recorded.
///
/// A fragment the manifest lists that no given fragment knows is returned as `Entry::Unknown`, in
/// its manifest place, not as a fault, so a restore can name it (FR-019). The id `store` is the
/// store data's, never a fragment's, so a fragment listed as `store` is unknown too (N3). Store
/// data that fails N1 is a named problem, not a fault, so a restore lists it (FR-017).
///
/// Sizes are claims made by the archive, so nothing is allocated on them (D159, D168, `entry`): every entry and
/// the total are within `Limits::D159` before anything is read, and each read stops one byte past its size.
pub(crate) fn check_archive(
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    visitor: &mut dyn ArchiveVisitor,
) -> Result<Checked, Fault> {
    check_archive_within(source, fragments, &Limits::D159, visitor)
}

/// `check_archive` under `limits`; tests use small ones, so each limit can be shown to decide on its own.
pub(crate) fn check_archive_within(
    source: &mut dyn ArchiveSource,
    fragments: &[&dyn BackupFragment],
    limits: &Limits,
    visitor: &mut dyn ArchiveVisitor,
) -> Result<Checked, Fault> {
    let watch = Watch::default();
    let checked = check_watched(source, &watch, fragments, limits, visitor);
    // Condition b: once the source itself has failed, nothing read from it is used, whatever the ZIP
    // reader made of the failure.
    match watch.failed() {
        Some(kind) => Err(Fault::Unreadable(kind)),
        None => checked,
    }
}

fn check_watched(
    source: &mut dyn ArchiveSource,
    watch: &Watch,
    fragments: &[&dyn BackupFragment],
    limits: &Limits,
    visitor: &mut dyn ArchiveVisitor,
) -> Result<Checked, Fault> {
    let len = source.byte_len().map_err(|e| Fault::Unreadable(e.kind()))?;
    // D168, before a byte is read: the file's length bounds its central directory.
    if len > limits.total.saturating_add(limits.envelope) {
        return Err(Fault::Damaged);
    }
    let mut zip =
        entry::open(Watched::new(source, watch), len, limits).map_err(|refusal| match refusal {
            Refusal::Damaged => Fault::Damaged,
            Refusal::Foreign => Fault::Foreign,
        })?;
    let ZipManifest {
        manifest,
        unknown_members,
        drained: manifest_read,
    } = read_zip_manifest(&mut zip, limits).map_err(fault)?;
    check_fragment_versions(&manifest, fragments).map_err(fault)?;
    plan(&zip, &manifest, manifest_read.size, limits)?;
    watch.start_digest();
    let read = read_in_order(
        &mut zip,
        &manifest,
        &manifest_read,
        fragments,
        limits,
        visitor,
    )?;
    let file_sha256 = match zip.into_inner().file_sha256(len) {
        Ok(WholeFile::Sha256(sha256)) => sha256,
        Ok(WholeFile::OutOfOrder) => return Err(Fault::Foreign),
        Ok(WholeFile::WrongLength) | Err(_) => return Err(Fault::Damaged),
    };
    let entries = entries(&manifest, fragments, &read.visited)?;
    let rescue = match (read.rescue, &read.history) {
        (Some(_), None) => return Err(Fault::Damaged),
        (Some(found), Some(history)) => Some(found.report(&manifest, &entries, history)?),
        (None, history) => {
            rescue_check::carried(&manifest, history.as_ref())?;
            None
        }
    };
    // FR-039: what a newer minor version added is told. In a file of this version it is damage.
    let unknown_parts = unknown_members || lists_an_unknown_path(&manifest);
    if unknown_parts && !is_newer(&manifest) {
        return Err(Fault::Damaged);
    }
    let (store, warnings) = read
        .store
        .unwrap_or_else(|| check_store_data(None, &manifest));
    Ok(Checked {
        manifest,
        entries,
        store,
        warnings,
        rescue,
        unknown_parts,
        file_sha256,
    })
}

/// Whether the manifest lists an entry that a backup of its features does not have.
fn lists_an_unknown_path(manifest: &Manifest) -> bool {
    let mut known: BTreeSet<String> = layout::FIXED_ENTRIES.map(str::to_string).into();
    for feature in &manifest.features {
        known.insert(layout::data_path(&feature.fragment_id));
        known.insert(layout::schema_path(&feature.fragment_id));
    }
    manifest.files.iter().any(|f| !known.contains(&f.path))
}

/// A restore's reading of a manifest error: a newer major version, or damage.
fn fault(e: Error) -> Fault {
    match e {
        Error::BackupTooNew => Fault::TooNew,
        _ => Fault::Damaged,
    }
}

/// The checks that need only the manifest and the ZIP's own directory, made before any entry is read (the
/// streaming design, 4.1 step 4).
fn plan(
    zip: &Zip<'_>,
    manifest: &Manifest,
    manifest_size: u64,
    limits: &Limits,
) -> Result<(), Fault> {
    let listed: BTreeSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    if listed.len() != manifest.files.len() {
        return Err(Fault::Damaged);
    }
    let mut folders = false;
    for index in 0..zip.len() {
        let entry = zip.by_index_data(index).map_err(|_| Fault::Damaged)?;
        let name = entry.name().map_err(|_| Fault::Damaged)?;
        if name == layout::MANIFEST || listed.contains(name.as_ref()) {
            continue;
        }
        // D185: an empty folder entry, which Meep never writes, is another program's re-zip; any other
        // unlisted entry is damage.
        if name.ends_with('/') && entry.size() == 0 {
            folders = true;
        } else {
            return Err(Fault::Damaged);
        }
    }
    if folders {
        return Err(Fault::Foreign);
    }
    if listed.iter().any(|path| zip.index_for_name(path).is_none()) {
        return Err(Fault::Damaged);
    }
    // D159: the declared sizes together, the manifest's included, fit the total before anything is read.
    if !entry::within_total(
        manifest
            .files
            .iter()
            .map(|f| f.size)
            .chain(std::iter::once(manifest_size)),
        limits,
    ) {
        return Err(Fault::Damaged);
    }
    if !listed.contains(layout::README) {
        return Err(Fault::Damaged);
    }
    // A rescue backup always carries the old history, however little of it could be read (FR-031).
    if manifest.kind == BackupKind::RescueBackup && !listed.contains(layout::HISTORY) {
        return Err(Fault::Damaged);
    }
    // A repeated fragment would be read and checked again for each listing, and a data file with no fragment
    // listed would be carried but never checked (review of #139).
    let mut ids = BTreeSet::new();
    for feature in &manifest.features {
        if !ids.insert(feature.fragment_id.as_str()) {
            return Err(Fault::Damaged);
        }
    }
    for path in &listed {
        if let Some(id) = layout::data_id(path)
            && id != STORE_DATA
            && !ids.contains(id)
        {
            return Err(Fault::Damaged);
        }
    }
    Ok(())
}

/// The store data checked: the store data or every problem found in it, and its warnings (WDP-7c N1).
type StoreChecked = (Result<StoreData, Vec<Problem>>, Vec<Problem>);

/// What the one in-order read found beyond each entry's own checks.
struct InOrder {
    /// `data/store.json`, checked as soon as its size and SHA-256 passed, so only the typed result and its
    /// warnings are kept, never its JSON (Codex P2 on #155); `None` when it is not listed.
    store: Option<StoreChecked>,
    /// The known fragments whose data was read, checked and handed to the visitor.
    visited: BTreeSet<String>,
    /// The one history file this Meep knows, `layout::HISTORY`.
    history: Option<HistoryFile>,
    /// What only a rescue backup is checked for; `None` for an owner backup.
    rescue: Option<RescueFound>,
}

/// What the read of a rescue backup found, for its report.
#[derive(Default)]
struct RescueFound {
    /// The records of the features this Meep knows.
    ids: BTreeSet<RecordId>,
}

impl RescueFound {
    /// Add the ids of one feature's `data`; `None` when they do not read or one is there already, in this
    /// feature or another.
    fn hold(&mut self, fragment: &dyn BackupFragment, data: &Value) -> Option<()> {
        let ids = fragment.record_ids(data)?;
        ids.into_iter().all(|id| self.ids.insert(id)).then_some(())
    }

    fn report(
        self,
        manifest: &Manifest,
        entries: &[Entry],
        history: &HistoryFile,
    ) -> Result<RescueReport, Fault> {
        let held = HeldRecords {
            ids: self.ids,
            complete: entries.iter().all(|e| matches!(e, Entry::Known { .. })),
        };
        rescue_check::report(manifest, &held, history)
    }
}

/// What an entry is, for reading it.
enum Kind<'f> {
    ReadMe,
    Manifest,
    /// The store data, checked against this manifest (WDP-7c N1).
    Store(&'f Manifest),
    /// A known fragment's data, and its listing.
    Fragment(&'f dyn BackupFragment, &'f Feature),
    /// The old, unverified history (FR-031).
    History(&'f Manifest),
    /// A schema, or a fragment's data this Meep does not know: read, checked and kept nowhere.
    Other,
}

fn kind_of<'f>(
    path: &str,
    manifest: &'f Manifest,
    fragments: &'f [&'f dyn BackupFragment],
) -> Kind<'f> {
    match path {
        layout::README => Kind::ReadMe,
        layout::MANIFEST => Kind::Manifest,
        STORE_DATA_PATH => Kind::Store(manifest),
        layout::HISTORY => Kind::History(manifest),
        _ => {
            let known = layout::data_id(path).and_then(|id| {
                let feature = manifest.features.iter().find(|f| f.fragment_id == id)?;
                let fragment = fragments.iter().find(|f| f.fragment_id() == id)?;
                Some(Kind::Fragment(*fragment, feature))
            });
            known.unwrap_or(Kind::Other)
        }
    }
}

/// Every entry, once, in the ZIP directory's order, which must be file order (the streaming design, 4.1
/// step 5): each through an `EntryReader`, checked against the manifest before what was parsed from it is
/// used, but for the old history (`ArchiveVisitor`). The manifest, read once to plan, is read again in its place and
/// must give the same bytes.
fn read_in_order(
    zip: &mut Zip<'_>,
    manifest: &Manifest,
    manifest_read: &Drained,
    fragments: &[&dyn BackupFragment],
    limits: &Limits,
    visitor: &mut dyn ArchiveVisitor,
) -> Result<InOrder, Fault> {
    let listed: BTreeMap<&str, &FileEntry> = manifest
        .files
        .iter()
        .map(|f| (f.path.as_str(), f))
        .collect();
    let mut found = InOrder {
        store: None,
        visited: BTreeSet::new(),
        history: None,
        rescue: (manifest.kind == BackupKind::RescueBackup).then(RescueFound::default),
    };
    for index in 0..zip.len() {
        let path = match zip.name_for_index(index) {
            Some(Ok(name)) => name.into_owned(),
            _ => return Err(Fault::Damaged),
        };
        let kind = kind_of(&path, manifest, fragments);
        let (size, sha256) = match kind {
            Kind::Manifest => (manifest_read.size, manifest_read.sha256.as_str()),
            _ => {
                let file = listed.get(path.as_str()).ok_or(Fault::Damaged)?;
                (file.size, file.sha256.as_str())
            }
        };
        let reader = entry::open_listed(zip, index, &path, size, limits).ok_or(Fault::Damaged)?;
        read_entry(kind, reader, size, sha256, &mut found, visitor)?;
    }
    Ok(found)
}

/// One entry, read through `reader` and checked against its `size` and `sha256`; what it holds is used only
/// after that, but for the old history (`ArchiveVisitor`).
fn read_entry(
    kind: Kind<'_>,
    mut reader: EntryReader<impl Read>,
    size: u64,
    sha256: &str,
    found: &mut InOrder,
    visitor: &mut dyn ArchiveVisitor,
) -> Result<(), Fault> {
    match kind {
        Kind::ReadMe | Kind::Manifest | Kind::Other => {
            let empty_readme = matches!(kind, Kind::ReadMe) && size == 0;
            if empty_readme || !reader.matches(size, sha256) {
                return Err(Fault::Damaged);
            }
        }
        Kind::History(manifest) => {
            let history =
                history_check::read(&mut reader, &mut |part| visitor.old_history(manifest, part));
            if !reader.matches(size, sha256) {
                return Err(Fault::Damaged);
            }
            found.history = Some(history.ok_or(Fault::Damaged)?);
        }
        Kind::Store(manifest) => {
            let parsed = parse(&mut reader).ok();
            if !reader.matches(size, sha256) {
                return Err(Fault::Damaged);
            }
            found.store = Some(check_store_data(Some(parsed), manifest));
        }
        Kind::Fragment(fragment, feature) => {
            let value = parse(&mut reader).map_err(|_| Fault::Damaged)?;
            if !reader.matches(size, sha256) {
                return Err(Fault::Damaged);
            }
            if fragment.record_count(&value) != Some(feature.record_count) {
                return Err(Fault::Damaged);
            }
            if let Some(rescue) = &mut found.rescue {
                rescue.hold(fragment, &value).ok_or(Fault::Damaged)?;
            }
            found.visited.insert(feature.fragment_id.clone());
            visitor.fragment(fragment, value);
        }
    }
    Ok(())
}

/// A JSON value parsed from `reader` to the end of its input (`from_reader`, which consumes the rest and
/// refuses anything but whitespace after the value: serde_json 1.0.157 `de.rs` lines 2627 to 2637). Buffered,
/// because serde_json reads a reader one byte at a time.
fn parse(reader: &mut impl Read) -> serde_json::Result<Value> {
    serde_json::from_reader(io::BufReader::new(reader))
}

/// Each fragment the manifest lists, in manifest order: known, when its data was read and checked, or
/// unknown. A known fragment whose data was not read as its own is damage (a fragment given as `store`,
/// whose data path is the store data's, included).
fn entries(
    manifest: &Manifest,
    fragments: &[&dyn BackupFragment],
    visited: &BTreeSet<String>,
) -> Result<Vec<Entry>, Fault> {
    let mut entries = Vec::new();
    for feature in &manifest.features {
        if !fragments
            .iter()
            .any(|f| f.fragment_id() == feature.fragment_id)
        {
            entries.push(Entry::Unknown(feature.fragment_id.clone()));
            continue;
        }
        if !visited.contains(&feature.fragment_id) {
            return Err(Fault::Damaged);
        }
        entries.push(Entry::Known {
            id: feature.fragment_id.clone(),
        });
    }
    Ok(entries)
}

/// WDP-7c N1 (DL21): `data/store.json` as parsed, `None` when the manifest does not list it and `Some(None)`
/// when it does not parse as JSON, checked against
/// Meep's own `StoreData` (the archive's schema is input, never the authority) and the manifest:
/// - N1a, `STOREVAL-01`: it is listed (an entry listed but missing is already damage);
/// - N1b, `STOREVAL-02`: it reads as a JSON object holding `account_id` and `format_version` as text;
/// - N1c, `STOREVAL-03`: `account_id` is an account id;
/// - N1d, `STOREVAL-04`: it is the manifest's account;
/// - N1e, `STOREVAL-05`: `format_version` reads and is the manifest's;
/// - N1f, `STOREVAL-06`: any other member is a warning naming them all, never dropped silently (D152,
///   XDL11). Unlike the manifest's (FR-039), these members may hold owner data.
fn check_store_data(parsed: Option<Option<Value>>, manifest: &Manifest) -> StoreChecked {
    let Some(parsed) = parsed else {
        return (
            Err(vec![problem(STORE_MISSING, STORE_DATA_PATH)]),
            Vec::new(),
        );
    };
    match parsed {
        Some(Value::Object(members)) => (store_data(&members, manifest), unknown_members(&members)),
        _ => (Err(vec![problem(STORE_SHAPE, STORE_DATA_PATH)]), Vec::new()),
    }
}

/// N1b to N1e on the store data's members: the store data, or every problem found.
fn store_data(
    members: &Map<String, Value>,
    manifest: &Manifest,
) -> Result<StoreData, Vec<Problem>> {
    let text = |name: &str| members.get(name).and_then(Value::as_str);
    let (Some(account), Some(format)) = (text("account_id"), text("format_version")) else {
        return Err(vec![problem(STORE_SHAPE, STORE_DATA_PATH)]);
    };
    let account_id = account.parse::<AccountId>().ok();
    let same_account =
        account_id.filter(|id| manifest.account_id.parse::<AccountId>().ok() == Some(*id));
    let same_format = FormatVersion::parse(format)
        .filter(|v| FormatVersion::parse(&manifest.format_version) == Some(*v));
    if let (Some(account_id), Some(format_version)) = (same_account, same_format) {
        return Ok(StoreData {
            account_id,
            format_version,
        });
    }
    let mut problems = Vec::new();
    if account_id.is_none() {
        problems.push(problem(STORE_ACCOUNT_MALFORMED, "account_id"));
    } else if same_account.is_none() {
        problems.push(problem(STORE_ACCOUNT_OTHER, "account_id"));
    }
    if same_format.is_none() {
        problems.push(problem(STORE_FORMAT_OTHER, "format_version"));
    }
    Err(problems)
}

/// N1f: the store data's members this Meep does not know, as one warning whose location names them
/// in sorted order; empty when there are none. Member names only, never their values.
fn unknown_members(members: &Map<String, Value>) -> Vec<Problem> {
    let mut unknown: Vec<&str> = members
        .keys()
        .map(String::as_str)
        .filter(|name| !STORE_MEMBERS.contains(name))
        .collect();
    unknown.sort_unstable();
    let mut warnings = Vec::new();
    if !unknown.is_empty() {
        warnings.push(problem(STORE_UNKNOWN_MEMBERS, &unknown.join(", ")));
    }
    warnings
}

fn problem(rule_id: &str, location: &str) -> Problem {
    Problem {
        rule_id: rule_id.to_string(),
        location: location.to_string(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! D159 and D168: each limit decides on its own. The limits are set one under a real archive's sizes, so
    //! only the limit named can refuse it (each has a fail-side break). Synthetic values only.
    use super::NotVerified::{Refused, Unconfirmed};
    use super::{
        Discard, Fault, check_archive_within, check_finished_rescue, check_open, judge,
        read_in_order, verify_source,
    };
    use crate::archive::Built;
    use crate::build_archive;
    use crate::entry::{self, Limits, Refusal, central_directory_at};
    use crate::layout::sha256_hex;
    use crate::manifest::{ZipManifest, read_archive_manifest, read_zip_manifest};
    use crate::size::Fullness;
    use crate::source::{ArchiveSource, Watch, Watched};
    use meep_core::address::Address;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::errors::Cause;
    use meep_core::fragment::BackupFragment;
    use meep_core::ports::{ChangeLog, Provenance, RecordStore};
    use meep_core::testing::{FakeStore, SampleFragment};
    use std::io::{self, Read, Seek, SeekFrom};
    use std::sync::Arc;

    /// A drive that was removed: its length fails, or every read does.
    struct Removed {
        len: Option<u64>,
    }

    impl Read for Removed {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::NotConnected.into())
        }
    }

    impl Seek for Removed {
        fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
            Ok(0)
        }
    }

    impl ArchiveSource for Removed {
        fn byte_len(&self) -> io::Result<u64> {
            self.len.ok_or(io::ErrorKind::NotConnected.into())
        }
    }

    /// Break: a source that failed taken for a file with a fault. One read to its end with a fault is refused.
    #[test]
    fn a_source_that_failed_leaves_the_file_unconfirmed_and_a_fault_refuses_it() {
        for len in [None, Some(4096)] {
            let read = verify_source(&mut Removed { len }, &[]).unwrap_err();
            let cause = Cause::Io(io::ErrorKind::NotConnected);
            assert_eq!(read, Unconfirmed(cause), "{len:?}");
        }
        let read = verify_source(&mut io::Cursor::new(vec![0u8; 4096]), &[]).unwrap_err();
        assert_eq!(read, Refused(Cause::None));
    }

    /// Every way two looks at a file end, one break each: what is known decides over what could not be told.
    #[test]
    fn what_is_known_decides_over_what_could_not_be_told() {
        let (gone, denied) = (
            Cause::Io(io::ErrorKind::NotConnected),
            Cause::Io(io::ErrorKind::PermissionDenied),
        );
        let no_answer = || -> io::Result<bool> { Err(io::ErrorKind::PermissionDenied.into()) };
        assert_eq!(judge(Ok(1), Ok(true)), Ok(1));
        assert_eq!(judge(Ok(1), Ok(false)), Err(Refused(Cause::None)));
        assert_eq!(judge(Ok(1), no_answer()), Err(Unconfirmed(denied)));
        let unread = || Err::<u8, _>(Unconfirmed(gone));
        assert_eq!(judge(unread(), Ok(true)), unread());
        assert_eq!(judge(unread(), Ok(false)), Err(Refused(gone)));
        assert_eq!(judge(unread(), no_answer()), unread());
        let damaged = || Err::<u8, _>(Refused(Cause::None));
        assert_eq!(judge(damaged(), Ok(true)), damaged());
        assert_eq!(judge(damaged(), Ok(false)), damaged());
        assert_eq!(judge(damaged(), no_answer()), damaged());
    }

    /// Break: the manifest compared only after the name was looked at, so a whole file of another content, at a name
    /// that cannot be told, is one that "may still be" the backup.
    #[test]
    fn another_content_is_known_to_be_wrong_whatever_the_name_says() {
        let (bytes, fragments) = archive();
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        let check = |same: bool, still: fn() -> io::Result<bool>| {
            let source = io::Cursor::new(bytes.as_slice());
            check_open(source, &refs, |_| same, |_, _| still()).map(|_| ())
        };
        let no_answer = || -> io::Result<bool> { Err(io::ErrorKind::PermissionDenied.into()) };
        let denied = Cause::Io(io::ErrorKind::PermissionDenied);
        assert_eq!(check(true, || Ok(true)), Ok(()));
        assert_eq!(check(true, no_answer), Err(Unconfirmed(denied)));
        assert_eq!(check(false, || Ok(true)), Err(Refused(Cause::None)));
        assert_eq!(check(false, no_answer), Err(Refused(Cause::None)));
    }

    /// The file of `archive`, and what it was written from with one byte more: the manifest is the same, the bytes
    /// are not.
    fn file_and_other_bytes() -> (tempfile::TempDir, Built, [SampleFragment; 2]) {
        let (bytes, fragments) = archive();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("backup.zip"), &bytes).unwrap();
        let mut built = Built {
            manifest: read_archive_manifest(&bytes).unwrap(),
            fullness: Fullness::Roomy,
            bytes,
        };
        built.bytes.push(0);
        (dir, built, fragments)
    }

    /// Break: a finished rescue file without a mark held to more than its manifest, as no file was before.
    #[test]
    fn a_finished_file_without_a_mark_passes_by_its_manifest() {
        let (dir, built, fragments) = file_and_other_bytes();
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        let path = dir.path().join("backup.zip");
        assert_eq!(check_finished_rescue(&path, &refs, &built), Ok(()));
    }

    /// Break: a marked file believed for its manifest alone, which says nothing about the bytes around the parts.
    #[cfg(windows)]
    #[test]
    fn a_marked_file_has_to_hold_every_byte_that_was_written() {
        use crate::named_file::marks;
        let (dir, mut built, fragments) = file_and_other_bytes();
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        let path = dir.path().join("backup.zip");
        let marked = |built: &Built| {
            marks::at_next_looks(&[marks::REPARSE_POINT; 2]);
            let result = check_finished_rescue(&path, &refs, built);
            assert_eq!(marks::not_found(), 0);
            result
        };
        let unsupported = Cause::Io(io::ErrorKind::Unsupported);
        assert_eq!(marked(&built), Err(Unconfirmed(unsupported)));
        built.bytes.pop();
        assert_eq!(marked(&built), Ok(()));
    }

    fn archive() -> (Vec<u8>, [SampleFragment; 2]) {
        let clock = Arc::new(FixedClock::new(
            parse_rfc3339("2026-11-22T08:00:00Z").unwrap(),
        ));
        let store = FakeStore::new(clock);
        for address in [
            "Alpha.Meep.Sample.Notes.Item",
            "Alpha.Meep.Sample.Tasks.Item",
        ] {
            store
                .register_address(Address::parse(address).unwrap())
                .unwrap();
        }
        store
            .save(
                "Alpha.Meep.Sample.Notes.Item",
                b"synthetic note".to_vec(),
                Provenance::Entered,
                vec![],
            )
            .unwrap();
        let fragments = [SampleFragment::notes(), SampleFragment::tasks()];
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        let bytes = build_archive(&store.snapshot(), &refs, "Synthetic read-me.\n").unwrap();
        (bytes, fragments)
    }

    /// The archive's sizes: the read-me, the largest data file, the manifest, and the total.
    fn sizes(bytes: &[u8]) -> (u64, u64, u64, u64) {
        let manifest = read_archive_manifest(bytes).unwrap();
        let file = |pred: &dyn Fn(&str) -> bool| {
            manifest
                .files
                .iter()
                .filter(|f| pred(&f.path))
                .map(|f| f.size)
                .max()
                .unwrap()
        };
        let readme = file(&|p| p == "READ-ME-FIRST.txt");
        let data = file(&|p| p.starts_with("data/"));
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let manifest_size = zip.by_name("manifest.json").unwrap().size();
        let total = manifest.files.iter().map(|f| f.size).sum::<u64>() + manifest_size;
        (readme, data, manifest_size, total)
    }

    /// The archive's entry count.
    fn entries(bytes: &[u8]) -> u64 {
        zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .unwrap()
            .len() as u64
    }

    fn check(bytes: &[u8], fragments: &[SampleFragment; 2], limits: &Limits) -> Result<(), Fault> {
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        check_archive_within(
            &mut std::io::Cursor::new(bytes),
            &refs,
            limits,
            &mut Discard,
        )
        .map(|_| ())
    }

    /// Exact sizes as limits pass: every limit is "at most", not "below".
    #[test]
    fn an_archive_exactly_at_every_limit_passes() {
        let (bytes, fragments) = archive();
        let (readme, data, manifest, total) = sizes(&bytes);
        // The file is deflated, so shorter than its entries' total: no archive overhead is needed. The length
        // limit is shown on its own by `a_file_larger_than_the_total_and_envelope_is_refused_before_opening`.
        assert!((bytes.len() as u64) < total);
        let exact = Limits {
            readme,
            schema: Limits::D159.schema,
            manifest,
            data,
            total,
            envelope: 0,
            entries: entries(&bytes),
        };
        assert_eq!(check(&bytes, &fragments, &exact), Ok(()));
        assert_eq!(check(&bytes, &fragments, &Limits::D159), Ok(()));
    }

    /// D159 (break: the per-entry limit removed): a read-me one byte over its limit is refused.
    #[test]
    fn a_readme_over_its_limit_is_refused() {
        let (bytes, fragments) = archive();
        let (readme, ..) = sizes(&bytes);
        let limits = Limits {
            readme: readme - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D159 (break: the per-entry limit removed): a data file one byte over its limit is refused.
    #[test]
    fn a_data_file_over_its_limit_is_refused() {
        let (bytes, fragments) = archive();
        let (_, data, ..) = sizes(&bytes);
        let limits = Limits {
            data: data - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D159 (break: the manifest's limit removed): a manifest one byte over its limit is refused.
    #[test]
    fn a_manifest_over_its_limit_is_refused() {
        let (bytes, fragments) = archive();
        let (_, _, manifest, _) = sizes(&bytes);
        let limits = Limits {
            manifest: manifest - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D159 (break: the total not checked): every entry within its own limit, but together one byte over the
    /// total, is refused before anything is read.
    #[test]
    fn entries_together_over_the_total_are_refused() {
        let (bytes, fragments) = archive();
        let (.., total) = sizes(&bytes);
        let limits = Limits {
            total: total - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D168 (break: the entry count not checked): an archive with one entry more than the limit is refused.
    #[test]
    fn more_entries_than_the_limit_are_refused() {
        let (bytes, fragments) = archive();
        let limits = Limits {
            entries: entries(&bytes) - 1,
            ..Limits::D159
        };
        assert_eq!(check(&bytes, &fragments, &limits), Err(Fault::Damaged));
    }

    /// D168 and D185, `entry::open` (one break per clause): the end record is read only in the shape Meep's
    /// writer makes, which pins the ZIP reader to it; each field changed alone is refused, as damage when it is
    /// no end record or claims too many entries, and as another program's ZIP when it is a whole record of
    /// another shape.
    #[test]
    fn the_end_record_is_refused_unless_it_is_meeps_own_shape() {
        let (bytes, _) = archive();
        let end_at = bytes.len() - 22;
        let good: [u8; 22] = bytes[end_at..].try_into().unwrap();
        let at = end_at as u64;
        assert!(central_directory_at(&good, at, &Limits::D159).is_ok());
        let changed = |offset: usize, value: u8| {
            let mut record = good;
            record[offset] = value;
            record
        };
        // The signature and the count on this disk: damage. The disk, the directory's disk, the comment's
        // length and the directory's size (so it no longer ends where the record starts): another shape.
        let cases = [
            (3, 0x07, Refusal::Damaged),
            (8, good[8] ^ 1, Refusal::Damaged),
            (4, 1, Refusal::Foreign),
            (6, 1, Refusal::Foreign),
            (20, 1, Refusal::Foreign),
            (12, good[12] ^ 1, Refusal::Foreign),
        ];
        for (offset, value, refusal) in cases {
            assert_eq!(
                central_directory_at(&changed(offset, value), at, &Limits::D159),
                Err(refusal),
                "byte {offset}"
            );
        }
        let fewer = Limits {
            entries: entries(&bytes) - 1,
            ..Limits::D159
        };
        assert_eq!(
            central_directory_at(&good, at, &fewer),
            Err(Refusal::Damaged),
            "the count"
        );
    }

    /// R6 as restated (break: the manifest's second read not compared with its first): the manifest, read once
    /// to plan, is read again in its place in file order, and must give the bytes the plan was made from.
    #[test]
    fn the_manifest_read_again_must_give_the_same_bytes() {
        let (bytes, fragments) = archive();
        let refs: [&dyn BackupFragment; 2] = [&fragments[0], &fragments[1]];
        let read_with = |planned_sha256: Option<String>| {
            let watch = Watch::default();
            let mut source = std::io::Cursor::new(&bytes[..]);
            let len = bytes.len() as u64;
            let mut zip =
                entry::open(Watched::new(&mut source, &watch), len, &Limits::D159).unwrap();
            let ZipManifest {
                manifest,
                drained: mut read,
                ..
            } = read_zip_manifest(&mut zip, &Limits::D159).unwrap();
            if let Some(other) = planned_sha256 {
                read.sha256 = other;
            }
            watch.start_digest();
            read_in_order(
                &mut zip,
                &manifest,
                &read,
                &refs,
                &Limits::D159,
                &mut Discard,
            )
            .map(|_| ())
        };
        assert_eq!(read_with(None), Ok(()));
        assert_eq!(
            read_with(Some(sha256_hex(b"another manifest"))),
            Err(Fault::Damaged)
        );
    }
}
