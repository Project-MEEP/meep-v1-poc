//! Fluent message IDs for every owner-facing message and label (R10, PLAN-26).
//! The wording lives only in `crates/meep-web/locales/en/`, never in code: `foundation.ftl` for the foundation,
//! `ui.ftl` for the screens of spec 010.

use crate::detail::{StoredValueError, closed_set, code_grammar};
use std::fmt;

closed_set! {
    /// How serious a message is, from the least to the most (spec 010 FR-033, ERR-01 item 7). It decides where a
    /// message shows, how it is announced and how it is styled, and it is the level of a Diagnostic log entry
    /// (spec 002 FR-046). There is no other set of levels.
    ///
    /// - `Info`: it worked, or it is a fact, a label or the next step.
    /// - `Warning`: Meep goes on, or asks first, but something is missing, lost or at risk. A store that can only be
    ///   read too.
    /// - `Error`: what was asked for did not happen. Meep itself goes on.
    /// - `Blocking`: Meep did not start, or the store cannot be opened, or not yet.
    Severity ['-'] {
        Info => "info",
        Warning => "warning",
        Error => "error",
        Blocking => "blocking",
    }
}

macro_rules! messages {
    ($($variant:ident => $id:literal, $severity:ident;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum MessageId {
            $($variant),+
        }

        impl MessageId {
            /// Every message: the foundation's in the order of contracts/owner-messages.md, then the screens'.
            pub const ALL: &'static [MessageId] = &[$(MessageId::$variant),+];

            /// The Fluent message ID used in the catalog.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(MessageId::$variant => $id),+
                }
            }

            /// How serious it is. The reviewed table is spec 010, contracts/message-severity.md; a test holds
            /// this list to it.
            pub const fn severity(self) -> Severity {
                match self {
                    $(MessageId::$variant => Severity::$severity),+
                }
            }
        }
    };
}

messages! {
    StoreAlreadyOpen => "store-already-open", Blocking;
    FirstRunRestarted => "first-run-restarted", Warning;
    FirstRunConfirm => "first-run-confirm", Info;
    FirstRunTitle => "first-run-title", Info;
    FirstRunShowKey => "first-run-show-key", Info;
    FirstRunFinish => "first-run-finish", Info;
    FirstRunKeyShownBefore => "first-run-key-shown-before", Warning;
    StoreCreatedRecoveryKey => "store-created-recovery-key", Warning;
    RecoveryKeyPrint => "recovery-key-print", Warning;
    RecoveryKeyField => "recovery-key-field", Info;
    MeepOpen => "meep-open", Info;
    CloseMeep => "close-meep", Info;
    MeepClosed => "meep-closed", Info;
    StoreNeedsRecoveryKey => "store-needs-recovery-key", Blocking;
    StoreKeychainUnreachable => "store-keychain-unreachable", Blocking;
    StoreLostBothKeys => "store-lost-both-keys", Blocking;
    StoreWrongKey => "store-wrong-key", Blocking;
    StoreDamagedReadonly => "store-damaged-readonly", Warning;
    StoreDamagedReadonlyInterim => "store-damaged-readonly-interim", Warning;
    WorkCopyFolderRefused => "work-copy-folder-refused", Blocking;
    WorkCopyNoSpace => "work-copy-no-space", Blocking;
    WorkCopyFailed => "work-copy-failed", Blocking;
    WorkCopyRemoveFailed => "work-copy-remove-failed", Blocking;
    WorkCopyKept => "work-copy-kept", Warning;
    StoreOriginalChanged => "store-original-changed", Blocking;
    WalCopyFailed => "wal-copy-failed", Blocking;
    WalCopyKept => "wal-copy-kept", Warning;
    StoreMissingWithCopy => "store-missing-with-copy", Blocking;
    WorkCopyCleanupFailed => "work-copy-cleanup-failed", Blocking;
    StoreUnreadable => "store-unreadable", Blocking;
    StoreFolderUnreadable => "store-folder-unreadable", Blocking;
    StoreFirstRunUnproven => "store-first-run-unproven", Blocking;
    StoreVersionTooNew => "store-version-too-new", Blocking;
    HistoryDoesNotVerify => "history-does-not-verify", Warning;
    HistoryFromNewerVersion => "history-from-newer-version", Warning;
    RecordsMissingReadonly => "records-missing-readonly", Warning;
    BackupNotEncryptedWarning => "backup-not-encrypted-warning", Warning;
    BackupMade => "backup-made", Info;
    RescueBackupMade => "rescue-backup-made", Warning;
    RescueBackupAlreadyThere => "rescue-backup-already-there", Warning;
    BackupUnconfirmed => "backup-unconfirmed", Error;
    BackupChangesAfter => "backup-changes-after", Warning;
    BackupMakeAnother => "backup-make-another", Info;
    BackupFailed => "backup-failed", Error;
    BackupTooLarge => "backup-too-large", Error;
    BackupTooLargeOldHistory => "backup-too-large-old-history", Error;
    BackupNearlyTooLarge => "backup-nearly-too-large", Warning;
    BackupOldHistoryUnknown => "backup-old-history-unknown", Warning;
    BackupOldHistoryMissing => "backup-old-history-missing", Warning;
    BackupRecordsUnreadable => "backup-records-unreadable", Error;
    BackupRecordsUnreadableInterim => "backup-records-unreadable-interim", Error;
    LastSuccessfulBackup => "last-successful-backup", Info;
    LastSuccessfulBackupNone => "last-successful-backup-none", Warning;
    RestoreNeedsReplaceEverything => "restore-needs-replace-everything", Warning;
    RestoreGoesBack => "restore-goes-back", Warning;
    RestoreSameHistory => "restore-same-history", Info;
    RestoreCannotCompare => "restore-cannot-compare", Warning;
    RestoreOtherAccount => "restore-other-account", Warning;
    RestoreRefused => "restore-refused", Error;
    RestoreVersionTooNew => "restore-version-too-new", Error;
    RestoreBackupDamaged => "restore-backup-damaged", Error;
    RestoreBackupUnreadable => "restore-backup-unreadable", Error;
    RestoreRescueWarning => "restore-rescue-warning", Warning;
    RestoreUnknownParts => "restore-unknown-parts", Warning;
    RestoreLaterBackupsTooLarge => "restore-later-backups-too-large", Warning;
    RestoreNewRecoveryKey => "restore-new-recovery-key", Warning;
    RestoreRecordUnreadable => "restore-record-unreadable", Blocking;
    RestoreInconsistent => "restore-inconsistent", Blocking;
    RestoreOldStranded => "restore-old-stranded", Blocking;
    RestoreOtherComputer => "restore-other-computer", Blocking;
    RestorePlanTooNew => "restore-plan-too-new", Blocking;
    RestoreLeftoverFolder => "restore-leftover-folder", Blocking;
    RestoreLeftoverNotEmpty => "restore-leftover-not-empty", Error;
    RestoreLeftoverStoreOpen => "restore-leftover-store-open", Error;
    RestoreLeftoverRemoveFailed => "restore-leftover-remove-failed", Error;
    RestoreLeftovers => "restore-leftovers", Error;
    RestorePathTooLong => "restore-path-too-long", Error;
    RestoreNoComputerId => "restore-no-computer-id", Error;
    RestoreStoreBusy => "restore-store-busy", Error;
    RestoreStoreChanged => "restore-store-changed", Error;
    RestoreNotUndone => "restore-not-undone", Blocking;
    RestoreNoHardLinks => "restore-no-hard-links", Error;
    RestoreBackupChanged => "restore-backup-changed", Error;
    RestoreMismatch => "restore-mismatch", Error;
    RestoreNoSpace => "restore-no-space", Error;
    RestoreKeyNotUsed => "restore-key-not-used", Info;
    RestoreReplaced => "restore-replaced", Info;
    RestoreReplacedUnverified => "restore-replaced-unverified", Warning;
    RestoreNoSafetyCopy => "restore-no-safety-copy", Error;
    RestoreCannotTell => "restore-cannot-tell", Blocking;
    RestoreAskOldKey => "restore-ask-old-key", Blocking;
    RestoreAskNewKey => "restore-ask-new-key", Blocking;
    RestoreUndoneAtStart => "restore-undone-at-start", Warning;
    RestoreFinishedAtStart => "restore-finished-at-start", Info;
    RestoreFinishedAtStartUnverified => "restore-finished-at-start-unverified", Warning;
    RestoreRecoveryFailed => "restore-recovery-failed", Blocking;
    RestoreFinishedReadOnly => "restore-finished-read-only", Warning;
    RestoreSafetyFolderExists => "restore-safety-folder-exists", Error;
    RestoreLiveUnreadable => "restore-live-unreadable", Warning;
    RecoveryKeyConfirm => "recovery-key-confirm", Info;
    RecoveryKeyMismatchGroup => "recovery-key-mismatch-group", Error;
    AddressInvalidSegments => "address-invalid-segments", Error;
    AddressInvalidSegment => "address-invalid-segment", Error;
    SaveFailed => "save-failed", Error;
    StoreReadOnly => "store-read-only", Error;
    RequestRefused => "request-refused", Error;
    RecordChanged => "record-changed", Error;
    RecordNotFound => "record-not-found", Error;
    RecordUnreadable => "record-unreadable", Error;
    RecordDeleted => "record-deleted", Error;
    InternalError => "internal-error", Error;
    StoreRecoveredNewKey => "store-recovered-new-key", Info;
    StoreRecoveredKeyNotStored => "store-recovered-key-not-stored", Warning;
    RecoveryKeyGroupMistyped => "recovery-key-group-mistyped", Error;
    RecoveryKeyId => "recovery-key-id", Info;
    RecordDeleteBackupsNote => "record-delete-backups-note", Warning;
    RecoveryKeyNotValid => "recovery-key-not-valid", Error;
    LaunchCheckFailed => "launch-check-failed", Blocking;
    LaunchNeedsJavascript => "launch-needs-javascript", Blocking;
    FormNeedsJavascript => "form-needs-javascript", Info;
    PageCheckFailed => "page-check-failed", Error;
    StartNoAddress => "start-no-address", Blocking;
    StartNoBrowser => "start-no-browser", Blocking;
    StartFolderRefused => "start-folder-refused", Blocking;
    StartNoSignIn => "start-no-sign-in", Blocking;
    StartNotOnMacs => "start-not-on-macs", Blocking;
    StartWaiting => "start-waiting", Info;
    StoreInSyncFolder => "store-in-sync-folder", Warning;
    LogTitle => "log-title", Info;
    LogIntro => "log-intro", Info;
    LogAliasNote => "log-alias-note", Info;
    LogFilterSeverity => "log-filter-severity", Info;
    LogFilterCode => "log-filter-code", Info;
    LogFilterArea => "log-filter-area", Info;
    LogFilterTime => "log-filter-time", Info;
    LogFilterAny => "log-filter-any", Info;
    LogTimeDay => "log-time-day", Info;
    LogTimeWeek => "log-time-week", Info;
    LogTimeMonth => "log-time-month", Info;
    LogSeverityInfo => "log-severity-info", Info;
    LogSeverityWarning => "log-severity-warning", Info;
    LogSeverityError => "log-severity-error", Info;
    LogSeverityBlocking => "log-severity-blocking", Info;
    LogFilterApply => "log-filter-apply", Info;
    LogFilterClear => "log-filter-clear", Info;
    LogCount => "log-count", Info;
    LogColumnNumber => "log-column-number", Info;
    LogColumnTime => "log-column-time", Info;
    LogColumnTimeUtc => "log-column-time-utc", Info;
    LogColumnSeverity => "log-column-severity", Info;
    LogColumnCode => "log-column-code", Info;
    LogColumnArea => "log-column-area", Info;
    LogColumnRecord => "log-column-record", Info;
    LogColumnDetails => "log-column-details", Info;
    LogOlder => "log-older", Info;
    LogNewest => "log-newest", Info;
    LogEmpty => "log-empty", Info;
    LogNoneMatch => "log-none-match", Info;
    LogNotKept => "log-not-kept", Info;
    LogDownloadCsv => "log-download-csv", Info;
    LogDownloadMarkdown => "log-download-markdown", Info;
    LogPrint => "log-print", Info;
    LogPrintHow => "log-print-how", Info;
    LogPrintTitle => "log-print-title", Info;
    LogPrintButton => "log-print-button", Info;
    LogPrintBack => "log-print-back", Info;
    LogMadeAt => "log-made-at", Info;
    LogMadeFilter => "log-made-filter", Info;
    LogFilterUnknown => "log-filter-unknown", Warning;
    LogUnreadable => "log-unreadable", Warning;
    LogTooNew => "log-too-new", Warning;
    LogEntriesLeftOut => "log-entries-left-out", Warning;
    LogFileNotEncrypted => "log-file-not-encrypted", Warning;
    LogPrintLimited => "log-print-limited", Warning;
}

/// A message to show the owner: its ID and the named values the catalog text uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerMessage {
    pub id: MessageId,
    pub args: Vec<(&'static str, String)>,
}
