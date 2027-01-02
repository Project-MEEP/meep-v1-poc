//! Error to message mapping and the stable diagnostic code (FR-025, PLAN-26, ERR-01).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::detail::DetailKey;
use meep_core::errors::{AddressReason, Cause, Error, OpenStep, RestoreFolder, RestoreKeyFor};
use meep_core::ids::RecordId;
use meep_core::log::{self, DiagnosticCode};
use meep_core::messages::{MessageId, Severity};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;

fn id_of(e: &Error) -> Option<MessageId> {
    e.message().map(|m| m.id)
}

// 1315#S9.2: these matches have no wildcard arm on purpose. Adding a variant to `Error` or
// `AddressReason` fails to compile here until it is numbered and given its code, and a test fails
// until `every_error()` has a sample of it. Variant counts are read from `src/errors.rs`.

fn ordinal(e: &Error) -> usize {
    match e {
        Error::AddressInvalid { .. } => 0,
        Error::StoreReadOnly => 1,
        Error::StoreFailed { .. } => 2,
        Error::Stale => 3,
        Error::NotFound => 4,
        Error::Unreadable { .. } => 5,
        Error::KindExists => 6,
        Error::UnknownKind => 7,
        Error::DetailRefused { .. } => 8,
        Error::ChainBroken { .. } => 9,
        Error::RecordKeyDestroyed => 10,
        Error::StoreKeyRejected => 11,
        Error::WorkCopyFolderRefused { .. } => 50,
        Error::WorkCopyNoSpace { .. } => 51,
        Error::WorkCopyFailed { .. } => 52,
        Error::WorkCopyRemoveFailed { .. } => 53,
        Error::StoreOriginalChanged { .. } => 54,
        Error::StoreMissing => 12,
        Error::StoreMissingWithCopy { .. } => 56,
        Error::WalCopyFailed { .. } => 59,
        Error::WorkCopyCleanupFailed { .. } => 49,
        Error::StoreExists => 13,
        Error::StoreFirstRunUnproven => 23,
        Error::StoreOpenFailed { .. } => 14,
        Error::TestBuildRefused => 15,
        Error::StoreTooNew => 16,
        Error::BackupTooNew => 17,
        Error::BackupDamaged => 18,
        Error::BackupBuildRefused => 19,
        Error::BackupFailed { .. } => 20,
        Error::BackupRecordsLeftOut { .. } => 21,
        Error::BackupRecordsUnclaimed { .. } => 22,
        Error::BackupUnreadable => 24,
        Error::RestoreRecordUnreadable => 25,
        Error::RestoreTooNew => 26,
        Error::RestoreOtherComputer => 27,
        Error::RestoreInconsistent => 28,
        Error::RestoreOldStranded { .. } => 29,
        Error::RestoreLeftoverFolder { .. } => 30,
        Error::RestoreLeftoverNotEmpty { .. } => 31,
        Error::RestoreLeftoverStoreOpen { .. } => 32,
        Error::RestoreLeftoverRemoveFailed { .. } => 33,
        // 7c2b2: appended at 34, never renumbered (addendum, numbering after 7c2b1).
        Error::RestoreLeftovers { .. } => 34,
        Error::RestorePathTooLong => 35,
        Error::RestoreNoComputerId => 36,
        Error::RestoreStoreBusy => 37,
        Error::RestoreStoreChanged => 38,
        Error::RestoreNoHardLinks => 39,
        Error::RestoreBackupChanged => 40,
        Error::RestoreMismatch { .. } => 41,
        Error::RestoreNoSpace { .. } => 42,
        Error::RestoreKeyNotConfirmed => 43,
        Error::RestoreNeedsReplaceEverything => 44,
        // 7c2b3: appended at 45, never renumbered.
        Error::RestoreNoSafetyCopy => 45,
        Error::RestoreCannotTell { .. } => 46,
        Error::RestoreSafetyFolderExists => 47,
        Error::RestoreRecoveryFailed { .. } => 48,
        // #180: appended after the damaged-store check's 49 to 54.
        Error::RestoreOtherAccount => 55,
        // #177: appended.
        Error::BackupTooLarge { .. } => 57,
        // #173: appended.
        Error::RecordsMissing { .. } => 58,
        // T142: appended after 59.
        Error::BackupUnconfirmed { .. } => 60,
        // LIST-01: appended.
        Error::StoreFolderUnreadable { .. } => 61,
        // #273: appended.
        Error::WorkCopyKept { .. } => 62,
        // FIRST-01: appended.
        Error::StoreFirstRunHoldsData => 63,
    }
}

fn reason_ordinal(r: AddressReason) -> usize {
    match r {
        AddressReason::WrongSegmentCount => 0,
        AddressReason::BadSegment => 1,
        AddressReason::Unregistered => 2,
        AddressReason::AlreadyRegistered => 3,
    }
}

/// The number of variants `src/errors.rs` declares for `header` (an enum), counted from the
/// source, so no count is kept by hand.
fn declared(header: &str) -> usize {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/errors.rs"))
        .expect("errors.rs");
    let body = src.split(header).nth(1).expect("enum header");
    let variant =
        |l: &&str| l.starts_with("    ") && l[4..].starts_with(|c: char| c.is_ascii_uppercase());
    body.lines()
        .skip(1)
        .take_while(|l| l.trim_end() != "}")
        .filter(variant)
        .count()
}

fn expected_code(e: &Error) -> &'static str {
    match e {
        Error::AddressInvalid { reason } => match reason {
            AddressReason::WrongSegmentCount => "E-ADDRESS-SEGMENT-COUNT",
            AddressReason::BadSegment => "E-ADDRESS-SEGMENT-CHARS",
            AddressReason::Unregistered => "E-ADDRESS-UNREGISTERED",
            AddressReason::AlreadyRegistered => "E-ADDRESS-ALREADY-REGISTERED",
        },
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
        Error::WorkCopyFolderRefused { .. } => "E-WORK-COPY-FOLDER-REFUSED",
        Error::WorkCopyNoSpace { .. } => "E-WORK-COPY-NO-SPACE",
        Error::WorkCopyFailed { .. } => "E-WORK-COPY-FAILED",
        Error::WorkCopyRemoveFailed { .. } => "E-WORK-COPY-REMOVE-FAILED",
        Error::WorkCopyKept { .. } => "W-WORK-COPY-KEPT",
        Error::StoreOriginalChanged { .. } => "E-STORE-ORIGINAL-CHANGED",
        Error::StoreMissing => "E-STORE-MISSING",
        Error::StoreMissingWithCopy { .. } => "E-STORE-MISSING-WITH-COPY",
        Error::WorkCopyCleanupFailed { .. } => "E-WORK-COPY-CLEANUP-FAILED",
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

fn every_error() -> Vec<Error> {
    vec![
        Error::AddressInvalid {
            reason: AddressReason::WrongSegmentCount,
        },
        Error::AddressInvalid {
            reason: AddressReason::BadSegment,
        },
        Error::AddressInvalid {
            reason: AddressReason::Unregistered,
        },
        Error::AddressInvalid {
            reason: AddressReason::AlreadyRegistered,
        },
        Error::StoreReadOnly,
        Error::StoreFailed { cause: Cause::None },
        Error::Stale,
        Error::NotFound,
        Error::Unreadable {
            id: RecordId::new(),
        },
        Error::KindExists,
        Error::UnknownKind,
        Error::DetailRefused {
            key: DetailKey::Address,
        },
        Error::ChainBroken { first_seq: 17 },
        Error::RecordsMissing { count: 3 },
        Error::RecordKeyDestroyed,
        Error::StoreKeyRejected,
        Error::StoreMissing,
        Error::StoreMissingWithCopy {
            folder: meep_core::errors::CopyFolder::Work,
        },
        Error::WorkCopyFolderRefused { cause: Cause::None },
        Error::WorkCopyNoSpace { cause: Cause::None },
        Error::WorkCopyFailed { cause: Cause::None },
        Error::WorkCopyRemoveFailed { cause: Cause::None },
        Error::WorkCopyKept { cause: Cause::None },
        Error::StoreOriginalChanged { cause: Cause::None },
        Error::WorkCopyCleanupFailed { cause: Cause::None },
        Error::StoreExists,
        Error::WalCopyFailed { cause: Cause::None },
        Error::StoreFirstRunUnproven,
        Error::StoreFirstRunHoldsData,
        Error::StoreOpenFailed { cause: Cause::None },
        Error::StoreFolderUnreadable { cause: Cause::None },
        Error::TestBuildRefused,
        Error::StoreTooNew,
        Error::BackupTooNew,
        Error::BackupDamaged,
        Error::BackupBuildRefused,
        Error::BackupFailed {
            cause: Cause::Io(std::io::ErrorKind::StorageFull),
        },
        Error::BackupTooLarge { records_fit: false },
        Error::BackupRecordsLeftOut { count: 2 },
        Error::BackupRecordsUnclaimed { count: 1 },
        Error::BackupUnconfirmed { cause: Cause::None },
        Error::BackupUnreadable,
        Error::RestoreRecordUnreadable,
        Error::RestoreTooNew,
        Error::RestoreOtherComputer,
        Error::RestoreInconsistent,
        Error::RestoreOldStranded {
            folder: RestoreFolder::Old,
        },
        Error::RestoreLeftoverFolder {
            folder: RestoreFolder::Staging,
        },
        Error::RestoreLeftoverNotEmpty {
            folder: RestoreFolder::Old,
        },
        Error::RestoreLeftoverStoreOpen {
            folder: RestoreFolder::Staging,
        },
        Error::RestoreLeftoverRemoveFailed {
            folder: RestoreFolder::Old,
            cause: Cause::Io(ErrorKind::PermissionDenied),
        },
        Error::RestoreLeftovers {
            folder: RestoreFolder::Staging,
        },
        Error::RestorePathTooLong,
        Error::RestoreNoComputerId,
        Error::RestoreStoreBusy,
        Error::RestoreStoreChanged,
        Error::RestoreNoHardLinks,
        Error::RestoreBackupChanged,
        Error::RestoreMismatch { count: 3 },
        Error::RestoreNoSpace {
            needed: 1_200_000_000,
        },
        Error::RestoreKeyNotConfirmed,
        Error::RestoreNeedsReplaceEverything,
        Error::RestoreOtherAccount,
        Error::RestoreNoSafetyCopy,
        // One sample per variant (codes are unique per variant); its prompts are checked by name in
        // `restore_commit_and_recovery_errors_map_to_their_messages`.
        Error::RestoreCannotTell {
            which: Some(RestoreKeyFor::Old),
        },
        Error::RestoreSafetyFolderExists,
        Error::RestoreRecoveryFailed {
            cause: Cause::Io(ErrorKind::StorageFull),
        },
    ]
}

#[test]
fn address_failures_map_to_their_own_messages() {
    let segments = Error::AddressInvalid {
        reason: AddressReason::WrongSegmentCount,
    };
    let segment = Error::AddressInvalid {
        reason: AddressReason::BadSegment,
    };
    assert_eq!(id_of(&segments), Some(MessageId::AddressInvalidSegments));
    assert_eq!(id_of(&segment), Some(MessageId::AddressInvalidSegment));
}

#[test]
fn write_failures_map_to_their_messages() {
    assert_eq!(id_of(&Error::StoreReadOnly), Some(MessageId::StoreReadOnly));
    assert_eq!(
        id_of(&Error::StoreFailed {
            cause: Cause::Sqlite(10)
        }),
        Some(MessageId::SaveFailed)
    );
}

/// D10, D12-A (002:T023): the store open and create failures and the owner message each shows.
#[test]
fn store_open_failures_map_to_their_messages() {
    assert_eq!(
        id_of(&Error::StoreKeyRejected),
        Some(MessageId::StoreWrongKey)
    );
    assert_eq!(
        id_of(&Error::StoreMissing),
        Some(MessageId::StoreUnreadable)
    );
    let exists = Error::StoreExists.message().unwrap();
    assert_eq!(exists.id, MessageId::InternalError);
    assert_eq!(exists.args, vec![("code", "E-STORE-EXISTS".to_string())]);
    let failed = Error::StoreOpenFailed {
        cause: Cause::Sqlite(14),
    };
    assert_eq!(id_of(&failed), Some(MessageId::StoreUnreadable));
    assert_eq!(failed.cause(), Cause::Sqlite(14));
    // LIST-01: a folder that cannot be listed says nothing about the data file.
    let folder = Error::StoreFolderUnreadable {
        cause: Cause::Io(std::io::ErrorKind::PermissionDenied),
    };
    assert_eq!(id_of(&folder), Some(MessageId::StoreFolderUnreadable));
    assert_eq!(
        folder.cause(),
        Cause::Io(std::io::ErrorKind::PermissionDenied)
    );
    // STORE-CREATE-01: the step a store's open or create failed at is diagnostic only; the owner's
    // message is the same.
    let at_step = Error::StoreOpenFailed {
        cause: Cause::SqliteAt {
            step: OpenStep::HeaderRow,
            code: 1,
        },
    };
    assert_eq!(id_of(&at_step), Some(MessageId::StoreUnreadable));
    assert_eq!(
        at_step.cause(),
        Cause::SqliteAt {
            step: OpenStep::HeaderRow,
            code: 1
        }
    );
    // FIRST-01: a discard refused because of records tells the owner what the refused start told.
    assert_eq!(
        id_of(&Error::StoreFirstRunHoldsData),
        Some(MessageId::StoreFirstRunUnproven)
    );
    // T051, owner decision D24: a store made by a newer Meep has its own message.
    assert_eq!(
        id_of(&Error::StoreTooNew),
        Some(MessageId::StoreVersionTooNew)
    );
    assert_eq!(Error::StoreTooNew.cause(), Cause::None);
}

/// FR-039 and owner decision D91-B (002:T087, T088): a backup that is too new and one that is
/// damaged each have their own message; a backup Meep cannot assemble is a programmer error.
#[test]
fn backup_failures_map_to_their_messages() {
    assert_eq!(
        id_of(&Error::BackupTooNew),
        Some(MessageId::RestoreVersionTooNew)
    );
    assert_eq!(
        id_of(&Error::BackupDamaged),
        Some(MessageId::RestoreBackupDamaged)
    );
    let refused = Error::BackupBuildRefused.message().unwrap();
    assert_eq!(refused.id, MessageId::InternalError);
    assert_eq!(
        refused.args,
        vec![("code", "E-BACKUP-BUILD-REFUSED".to_string())]
    );
    for e in [
        Error::BackupTooNew,
        Error::BackupDamaged,
        Error::BackupBuildRefused,
        Error::BackupTooLarge { records_fit: false },
        Error::BackupRecordsLeftOut { count: 2 },
        Error::BackupRecordsUnclaimed { count: 1 },
    ] {
        assert_eq!(e.cause(), Cause::None);
    }
}

/// Owner decision D170 (batch 2, B3 option a; the streaming design, condition b): a backup that could not
/// be read to the end, for example because its drive was unplugged, has its own code and message, not the
/// damaged one, and no underlying cause reaches the owner.
#[test]
fn an_unreadable_backup_has_its_own_code_and_message() {
    assert_eq!(
        id_of(&Error::BackupUnreadable),
        Some(MessageId::RestoreBackupUnreadable)
    );
    assert_eq!(
        Error::BackupUnreadable.diagnostic_code(),
        "E-RESTORE-BACKUP-UNREADABLE"
    );
    assert_eq!(Error::BackupUnreadable.cause(), Cause::None);
}

/// FR-043, T091; owner decisions D145-C, D146-A: a backup that did not finish shows
/// `backup-failed` with its content-free cause; one refused for unreadable records shows the
/// interim text until the rescue backup exists (7e), naming how many records could not be read
/// (D148-A).
#[test]
fn writing_a_backup_maps_its_two_failures_to_their_messages() {
    let disk_full = Cause::Io(std::io::ErrorKind::StorageFull);
    let failed = Error::BackupFailed { cause: disk_full };
    assert_eq!(id_of(&failed), Some(MessageId::BackupFailed));
    assert_eq!(failed.cause(), disk_full);
    let left_out = Error::BackupRecordsLeftOut { count: 2 };
    let m = left_out.message().unwrap();
    assert_eq!(m.id, MessageId::BackupRecordsUnreadableInterim);
    assert_eq!(m.args, vec![("count", "2".to_string())]);
    // D152, DL27: records no fragment claimed are refused with the confirmed backup-failed text until
    // their own text is confirmed (D162).
    assert_eq!(
        id_of(&Error::BackupRecordsUnclaimed { count: 1 }),
        Some(MessageId::BackupFailed)
    );
}

/// T142 (owner, 2026-12-30): a backup that failed and may have left a file has its own message, not the one that
/// says no file was made, and keeps its content-free cause.
#[test]
fn a_backup_that_could_not_be_confirmed_has_its_own_message() {
    let cause = Cause::Io(ErrorKind::PermissionDenied);
    let unconfirmed = Error::BackupUnconfirmed { cause };
    let message = unconfirmed.message().unwrap();
    assert_eq!(message.id, MessageId::BackupUnconfirmed);
    assert!(message.args.is_empty());
    assert_eq!(unconfirmed.cause(), cause);
}

/// WDP-7c Revision 5 sections 1 and 3 (7c2b1): each start-up refusal of an interrupted restore has
/// its own message; the stranded one names its folder (R5), which is a fixed Meep name, not content.
#[test]
fn restore_start_refusals_map_to_their_messages() {
    assert_eq!(
        id_of(&Error::RestoreRecordUnreadable),
        Some(MessageId::RestoreRecordUnreadable)
    );
    assert_eq!(
        id_of(&Error::RestoreTooNew),
        Some(MessageId::RestorePlanTooNew)
    );
    assert_eq!(
        id_of(&Error::RestoreOtherComputer),
        Some(MessageId::RestoreOtherComputer)
    );
    assert_eq!(
        id_of(&Error::RestoreInconsistent),
        Some(MessageId::RestoreInconsistent)
    );
    for (folder, name) in [
        (RestoreFolder::Old, "restore.old"),
        (RestoreFolder::Staging, "restore.staging"),
    ] {
        let m = Error::RestoreOldStranded { folder }.message().unwrap();
        assert_eq!(m.id, MessageId::RestoreOldStranded);
        assert_eq!(m.args, vec![("folder", name.to_string())]);
        assert_eq!(folder.name(), name);
        // 7c2b1 item 5: the leftover folder at start, and the removal refused, both name it.
        let m = Error::RestoreLeftoverFolder { folder }.message().unwrap();
        assert_eq!(m.id, MessageId::RestoreLeftoverFolder);
        assert_eq!(m.args, vec![("folder", name.to_string())]);
        let m = Error::RestoreLeftoverNotEmpty { folder }.message().unwrap();
        assert_eq!(m.id, MessageId::RestoreLeftoverNotEmpty);
        assert_eq!(m.args, vec![("folder", name.to_string())]);
        // D186 (known issue TXT-01): the removal refused while Meep holds the store names it too.
        let m = Error::RestoreLeftoverStoreOpen { folder }
            .message()
            .unwrap();
        assert_eq!(m.id, MessageId::RestoreLeftoverStoreOpen);
        assert_eq!(m.args, vec![("folder", name.to_string())]);
        // Desk ruling on #157: a failed removal or flush names it, and keeps the failure's kind
        // for the diagnostic log only (ERR-01 item 3), as StoreFailed does.
        let cause = Cause::Io(ErrorKind::PermissionDenied);
        let e = Error::RestoreLeftoverRemoveFailed { folder, cause };
        let m = e.message().unwrap();
        assert_eq!(m.id, MessageId::RestoreLeftoverRemoveFailed);
        assert_eq!(m.args, vec![("folder", name.to_string())]);
        assert_eq!(e.cause(), cause);
    }
}

/// Directive 7c2b section 9 (7c2b2): each refusal of a restore's prepare has its own confirmed text
/// (D167 B5, B8, B9; D170 B1, B2, B4, B5, B6). The leftovers refusal names its folder (N4); the
/// mismatch keeps its count for the diagnostic log only (R7); no space names the shortfall in plain
/// units (D170 B4). A store changed after its preview shows the "store busy" text (N11), a
/// confirmation for another prepare is a programmer error (Q6), and a missing "Replace everything"
/// shows its confirmed prompt (FR-017). Another account's backup confirmed only once says whose it is
/// (D167 C1 b).
#[test]
fn restore_prepare_refusals_map_to_their_messages() {
    for (e, id) in [
        (Error::RestorePathTooLong, MessageId::RestorePathTooLong),
        (Error::RestoreNoComputerId, MessageId::RestoreNoComputerId),
        (Error::RestoreStoreBusy, MessageId::RestoreStoreBusy),
        (Error::RestoreStoreChanged, MessageId::RestoreStoreChanged),
        (Error::RestoreNoHardLinks, MessageId::RestoreNoHardLinks),
        (Error::RestoreBackupChanged, MessageId::RestoreBackupChanged),
        (
            Error::RestoreNeedsReplaceEverything,
            MessageId::RestoreNeedsReplaceEverything,
        ),
        (Error::RestoreOtherAccount, MessageId::RestoreOtherAccount),
    ] {
        let m = e.message().unwrap();
        assert_eq!(m.id, id, "{e}");
        assert!(m.args.is_empty(), "{e}");
        assert_eq!(e.cause(), Cause::None);
    }
    for (folder, name) in [
        (RestoreFolder::Old, "restore.old"),
        (RestoreFolder::Staging, "restore.staging"),
    ] {
        let m = Error::RestoreLeftovers { folder }.message().unwrap();
        assert_eq!(m.id, MessageId::RestoreLeftovers);
        assert_eq!(m.args, vec![("folder", name.to_string())]);
    }
    let m = Error::RestoreMismatch { count: 3 }.message().unwrap();
    assert_eq!(m.id, MessageId::RestoreMismatch);
    assert!(
        m.args.is_empty(),
        "the count goes to the diagnostic log only"
    );
    let m = Error::RestoreKeyNotConfirmed.message().unwrap();
    assert_eq!(m.id, MessageId::InternalError);
    assert_eq!(
        m.args,
        vec![("code", "E-RESTORE-KEY-NOT-CONFIRMED".to_string())]
    );
}

/// D170 B4: the free space still needed is shown in plain units, one decimal place, rounded up so the
/// owner never frees too little.
#[test]
fn no_space_names_the_shortfall_in_plain_units() {
    let needed = |bytes: u64| {
        let m = Error::RestoreNoSpace { needed: bytes }.message().unwrap();
        assert_eq!(m.id, MessageId::RestoreNoSpace);
        assert_eq!(m.args.len(), 1);
        assert_eq!(m.args[0].0, "needed");
        m.args[0].1.clone()
    };
    assert_eq!(needed(1_200_000_000), "1.2 GB");
    assert_eq!(needed(1_200_000_001), "1.3 GB");
    assert_eq!(needed(536_870_912), "536.9 MB");
    assert_eq!(needed(2_000_000_000_000), "2.0 TB");
    assert_eq!(needed(1_500), "1.5 KB");
    assert_eq!(needed(999), "999 bytes");
}

#[test]
fn a_broken_chain_names_the_first_broken_entry() {
    let m = Error::ChainBroken { first_seq: 17 }.message().unwrap();
    assert_eq!(m.id, MessageId::HistoryDoesNotVerify);
    assert_eq!(m.args, vec![("seq", "17".to_string())]);
}

/// #173: missing records have their own code and message, naming how many, and no cause.
#[test]
fn missing_records_name_how_many() {
    let missing = Error::RecordsMissing { count: 3 };
    let m = missing.message().unwrap();
    assert_eq!(m.id, MessageId::RecordsMissingReadonly);
    assert_eq!(m.args, vec![("count", "3".to_string())]);
    assert_eq!(missing.diagnostic_code(), "W-RECORDS-MISSING");
    assert_eq!(missing.cause(), Cause::None);
}

#[test]
fn record_failures_map_to_their_own_messages() {
    assert_eq!(id_of(&Error::Stale), Some(MessageId::RecordChanged));
    assert_eq!(id_of(&Error::NotFound), Some(MessageId::RecordNotFound));
    assert_eq!(
        id_of(&Error::Unreadable {
            id: RecordId::new()
        }),
        Some(MessageId::RecordUnreadable)
    );
    // #172, D167 D1: a lost key is told as unreadable, never as deleted.
    assert_eq!(
        id_of(&Error::RecordKeyDestroyed),
        Some(MessageId::RecordUnreadable)
    );
    assert_ne!(
        id_of(&Error::RecordKeyDestroyed),
        Some(MessageId::RecordDeleted)
    );
}

/// #172: the lost-key message is the confirmed `record-unreadable` text, and the code stays
/// `E-RECORD-DELETED` for the diagnostic log.
#[test]
fn a_lost_key_uses_the_unreadable_text_and_keeps_its_code() {
    let m = Error::RecordKeyDestroyed.message().expect("message");
    assert_eq!(m.id.as_str(), "record-unreadable");
    assert!(m.args.is_empty());
    assert_eq!(
        Error::RecordKeyDestroyed.diagnostic_code(),
        "E-RECORD-DELETED"
    );
}

#[test]
fn programmer_errors_share_one_generic_message_with_a_diagnostic_code() {
    let cases = [
        (Error::KindExists, "E-KIND-EXISTS"),
        (Error::UnknownKind, "E-KIND-UNKNOWN"),
        (
            Error::DetailRefused {
                key: DetailKey::EntrySeq,
            },
            "E-DETAIL-REFUSED",
        ),
    ];
    for (e, code) in cases {
        let m = e.message().expect("generic message");
        assert_eq!(m.id, MessageId::InternalError, "{e}");
        assert_eq!(m.args, vec![("code", code.to_string())], "{e}");
    }
}

/// ERR-01 item 2: Display is the stable diagnostic code, never prose.
#[test]
fn display_is_the_diagnostic_code_for_every_variant() {
    for e in every_error() {
        assert_eq!(e.to_string(), e.diagnostic_code());
    }
}

#[test]
fn diagnostic_codes_are_uppercase_area_condition_and_unique() {
    let mut seen = BTreeSet::new();
    for e in every_error() {
        let code = e.diagnostic_code();
        assert!(code.starts_with("E-") || code.starts_with("W-"), "{code}");
        assert!(
            code.chars()
                .all(|c| c.is_ascii_uppercase() || c == '-' || c.is_ascii_digit()),
            "{code}"
        );
        assert!(code.split('-').count() >= 3, "{code}");
        // Each variant has its own code, and the four address reasons each have a separate one.
        seen.insert(code);
    }
    assert_eq!(seen.len(), every_error().len());
}

#[test]
fn display_never_carries_a_record_id_or_a_key_name() {
    let id = RecordId::new();
    let text = Error::Unreadable { id }.to_string();
    assert!(!text.contains(&id.to_string()));
    let text = Error::DetailRefused {
        key: DetailKey::Address,
    }
    .to_string();
    assert!(!text.contains("address"));
}

/// ERR-01 item 3: the cause is content-free, Copy, and never shown in Display.
#[test]
fn a_storage_failure_carries_a_content_free_cause() {
    let cause = Cause::Io(ErrorKind::PermissionDenied);
    let copy = cause;
    let e = Error::StoreFailed { cause };
    assert_eq!(e.cause(), copy);
    assert_eq!(
        e.to_string(),
        Error::StoreFailed { cause: Cause::None }.to_string()
    );
    assert_eq!(Error::Stale.cause(), Cause::None);
    assert_eq!(
        Error::StoreFailed {
            cause: Cause::Sqlite(10)
        }
        .cause(),
        Cause::Sqlite(10)
    );
}

/// ERR-01 / NAMING.md section 2: the exact registered codes, one per sample, including every
/// address reason. `expected_code` matches without a wildcard, so a new variant or reason fails
/// to compile until its code is written down here.
#[test]
fn the_registered_codes_are_exactly_these() {
    for e in every_error() {
        assert_eq!(e.diagnostic_code(), expected_code(&e));
    }
}

/// FR-046, spec 010 FR-033 (owner, 2027-01-01): an error is as serious as its message, its code says the same when
/// it is logged alone, as a boot line is, and the entry takes it as its level. (Breaks: the code names another
/// message than the error; the entry has a level of its own.)
#[test]
fn an_error_its_code_and_its_log_entry_have_the_severity_of_its_message() {
    let asked = [Some(RestoreKeyFor::New), None].map(|which| Error::RestoreCannotTell { which });
    let old_history = Error::BackupTooLarge { records_fit: true };
    for e in every_error().into_iter().chain(asked).chain([old_history]) {
        let severity = e.message().unwrap().id.severity();
        assert_eq!(e.severity(), severity, "{e}");
        let code = DiagnosticCode::find(e.diagnostic_code()).unwrap();
        assert_eq!(code.severity(), severity, "{e}");
        let entry = log::write(|entry| entry, &e, None, None, None, None);
        assert_eq!(entry.level(), severity, "{e}");
    }
}

/// FR-046, spec 010 FR-033: a code of no error is as serious as its row in contracts/diagnostic-codes.md says, and
/// each of them has a row. (Break: such a code is logged with another level, a blocking one as an error.)
#[test]
fn a_code_of_no_error_has_the_severity_of_its_row() {
    let contract = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/002-foundation/contracts/diagnostic-codes.md"
    ))
    .expect("registry file");
    let (_, table) = contract
        .split_once("## Codes that are no `Error` variant")
        .expect("the table");
    let reviewed: BTreeMap<&str, Severity> = table
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.strip_suffix(" |"))
        .map(|row| {
            let (code, goes_with) = row
                .split_once("` | ")
                .expect("a code, then what it goes with");
            let message = MessageId::ALL
                .iter()
                .find(|id| format!("`{}`", id.as_str()) == goes_with)
                .map(|id| id.severity());
            let severity = message.or_else(|| Severity::from_code(goes_with).ok());
            (code, severity.expect("a message or a severity"))
        })
        .collect();
    let of_errors: BTreeSet<&str> = every_error().iter().map(Error::diagnostic_code).collect();
    let registered: BTreeMap<&str, Severity> = DiagnosticCode::registered()
        .filter(|code| !of_errors.contains(code.as_str()))
        .map(|code| (code.as_str(), code.severity()))
        .collect();
    assert_eq!(registered, reviewed);
}

/// The registry in contracts/diagnostic-codes.md lists every code exactly once.
#[test]
fn the_code_registry_lists_every_code() {
    let registry = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/002-foundation/contracts/diagnostic-codes.md"
    ))
    .expect("registry file");
    let mut codes = BTreeSet::new();
    for e in every_error() {
        codes.insert(e.diagnostic_code());
    }
    for code in codes {
        assert_eq!(
            registry.matches(&format!("`{code}`")).count(),
            1,
            "{code} must appear once in the registry"
        );
    }
}

/// 1315#S9.2: every `Error` variant and every address reason has a sample in `every_error()`.
/// `ordinal` and `reason_ordinal` match without a wildcard, so a new variant fails to compile
/// until it is numbered there, and fails here until it is counted and given a sample.
#[test]
fn every_error_has_a_sample_of_every_variant_and_address_reason() {
    let samples = every_error();
    let variants: BTreeSet<usize> = samples.iter().map(ordinal).collect();
    assert_eq!(
        variants,
        (0..declared("pub enum Error {")).collect::<BTreeSet<_>>()
    );
    let reasons: BTreeSet<usize> = samples
        .iter()
        .filter_map(|e| match e {
            Error::AddressInvalid { reason } => Some(reason_ordinal(*reason)),
            _ => None,
        })
        .collect();
    assert_eq!(
        reasons,
        (0..declared("pub enum AddressReason {")).collect::<BTreeSet<_>>()
    );
}

/// The variant's name, as `Debug` starts it (`StoreFailed { .. }` reads `StoreFailed`).
fn variant_name(e: &Error) -> String {
    let debug = format!("{e:?}");
    debug
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Every hand-numbered ordinal that two or more variants share, with the variants' names, so a
/// clash names both sides (known issue TEST-01).
fn ordinal_clashes(samples: &[Error]) -> Vec<String> {
    let mut by_ordinal: std::collections::BTreeMap<usize, BTreeSet<String>> =
        std::collections::BTreeMap::new();
    for e in samples {
        by_ordinal
            .entry(ordinal(e))
            .or_default()
            .insert(variant_name(e));
    }
    by_ordinal
        .into_iter()
        .filter(|(_, names)| names.len() > 1)
        .map(|(n, names)| format!("{n}: {}", names.into_iter().collect::<Vec<_>>().join(", ")))
        .collect()
}

/// Known issue TEST-01 (break: two variants given one number). `ordinal` is numbered by hand, so two
/// pull requests that each add a variant can both take the same number with no textual conflict
/// (#141 and #143 both took 22). The table checks itself: every number is used by exactly one
/// variant, and the numbers are dense from 0, and a clash names both variants.
#[test]
fn the_ordinal_table_is_unique_and_dense() {
    let samples = every_error();
    let clashes = ordinal_clashes(&samples);
    assert!(
        clashes.is_empty(),
        "two Error variants share an ordinal; renumber one: {clashes:?}"
    );
    let used: BTreeSet<usize> = samples.iter().map(ordinal).collect();
    let max = used.iter().max().copied().unwrap_or(0);
    let gaps: Vec<usize> = (0..=max).filter(|n| !used.contains(n)).collect();
    assert!(gaps.is_empty(), "the Error ordinals skip {gaps:?}");
}

/// 7c2b3 (texts Confirmed, D199): a safety copy that did not verify (M13), the key path's two
/// prompts and its "cannot tell" when no key is given (Y2 to Y4), the clock set back (Q7), and a start
/// whose recovery failed, which never shows `save-failed` and keeps its cause for the diagnostic log only
/// (#164, ERR-01 item 3).
#[test]
fn restore_commit_and_recovery_errors_map_to_their_messages() {
    for (e, id) in [
        (Error::RestoreNoSafetyCopy, MessageId::RestoreNoSafetyCopy),
        (
            Error::RestoreCannotTell {
                which: Some(RestoreKeyFor::Old),
            },
            MessageId::RestoreAskOldKey,
        ),
        (
            Error::RestoreCannotTell {
                which: Some(RestoreKeyFor::New),
            },
            MessageId::RestoreAskNewKey,
        ),
        (
            Error::RestoreCannotTell { which: None },
            MessageId::RestoreCannotTell,
        ),
        (
            Error::RestoreSafetyFolderExists,
            MessageId::RestoreSafetyFolderExists,
        ),
    ] {
        let m = e.message().unwrap();
        assert_eq!(m.id, id, "{e}");
        assert!(m.args.is_empty(), "{e}");
        assert_eq!(e.cause(), Cause::None);
    }
    let cause = Cause::Io(ErrorKind::StorageFull);
    let e = Error::RestoreRecoveryFailed { cause };
    let m = e.message().unwrap();
    assert_eq!(m.id, MessageId::RestoreRecoveryFailed);
    assert_ne!(m.id, MessageId::SaveFailed);
    assert!(
        m.args.is_empty(),
        "the cause goes to the diagnostic log only"
    );
    assert_eq!(e.cause(), cause);
}
