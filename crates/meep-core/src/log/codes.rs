//! The closed registry of diagnostic codes (contracts/diagnostic-codes.md). It exists so that a
//! code can be read back from a file, or taken over from a crate that keeps its codes as text,
//! without ever accepting text that is not a registered code (LOG-01 item 6).

use super::Level;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub const HISTORY_NEWER: DiagnosticCode = DiagnosticCode("E-HISTORY-NEWER");
    /// With a count: checkpoints after a deletion that could not finish (D56-A). Proposed.
    pub const CHECKPOINTS_FAILED: DiagnosticCode = DiagnosticCode("W-STORE-CHECKPOINT-FAILED");

    /// The registered code with exactly this text.
    pub fn find(text: &str) -> Option<DiagnosticCode> {
        DiagnosticCode::registered().find(|code| code.0 == text)
    }

    /// Every registered code.
    pub fn registered() -> impl Iterator<Item = DiagnosticCode> {
        REGISTERED.iter().copied().map(DiagnosticCode)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// The level of a code that is logged without an error: `W-` is a warning, `E-` an error.
    pub(super) fn level(self) -> Level {
        if self.0.starts_with("W-") {
            Level::Warn
        } else {
            Level::Error
        }
    }
}

const REGISTERED: &[&str] = &[
    "E-ADDRESS-ALREADY-REGISTERED",
    "E-ADDRESS-SEGMENT-CHARS",
    "E-ADDRESS-SEGMENT-COUNT",
    "E-ADDRESS-UNREGISTERED",
    "E-BACKUP-ADDRESS-UNNAMED",
    "E-BACKUP-BUILD-REFUSED",
    "E-BACKUP-CHANGES-UNKNOWN",
    "E-BACKUP-DAMAGED",
    "E-BACKUP-FAILED",
    "E-BACKUP-FLUSH-UNCONFIRMED",
    "E-BACKUP-RECORD-FAILED",
    "E-BACKUP-RECORDS-LEFT-OUT",
    "E-BACKUP-RECORDS-UNCLAIMED",
    "E-BACKUP-STALE-PARTIAL-KEPT",
    "E-BACKUP-TOO-LARGE",
    "E-BACKUP-TOO-NEW",
    "E-BACKUP-UNCONFIRMED",
    "E-BUILD-TEST-FEATURES",
    "E-CLOCK-NO-LOCAL-OFFSET",
    "E-DETAIL-REFUSED",
    "E-HISTORY-NEWER",
    "E-HISTORY-UNVERIFIED",
    "E-KIND-EXISTS",
    "E-KIND-UNKNOWN",
    "E-LAUNCH-FOLDER-NOT-JUDGED",
    "E-LAUNCH-FOLDER-REFUSED",
    "E-LAUNCH-NO-BROWSER",
    "E-LAUNCH-NO-LOCK",
    "E-LOG-ENTRIES-LOST",
    "E-PANIC",
    "E-RECORD-DELETED",
    "E-RECORD-NOT-FOUND",
    "E-RECORD-STALE",
    "E-RECORD-UNREADABLE",
    "E-RECORDS-MISSING",
    "E-RESTORE-BACKUP-CHANGED",
    "E-RESTORE-BACKUP-UNREADABLE",
    "E-RESTORE-CANNOT-TELL",
    "E-RESTORE-INCONSISTENT",
    "E-RESTORE-KEY-NOT-CONFIRMED",
    "E-RESTORE-LEFTOVER-FOLDER",
    "E-RESTORE-LEFTOVER-NOT-EMPTY",
    "E-RESTORE-LEFTOVER-REMOVE-FAILED",
    "E-RESTORE-LEFTOVER-STORE-OPEN",
    "E-RESTORE-LEFTOVERS",
    "E-RESTORE-MISMATCH",
    "E-RESTORE-NEEDS-REPLACE-EVERYTHING",
    "E-RESTORE-NO-COMPUTER-ID",
    "E-RESTORE-NO-HARD-LINKS",
    "E-RESTORE-NO-SAFETY-COPY",
    "E-RESTORE-NO-SPACE",
    "E-RESTORE-OLD-STRANDED",
    "E-RESTORE-OTHER-ACCOUNT",
    "E-RESTORE-OTHER-COMPUTER",
    "E-RESTORE-PATH-TOO-LONG",
    "E-RESTORE-RECORD-UNREADABLE",
    "E-RESTORE-RECOVERY-FAILED",
    "E-RESTORE-SAFETY-FOLDER-EXISTS",
    "E-RESTORE-STORE-BUSY",
    "E-RESTORE-STORE-CHANGED",
    "E-RESTORE-TOO-NEW",
    "E-STORE-EXISTS",
    "E-STORE-FIRST-RUN-UNPROVEN",
    "E-STORE-FOLDER-UNREADABLE",
    "E-STORE-KEY-REJECTED",
    "E-STORE-KEYCHAIN-UNREACHABLE",
    "E-STORE-LOST-BOTH-KEYS",
    "E-STORE-MISSING",
    "E-STORE-MISSING-WITH-COPY",
    "E-STORE-NEEDS-RECOVERY-KEY",
    "E-STORE-OPEN-FAILED",
    "E-STORE-ORIGINAL-CHANGED",
    "E-STORE-READ-ONLY",
    "E-STORE-TOO-NEW",
    "E-STORE-WRITE-FAILED",
    "E-WAL-COPY-FAILED",
    "E-WEB-NO-ADDRESS",
    "E-WEB-NO-RANDOM",
    "E-WEB-PORT-NOT-EXCLUSIVE",
    "E-WORK-COPY-CLEANUP-FAILED",
    "E-WORK-COPY-FAILED",
    "E-WORK-COPY-FOLDER-REFUSED",
    "E-WORK-COPY-KEPT",
    "E-WORK-COPY-NO-SPACE",
    "E-WORK-COPY-REMOVE-FAILED",
    "W-STORE-CHECKPOINT-FAILED",
    "W-WAL-REMINDER-SKIPPED",
];
