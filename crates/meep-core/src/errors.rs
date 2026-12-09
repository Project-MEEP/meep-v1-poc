//! Typed failures of the ports (contracts/ports.md, FR-025, ERR-01). Each one maps to a Fluent
//! message ID (PLAN-26) and has a stable diagnostic code. `Display` is that code, never prose, so
//! no developer text can reach the owner (R10). There are no `From` impls: a library error is
//! never converted with `?`; the storage layer maps it to a `Cause` (ERR-01 item 3).

use crate::detail::DetailKey;
use crate::ids::RecordId;
use crate::messages::{MessageId, OwnerMessage};
use std::fmt;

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

/// What went wrong underneath a storage failure, without any message text (ERR-01 item 3).
/// It goes to the diagnostic log only, never to the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    None,
    /// The kind of an operating-system I/O failure.
    Io(std::io::ErrorKind),
    /// The extended result code of a SQLite failure.
    Sqlite(i32),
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
    /// The record key was destroyed.
    RecordKeyDestroyed,
    /// No key, a wrong key, or not a Meep store; SQLCipher cannot tell these apart (FR-003).
    StoreKeyRejected,
    /// The store file to open does not exist.
    StoreMissing,
    /// Create was asked to write where a store already exists (a programmer error).
    StoreExists,
    /// A first-run marker (`store.creating`) sits beside a store that start-up cannot prove is an
    /// unfinished first run: no key for it on this computer, or records, or history past its first
    /// entry. Nothing is opened or deleted (no-data-loss review XDL8; owner direction with D155 and
    /// D156). The owner may discard it explicitly (`startup::discard_unfinished_first_run`).
    StoreFirstRunUnproven,
    /// Creating or opening the store failed for another reason; the cause is content-free.
    StoreOpenFailed {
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
    /// An owner backup did not finish: writing, verifying, flushing or naming the file failed, so
    /// no backup file was made and the store is unchanged (FR-043, T091). `cause` is content-free.
    BackupFailed {
        cause: Cause,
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
    /// A supplied backup could not be read to the end, for example because the drive holding it was
    /// removed: the source itself failed while the check read it, so nothing is restored and nothing read
    /// from it is kept (owner decision D170, batch 2 B3 option a; the streaming design, condition b). Also a
    /// backup another program saved again, not in the shape Meep writes (owner decision D185).
    BackupUnreadable,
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
            Error::Stale => (MessageId::RecordChanged, Vec::new()),
            Error::NotFound => (MessageId::RecordNotFound, Vec::new()),
            Error::Unreadable { .. } => (MessageId::RecordUnreadable, Vec::new()),
            Error::RecordKeyDestroyed => (MessageId::RecordDeleted, Vec::new()),
            Error::StoreKeyRejected => (MessageId::StoreWrongKey, Vec::new()),
            Error::StoreMissing | Error::StoreOpenFailed { .. } => {
                (MessageId::StoreUnreadable, Vec::new())
            }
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
            Error::StoreFirstRunUnproven => (MessageId::StoreFirstRunUnproven, Vec::new()),
            // D162 pending: the confirmed backup-failed text, until this refusal has its own.
            Error::BackupRecordsUnclaimed { .. } => (MessageId::BackupFailed, Vec::new()),
            Error::KindExists
            | Error::UnknownKind
            | Error::DetailRefused { .. }
            | Error::StoreExists
            | Error::TestBuildRefused
            | Error::BackupBuildRefused => (
                MessageId::InternalError,
                vec![("code", self.diagnostic_code().to_string())],
            ),
        };
        Some(OwnerMessage { id, args })
    }

    /// A short, stable code for developers and support, `E-<AREA>-<CONDITION>` (NAMING.md §2).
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
            Error::ChainBroken { .. } => "E-HISTORY-UNVERIFIED",
            Error::RecordKeyDestroyed => "E-RECORD-DELETED",
            Error::StoreKeyRejected => "E-STORE-KEY-REJECTED",
            Error::StoreMissing => "E-STORE-MISSING",
            Error::StoreExists => "E-STORE-EXISTS",
            Error::StoreFirstRunUnproven => "E-STORE-FIRST-RUN-UNPROVEN",
            Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",
            Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
            Error::StoreTooNew => "E-STORE-TOO-NEW",
            Error::BackupTooNew => "E-BACKUP-TOO-NEW",
            Error::BackupDamaged => "E-BACKUP-DAMAGED",
            Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
            Error::BackupFailed { .. } => "E-BACKUP-FAILED",
            Error::BackupRecordsLeftOut { .. } => "E-BACKUP-RECORDS-LEFT-OUT",
            Error::BackupRecordsUnclaimed { .. } => "E-BACKUP-RECORDS-UNCLAIMED",
            Error::BackupUnreadable => "E-RESTORE-BACKUP-UNREADABLE",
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
            | Error::RecordKeyDestroyed
            | Error::StoreKeyRejected
            | Error::StoreMissing
            | Error::StoreExists
            | Error::StoreFirstRunUnproven
            | Error::StoreOpenFailed { .. }
            | Error::TestBuildRefused
            | Error::StoreTooNew
            | Error::BackupTooNew
            | Error::BackupDamaged
            | Error::BackupBuildRefused
            | Error::BackupFailed { .. }
            | Error::BackupRecordsLeftOut { .. }
            | Error::BackupRecordsUnclaimed { .. }
            | Error::BackupUnreadable => None,
        }
    }

    /// The content-free cause for the diagnostic log (ERR-01 item 3); `Cause::None` when the
    /// variant wraps no underlying failure.
    pub fn cause(&self) -> Cause {
        match self {
            Error::StoreFailed { cause }
            | Error::StoreOpenFailed { cause }
            | Error::BackupFailed { cause } => *cause,
            Error::AddressInvalid { .. }
            | Error::StoreReadOnly
            | Error::Stale
            | Error::NotFound
            | Error::Unreadable { .. }
            | Error::KindExists
            | Error::UnknownKind
            | Error::DetailRefused { .. }
            | Error::ChainBroken { .. }
            | Error::RecordKeyDestroyed
            | Error::StoreKeyRejected
            | Error::StoreMissing
            | Error::StoreExists
            | Error::StoreFirstRunUnproven
            | Error::TestBuildRefused
            | Error::StoreTooNew
            | Error::BackupTooNew
            | Error::BackupDamaged
            | Error::BackupBuildRefused
            | Error::BackupRecordsLeftOut { .. }
            | Error::BackupRecordsUnclaimed { .. }
            | Error::BackupUnreadable => Cause::None,
        }
    }
}
