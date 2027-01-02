//! One running copy (spec 002 T047; FR-024, FR-035, PLAN-19, FOUND-04). The running Meep holds
//! an operating-system lock on `store.lock` for the life of the process. The operating system
//! releases it when the process ends, crash and power loss included, so there is no marker whose
//! owner has to be guessed. Meep never reads, writes or removes anything in the file.
//! Wiring the outcomes into start-up is T051 and T052 (`startup.rs`).

use crate::crash_line::CrashFolder;
use meep_core::errors::Cause;
use meep_core::messages::MessageId;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::sync::Arc;

/// The lock file inside a store directory (data-model.md file names).
pub const LOCK_FILE: &str = "store.lock";

/// The held lock. Keep it for the life of the process; dropping it, or the process ending,
/// releases the store. When it is shared, the last share releases it.
pub struct StoreLock {
    hold: Arc<Hold>,
    #[cfg(windows)]
    pub(crate) _guards: Option<Arc<[meep_durable::JudgedFolder; 3]>>,
}

struct Hold {
    /// Before the file, so that it ends before the lock does: fields drop in this order.
    crash_folder: CrashFolder,
    _file: File,
}

impl StoreLock {
    /// The same lock once more, for the one owner of the store (`holder.rs`): it stays held when a start or a
    /// store that took the other share fails.
    pub(crate) fn share(&self) -> StoreLock {
        StoreLock {
            hold: Arc::clone(&self.hold),
            #[cfg(windows)]
            _guards: self._guards.clone(),
        }
    }

    /// The store is open under this lock, and no restore of it has a step left.
    pub(crate) fn store_opened(&self) {
        self.hold.crash_folder.set_store_open(true);
    }

    /// The store is viewed on a drive that fails, so nothing is written beside it: from here on a panic's line
    /// goes to standard error.
    pub(crate) fn take_no_crash_line(&self) {
        self.hold.crash_folder.forget();
    }

    /// The store is closed, or a restore takes it over, and this lock is still held.
    pub(crate) fn store_closed(&self) {
        self.hold.crash_folder.set_store_open(false);
    }
}

impl std::fmt::Debug for StoreLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StoreLock(..)")
    }
}

/// What one attempt to take the store found (PLAN-19).
#[derive(Debug)]
pub enum LockOutcome {
    /// This program now holds the store.
    Acquired(StoreLock),
    /// Another running program holds the store.
    Held,
    /// Meep cannot tell whether another program holds the store, so it refuses as if one does
    /// (FOUND-04 item 3). The cause is content-free and only for the diagnostic log.
    CannotTell(Cause),
}

impl LockOutcome {
    /// The owner message for a refusal: `store-already-open` for both `Held` and `CannotTell`.
    /// No outcome asks the owner to confirm anything (FR-035). `None` when the lock was taken.
    pub fn refusal(&self) -> Option<MessageId> {
        match self {
            LockOutcome::Acquired(_) => None,
            LockOutcome::Held | LockOutcome::CannotTell(_) => Some(MessageId::StoreAlreadyOpen),
        }
    }
}

/// Try once, without waiting, to take the store in `dir`. Creates an empty `store.lock` when
/// there is none, and never truncates, reads or deletes an existing one.
pub fn acquire(dir: &Path) -> LockOutcome {
    let opened = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(LOCK_FILE));
    let file = match opened {
        Ok(file) => file,
        Err(e) => return LockOutcome::CannotTell(Cause::Io(e.kind())),
    };
    match file.try_lock() {
        Ok(()) => LockOutcome::Acquired(StoreLock {
            hold: Arc::new(Hold {
                crash_folder: CrashFolder::of(dir),
                _file: file,
            }),
            #[cfg(windows)]
            _guards: None,
        }),
        Err(TryLockError::WouldBlock) => LockOutcome::Held,
        Err(TryLockError::Error(e)) => LockOutcome::CannotTell(Cause::Io(e.kind())),
    }
}
