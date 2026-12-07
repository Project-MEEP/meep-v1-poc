//! What the owner is told about the last backup (FR-044 "make it available to be shown"; WDP-7b
//! finding F7 and revision 1, S2). Settings shows this message (spec 010); 7b proves it at
//! library level (D85-A).

use crate::time_text;
use meep_core::clock::Clock;
use meep_core::errors::Error;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::BackupLedger;

/// `last-successful-backup` with the on-screen time, or `last-successful-backup-none` before the
/// first backup. A stored time that does not read is an error, never a silent "none".
pub fn last_backup_message(
    ledger: &dyn BackupLedger,
    clock: &dyn Clock,
) -> Result<OwnerMessage, Error> {
    Ok(match ledger.last_successful_backup()? {
        Some(as_of) => OwnerMessage {
            id: MessageId::LastSuccessfulBackup,
            args: vec![("time", time_text::on_screen(as_of, clock.offset_at(as_of)))],
        },
        None => OwnerMessage {
            id: MessageId::LastSuccessfulBackupNone,
            args: vec![],
        },
    })
}
