//! What each feature contributes to the owner backup (contracts/ports.md, FR-036, FR-037,
//! FR-041, FOUND-05). The foundation collects fragments; the features supply their own data,
//! schema and part of the read-me.

use crate::address::Address;
use crate::change_log::ChainHash;
use crate::errors::Error;
use crate::ids::{AccountId, RecordId};
use crate::log::Entry;
use crate::ports::{Envelope, LogEntryView, Provenance, Record};
use crate::rescue::KeptArchive;
use serde_json::Value;
use std::fmt;
use time::OffsetDateTime;

/// A `major.minor` version, of the backup format or of one fragment (FR-039, CHK042). A reader
/// refuses a greater major and reads a greater minor, ignoring what it does not know. Written as
/// `"major.minor"`; there is no patch number, which would mean nothing for a data format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormatVersion {
    pub major: u16,
    pub minor: u16,
}

impl FormatVersion {
    pub const fn new(major: u16, minor: u16) -> FormatVersion {
        FormatVersion { major, minor }
    }

    /// Exactly two dot-separated decimal numbers, each `0` or starting with `1` to `9`, each at most
    /// `u16::MAX`. Anything else (`"1"`, `"1.0.0"`, `"01.0"`, `"-1.0"`, `"1.x"`) is `None`.
    pub fn parse(text: &str) -> Option<FormatVersion> {
        let (major, minor) = text.split_once('.')?;
        Some(FormatVersion {
            major: number(major)?,
            minor: number(minor)?,
        })
    }

    /// Whether a reader of `self` may read data written as `other`: the same major, or an older
    /// one (FR-039, CHK042).
    pub fn can_read(self, other: FormatVersion) -> bool {
        other.major <= self.major
    }
}

fn number(part: &str) -> Option<u16> {
    let digits_only = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let no_leading_zero = part == "0" || !part.starts_with('0');
    if digits_only && no_leading_zero {
        part.parse().ok()
    } else {
        None
    }
}

impl fmt::Display for FormatVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// The change-log head at the snapshot's moment: the last entry's `seq` and full hash (FOUND-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogHead {
    pub seq: u64,
    pub hash: ChainHash,
}

/// One consistent, read-only view of the store taken at a single moment (FR-041).
pub trait Snapshot {
    /// The moment the snapshot shows; changes after it are not in the backup (FR-042).
    fn as_of(&self) -> OffsetDateTime;

    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope>;

    fn read(&self, id: RecordId) -> Result<Record, Error>;

    /// The account ID a restore adopts (R9, FR-032), read in the same snapshot.
    fn account_id(&self) -> AccountId;

    /// The change-log head in the same snapshot (FOUND-10); `None` only when the log is empty,
    /// which a real store never is.
    fn log_head(&self) -> Option<LogHead>;

    /// The hash of the change-log entry at `seq`, as of this snapshot; `Ok(None)` when the log has
    /// no entry there (FOUND-10, T159; WDP-7c R5). A read that fails is its error, never "no entry"
    /// (D152; 7c2a Q4).
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error>;

    /// How many records the snapshot could not read and so left out of `list` (owner decisions
    /// D51-C, D54-A). The writer decides what a non-zero count means for a backup (D145).
    fn left_out(&self) -> u64;

    /// The records in this snapshot whose key alone was destroyed (D55-A, FR-010), fixed when the
    /// snapshot is taken, in `id` order (owner decision D147, as Executive Coordination reads
    /// it). They still list, and `read` still returns `Unreadable` for them; they are not in
    /// `left_out`. A fragment skips them, so deliberate destruction neither blocks an owner backup
    /// nor appears in it.
    ///
    /// Invariant: every stored row is either listed (`list(None)`) or counted in `left_out`, never
    /// both, and `key_destroyed` is a subset of the listed records. A damaged record (its id or
    /// envelope does not read) is left out even if its key row is also gone.
    fn key_destroyed(&self) -> &[RecordId];

    /// Whether the store this snapshot was taken from was opened read-only because its start-up
    /// check found damage: unreadable data, a history that does not verify, or missing records
    /// (FR-028, #173). From such a store the only backup is the rescue backup, so the writer
    /// refuses an ordinary one. A store that is whole says `false`. Every implementer answers.
    fn opened_read_only_for_damage(&self) -> bool;

    /// Every change-log entry after the first, in `seq` order, `1` up to the head, as of this snapshot. It is
    /// `None` unless the snapshot can give every one of them exactly: a read that failed, a row this version
    /// cannot show (a newer Meep's, or damaged), a gap or more rows than the head says. Restore asks for them
    /// only to tell whether the history is the entries that settings make themselves (spec 010 FR-042), and
    /// `None` there means it is not. The default is `None`, so a snapshot that cannot read its history cannot
    /// prove it.
    fn log_entries_after_first(&self) -> Option<Vec<LogEntryView>> {
        None
    }

    /// The old, unverified history the store keeps from a rescue restore, which every later owner backup carries
    /// along (FR-031); `None` when it keeps none. It is `BackupTooLarge` when it takes more than `limit` bytes as
    /// JSON (whether the records alone would fit is not known here), and any other failure is an error too, never "none". Every implementer answers. For a damaged store
    /// it is an error: there `RescueSource::old_history` has it.
    fn old_archive(&self, limit: u64) -> Result<Option<KeptArchive>, Error>;

    /// Write `entry` to the log of the store this snapshot was taken from: how a backup that fails, or is made
    /// with something left undone, leaves its line (LOG-01; contracts/logging.md, "Failed actions"). Every
    /// implementer answers.
    fn note(&self, entry: Entry);
}

/// A problem found in imported data. The restore refusal lists every problem (FR-017). A problem
/// names its rule and where it was found, never the data itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The stable rule ID (for example `NAMEVAL-03`), which the feature's catalog words.
    pub rule_id: String,
    /// Where it was found, as a field reference path (for example `names[2].family`).
    pub location: String,
}

/// A feature's part of the owner backup.
pub trait BackupFragment {
    /// Stable id, for example `names`.
    fn fragment_id(&self) -> &str;

    /// The version of this fragment's data, kept in the manifest (CHK042).
    fn fragment_version(&self) -> FormatVersion;

    /// The most bytes this feature's data may take in a backup, as written there. A reader checks the size the
    /// backup declares for this part against it before it parses the part, and refuses a larger one (CWE-400). It
    /// sets no peak for the memory of a whole restore. The writer makes no backup the reader would refuse. The
    /// archive's own limit for a part (D159) holds for every feature.
    fn data_limit(&self) -> u64 {
        u64::MAX
    }

    /// Every address this version of the feature keeps records at, the same ones it registers when the
    /// program starts (`ChangeLog::register_address`, FOUND-13). A restore refuses a backup that holds a
    /// record at any other address (T154). Two features never name the same address.
    fn addresses(&self) -> Vec<Address>;

    /// How many of the snapshot's listed records `data` holds, one for each record exported, so the
    /// count can be checked again from data read back (FR-043) or restored (FR-017); `None` when
    /// `data` is not in this fragment's shape. The backup writer refuses unless the fragments'
    /// counts together equal the records the snapshot lists (`BackupRecordsUnclaimed`): every
    /// listed record belongs to exactly one fragment, and none is skipped silently (D152, DL27);
    /// which records are claimed is checked by `record_ids`.
    fn record_count(&self, data: &Value) -> Option<u64>;

    /// The id of each record `data` holds, once per record exported, so the backup writer can
    /// check that every listed record is claimed exactly once by id, not only that the counts add
    /// up (D152, DL27); `None` when `data` is not in this fragment's shape. Its length is
    /// `record_count`, or the writer refuses the backup as a programmer error.
    fn record_ids(&self, data: &Value) -> Option<Vec<RecordId>>;

    /// The feature's data, read from one snapshot. It skips every id in
    /// `snapshot.key_destroyed()` (D147) and returns every other read `Err`, so the backup writer
    /// can refuse when a record could not be read (D145-C). `record_count` then counts only what
    /// was exported.
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error>;

    /// The machine-readable schema of that data (FR-036).
    fn schema(&self) -> Value;

    /// The feature's part of READ-ME-FIRST.txt, including how its fields map to standard
    /// formats where relevant (FR-037).
    fn readme_section(&self) -> String;

    /// Every problem that keeps `data` from being restored as it is: a value that is not in this fragment's shape
    /// or that no store can hold. One refuses the whole restore (FR-017), so a value that only breaks a rule the
    /// feature checks now is none: it is restored as it was (FR-030, FR-053).
    fn validate(&self, data: &Value) -> Vec<Problem>;

    /// The members of `data` this version of the fragment does not read, which a newer version may
    /// have written, as named warnings: never dropped silently (D152; XDL11's second half, EXE
    /// review of the R7 item). A warning does not refuse the restore, which still needs the typed
    /// confirmation, as for the store data's `STOREVAL-06` (WDP-7c N1f). Member names only, never
    /// their values. Empty when there are none.
    fn unknown_members(&self, data: &Value) -> Vec<Problem>;

    /// Write validated data during a restore: every record `data` holds goes to `sink`, with its
    /// id, times and provenance as exported (D154 a). A record that does not read is
    /// `Err(BackupDamaged)`, never skipped (D152). The check before a restore calls it too, with a sink that
    /// writes nothing and with data that may still have problems, to see where each record belongs (T154).
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error>;
}

/// One record as a backup holds it, handed to a restore (owner decision D154 a): its id, times and
/// provenance are kept as exported, never regenerated, so a restore reproduces it exactly (SC-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredRecord {
    pub id: RecordId,
    pub address: Address,
    pub provenance: Provenance,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub content: Vec<u8>,
}

/// Where a fragment's `apply` puts restored records (D154 a). The foundation's implementation writes
/// them into the staged store in one transaction (7c2b); a fragment never calls `RecordStore::save`
/// during a restore. A record id given twice is refused (`BackupDamaged`).
pub trait RestoreSink {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error>;
}
