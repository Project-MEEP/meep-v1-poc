//! Typed failures of the ports (contracts/ports.md, FR-025, ERR-01). Each one maps to a Fluent
//! message ID (PLAN-26) and has a stable diagnostic code. `Display` is that code, never prose, so
//! no developer text can reach the owner (R10). There are no `From` impls: a library error is
//! never converted with `?`; the storage layer maps it to a `Cause` (ERR-01 item 3).

use crate::detail::DetailKey;
use crate::ids::RecordId;
use crate::messages::{MessageId, OwnerMessage, Severity};
use std::fmt;

/// The reserved folders where a copy can survive the main store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFolder {
    Safety,
    Wal,
    Work,
}

impl CopyFolder {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Safety => "safety",
            Self::Work => WORK_COPY_FOLDER,
            Self::Wal => "wal-copies",
        }
    }
}

/// Why an address was refused (FR-008, R16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressReason {
    /// Not exactly five dot-separated parts.
    WrongSegmentCount,
    /// A part does not start with a letter, or holds a character other than letters, digits or hyphens.
    BadSegment,
    /// Well formed, but no feature registered this address (FOUND-13, registered addresses).
    Unregistered,
    /// A feature registered the same address twice (a programmer error).
    AlreadyRegistered,
}

/// A folder an interrupted restore uses inside the store folder (WDP-7c Revision 5; build criterion
/// R5): a fixed Meep name, never content, so a refusal may name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RestoreFolder {
    /// `restore.old/`, where a restore sets the earlier store aside.
    Old,
    /// `restore.staging/`, where a restore builds the new store.
    Staging,
}

/// Which store's recovery key the start of an interrupted restore asks for, when this computer's
/// keychain cannot tell that the restore is this computer's (WDP-7c Revision 4 Y2 to Y4): the earlier
/// store's, to undo it, or the restored store's, to finish it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RestoreKeyFor {
    /// The recovery key the owner had before the restore (a rollback).
    Old,
    /// The new recovery key the restore showed and the owner typed back (a roll forward).
    New,
}

impl RestoreFolder {
    /// The folder's name inside the store folder.
    pub const fn name(self) -> &'static str {
        match self {
            RestoreFolder::Old => "restore.old",
            RestoreFolder::Staging => "restore.staging",
        }
    }
}

/// What went wrong underneath a storage failure, without any message text (ERR-01 item 3).
/// It goes to the diagnostic log only, never to the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    None,
    /// The kind of an operating-system I/O failure.
    Io(std::io::ErrorKind),
    /// The extended result code of a SQLite failure.
    Sqlite(i32),
    /// The extended result code of a SQLite failure while a store was opened or created, with the
    /// step it came from (known issue STORE-CREATE-01). Diagnostic only: it changes no outcome.
    SqliteAt {
        step: OpenStep,
        code: i32,
    },
}

/// The steps of a store's opening and creating sequence, in order, named for the diagnostic log
/// (known issue STORE-CREATE-01; the desk's ruling of 2026-12-09). No step changes what the owner
/// sees; the name only says where a SQLite failure came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenStep {
    /// Opening the database connection.
    Connect,
    CipherLogLevel,
    MemorySecurity,
    /// Applying the store key (keyed stores only).
    Key,
    CipherCompatibility,
    /// The first read, where SQLCipher finds out whether the key fits.
    FirstRead,
    JournalMode,
    Synchronous,
    SecureDelete,
    ForeignKeys,
    BusyTimeout,
    /// Reading the settings back.
    ReadSettings,
    /// Creating only: beginning the header transaction.
    HeaderBegin,
    HeaderTable,
    HeaderRow,
    ChangeLog,
    RecordTables,
    Genesis,
    HeaderCommit,
}

impl OpenStep {
    /// Every step a keyed create runs, in order.
    pub const ALL: [OpenStep; 19] = [
        OpenStep::Connect,
        OpenStep::CipherLogLevel,
        OpenStep::MemorySecurity,
        OpenStep::Key,
        OpenStep::CipherCompatibility,
        OpenStep::FirstRead,
        OpenStep::JournalMode,
        OpenStep::Synchronous,
        OpenStep::SecureDelete,
        OpenStep::ForeignKeys,
        OpenStep::BusyTimeout,
        OpenStep::ReadSettings,
        OpenStep::HeaderBegin,
        OpenStep::HeaderTable,
        OpenStep::HeaderRow,
        OpenStep::ChangeLog,
        OpenStep::RecordTables,
        OpenStep::Genesis,
        OpenStep::HeaderCommit,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    AddressInvalid {
        reason: AddressReason,
    },
    StoreReadOnly,
    /// The store operation failed and nothing was changed.
    StoreFailed {
        cause: Cause,
    },
    /// The record changed since it was read.
    Stale,
    NotFound,
    /// The record cannot be decrypted or validated.
    Unreadable {
        id: RecordId,
    },
    KindExists,
    UnknownKind,
    /// The event detail key is not allowed for this kind.
    DetailRefused {
        key: DetailKey,
    },
    /// The history chain breaks at entry `first_seq`.
    ChainBroken {
        first_seq: u64,
    },
    /// The history says `count` records should exist whose rows are gone (#173). The store opens
    /// for viewing only; no ordinary backup is made from it.
    RecordsMissing {
        count: u64,
    },
    /// The record key was destroyed.
    RecordKeyDestroyed,
    /// No key, a wrong key, or not a Meep store; SQLCipher cannot tell these apart (FR-003).
    StoreKeyRejected,
    /// T103, FR-045. The reserved working folder could not be removed.
    WorkCopyCleanupFailed {
        cause: Cause,
    },
    WorkCopyFolderRefused {
        cause: Cause,
    },
    WorkCopyNoSpace {
        cause: Cause,
    },
    WorkCopyFailed {
        cause: Cause,
    },
    WorkCopyRemoveFailed {
        cause: Cause,
    },
    /// A working copy left by an earlier check holds something the live data does not, so it is kept (#273). `cause`
    /// is why the live data did not open, or none when a new check would have needed the copy's place.
    WorkCopyKept {
        cause: Cause,
    },
    StoreOriginalChanged {
        cause: Cause,
    },
    /// The store file to open does not exist.
    StoreMissing,
    /// Pending saves may be missing and no verified copy could be kept (#262).
    WalCopyFailed {
        cause: Cause,
    },
    /// No live database or restore to route. A nonempty copy folder remains untouched.
    StoreMissingWithCopy {
        folder: CopyFolder,
    },
    /// Create was asked to write where a store already exists (a programmer error).
    StoreExists,
    /// A first-run marker (`store.creating`) sits beside a store that start-up cannot prove is an
    /// unfinished first run: no key for it on this computer, or records, or history past its first
    /// entry. Nothing is opened or deleted (no-data-loss review XDL8; owner direction with D155 and
    /// D156). The owner may discard it explicitly (`startup::discard_unfinished_first_run`).
    StoreFirstRunUnproven,
    /// The owner asked Meep to discard an unfinished first run, and the store beside its marker shows that it
    /// has been used: records, history, a Diagnostic log, a renewed key slot, or a size above a new store's when
    /// Meep cannot look into it. Nothing is deleted or changed (FIRST-01, XDL8).
    StoreFirstRunHoldsData,
    /// Creating or opening the store failed for another reason; the cause is content-free.
    StoreOpenFailed {
        cause: Cause,
    },
    /// A start could not list the folder that holds the store, so it cannot tell what is there, a restore's
    /// record included (LIST-01). Nothing is opened, changed or deleted.
    StoreFolderUnreadable {
        cause: Cause,
    },
    /// A test-only cargo feature is compiled in outside a test run, so no store is created or
    /// opened (FOUND-07 item 3, D13). A build error, shown with `internal-error`.
    TestBuildRefused,
    /// The store or its key-slot file was made by a newer version of Meep, so it is not opened and
    /// nothing in it is changed (T051, owner decision D24).
    StoreTooNew,
    /// The backup, or one of its fragments, was made by a newer version of Meep (a greater major
    /// version), so nothing is read from it and nothing is guessed (FR-039, CHK042).
    BackupTooNew,
    /// The backup file is damaged or incomplete: its manifest is missing or does not read as this
    /// version writes it (owner decision D91-B).
    BackupDamaged,
    /// A backup could not be assembled because a fragment or the snapshot broke the archive's rules
    /// (a duplicate or malformed fragment ID, data its own count cannot read, an empty change log).
    /// A programmer error, shown with `internal-error`.
    BackupBuildRefused,
    /// A backup did not finish: writing, verifying, flushing or naming the file failed. It is known that no
    /// file of it is left, and the store is unchanged (FR-043, T091). `cause` is content-free.
    BackupFailed {
        cause: Cause,
    },
    /// An owner backup was refused before anything was written because it would pass the size limit
    /// the reader applies: its largest data part over 1 GiB, or its entries together over 2 GiB
    /// (issue #177; CWE-400, D159). No file is made and the store is unchanged; trying again
    /// cannot help, so it has its own text, which carries the code. With `records_fit` the records alone would
    /// fit, and the old, unverified history the store keeps makes it too large (FR-031); its text then says so.
    BackupTooLarge {
        records_fit: bool,
    },
    /// An owner backup was refused because `count` records could not be read: rows the snapshot
    /// left out, and records whose read failed while the backup was written (owner decisions
    /// D145-C, D146-A; EXE review N4). No file is written. Shown with the interim text until the
    /// rescue backup exists (7e); the text names the count (owner decision D148-A).
    BackupRecordsLeftOut {
        count: u64,
    },
    /// An owner backup was refused because the fragments together did not account for exactly the
    /// records the snapshot lists: `count` records no fragment claimed (an address no fragment
    /// owns, or a record a fragment left out), or claimed twice. No file is written; nothing is
    /// skipped silently (owner decision D152; no-silent-skip audit, DL27). Shown with the
    /// `backup-failed` text until its own text is confirmed (D162).
    BackupRecordsUnclaimed {
        count: u64,
    },
    /// A backup of either kind did not finish, and a file of it may still be in the folder, not encrypted, under
    /// its partial or its final name: it could not be removed, a rescue leaves what it did not write, or it
    /// cannot be told (T142, BACKUP-01). When it is known that none is left it is `BackupFailed`. `cause` is
    /// content-free.
    BackupUnconfirmed {
        cause: Cause,
    },
    /// A supplied backup could not be read to the end, for example because the drive holding it was
    /// removed: the source itself failed while the check read it, so nothing is restored and nothing read
    /// from it is kept (owner decision D170, batch 2 B3 option a; the streaming design, condition b). Also a
    /// backup another program saved again, not in the shape Meep writes (owner decision D185).
    BackupUnreadable,
    /// Start-up found a restore record that cannot be read: a torn or tampered generation, a
    /// generation file above the highest valid one, or record files of which none is valid
    /// (WDP-7c Revision 5.1 V3 a, 5.2 D1). Nothing is opened, changed or deleted. Owner text D167 B2,
    /// under this code and ID (the record replaced the plan; D170 C1).
    RestoreRecordUnreadable,
    /// Start-up found a restore record written by a newer Meep (WDP-7c N21). Nothing is changed.
    /// Owner text D167 B10, under this code (D170 C2).
    RestoreTooNew,
    /// Start-up found an unfinished restore started on another computer (owner decision D157 b).
    /// Nothing is changed (I32).
    RestoreOtherComputer,
    /// Start-up found a restore whose files do not match what its record says, or that no row of the
    /// routing table covers (WDP-7c Revision 5 section 3, functional escalation). Nothing is changed.
    RestoreInconsistent,
    /// Start-up found, with no restore record, a restore folder holding a store file the store
    /// folder lacks: earlier data set aside and not back in place (WDP-7c N2, I35; R5). Nothing is
    /// changed, and no new store is made over it. `folder` names the folder, which the owner text
    /// shows (D170 B11).
    RestoreOldStranded {
        folder: RestoreFolder,
    },
    /// Start-up found, with no store, a restore folder left by an earlier restore that holds no store
    /// file: it will not make a new store beside it (WDP-7c N2), and names the folder so the owner
    /// can be offered its removal (7c2b1 item 5). Nothing is changed. Owner text D170 B9.
    RestoreLeftoverFolder {
        folder: RestoreFolder,
    },
    /// The owner asked Meep to remove a leftover restore folder, and it is not empty: something is in
    /// it, at any depth. Nothing is removed or changed (7c2b1 item 5). Owner text D170 B10.
    RestoreLeftoverNotEmpty {
        folder: RestoreFolder,
    },
    /// The owner asked Meep to remove a leftover restore folder while a Meep holds the store, or
    /// while the lock cannot be told: nothing is removed or changed (7c2b1 item 5). Its own text,
    /// not the read-only one, which misleads here (D186, known issue TXT-01); text Confirmed (desk check, D186).
    RestoreLeftoverStoreOpen {
        folder: RestoreFolder,
    },
    /// The owner asked Meep to remove an empty leftover restore folder, and the removal or the
    /// flush of the store folder after it failed: the folder is kept and nothing else is changed
    /// (7c2b1 item 5). Its own text, not the generic could-not-be-saved one, which misleads here
    /// (the desk's ruling on #157); text Confirmed (desk check, D186). `cause` goes to the diagnostic log only,
    /// as `StoreFailed`'s does.
    RestoreLeftoverRemoveFailed {
        folder: RestoreFolder,
        cause: Cause,
    },
    /// A restore was refused at its first step: a folder an earlier restore left is beside the store
    /// (WDP-7c N4, Revision 3 R7; directive 7c2b P1). Nothing is changed. Carries the folder's fixed
    /// name, which the text shows (D170 B5).
    RestoreLeftovers {
        folder: RestoreFolder,
    },
    /// A restore was refused at its first step: a name it would create does not fit the platform's
    /// path limit (WDP-7c N17). Nothing is changed (D167 B5).
    RestorePathTooLong,
    /// A restore was refused before anything was written: this computer's id could not be read
    /// back from its keychain (WDP-7c X4 c, 7c2b1 ruling 6). Nothing is changed (D167 B8).
    RestoreNoComputerId,
    /// A restore was refused: the store could not be closed cleanly, because its write-ahead log was
    /// still not empty after the checkpoint (WDP-7c V6, R3), or the staged store left a side file
    /// (N7, I38). Nothing of the live store is changed (D170 B6).
    RestoreStoreBusy,
    /// A restore was refused before anything was written: the live store changed after the preview
    /// the owner confirmed (WDP-7c N11). Shown with the "store busy" text (D170 B6), which says to
    /// close other windows and try again; a text of its own is a choice for the next batch.
    RestoreStoreChanged,
    /// A restore was refused and rolled back in the call: the store folder has no hard links, which
    /// the restore's no-replace moves need (WDP-7c X10, I44). Nothing is changed (D167 B9).
    RestoreNoHardLinks,
    /// A restore was refused and rolled back in the call: the backup file read by the one import
    /// pass is not the file the preview checked (WDP-7c N11, R6, DL22, DL32). Nothing is changed
    /// (D170 B2).
    RestoreBackupChanged,
    /// A restore's staged store, read back and re-exported, did not equal the backup it came from
    /// (WDP-7c R7, XDL11; FR-018, SC-004, DL20). `count` is how many record ids differ; it goes to
    /// the diagnostic log only. The restore is refused before anything is swapped, so the live
    /// store is unchanged (D170 B1).
    RestoreMismatch {
        count: u64,
    },
    /// A restore was refused, touching nothing or rolled back in the call: the free space where the
    /// data is kept is below the staged store's size plus D168's margin. `needed` is the shortfall
    /// in bytes, shown in plain units (D170 B4; EXE review Q8).
    RestoreNoSpace {
        needed: u64,
    },
    /// Commit was given a key confirmation that belongs to another prepared restore (directive 7c2b
    /// Q6): a programmer error, shown with `internal-error` (D170 C4).
    RestoreKeyNotConfirmed,
    /// A restore into a store that holds data was asked without the typed "Replace everything"
    /// (FR-017, T143, NAMES-07, DL18). Nothing is changed.
    RestoreNeedsReplaceEverything,
    /// A restore of another account's backup over a store that holds data was asked with "Replace
    /// everything" typed once, not twice (owner decision D167 C1 b). Nothing is changed.
    RestoreOtherAccount,
    /// 7c2b3 (M13 as amended by owner decision D197): Meep could not keep an exact copy of the earlier
    /// store: a file could not be read to hash it (refused before anything was written), could not be set
    /// aside, or did not match its recorded hash once it was (rolled back in the call). Nothing is
    /// changed. Damage in the store never causes it: a copy that does not verify is kept and marked.
    /// Text Confirmed (D199).
    RestoreNoSafetyCopy,
    /// 7c2b3 (Y2 to Y4, R4): an interrupted restore's start cannot tell from this computer's keychain
    /// that the restore is this computer's (no computer id, a keychain that cannot be asked, or an
    /// adopted record from another id), so it asks for the recovery key of the store `which` names
    /// (`restore-ask-old-key`, `restore-ask-new-key`), or, when the owner has no key to give (`None`),
    /// says it cannot tell (`restore-cannot-tell`). Nothing is changed until a key is proven. Texts
    /// Confirmed (D199).
    RestoreCannotTell {
        which: Option<RestoreKeyFor>,
    },
    /// 7c2b3 (directive 7c2b Q7): the safety folder this restore would make, named for this second,
    /// already exists (the clock was set back), so the restore is refused before anything is written.
    /// Text Confirmed (D199).
    RestoreSafetyFolderExists,
    /// 7c2b3 (known issue #164): a start found an interrupted restore and could not finish rolling it
    /// back or forward, so the store is not opened; the record stays and the next start tries again. `cause` goes to the
    /// diagnostic log only. Replaces `save-failed` there. Text Confirmed (D199).
    RestoreRecoveryFailed {
        cause: Cause,
    },
}

/// A byte count in plain units for an owner text (D170 B4: "for example 1.2 GB"): decimal units,
/// one decimal place, rounded up, so the owner is never told to free less than is needed.
fn plain_size(bytes: u64) -> String {
    const UNITS: [(u64, &str); 4] = [
        (1_000_000_000_000, "TB"),
        (1_000_000_000, "GB"),
        (1_000_000, "MB"),
        (1_000, "KB"),
    ];
    for (unit, name) in UNITS {
        if bytes >= unit {
            let tenths = bytes.div_ceil(unit / 10);
            return format!("{}.{} {name}", tenths / 10, tenths % 10);
        }
    }
    format!("{bytes} bytes")
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.diagnostic_code())
    }
}

impl std::error::Error for Error {}

impl Error {
    /// The owner-facing message for this failure. Programmer errors (`KindExists`, `UnknownKind`,
    /// `DetailRefused`, `StoreExists`, `BackupBuildRefused`) share the generic `internal-error` message and carry the
    /// diagnostic code.
    /// Always `Some` today; the `Option` leaves room for a failure that is never shown.
    pub fn message(&self) -> Option<OwnerMessage> {
        let (id, args) = match self {
            Error::AddressInvalid {
                reason: AddressReason::WrongSegmentCount,
            } => (MessageId::AddressInvalidSegments, Vec::new()),
            Error::AddressInvalid {
                reason: AddressReason::BadSegment,
            } => (MessageId::AddressInvalidSegment, Vec::new()),
            Error::AddressInvalid {
                reason: AddressReason::Unregistered | AddressReason::AlreadyRegistered,
            } => (
                MessageId::InternalError,
                vec![("code", self.diagnostic_code().to_string())],
            ),
            Error::StoreReadOnly => (MessageId::StoreReadOnly, Vec::new()),
            Error::StoreFailed { .. } => (MessageId::SaveFailed, Vec::new()),
            Error::ChainBroken { first_seq } => (
                MessageId::HistoryDoesNotVerify,
                vec![("seq", first_seq.to_string())],
            ),
            Error::RecordsMissing { count } => (
                MessageId::RecordsMissingReadonly,
                vec![("count", count.to_string())],
            ),
            Error::Stale => (MessageId::RecordChanged, Vec::new()),
            Error::NotFound => (MessageId::RecordNotFound, Vec::new()),
            Error::Unreadable { .. } => (MessageId::RecordUnreadable, Vec::new()),
            Error::RecordKeyDestroyed => (MessageId::RecordUnreadable, Vec::new()),
            Error::StoreKeyRejected => (MessageId::StoreWrongKey, Vec::new()),
            Error::WorkCopyCleanupFailed { .. } => (
                MessageId::WorkCopyCleanupFailed,
                vec![("folder", WORK_COPY_FOLDER.to_owned())],
            ),
            Error::WorkCopyKept { .. } => (
                MessageId::WorkCopyKept,
                vec![("folder", WORK_COPY_FOLDER.to_owned())],
            ),
            Error::WorkCopyFolderRefused { .. } => (MessageId::WorkCopyFolderRefused, Vec::new()),
            Error::WorkCopyNoSpace { .. } => (MessageId::WorkCopyNoSpace, Vec::new()),
            Error::WorkCopyFailed { .. } => (MessageId::WorkCopyFailed, Vec::new()),
            Error::WorkCopyRemoveFailed { .. } => (MessageId::WorkCopyRemoveFailed, Vec::new()),
            Error::StoreOriginalChanged { .. } => (MessageId::StoreOriginalChanged, Vec::new()),
            Error::StoreMissingWithCopy { folder } => (
                MessageId::StoreMissingWithCopy,
                vec![("folder", folder.name().to_owned())],
            ),
            Error::StoreMissing | Error::StoreOpenFailed { .. } => {
                (MessageId::StoreUnreadable, Vec::new())
            }
            Error::StoreFolderUnreadable { .. } => (MessageId::StoreFolderUnreadable, Vec::new()),
            Error::StoreTooNew => (MessageId::StoreVersionTooNew, Vec::new()),
            Error::BackupTooNew => (MessageId::RestoreVersionTooNew, Vec::new()),
            Error::BackupDamaged => (MessageId::RestoreBackupDamaged, Vec::new()),
            Error::BackupUnreadable => (MessageId::RestoreBackupUnreadable, Vec::new()),
            Error::BackupFailed { .. } => (MessageId::BackupFailed, Vec::new()),
            // D148-A: the refusal names how many records could not be read.
            Error::BackupRecordsLeftOut { count } => (
                MessageId::BackupRecordsUnreadableInterim,
                vec![("count", count.to_string())],
            ),
            Error::WalCopyFailed { .. } => (MessageId::WalCopyFailed, Vec::new()),
            Error::BackupTooLarge { records_fit } => (
                if *records_fit {
                    MessageId::BackupTooLargeOldHistory
                } else {
                    MessageId::BackupTooLarge
                },
                vec![("code", self.diagnostic_code().to_string())],
            ),
            Error::StoreFirstRunUnproven | Error::StoreFirstRunHoldsData => {
                (MessageId::StoreFirstRunUnproven, Vec::new())
            }
            // D162 pending: the confirmed backup-failed text, until this refusal has its own.
            Error::BackupRecordsUnclaimed { .. } => (MessageId::BackupFailed, Vec::new()),
            Error::BackupUnconfirmed { .. } => (MessageId::BackupUnconfirmed, Vec::new()),
            Error::RestoreRecordUnreadable => (MessageId::RestoreRecordUnreadable, Vec::new()),
            Error::RestoreTooNew => (MessageId::RestorePlanTooNew, Vec::new()),
            Error::RestoreOtherComputer => (MessageId::RestoreOtherComputer, Vec::new()),
            Error::RestoreInconsistent => (MessageId::RestoreInconsistent, Vec::new()),
            // R5: the folder is named; it is a fixed Meep name, not content.
            Error::RestoreOldStranded { folder } => (
                MessageId::RestoreOldStranded,
                vec![("folder", folder.name().to_string())],
            ),
            Error::RestoreLeftoverFolder { folder } => (
                MessageId::RestoreLeftoverFolder,
                vec![("folder", folder.name().to_string())],
            ),
            Error::RestoreLeftoverNotEmpty { folder } => (
                MessageId::RestoreLeftoverNotEmpty,
                vec![("folder", folder.name().to_string())],
            ),
            Error::RestoreLeftoverStoreOpen { folder } => (
                MessageId::RestoreLeftoverStoreOpen,
                vec![("folder", folder.name().to_string())],
            ),
            Error::RestoreLeftoverRemoveFailed { folder, .. } => (
                MessageId::RestoreLeftoverRemoveFailed,
                vec![("folder", folder.name().to_string())],
            ),
            Error::RestoreLeftovers { folder } => (
                MessageId::RestoreLeftovers,
                vec![("folder", folder.name().to_string())],
            ),
            Error::RestorePathTooLong => (MessageId::RestorePathTooLong, Vec::new()),
            Error::RestoreNoComputerId => (MessageId::RestoreNoComputerId, Vec::new()),
            // N11: a store changed after its preview shows the confirmed "store busy" text.
            Error::RestoreStoreBusy => (MessageId::RestoreStoreBusy, Vec::new()),
            Error::RestoreStoreChanged => (MessageId::RestoreStoreChanged, Vec::new()),
            Error::RestoreNoHardLinks => (MessageId::RestoreNoHardLinks, Vec::new()),
            Error::RestoreBackupChanged => (MessageId::RestoreBackupChanged, Vec::new()),
            // R7: the count goes to the diagnostic log only.
            Error::RestoreMismatch { .. } => (MessageId::RestoreMismatch, Vec::new()),
            Error::RestoreNoSpace { needed } => (
                MessageId::RestoreNoSpace,
                vec![("needed", plain_size(*needed))],
            ),
            Error::RestoreNeedsReplaceEverything => {
                (MessageId::RestoreNeedsReplaceEverything, Vec::new())
            }
            Error::RestoreOtherAccount => (MessageId::RestoreOtherAccount, Vec::new()),
            Error::RestoreNoSafetyCopy => (MessageId::RestoreNoSafetyCopy, Vec::new()),
            Error::RestoreCannotTell {
                which: Some(RestoreKeyFor::Old),
            } => (MessageId::RestoreAskOldKey, Vec::new()),
            Error::RestoreCannotTell {
                which: Some(RestoreKeyFor::New),
            } => (MessageId::RestoreAskNewKey, Vec::new()),
            Error::RestoreCannotTell { which: None } => (MessageId::RestoreCannotTell, Vec::new()),
            Error::RestoreSafetyFolderExists => (MessageId::RestoreSafetyFolderExists, Vec::new()),
            // #164: never `save-failed` for a start's unfinished recovery; the cause is logged only.
            Error::RestoreRecoveryFailed { .. } => (MessageId::RestoreRecoveryFailed, Vec::new()),
            Error::KindExists
            | Error::UnknownKind
            | Error::DetailRefused { .. }
            | Error::StoreExists
            | Error::TestBuildRefused
            | Error::BackupBuildRefused
            | Error::RestoreKeyNotConfirmed => (
                MessageId::InternalError,
                vec![("code", self.diagnostic_code().to_string())],
            ),
        };
        Some(OwnerMessage { id, args })
    }

    /// How serious it is: the severity of its owner message, which the Diagnostic log takes as its level (FR-046).
    pub fn severity(&self) -> Severity {
        self.message()
            .map_or(Severity::Error, |message| message.id.severity())
    }

    /// A short, stable code for developers and support, `<E or W>-<AREA>-<CONDITION>` (NAMING.md §2); W for a
    /// warning and for nothing else.
    /// Codes are permanent once shipped. It never holds record content or a key.
    pub fn diagnostic_code(&self) -> &'static str {
        match self {
            Error::AddressInvalid {
                reason: AddressReason::WrongSegmentCount,
            } => "E-ADDRESS-SEGMENT-COUNT",
            Error::AddressInvalid {
                reason: AddressReason::BadSegment,
            } => "E-ADDRESS-SEGMENT-CHARS",
            Error::AddressInvalid {
                reason: AddressReason::Unregistered,
            } => "E-ADDRESS-UNREGISTERED",
            Error::AddressInvalid {
                reason: AddressReason::AlreadyRegistered,
            } => "E-ADDRESS-ALREADY-REGISTERED",
            Error::StoreReadOnly => "E-STORE-READ-ONLY",
            Error::StoreFailed { .. } => "E-STORE-WRITE-FAILED",
            Error::Stale => "E-RECORD-STALE",
            Error::NotFound => "E-RECORD-NOT-FOUND",
            Error::Unreadable { .. } => "E-RECORD-UNREADABLE",
            Error::KindExists => "E-KIND-EXISTS",
            Error::UnknownKind => "E-KIND-UNKNOWN",
            Error::DetailRefused { .. } => "E-DETAIL-REFUSED",
            Error::ChainBroken { .. } => "W-HISTORY-UNVERIFIED",
            Error::RecordsMissing { .. } => "W-RECORDS-MISSING",
            Error::RecordKeyDestroyed => "E-RECORD-DELETED",
            Error::StoreKeyRejected => "E-STORE-KEY-REJECTED",
            Error::WorkCopyCleanupFailed { .. } => "E-WORK-COPY-CLEANUP-FAILED",
            Error::WorkCopyFolderRefused { .. } => "E-WORK-COPY-FOLDER-REFUSED",
            Error::WorkCopyNoSpace { .. } => "E-WORK-COPY-NO-SPACE",
            Error::WorkCopyFailed { .. } => "E-WORK-COPY-FAILED",
            Error::WorkCopyRemoveFailed { .. } => "E-WORK-COPY-REMOVE-FAILED",
            Error::WorkCopyKept { .. } => "W-WORK-COPY-KEPT",
            Error::StoreOriginalChanged { .. } => "E-STORE-ORIGINAL-CHANGED",
            Error::StoreMissingWithCopy { .. } => "E-STORE-MISSING-WITH-COPY",
            Error::StoreMissing => "E-STORE-MISSING",
            Error::StoreExists => "E-STORE-EXISTS",
            Error::WalCopyFailed { .. } => "E-WAL-COPY-FAILED",
            Error::StoreFirstRunUnproven => "E-STORE-FIRST-RUN-UNPROVEN",
            Error::StoreFirstRunHoldsData => "E-STORE-FIRST-RUN-HOLDS-DATA",
            Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",
            Error::StoreFolderUnreadable { .. } => "E-STORE-FOLDER-UNREADABLE",
            Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
            Error::StoreTooNew => "E-STORE-TOO-NEW",
            Error::BackupTooNew => "E-BACKUP-TOO-NEW",
            Error::BackupDamaged => "E-BACKUP-DAMAGED",
            Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
            Error::BackupFailed { .. } => "E-BACKUP-FAILED",
            Error::BackupTooLarge { .. } => "E-BACKUP-TOO-LARGE",
            Error::BackupRecordsLeftOut { .. } => "E-BACKUP-RECORDS-LEFT-OUT",
            Error::BackupRecordsUnclaimed { .. } => "E-BACKUP-RECORDS-UNCLAIMED",
            Error::BackupUnconfirmed { .. } => "E-BACKUP-UNCONFIRMED",
            Error::BackupUnreadable => "E-RESTORE-BACKUP-UNREADABLE",
            Error::RestoreRecordUnreadable => "E-RESTORE-RECORD-UNREADABLE",
            Error::RestoreTooNew => "E-RESTORE-TOO-NEW",
            Error::RestoreOtherComputer => "E-RESTORE-OTHER-COMPUTER",
            Error::RestoreInconsistent => "E-RESTORE-INCONSISTENT",
            Error::RestoreOldStranded { .. } => "E-RESTORE-OLD-STRANDED",
            Error::RestoreLeftoverFolder { .. } => "E-RESTORE-LEFTOVER-FOLDER",
            Error::RestoreLeftoverNotEmpty { .. } => "E-RESTORE-LEFTOVER-NOT-EMPTY",
            Error::RestoreLeftoverStoreOpen { .. } => "E-RESTORE-LEFTOVER-STORE-OPEN",
            Error::RestoreLeftoverRemoveFailed { .. } => "E-RESTORE-LEFTOVER-REMOVE-FAILED",
            Error::RestoreLeftovers { .. } => "E-RESTORE-LEFTOVERS",
            Error::RestorePathTooLong => "E-RESTORE-PATH-TOO-LONG",
            Error::RestoreNoComputerId => "E-RESTORE-NO-COMPUTER-ID",
            Error::RestoreStoreBusy => "E-RESTORE-STORE-BUSY",
            Error::RestoreStoreChanged => "E-RESTORE-STORE-CHANGED",
            Error::RestoreNoHardLinks => "E-RESTORE-NO-HARD-LINKS",
            Error::RestoreBackupChanged => "E-RESTORE-BACKUP-CHANGED",
            Error::RestoreMismatch { .. } => "E-RESTORE-MISMATCH",
            Error::RestoreNoSpace { .. } => "E-RESTORE-NO-SPACE",
            Error::RestoreKeyNotConfirmed => "E-RESTORE-KEY-NOT-CONFIRMED",
            Error::RestoreNeedsReplaceEverything => "W-RESTORE-NEEDS-REPLACE-EVERYTHING",
            Error::RestoreOtherAccount => "W-RESTORE-OTHER-ACCOUNT",
            Error::RestoreNoSafetyCopy => "E-RESTORE-NO-SAFETY-COPY",
            Error::RestoreCannotTell { .. } => "E-RESTORE-CANNOT-TELL",
            Error::RestoreSafetyFolderExists => "E-RESTORE-SAFETY-FOLDER-EXISTS",
            Error::RestoreRecoveryFailed { .. } => "E-RESTORE-RECOVERY-FAILED",
        }
    }

    /// The refused detail key, for the diagnostic log only (ERR-01 item 4).
    pub fn detail_key(&self) -> Option<DetailKey> {
        match self {
            Error::DetailRefused { key } => Some(*key),
            Error::AddressInvalid { .. }
            | Error::StoreReadOnly
            | Error::StoreFailed { .. }
            | Error::Stale
            | Error::NotFound
            | Error::Unreadable { .. }
            | Error::KindExists
            | Error::UnknownKind
            | Error::ChainBroken { .. }
            | Error::RecordsMissing { .. }
            | Error::RecordKeyDestroyed
            | Error::StoreKeyRejected
            | Error::StoreMissing
            | Error::StoreMissingWithCopy { .. }
            | Error::StoreExists
            | Error::StoreFirstRunUnproven
            | Error::StoreFirstRunHoldsData
            | Error::WalCopyFailed { .. }
            | Error::WorkCopyFolderRefused { .. }
            | Error::WorkCopyNoSpace { .. }
            | Error::WorkCopyFailed { .. }
            | Error::WorkCopyRemoveFailed { .. }
            | Error::WorkCopyKept { .. }
            | Error::StoreOriginalChanged { .. }
            | Error::WorkCopyCleanupFailed { .. }
            | Error::StoreOpenFailed { .. }
            | Error::StoreFolderUnreadable { .. }
            | Error::TestBuildRefused
            | Error::StoreTooNew
            | Error::BackupTooNew
            | Error::BackupDamaged
            | Error::BackupBuildRefused
            | Error::BackupFailed { .. }
            | Error::BackupUnconfirmed { .. }
            | Error::BackupTooLarge { .. }
            | Error::BackupRecordsLeftOut { .. }
            | Error::BackupRecordsUnclaimed { .. }
            | Error::BackupUnreadable
            | Error::RestoreRecordUnreadable
            | Error::RestoreTooNew
            | Error::RestoreOtherComputer
            | Error::RestoreInconsistent
            | Error::RestoreOldStranded { .. }
            | Error::RestoreLeftoverFolder { .. }
            | Error::RestoreLeftoverNotEmpty { .. }
            | Error::RestoreLeftoverStoreOpen { .. }
            | Error::RestoreLeftoverRemoveFailed { .. }
            | Error::RestoreLeftovers { .. }
            | Error::RestorePathTooLong
            | Error::RestoreNoComputerId
            | Error::RestoreStoreBusy
            | Error::RestoreStoreChanged
            | Error::RestoreNoHardLinks
            | Error::RestoreBackupChanged
            | Error::RestoreMismatch { .. }
            | Error::RestoreNoSpace { .. }
            | Error::RestoreKeyNotConfirmed
            | Error::RestoreNeedsReplaceEverything
            | Error::RestoreOtherAccount
            | Error::RestoreNoSafetyCopy
            | Error::RestoreCannotTell { .. }
            | Error::RestoreSafetyFolderExists
            | Error::RestoreRecoveryFailed { .. } => None,
        }
    }

    /// The content-free cause for the diagnostic log (ERR-01 item 3); `Cause::None` when the
    /// variant wraps no underlying failure.
    pub fn cause(&self) -> Cause {
        match self {
            Error::StoreFailed { cause }
            | Error::WalCopyFailed { cause }
            | Error::WorkCopyFolderRefused { cause }
            | Error::WorkCopyNoSpace { cause }
            | Error::WorkCopyFailed { cause }
            | Error::WorkCopyRemoveFailed { cause }
            | Error::WorkCopyKept { cause }
            | Error::StoreOriginalChanged { cause }
            | Error::WorkCopyCleanupFailed { cause }
            | Error::StoreOpenFailed { cause }
            | Error::StoreFolderUnreadable { cause }
            | Error::BackupFailed { cause }
            | Error::BackupUnconfirmed { cause }
            | Error::RestoreLeftoverRemoveFailed { cause, .. }
            | Error::RestoreRecoveryFailed { cause } => *cause,
            Error::AddressInvalid { .. }
            | Error::StoreReadOnly
            | Error::Stale
            | Error::NotFound
            | Error::Unreadable { .. }
            | Error::KindExists
            | Error::UnknownKind
            | Error::DetailRefused { .. }
            | Error::ChainBroken { .. }
            | Error::RecordsMissing { .. }
            | Error::RecordKeyDestroyed
            | Error::StoreKeyRejected
            | Error::StoreMissing
            | Error::StoreMissingWithCopy { .. }
            | Error::StoreExists
            | Error::StoreFirstRunUnproven
            | Error::StoreFirstRunHoldsData
            | Error::TestBuildRefused
            | Error::StoreTooNew
            | Error::BackupTooNew
            | Error::BackupDamaged
            | Error::BackupBuildRefused
            | Error::BackupTooLarge { .. }
            | Error::BackupRecordsLeftOut { .. }
            | Error::BackupRecordsUnclaimed { .. }
            | Error::BackupUnreadable
            | Error::RestoreRecordUnreadable
            | Error::RestoreTooNew
            | Error::RestoreOtherComputer
            | Error::RestoreInconsistent
            | Error::RestoreOldStranded { .. }
            | Error::RestoreLeftoverFolder { .. }
            | Error::RestoreLeftoverNotEmpty { .. }
            | Error::RestoreLeftoverStoreOpen { .. }
            | Error::RestoreLeftovers { .. }
            | Error::RestorePathTooLong
            | Error::RestoreNoComputerId
            | Error::RestoreStoreBusy
            | Error::RestoreStoreChanged
            | Error::RestoreNoHardLinks
            | Error::RestoreBackupChanged
            | Error::RestoreMismatch { .. }
            | Error::RestoreNoSpace { .. }
            | Error::RestoreKeyNotConfirmed
            | Error::RestoreNeedsReplaceEverything
            | Error::RestoreOtherAccount
            | Error::RestoreNoSafetyCopy
            | Error::RestoreCannotTell { .. }
            | Error::RestoreSafetyFolderExists => Cause::None,
        }
    }
}

/// Reserved for the encrypted working copy (T103, FR-045).
pub const WORK_COPY_FOLDER: &str = ".meep-damaged";
