//! Diagnostic codes an owner backup returns in `BackupOutcome::diagnostics` when it still counts
//! as made (contracts/diagnostic-codes.md; WDP-7b, 7b2b Revision 1, item 6). They are codes only,
//! with no record content (LOG-01); until the diagnostic log exists, the caller drops them. A
//! refused backup carries its code through `Error::diagnostic_code()` instead.

/// The verified file is in place, but recording it failed, so the last-backup time stays older
/// (owner decision D98-A).
pub const BACKUP_RECORD_FAILED: &str = "E-BACKUP-RECORD-FAILED";

/// Whether a change came after the backup could not be read, so the changes-after messages are
/// shown, the safe direction.
pub const BACKUP_CHANGES_UNKNOWN: &str = "E-BACKUP-CHANGES-UNKNOWN";

/// A `.partial` file left by an earlier crash is still there: an ordinary backup could not remove it (owner
/// decision D103-A) or kept it, because a finished backup's name is a link that may lead to it, or a rescue
/// backup found it, which removes none. The backup goes on (warn, never block).
pub const BACKUP_STALE_PARTIAL_KEPT: &str = "E-BACKUP-STALE-PARTIAL-KEPT";

/// The backup has its final name, but a folder flush after publishing failed, so the name may not survive
/// a power loss (review of #140, N3); the backup still counts as made (warn, never block).
pub const BACKUP_FLUSH_UNCONFIRMED: &str = "E-BACKUP-FLUSH-UNCONFIRMED";

/// A rescue backup holds a record at an address no fragment names. It is written, with every readable record; a
/// restore of it lists the record and refuses, until a Meep that names the address reads it (T154; log only).
pub const BACKUP_ADDRESS_UNNAMED: &str = "E-BACKUP-ADDRESS-UNNAMED";

/// Every code above, for the registry test.
pub const ALL: &[&str] = &[
    BACKUP_ADDRESS_UNNAMED,
    BACKUP_RECORD_FAILED,
    BACKUP_CHANGES_UNKNOWN,
    BACKUP_STALE_PARTIAL_KEPT,
    BACKUP_FLUSH_UNCONFIRMED,
];
