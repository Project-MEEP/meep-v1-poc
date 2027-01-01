//! Fluent message IDs for every owner-facing foundation message (R10, PLAN-26).
//! The wording lives only in `crates/meep-web/locales/en/foundation.ftl`, never in code.

macro_rules! messages {
    ($($variant:ident => $id:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum MessageId {
            $($variant),+
        }

        impl MessageId {
            /// Every message, in the order of contracts/owner-messages.md.
            pub const ALL: &'static [MessageId] = &[$(MessageId::$variant),+];

            /// The Fluent message ID used in the catalog.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(MessageId::$variant => $id),+
                }
            }
        }
    };
}

messages! {
    StoreAlreadyOpen => "store-already-open",
    FirstRunRestarted => "first-run-restarted",
    FirstRunConfirm => "first-run-confirm",
    StoreCreatedRecoveryKey => "store-created-recovery-key",
    StoreNeedsRecoveryKey => "store-needs-recovery-key",
    StoreKeychainUnreachable => "store-keychain-unreachable",
    StoreLostBothKeys => "store-lost-both-keys",
    StoreWrongKey => "store-wrong-key",
    StoreDamagedReadonly => "store-damaged-readonly",
    StoreDamagedReadonlyInterim => "store-damaged-readonly-interim",
    WorkCopyFolderRefused => "work-copy-folder-refused",
    WorkCopyNoSpace => "work-copy-no-space",
    WorkCopyFailed => "work-copy-failed",
    WorkCopyRemoveFailed => "work-copy-remove-failed",
    WorkCopyKept => "work-copy-kept",
    StoreOriginalChanged => "store-original-changed",
    WalCopyFailed => "wal-copy-failed",
    WalCopyKept => "wal-copy-kept",
    StoreMissingWithCopy => "store-missing-with-copy",
    WorkCopyCleanupFailed => "work-copy-cleanup-failed",
    StoreUnreadable => "store-unreadable",
    StoreFolderUnreadable => "store-folder-unreadable",
    StoreFirstRunUnproven => "store-first-run-unproven",
    StoreVersionTooNew => "store-version-too-new",
    HistoryDoesNotVerify => "history-does-not-verify",
    HistoryFromNewerVersion => "history-from-newer-version",
    RecordsMissingReadonly => "records-missing-readonly",
    BackupNotEncryptedWarning => "backup-not-encrypted-warning",
    BackupMade => "backup-made",
    RescueBackupMade => "rescue-backup-made",
    RescueBackupAlreadyThere => "rescue-backup-already-there",
    BackupUnconfirmed => "backup-unconfirmed",
    BackupChangesAfter => "backup-changes-after",
    BackupMakeAnother => "backup-make-another",
    BackupFailed => "backup-failed",
    BackupTooLarge => "backup-too-large",
    BackupTooLargeOldHistory => "backup-too-large-old-history",
    BackupNearlyTooLarge => "backup-nearly-too-large",
    BackupOldHistoryUnknown => "backup-old-history-unknown",
    BackupOldHistoryMissing => "backup-old-history-missing",
    BackupRecordsUnreadable => "backup-records-unreadable",
    BackupRecordsUnreadableInterim => "backup-records-unreadable-interim",
    LastSuccessfulBackup => "last-successful-backup",
    LastSuccessfulBackupNone => "last-successful-backup-none",
    RestoreNeedsReplaceEverything => "restore-needs-replace-everything",
    RestoreGoesBack => "restore-goes-back",
    RestoreSameHistory => "restore-same-history",
    RestoreCannotCompare => "restore-cannot-compare",
    RestoreOtherAccount => "restore-other-account",
    RestoreRefused => "restore-refused",
    RestoreVersionTooNew => "restore-version-too-new",
    RestoreBackupDamaged => "restore-backup-damaged",
    RestoreBackupUnreadable => "restore-backup-unreadable",
    RestoreRescueWarning => "restore-rescue-warning",
    RestoreUnknownParts => "restore-unknown-parts",
    RestoreLaterBackupsTooLarge => "restore-later-backups-too-large",
    RestoreNewRecoveryKey => "restore-new-recovery-key",
    RestoreRecordUnreadable => "restore-record-unreadable",
    RestoreInconsistent => "restore-inconsistent",
    RestoreOldStranded => "restore-old-stranded",
    RestoreOtherComputer => "restore-other-computer",
    RestorePlanTooNew => "restore-plan-too-new",
    RestoreLeftoverFolder => "restore-leftover-folder",
    RestoreLeftoverNotEmpty => "restore-leftover-not-empty",
    RestoreLeftoverStoreOpen => "restore-leftover-store-open",
    RestoreLeftoverRemoveFailed => "restore-leftover-remove-failed",
    RestoreLeftovers => "restore-leftovers",
    RestorePathTooLong => "restore-path-too-long",
    RestoreNoComputerId => "restore-no-computer-id",
    RestoreStoreBusy => "restore-store-busy",
    RestoreStoreChanged => "restore-store-changed",
    RestoreNotUndone => "restore-not-undone",
    RestoreNoHardLinks => "restore-no-hard-links",
    RestoreBackupChanged => "restore-backup-changed",
    RestoreMismatch => "restore-mismatch",
    RestoreNoSpace => "restore-no-space",
    RestoreKeyNotUsed => "restore-key-not-used",
    RestoreReplaced => "restore-replaced",
    RestoreReplacedUnverified => "restore-replaced-unverified",
    RestoreNoSafetyCopy => "restore-no-safety-copy",
    RestoreCannotTell => "restore-cannot-tell",
    RestoreAskOldKey => "restore-ask-old-key",
    RestoreAskNewKey => "restore-ask-new-key",
    RestoreUndoneAtStart => "restore-undone-at-start",
    RestoreFinishedAtStart => "restore-finished-at-start",
    RestoreFinishedAtStartUnverified => "restore-finished-at-start-unverified",
    RestoreRecoveryFailed => "restore-recovery-failed",
    RestoreFinishedReadOnly => "restore-finished-read-only",
    RestoreSafetyFolderExists => "restore-safety-folder-exists",
    RestoreLiveUnreadable => "restore-live-unreadable",
    RecoveryKeyConfirm => "recovery-key-confirm",
    RecoveryKeyMismatchGroup => "recovery-key-mismatch-group",
    AddressInvalidSegments => "address-invalid-segments",
    AddressInvalidSegment => "address-invalid-segment",
    SaveFailed => "save-failed",
    StoreReadOnly => "store-read-only",
    RequestRefused => "request-refused",
    RecordChanged => "record-changed",
    RecordNotFound => "record-not-found",
    RecordUnreadable => "record-unreadable",
    RecordDeleted => "record-deleted",
    InternalError => "internal-error",
    StoreRecoveredNewKey => "store-recovered-new-key",
    StoreRecoveredKeyNotStored => "store-recovered-key-not-stored",
    RecoveryKeyGroupMistyped => "recovery-key-group-mistyped",
    RecoveryKeyId => "recovery-key-id",
    RecordDeleteBackupsNote => "record-delete-backups-note",
    RecoveryKeyNotValid => "recovery-key-not-valid",
    LaunchCheckFailed => "launch-check-failed",
    LaunchNeedsJavascript => "launch-needs-javascript",
    StartNoAddress => "start-no-address",
    StartNoBrowser => "start-no-browser",
    StartFolderRefused => "start-folder-refused",
    StartNoSignIn => "start-no-sign-in",
    StartNotOnMacs => "start-not-on-macs",
    StartWaiting => "start-waiting",
    StoreInSyncFolder => "store-in-sync-folder",
    NoticeNotSaved => "notice-not-saved",
    NoticeUnknown => "notice-unknown",
}

/// A message to show the owner: its ID and the named values the catalog text uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerMessage {
    pub id: MessageId,
    pub args: Vec<(&'static str, String)>,
}
