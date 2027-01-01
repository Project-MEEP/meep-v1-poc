//! The restore record (WDP-7c Revision 5 section 1, Revision 5.1 V1 to V3, Revision 5.2 D1 and D2;
//! build criterion R5): the ONLY record of a restore's state, kept in the store folder as
//! `store.restore.<N>`, one generation per change. A generation is written ahead of the step it
//! names, and gets its own name only once its content is flushed, so a torn or lost write is never
//! read as a newer state.
//!
//! - **Write** (`write_next`): remove `store.restore.<N>.tmp` by its exact name; write it new and
//!   flush it; `rename_no_replace` it to `store.restore.<N>` (link, flush the folder, remove,
//!   flush the folder: X3); then remove every older generation, and every temporary record file at
//!   or below N, by exact name, and flush the folder (V1).
//! - **Read** (`read_highest`): the highest-numbered generation file decides (D1). A `*.tmp` file is
//!   never a record (R5); numbers are parsed as integers (R5). A torn, tampered or misnamed highest
//!   file, or a name in the record's namespace that is no generation number, is `Unreadable`, never
//!   a fall back to an older generation. A newer format, major or minor, is `TooNew` (N21; TPM
//!   ruling 10: a record is never read with members it does not know).
//! - **Sweep** (`remove_below`): only after the start-up route acts (D2), never on a refusal (M10).
//!
//! The encoding is canonical JSON (RFC 8785, as the change log's details) with a SHA-256 checksum
//! of every other member, so a torn write cannot read as a valid record. Every member is required,
//! and its type and form are checked; the generation is a decimal string, because JSON numbers are
//! not exact past 2^53. The record holds ids, hashes and fixed names only: nothing from a record's
//! content, and nothing personal.

use super::fs::RestoreFs;
use super::observe::{DB_FILE, KEYS_FILE, LOG_FILE};
use crate::keychain::ComputerId;
use data_encoding::HEXLOWER;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::FormatVersion;
use meep_core::ids::StoreId;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};

/// Every generation's file name starts with this; the rest is the generation number.
pub const RECORD_PREFIX: &str = "store.restore.";

/// A record being written, before it has its own name (R5: never read as a record).
pub const TMP_SUFFIX: &str = ".tmp";

/// The record's own format version (N21). Still 1.0 with the log's hash and `verified` (D197): no
/// release has written a record, so there is none without them to read.
pub const RECORD_FORMAT: FormatVersion = FormatVersion::new(1, 0);

/// What the restore is about to do (Revision 5 section 2): each phase is written before its step,
/// and phases only move forward.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Phase {
    /// Before staging is made (P4); holds the new store id and the computer id.
    Prepared,
    /// The staged store is built, verified and closed; holds the staged files' hashes.
    Staged,
    /// Before the old files move aside (C1).
    Swapping,
    /// The commit point: the new store is in place and checked by hash (C2).
    Committed,
    /// Before the first move back of a rollback.
    RollingBack,
    /// Only keychain work is left.
    Done,
}

impl Phase {
    const ALL: [Phase; 6] = [
        Phase::Prepared,
        Phase::Staged,
        Phase::Swapping,
        Phase::Committed,
        Phase::RollingBack,
        Phase::Done,
    ];

    fn name(self) -> &'static str {
        match self {
            Phase::Prepared => "prepared",
            Phase::Staged => "staged",
            Phase::Swapping => "swapping",
            Phase::Committed => "committed",
            Phase::RollingBack => "rolling_back",
            Phase::Done => "done",
        }
    }

    fn parse(text: &str) -> Option<Phase> {
        Phase::ALL.into_iter().find(|p| p.name() == text)
    }
}

/// The SHA-256 of a store's files: `store.db` and `store.keys`, and its write-ahead log only for a
/// damaged store set aside with a log still pending, whose log is part of the owner's data (owner
/// decision D197). A sound store's log is empty before a restore goes on (R3), and its `-shm` is never
/// evidence (V6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hashes {
    pub db: [u8; 32],
    pub keys: [u8; 32],
    pub log: Option<[u8; 32]>,
}

impl Hashes {
    /// Each file of the store these hashes name, by its fixed name, the log last. Every move, proof and
    /// rollback of a store's files goes through this one list, so the log is never treated apart.
    pub fn files(&self) -> Vec<(&'static str, [u8; 32])> {
        [(DB_FILE, self.db), (KEYS_FILE, self.keys)]
            .into_iter()
            .chain(self.log.map(|log| (LOG_FILE, log)))
            .collect()
    }
}

/// The safety copy a Committed record names (owner decisions D160, D161 S2, D197; M13).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SafetyCopy {
    /// `safety/<UTC>`, the UTC as `YYYYMMDDTHHMMSSZ` (directive 7c2b, Q7).
    pub folder: String,
    pub old_store_id: StoreId,
    pub hashes: Hashes,
    /// Whether the copy also opened and passed its checks. One that did not is kept all the same,
    /// byte for byte, and marked (D197).
    pub verified: bool,
}

/// One generation of the record.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RestoreRecord {
    pub generation: u64,
    pub phase: Phase,
    pub old_store_id: StoreId,
    /// Chosen before the first write (N5).
    pub new_store_id: StoreId,
    /// The old store's files, hashed at P2 (V6).
    pub old_files: Hashes,
    /// The staged store's files, set from Staged on.
    pub staged_files: Option<Hashes>,
    /// The id of the computer that wrote the record, read back from its keychain (X4 c).
    pub computer_id: ComputerId,
    pub adopted_by_recovery_key: bool,
    /// Store ids whose keychain entries are still to be deleted; never a kept store's (D161, M14).
    pub keychain_pending: Vec<StoreId>,
    /// Set at Committed (M13).
    pub safety: Option<SafetyCopy>,
}

/// What start-up finds. Read once per start, so the size of `Valid` costs nothing worth a box.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RecordRead {
    None,
    Valid(RestoreRecord),
    Unreadable,
    TooNew,
}

/// The file name of generation `generation`. Joined, not formatted: SEC-05 check 5 allows no
/// formatting macro in this crate outside the one D11 statement (as `RecoveryKey::stored`).
pub fn file_name(generation: u64) -> String {
    [RECORD_PREFIX, &generation.to_string()].concat()
}

/// The file name of generation `generation` while it is written (R5: never read as a record).
pub(crate) fn tmp_name(generation: u64) -> String {
    [RECORD_PREFIX, &generation.to_string(), TMP_SUFFIX].concat()
}

/// What a name in the store folder is to the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Name {
    /// Not in the record's namespace.
    Other,
    /// A generation, by number.
    Generation(u64),
    /// A record being written; never read (R5). Its number, when it has one.
    Temporary(Option<u64>),
    /// In the record's namespace but no number this Meep writes: it cannot be placed above or
    /// below the others, so the record is unreadable (D1, fail closed).
    Unplaceable,
}

fn classify(name: &str) -> Name {
    let Some(rest) = name.strip_prefix(RECORD_PREFIX) else {
        return Name::Other;
    };
    if let Some(number) = rest.strip_suffix(TMP_SUFFIX) {
        return Name::Temporary(generation_number(number));
    }
    match generation_number(rest) {
        Some(n) => Name::Generation(n),
        None => Name::Unplaceable,
    }
}

/// A generation number as this Meep writes it: decimal digits, no leading zero, within u64 (R5:
/// parsed as an integer, so 10 is above 9).
fn generation_number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let no_leading_zero = text == "0" || !text.starts_with('0');
    if digits && no_leading_zero {
        text.parse().ok()
    } else {
        None
    }
}

fn read_failed(e: &io::Error) -> Error {
    Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// A record gets its name by a hard link (X3), so a volume without hard links fails the first record
/// write, before the restore's own probe (X10) runs: the same refusal (7c2b2 finding).
fn link_failed(e: &io::Error) -> Error {
    if meep_durable::links_unsupported(e) {
        return Error::RestoreNoHardLinks;
    }
    write_failed(e)
}

fn write_failed(e: &io::Error) -> Error {
    Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// Why no record could be read: the folder itself, or the record it lists.
pub(crate) enum NotRead {
    Folder(io::Error),
    Record(io::Error),
}

/// The highest generation, as start-up and every restore step read it (D1, R5, N21).
pub fn read_highest(fs: &dyn RestoreFs, dir: &Path) -> Result<RecordRead, Error> {
    find_highest(fs, dir).map_err(|e| match e {
        NotRead::Folder(e) | NotRead::Record(e) => read_failed(&e),
    })
}

/// `read_highest`, which also tells what could not be read (LIST-01).
pub(crate) fn find_highest(fs: &dyn RestoreFs, dir: &Path) -> Result<RecordRead, NotRead> {
    let mut highest: Option<u64> = None;
    for name in fs.list(dir).map_err(NotRead::Folder)? {
        match classify(&name) {
            Name::Other | Name::Temporary(_) => {}
            Name::Unplaceable => return Ok(RecordRead::Unreadable),
            Name::Generation(n) => highest = highest.max(Some(n)),
        }
    }
    let Some(generation) = highest else {
        return Ok(RecordRead::None);
    };
    let bytes = fs
        .read(&dir.join(file_name(generation)))
        .map_err(NotRead::Record)?;
    Ok(decode(&bytes, generation))
}

/// Write `record` as its generation, then remove every older one (Revision 5 section 1, V1). It
/// refuses, writing nothing, when the folder already holds that generation or a higher one, or a
/// name it cannot place: a new generation must be the highest, or it would never be read (V2).
pub fn write_next(fs: &dyn RestoreFs, dir: &Path, record: &RestoreRecord) -> Result<(), Error> {
    let generation = record.generation;
    for name in fs.list(dir).map_err(|e| write_failed(&e))? {
        match classify(&name) {
            Name::Generation(n) if n >= generation => return Err(Error::RestoreInconsistent),
            Name::Unplaceable => return Err(Error::RestoreInconsistent),
            _ => {}
        }
    }
    let bytes = encode(record)?;
    let tmp = dir.join(tmp_name(generation));
    fs.remove_file(&tmp).map_err(|e| write_failed(&e))?;
    fs.write_new(&tmp, &bytes).map_err(|e| write_failed(&e))?;
    let moved = fs
        .rename_no_replace(&tmp, &dir.join(file_name(generation)))
        .map_err(|e| link_failed(&e))?;
    if !moved.flushed {
        // The new name may not survive a power loss, so nothing older may go yet.
        return Err(Error::StoreFailed { cause: Cause::None });
    }
    remove_below(fs, dir, generation)
}

/// Remove every generation below `generation`, and every temporary record file at or below it, each
/// by its exact name, then flush the folder (V1). Nothing else in the folder is touched. The folder is
/// flushed first too: a stop may have left `generation`'s own name unflushed, and until it is durable an
/// older record may be the only one a power loss keeps.
pub fn remove_below(fs: &dyn RestoreFs, dir: &Path, generation: u64) -> Result<(), Error> {
    fs.flush_dir(dir).map_err(|e| write_failed(&e))?;
    let mut stale: Vec<PathBuf> = Vec::new();
    for name in fs.list(dir).map_err(|e| write_failed(&e))? {
        let goes = match classify(&name) {
            Name::Generation(n) => n < generation,
            Name::Temporary(Some(n)) => n <= generation,
            Name::Temporary(None) | Name::Other | Name::Unplaceable => false,
        };
        if goes {
            stale.push(dir.join(name));
        }
    }
    for path in &stale {
        fs.remove_file(path).map_err(|e| write_failed(&e))?;
    }
    fs.flush_dir(dir).map_err(|e| write_failed(&e))
}

fn hex(bytes: &[u8]) -> Value {
    Value::String(HEXLOWER.encode(bytes))
}

fn hashes_value(h: &Hashes) -> Value {
    let mut m = Map::new();
    m.insert(DB_FILE.into(), hex(&h.db));
    m.insert(KEYS_FILE.into(), hex(&h.keys));
    m.insert(
        LOG_FILE.into(),
        h.log.as_ref().map_or(Value::Null, |log| hex(log)),
    );
    Value::Object(m)
}

fn id_value(id: &StoreId) -> Value {
    Value::String(id.to_string())
}

fn members(record: &RestoreRecord) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(
        "format_version".into(),
        Value::String(RECORD_FORMAT.to_string()),
    );
    m.insert(
        "generation".into(),
        Value::String(record.generation.to_string()),
    );
    m.insert("phase".into(), Value::String(record.phase.name().into()));
    m.insert("old_store_id".into(), id_value(&record.old_store_id));
    m.insert("new_store_id".into(), id_value(&record.new_store_id));
    m.insert("old_files".into(), hashes_value(&record.old_files));
    m.insert(
        "staged_files".into(),
        record
            .staged_files
            .as_ref()
            .map_or(Value::Null, hashes_value),
    );
    m.insert("computer_id".into(), hex(record.computer_id.as_bytes()));
    m.insert(
        "adopted_by_recovery_key".into(),
        Value::Bool(record.adopted_by_recovery_key),
    );
    m.insert(
        "keychain_pending".into(),
        Value::Array(record.keychain_pending.iter().map(id_value).collect()),
    );
    m.insert(
        "safety".into(),
        record.safety.as_ref().map_or(Value::Null, |s| {
            let mut c = Map::new();
            c.insert("folder".into(), Value::String(s.folder.clone()));
            c.insert("old_store_id".into(), id_value(&s.old_store_id));
            c.insert("hashes".into(), hashes_value(&s.hashes));
            c.insert("verified".into(), Value::Bool(s.verified));
            Value::Object(c)
        }),
    );
    m
}

/// The canonical JSON of `members`, and its SHA-256 as lowercase hex.
fn canonical(members: &Map<String, Value>) -> Result<String, Error> {
    serde_json_canonicalizer::to_string(&Value::Object(members.clone()))
        .map_err(|_| Error::StoreFailed { cause: Cause::None })
}

fn checksum(canonical: &str) -> String {
    HEXLOWER.encode(&Sha256::digest(canonical.as_bytes()))
}

/// The record's bytes: its canonical JSON, with the checksum of every other member.
pub fn encode(record: &RestoreRecord) -> Result<Vec<u8>, Error> {
    let mut m = members(record);
    let sum = checksum(&canonical(&m)?);
    m.insert("checksum".into(), Value::String(sum));
    Ok(canonical(&m)?.into_bytes())
}

/// Read the bytes of generation `generation`'s file.
fn decode(bytes: &[u8], generation: u64) -> RecordRead {
    let Ok(Value::Object(mut m)) = serde_json::from_slice::<Value>(bytes) else {
        return RecordRead::Unreadable;
    };
    let Some(version) = m
        .get("format_version")
        .and_then(Value::as_str)
        .and_then(FormatVersion::parse)
    else {
        return RecordRead::Unreadable;
    };
    // TPM ruling 10 on 7c2b1: any newer version, minor included, is too new. FR-039's newer-minor
    // tolerance is for backup data; a record drives deletions, so a member this Meep does not know
    // must never be ignored (D152).
    if version > RECORD_FORMAT {
        return RecordRead::TooNew;
    }
    let Some(Value::String(sum)) = m.remove("checksum") else {
        return RecordRead::Unreadable;
    };
    match canonical(&m) {
        Ok(text) if checksum(&text) == sum => {}
        _ => return RecordRead::Unreadable,
    }
    // A record of this version has exactly these members.
    if m.len() != MEMBERS {
        return RecordRead::Unreadable;
    }
    match fields(&m) {
        Some(record) if record.generation == generation => RecordRead::Valid(record),
        _ => RecordRead::Unreadable,
    }
}

/// The members of a record besides its checksum.
const MEMBERS: usize = 11;

fn hash_of(v: Option<&Value>) -> Option<[u8; 32]> {
    let text = v?.as_str()?;
    let bytes = HEXLOWER.decode(text.as_bytes()).ok()?;
    bytes.try_into().ok()
}

fn hashes_of(v: Option<&Value>) -> Option<Hashes> {
    let m = v?.as_object()?;
    if m.len() != 3 {
        return None;
    }
    Some(Hashes {
        db: hash_of(m.get(DB_FILE))?,
        keys: hash_of(m.get(KEYS_FILE))?,
        log: match m.get(LOG_FILE)? {
            Value::Null => None,
            log => Some(hash_of(Some(log))?),
        },
    })
}

fn id_of(v: Option<&Value>) -> Option<StoreId> {
    v?.as_str()?.parse().ok()
}

/// `safety/YYYYMMDDTHHMMSSZ`, nothing else (Q7).
fn safety_folder(text: &str) -> bool {
    let Some(stamp) = text.strip_prefix("safety/") else {
        return false;
    };
    let b = stamp.as_bytes();
    b.len() == 16
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'T'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'Z'
}

fn safety_of(v: Option<&Value>) -> Option<Option<SafetyCopy>> {
    match v? {
        Value::Null => Some(None),
        Value::Object(c) => {
            let folder = c.get("folder")?.as_str()?;
            if c.len() != 4 || !safety_folder(folder) {
                return None;
            }
            Some(Some(SafetyCopy {
                folder: folder.to_string(),
                old_store_id: id_of(c.get("old_store_id"))?,
                hashes: hashes_of(c.get("hashes"))?,
                verified: c.get("verified")?.as_bool()?,
            }))
        }
        _ => None,
    }
}

fn fields(m: &Map<String, Value>) -> Option<RestoreRecord> {
    let computer: [u8; 16] = HEXLOWER
        .decode(m.get("computer_id")?.as_str()?.as_bytes())
        .ok()?
        .try_into()
        .ok()?;
    let staged_files = match m.get("staged_files")? {
        Value::Null => None,
        // A staged store is closed with no log (N7), so a record that names one is not Meep's.
        v => Some(hashes_of(Some(v)).filter(|h| h.log.is_none())?),
    };
    let keychain_pending = m
        .get("keychain_pending")?
        .as_array()?
        .iter()
        .map(|v| id_of(Some(v)))
        .collect::<Option<Vec<StoreId>>>()?;
    Some(RestoreRecord {
        generation: generation_number(m.get("generation")?.as_str()?)?,
        phase: Phase::parse(m.get("phase")?.as_str()?)?,
        old_store_id: id_of(m.get("old_store_id"))?,
        new_store_id: id_of(m.get("new_store_id"))?,
        old_files: hashes_of(m.get("old_files"))?,
        staged_files,
        computer_id: ComputerId::from_bytes(computer),
        adopted_by_recovery_key: m.get("adopted_by_recovery_key")?.as_bool()?,
        keychain_pending,
        safety: safety_of(m.get("safety"))?,
    })
}
