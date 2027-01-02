//! The closed registry of diagnostic codes (contracts/diagnostic-codes.md). It exists so that a
//! code can be read back from a file, or taken over from a crate that keeps its codes as text,
//! without ever accepting text that is not a registered code (LOG-01 item 6).

use crate::messages::{MessageId, Severity};

/// A registered code. One comes only from an error (ERR-01), from a constant here, or from `find`,
/// which gives back the registry's own text and never the caller's.
///
/// ```
/// use meep_core::{errors::Error, log::{DiagnosticCode, DiagnosticEvent}};
/// let DiagnosticEvent::Error(code) = DiagnosticEvent::from(&Error::NotFound);
/// let _: DiagnosticCode = code;
/// ```
///
/// ```compile_fail
/// use meep_core::{errors::Error, log::{DiagnosticCode, DiagnosticEvent}};
/// let DiagnosticEvent::Error(code) = DiagnosticEvent::from(&Error::NotFound);
/// let _: DiagnosticCode = DiagnosticCode("fake\nentry");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DiagnosticCode(pub(super) &'static str);

impl DiagnosticCode {
    /// A kept log copy from an earlier start could not be checked (#262).
    pub const WAL_REMINDER_SKIPPED: DiagnosticCode = DiagnosticCode("W-WAL-REMINDER-SKIPPED");
    /// A start could not reach the keychain, so it could not tell whether its key is there. Logged
    /// only in the boot log, with `Refusal::KeychainUnreachable` (no owner message of its own). Proposed.
    pub const STORE_KEYCHAIN_UNREACHABLE: DiagnosticCode =
        DiagnosticCode("E-STORE-KEYCHAIN-UNREACHABLE");
    /// A start found no usable key on this computer and asked for the recovery key. Proposed.
    pub const STORE_NEEDS_RECOVERY_KEY: DiagnosticCode =
        DiagnosticCode("E-STORE-NEEDS-RECOVERY-KEY");
    /// A start was told that neither key is available. Proposed.
    pub const STORE_LOST_BOTH_KEYS: DiagnosticCode = DiagnosticCode("E-STORE-LOST-BOTH-KEYS");
    /// The local time offset could not be determined, so times show in UTC (D99-A).
    pub const CLOCK_NO_LOCAL_OFFSET: DiagnosticCode = DiagnosticCode("E-CLOCK-NO-LOCAL-OFFSET");
    /// The Diagnostic log has a gap before the entry with this code. Proposed.
    pub const LOG_ENTRIES_LOST: DiagnosticCode = DiagnosticCode("E-LOG-ENTRIES-LOST");

    /// A panic, with its place. Written by [`super::write_panic`].
    pub const PANIC: DiagnosticCode = DiagnosticCode("E-PANIC");

    /// With a count: rows that lists and log reads left out because they could not be read (D51-C,
    /// D54-A). The code of one unreadable record, because D54-A adds none.
    pub const ROWS_LEFT_OUT: DiagnosticCode = DiagnosticCode("E-RECORD-UNREADABLE");
    /// History entries a newer Meep wrote: kept unchanged, reported once for each opened store (T155).
    pub const HISTORY_NEWER: DiagnosticCode = DiagnosticCode("W-HISTORY-NEWER");
    /// With a count: checkpoints after a deletion that could not finish (D56-A). Proposed.
    pub const CHECKPOINTS_FAILED: DiagnosticCode = DiagnosticCode("W-STORE-CHECKPOINT-FAILED");

    /// A store opened read-only because part of its data file does not read. Proposed.
    pub const STORE_DAMAGED: DiagnosticCode = DiagnosticCode("W-STORE-DAMAGED");
    /// A store opened read-only because a restore past its commit has a step left. Proposed.
    pub const RESTORE_FINISH_PENDING: DiagnosticCode = DiagnosticCode("W-RESTORE-FINISH-PENDING");

    /// The verified backup is in place, but recording it failed, so the last-backup time stays older
    /// (owner decision D98-A). This and the four below are of a backup that counts as made.
    pub const BACKUP_RECORD_FAILED: DiagnosticCode = DiagnosticCode("W-BACKUP-RECORD-FAILED");
    /// Whether a change came after the backup could not be read, so the changes-after messages are
    /// shown, the safe direction.
    pub const BACKUP_CHANGES_UNKNOWN: DiagnosticCode = DiagnosticCode("W-BACKUP-CHANGES-UNKNOWN");
    /// A `.partial` file left by an earlier crash is still there: an ordinary backup could not remove it
    /// (owner decision D103-A) or kept it, because a finished backup's name is a link that may lead to it, or
    /// a rescue backup found it, which removes none. The backup goes on (warn, never block).
    pub const BACKUP_STALE_PARTIAL_KEPT: DiagnosticCode =
        DiagnosticCode("W-BACKUP-STALE-PARTIAL-KEPT");
    /// The backup has its final name, but a folder flush after publishing failed, so the name may not
    /// survive a power loss (review of #140, N3).
    pub const BACKUP_FLUSH_UNCONFIRMED: DiagnosticCode =
        DiagnosticCode("W-BACKUP-FLUSH-UNCONFIRMED");
    /// A rescue backup holds a record at an address no fragment names. A restore of it lists the record and
    /// refuses, until a Meep that names the address reads it (T154; log only).
    pub const BACKUP_ADDRESS_UNNAMED: DiagnosticCode = DiagnosticCode("W-BACKUP-ADDRESS-UNNAMED");

    /// The registered code with exactly this text.
    pub fn find(text: &str) -> Option<DiagnosticCode> {
        DiagnosticCode::registered().find(|code| code.0 == text)
    }

    /// Every registered code.
    pub fn registered() -> impl Iterator<Item = DiagnosticCode> {
        REGISTERED.iter().map(|(code, _)| DiagnosticCode(code))
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// How serious it is: the severity of the owner message it goes with, or its own where it has none. It is
    /// the level of its entries in the Diagnostic log (FR-046).
    pub fn severity(self) -> Severity {
        match REGISTERED.iter().find(|(code, _)| *code == self.0) {
            Some((_, Source::Of(message))) => message.severity(),
            Some((_, Source::Own(severity))) => *severity,
            // No code is made outside the registry; a test holds that for the codes of errors.
            None => Severity::Error,
        }
    }
}

/// Where the severity of a code comes from.
#[derive(Clone, Copy)]
enum Source {
    /// The owner message it goes with, so that the log and the message say the same.
    Of(MessageId),
    /// It has no owner message.
    Own(Severity),
}

macro_rules! codes {
    (@source message $message:ident) => { Source::Of(MessageId::$message) };
    (@source own $severity:ident) => { Source::Own(Severity::$severity) };
    ($($code:literal => $from:ident $name:ident;)+) => {
        /// Every code and where its severity comes from. An error's code goes with the message of
        /// `Error::message`; a test holds the two together.
        const REGISTERED: &[(&str, Source)] = &[$(($code, codes!(@source $from $name))),+];
    };
}

codes! {
    "E-ADDRESS-ALREADY-REGISTERED" => message InternalError;
    "E-ADDRESS-SEGMENT-CHARS" => message AddressInvalidSegment;
    "E-ADDRESS-SEGMENT-COUNT" => message AddressInvalidSegments;
    "E-ADDRESS-UNREGISTERED" => message InternalError;
    "E-BACKUP-BUILD-REFUSED" => message InternalError;
    "E-BACKUP-DAMAGED" => message RestoreBackupDamaged;
    "E-BACKUP-FAILED" => message BackupFailed;
    "E-BACKUP-RECORDS-LEFT-OUT" => message BackupRecordsUnreadableInterim;
    "E-BACKUP-RECORDS-UNCLAIMED" => message BackupFailed;
    "E-BACKUP-TOO-LARGE" => message BackupTooLargeOldHistory;
    "E-BACKUP-TOO-NEW" => message RestoreVersionTooNew;
    "E-BACKUP-UNCONFIRMED" => message BackupUnconfirmed;
    "E-BUILD-TEST-FEATURES" => message InternalError;
    "E-CLOCK-NO-LOCAL-OFFSET" => own Error;
    "E-DETAIL-REFUSED" => message InternalError;
    "E-KIND-EXISTS" => message InternalError;
    "E-KIND-UNKNOWN" => message InternalError;
    "E-LAUNCH-FOLDER-NOT-JUDGED" => message InternalError;
    "E-LAUNCH-FOLDER-REFUSED" => message StartFolderRefused;
    "E-LAUNCH-NO-BROWSER" => message StartNoBrowser;
    "E-LAUNCH-NO-DATA-FOLDER" => message InternalError;
    "E-LAUNCH-NO-LOCK" => message InternalError;
    "E-LOG-ENTRIES-LOST" => own Error;
    "E-PANIC" => own Error;
    "E-RECORD-DELETED" => message RecordUnreadable;
    "E-RECORD-NOT-FOUND" => message RecordNotFound;
    "E-RECORD-STALE" => message RecordChanged;
    "E-RECORD-UNREADABLE" => message RecordUnreadable;
    "E-RESTORE-BACKUP-CHANGED" => message RestoreBackupChanged;
    "E-RESTORE-BACKUP-UNREADABLE" => message RestoreBackupUnreadable;
    "E-RESTORE-CANNOT-TELL" => message RestoreAskOldKey;
    "E-RESTORE-INCONSISTENT" => message RestoreInconsistent;
    "E-RESTORE-KEY-NOT-CONFIRMED" => message InternalError;
    "E-RESTORE-LEFTOVER-FOLDER" => message RestoreLeftoverFolder;
    "E-RESTORE-LEFTOVER-NOT-EMPTY" => message RestoreLeftoverNotEmpty;
    "E-RESTORE-LEFTOVER-REMOVE-FAILED" => message RestoreLeftoverRemoveFailed;
    "E-RESTORE-LEFTOVER-STORE-OPEN" => message RestoreLeftoverStoreOpen;
    "E-RESTORE-LEFTOVERS" => message RestoreLeftovers;
    "E-RESTORE-MISMATCH" => message RestoreMismatch;
    "E-RESTORE-NO-COMPUTER-ID" => message RestoreNoComputerId;
    "E-RESTORE-NO-HARD-LINKS" => message RestoreNoHardLinks;
    "E-RESTORE-NO-SAFETY-COPY" => message RestoreNoSafetyCopy;
    "E-RESTORE-NO-SPACE" => message RestoreNoSpace;
    "E-RESTORE-OLD-STRANDED" => message RestoreOldStranded;
    "E-RESTORE-OTHER-COMPUTER" => message RestoreOtherComputer;
    "E-RESTORE-PATH-TOO-LONG" => message RestorePathTooLong;
    "E-RESTORE-RECORD-UNREADABLE" => message RestoreRecordUnreadable;
    "E-RESTORE-RECOVERY-FAILED" => message RestoreRecoveryFailed;
    "E-RESTORE-SAFETY-FOLDER-EXISTS" => message RestoreSafetyFolderExists;
    "E-RESTORE-STORE-BUSY" => message RestoreStoreBusy;
    "E-RESTORE-STORE-CHANGED" => message RestoreStoreChanged;
    "E-RESTORE-TOO-NEW" => message RestorePlanTooNew;
    "E-STORE-EXISTS" => message InternalError;
    "E-STORE-FIRST-RUN-HOLDS-DATA" => message StoreFirstRunUnproven;
    "E-STORE-FIRST-RUN-UNPROVEN" => message StoreFirstRunUnproven;
    "E-STORE-FOLDER-UNREADABLE" => message StoreFolderUnreadable;
    "E-STORE-KEY-REJECTED" => message StoreWrongKey;
    "E-STORE-KEYCHAIN-UNREACHABLE" => message StoreKeychainUnreachable;
    "E-STORE-LOST-BOTH-KEYS" => message StoreLostBothKeys;
    "E-STORE-MISSING" => message StoreUnreadable;
    "E-STORE-MISSING-WITH-COPY" => message StoreMissingWithCopy;
    "E-STORE-NEEDS-RECOVERY-KEY" => message StoreNeedsRecoveryKey;
    "E-STORE-OPEN-FAILED" => message StoreUnreadable;
    "E-STORE-ORIGINAL-CHANGED" => message StoreOriginalChanged;
    "E-STORE-READ-ONLY" => message StoreReadOnly;
    "E-STORE-TOO-NEW" => message StoreVersionTooNew;
    "E-STORE-WRITE-FAILED" => message SaveFailed;
    "E-WAL-COPY-FAILED" => message WalCopyFailed;
    "E-WEB-NO-ADDRESS" => message StartNoAddress;
    "E-WEB-NO-RANDOM" => message InternalError;
    "E-WEB-NO-RUNTIME" => message InternalError;
    "E-WEB-PORT-NOT-EXCLUSIVE" => message StartNoAddress;
    "E-WORK-COPY-CLEANUP-FAILED" => message WorkCopyCleanupFailed;
    "E-WORK-COPY-FAILED" => message WorkCopyFailed;
    "E-WORK-COPY-FOLDER-REFUSED" => message WorkCopyFolderRefused;
    "E-WORK-COPY-NO-SPACE" => message WorkCopyNoSpace;
    "E-WORK-COPY-REMOVE-FAILED" => message WorkCopyRemoveFailed;
    "W-BACKUP-ADDRESS-UNNAMED" => own Warning;
    "W-BACKUP-CHANGES-UNKNOWN" => message BackupChangesAfter;
    "W-BACKUP-FLUSH-UNCONFIRMED" => own Warning;
    "W-BACKUP-RECORD-FAILED" => own Warning;
    "W-BACKUP-STALE-PARTIAL-KEPT" => own Warning;
    "W-HISTORY-NEWER" => message HistoryFromNewerVersion;
    "W-HISTORY-UNVERIFIED" => message HistoryDoesNotVerify;
    "W-RECORDS-MISSING" => message RecordsMissingReadonly;
    "W-RESTORE-FINISH-PENDING" => message RestoreFinishedReadOnly;
    "W-RESTORE-NEEDS-REPLACE-EVERYTHING" => message RestoreNeedsReplaceEverything;
    "W-RESTORE-OTHER-ACCOUNT" => message RestoreOtherAccount;
    "W-STORE-CHECKPOINT-FAILED" => own Warning;
    "W-STORE-DAMAGED" => message StoreDamagedReadonlyInterim;
    "W-WAL-REMINDER-SKIPPED" => own Warning;
    "W-WORK-COPY-KEPT" => message WorkCopyKept;
}
