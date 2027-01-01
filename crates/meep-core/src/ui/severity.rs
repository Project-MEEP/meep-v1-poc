//! How serious each message is (spec 010 T005; FR-033, UIP-5, ERR-01 item 7). The severity decides where
//! a message shows, how it is announced and how it is styled; nothing here knows about pages.
//!
//! The table to review is `specs/010-shared-ui/contracts/message-severity.md`; the tests hold this
//! code to it. A row stays marked Proposed until the owner has confirmed it.

use crate::messages::MessageId;

/// The four levels of ERR-01 item 7, from the least serious to the most.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// It worked, or it is a fact, a label or the next step.
    Info,
    /// Meep goes on, or asks first, but something is missing, lost or at risk. A store that can only be read too.
    Warning,
    /// What was asked for did not happen. Meep itself goes on.
    Error,
    /// Meep did not start, or the store cannot be opened, or not yet.
    Blocking,
}

/// The severity of `message`. There is no default case, so a new message without a severity does not
/// compile (FR-033), and the lint refuses one that is added later.
#[deny(clippy::wildcard_enum_match_arm)]
pub const fn severity_of(message: MessageId) -> Severity {
    match message {
        MessageId::FirstRunConfirm => Severity::Info, // Proposed
        MessageId::BackupMade => Severity::Info,      // Proposed
        MessageId::BackupMakeAnother => Severity::Info, // Proposed
        MessageId::LastSuccessfulBackup => Severity::Info, // Proposed
        MessageId::RestoreSameHistory => Severity::Info, // Proposed
        MessageId::RestoreKeyNotUsed => Severity::Info, // Proposed
        MessageId::RestoreReplaced => Severity::Info, // Proposed
        MessageId::RestoreFinishedAtStart => Severity::Info, // Proposed
        MessageId::RecoveryKeyConfirm => Severity::Info, // Proposed
        MessageId::StoreRecoveredNewKey => Severity::Info, // Proposed
        MessageId::RecoveryKeyId => Severity::Info,   // Proposed
        MessageId::StartWaiting => Severity::Info,    // Proposed

        MessageId::FirstRunRestarted => Severity::Warning, // Proposed
        MessageId::StoreCreatedRecoveryKey => Severity::Warning, // Proposed
        MessageId::StoreDamagedReadonly => Severity::Warning, // Proposed
        MessageId::StoreDamagedReadonlyInterim => Severity::Warning, // Proposed
        MessageId::WalCopyKept => Severity::Warning,       // Proposed
        MessageId::HistoryDoesNotVerify => Severity::Warning, // Proposed
        MessageId::RecordsMissingReadonly => Severity::Warning, // Proposed
        MessageId::BackupNotEncryptedWarning => Severity::Warning, // Proposed
        MessageId::RescueBackupMade => Severity::Warning,  // Proposed
        MessageId::RescueBackupAlreadyThere => Severity::Warning, // Proposed
        MessageId::BackupChangesAfter => Severity::Warning, // Proposed
        MessageId::BackupNearlyTooLarge => Severity::Warning, // Proposed
        MessageId::BackupOldHistoryUnknown => Severity::Warning, // Proposed
        MessageId::BackupOldHistoryMissing => Severity::Warning, // Proposed
        MessageId::LastSuccessfulBackupNone => Severity::Warning, // Proposed
        MessageId::RestoreNeedsReplaceEverything => Severity::Warning, // Proposed
        MessageId::RestoreGoesBack => Severity::Warning,   // Proposed
        MessageId::RestoreCannotCompare => Severity::Warning, // Proposed
        MessageId::RestoreOtherAccount => Severity::Warning, // Proposed
        MessageId::RestoreRescueWarning => Severity::Warning, // Proposed
        MessageId::RestoreUnknownParts => Severity::Warning, // Proposed
        MessageId::RestoreLaterBackupsTooLarge => Severity::Warning, // Proposed
        MessageId::RestoreNewRecoveryKey => Severity::Warning, // Proposed
        MessageId::RestoreReplacedUnverified => Severity::Warning, // Proposed
        MessageId::RestoreUndoneAtStart => Severity::Warning, // Proposed
        MessageId::RestoreFinishedAtStartUnverified => Severity::Warning, // Proposed
        MessageId::RestoreFinishedReadOnly => Severity::Warning, // Proposed
        MessageId::RestoreLiveUnreadable => Severity::Warning, // Proposed
        MessageId::StoreRecoveredKeyNotStored => Severity::Warning, // Proposed
        MessageId::RecordDeleteBackupsNote => Severity::Warning, // Proposed
        MessageId::StoreInSyncFolder => Severity::Warning, // Proposed

        MessageId::BackupUnconfirmed => Severity::Error, // Proposed
        MessageId::BackupFailed => Severity::Error,      // Proposed
        MessageId::BackupTooLarge => Severity::Error,    // Proposed
        MessageId::BackupTooLargeOldHistory => Severity::Error, // Proposed
        MessageId::BackupRecordsUnreadable => Severity::Error, // Proposed
        MessageId::BackupRecordsUnreadableInterim => Severity::Error, // Proposed
        MessageId::RestoreRefused => Severity::Error,    // Proposed
        MessageId::RestoreVersionTooNew => Severity::Error, // Proposed
        MessageId::RestoreBackupDamaged => Severity::Error, // Proposed
        MessageId::RestoreBackupUnreadable => Severity::Error, // Proposed
        MessageId::RestoreLeftoverNotEmpty => Severity::Error, // Proposed
        MessageId::RestoreLeftoverStoreOpen => Severity::Error, // Proposed
        MessageId::RestoreLeftoverRemoveFailed => Severity::Error, // Proposed
        MessageId::RestoreLeftovers => Severity::Error,  // Proposed
        MessageId::RestorePathTooLong => Severity::Error, // Proposed
        MessageId::RestoreNoComputerId => Severity::Error, // Proposed
        MessageId::RestoreStoreBusy => Severity::Error,  // Proposed
        MessageId::RestoreStoreChanged => Severity::Error, // Proposed
        MessageId::RestoreNoHardLinks => Severity::Error, // Proposed
        MessageId::RestoreBackupChanged => Severity::Error, // Proposed
        MessageId::RestoreMismatch => Severity::Error,   // Proposed
        MessageId::RestoreNoSpace => Severity::Error,    // Proposed
        MessageId::RestoreNoSafetyCopy => Severity::Error, // Proposed
        MessageId::RestoreSafetyFolderExists => Severity::Error, // Proposed
        MessageId::RecoveryKeyMismatchGroup => Severity::Error, // Proposed
        MessageId::AddressInvalidSegments => Severity::Error, // Proposed
        MessageId::AddressInvalidSegment => Severity::Error, // Proposed
        MessageId::SaveFailed => Severity::Error,        // Proposed
        MessageId::StoreReadOnly => Severity::Error,     // Proposed
        MessageId::RequestRefused => Severity::Error,    // Proposed
        MessageId::RecordChanged => Severity::Error,     // Proposed
        MessageId::RecordNotFound => Severity::Error,    // Proposed
        MessageId::RecordUnreadable => Severity::Error,  // Proposed
        MessageId::RecordDeleted => Severity::Error,     // Proposed
        MessageId::InternalError => Severity::Error,     // Proposed
        MessageId::RecoveryKeyGroupMistyped => Severity::Error, // Proposed
        MessageId::RecoveryKeyNotValid => Severity::Error, // Proposed

        MessageId::StoreAlreadyOpen => Severity::Blocking, // Proposed
        MessageId::StoreNeedsRecoveryKey => Severity::Blocking, // Proposed
        MessageId::StoreKeychainUnreachable => Severity::Blocking, // Proposed
        MessageId::StoreLostBothKeys => Severity::Blocking, // Proposed
        MessageId::StoreWrongKey => Severity::Blocking,    // Proposed
        MessageId::WorkCopyFolderRefused => Severity::Blocking, // Proposed
        MessageId::WorkCopyNoSpace => Severity::Blocking,  // Proposed
        MessageId::WorkCopyFailed => Severity::Blocking,   // Proposed
        MessageId::WorkCopyRemoveFailed => Severity::Blocking, // Proposed
        MessageId::StoreOriginalChanged => Severity::Blocking, // Proposed
        MessageId::WalCopyFailed => Severity::Blocking,    // Proposed
        MessageId::StoreMissingWithCopy => Severity::Blocking, // Proposed
        MessageId::WorkCopyCleanupFailed => Severity::Blocking, // Proposed
        MessageId::StoreUnreadable => Severity::Blocking,  // Proposed
        MessageId::StoreFirstRunUnproven => Severity::Blocking, // Proposed
        MessageId::StoreVersionTooNew => Severity::Blocking, // Proposed
        MessageId::RestoreRecordUnreadable => Severity::Blocking, // Proposed
        MessageId::RestoreInconsistent => Severity::Blocking, // Proposed
        MessageId::RestoreOldStranded => Severity::Blocking, // Proposed
        MessageId::RestoreOtherComputer => Severity::Blocking, // Proposed
        MessageId::RestorePlanTooNew => Severity::Blocking, // Proposed
        MessageId::RestoreLeftoverFolder => Severity::Blocking, // Proposed
        MessageId::RestoreNotUndone => Severity::Blocking, // Proposed
        MessageId::RestoreCannotTell => Severity::Blocking, // Proposed
        MessageId::RestoreAskOldKey => Severity::Blocking, // Proposed
        MessageId::RestoreAskNewKey => Severity::Blocking, // Proposed
        MessageId::RestoreRecoveryFailed => Severity::Blocking, // Proposed
        MessageId::LaunchCheckFailed => Severity::Blocking, // Proposed
        MessageId::LaunchNeedsJavascript => Severity::Blocking, // Proposed
        MessageId::StartNoAddress => Severity::Blocking,   // Proposed
        MessageId::StartNoBrowser => Severity::Blocking,   // Proposed
        MessageId::StartFolderRefused => Severity::Blocking, // Proposed
        MessageId::StartNoSignIn => Severity::Blocking,    // Proposed
        MessageId::StartNotOnMacs => Severity::Blocking,   // Proposed
    }
}
