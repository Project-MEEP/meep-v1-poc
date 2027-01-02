//! Start-up (spec 002 T051; FR-001, FR-002, FR-003, FR-004, R5, PLAN-14, PLAN-15, FOUND-12, D25).
//! One call takes the one-running-copy lock, then creates the store on first run or opens it on
//! every later run. A first run makes a random data key, a random keychain wrapping key and a
//! recovery key; the store is encrypted with the database key derived from the data key, the
//! data key is wrapped once per unlock method in `store.keys`, the keychain wrapping key goes to
//! the `KeyStore`, and the recovery key is shown once and checked (FR-002). A
//! later run opens silently through the keychain slot (FR-003). When the keychain has no key, or
//! its key does not open the slot, the recovery key opens the store and a fresh keychain key is
//! put back (FR-004). With neither key the store stays closed; there is no other way in (FR-004).
//! A store or slot file made by a newer Meep is refused and left unchanged (D24).
//!
//! A first run keeps `store.creating` until the owner types the displayed key back (#175).
//! The checkpointed confirmation survives a crash before marker removal.
//! Until then the caller gets no usable store. A restart replaces only a proven unfinished,
//! empty store and warns the owner that the previous key is obsolete.
//!
//! Under the lock, unless a first-run marker conflicts, restore routing handles what an
//! interrupted restore may have left (`restore::at_start`; WDP-7c Revision 5 section 3): a record
//! or restore folder it cannot account for refuses the start and changes nothing, and while any
//! restore artefact is in the folder no new store is made (N2).
//!
//! Every later run checks the store before handing it over (T079, FR-034, FOUND-04): SQLite's page
//! and structure checks, then the history chain (`verify`, FR-013). A store that passes both opens
//! read-write. One whose history does not verify, or whose data cannot be read, opens read-only
//! with the matching warning (T080, FR-033, owner decision D72-A), from a private copy of its files
//! that is made only then (T104; owner, 2026-12-31); when no record can be read it is refused
//! (FR-028). `OpenStore::offered` says what a page may offer. The table of every state a start ends
//! in is in research.md, D8. Nothing is left to clear after a hard stop: the lock is the
//! operating system's and goes with the process (FR-034).

use crate::boot_log::BootLog;
use crate::damaged::{Damage, Leftover, Session};
use crate::diagnostic::{DiagnosticLog, SizeCap};
use crate::keychain::{KeyStore, KeychainKey};
use crate::keys::{DataKey, Subkey};
use crate::lock::{self, LockOutcome, StoreLock};
use crate::log_store;
use crate::missing_records;
use crate::records::{Access, Records};
use crate::recovery::RecoveryKey;
use crate::restore::{
    self,
    at_start::{KeptCopy, Proceed},
    fs::StdFs,
    observe::folder_path,
    record::RecordRead,
    route::{Which, which},
};
use crate::slots::{self, Method};
use crate::sql;
use crate::store::{self, DbKey, Store};
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error, RestoreFolder};
use meep_core::ids::StoreId;
use meep_core::log::{self, DiagnosticCode, DiagnosticEvent, Entry};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::Record;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[cfg(test)]
pub(crate) mod lock_test;
#[cfg(test)]
mod unfinished_test;

/// Present only while a first run is being made (owner decision D26).
pub const CREATING_FILE: &str = "store.creating";

/// The store's database file (data-model.md file names).
const STORE_FILE: &str = "store.db";

/// Remove staging first while the marker still protects the live files.
/// First creation never uses that name; its own is `slots::SETUP_SLOTS`. Never adopt an orphan.
const FIRST_RUN_FILES: [&str; 6] = [
    slots::STAGED_SLOTS,
    STORE_FILE,
    "store.db-wal",
    "store.db-shm",
    slots::SLOTS_FILE,
    slots::SETUP_SLOTS,
];

/// The recovery key, as far as the owner has given it.
#[derive(Debug, Clone, Copy)]
pub enum Recovery<'a> {
    /// The owner has not been asked yet.
    NotGiven,
    /// The key the owner typed, already read and checked by `RecoveryKey::parse`.
    Key(&'a RecoveryKey),
    /// The owner says they do not have the recovery key (FR-004).
    Lost,
}

/// An open store, its record-wrapping subkey, and the lock that keeps it this program's for as
/// long as it is held (FR-024).
pub struct OpenStore {
    ready: ReadyStore,
    lock: StoreLock,
}

/// A store that start-up has opened and checked, while the start still holds the lock itself. It
/// gives nobody a way to the data: only `holding`, which takes the lock, makes an `OpenStore` of it.
struct ReadyStore {
    store: Store,
    /// What a damaged store is read from, and what reading every record found. After `store`, whose connection
    /// to the copy must close first (fields drop in order). `None` for a sound store,
    /// and for a damaged one whose files the drive cannot read whole (`open_damaged`).
    damage: Option<Box<Damage>>,
    record_wrap: Subkey,
    dir: PathBuf,
    db_key: DbKey,
    diagnostic_key: DbKey,
    diagnostic_cap: SizeCap,
    health: Health,
    /// What the restore's part of this start did, if the owner is to be told (7c2b3).
    restore: Option<RestoreOutcome>,
    /// The call that opened this store tells the owner how its restore ended, so `warnings` does not.
    restore_told: bool,
    wal_copies: Vec<PathBuf>,
    /// A working copy of an earlier check holds something this store does not, and was kept (#273).
    work_copy: Leftover,
    /// An earlier kept copy could not be checked; for the Diagnostic log.
    wal_reminder_skipped: bool,
    /// Why the restore before this opening did not go ahead, or has a step left; for the Diagnostic log.
    restore_failed: Option<Error>,
}

impl ReadyStore {
    /// What this opening has to say in the Diagnostic log (contracts/logging.md, "Failed actions"): that the
    /// reminder about kept log copies was skipped, why the store can only be read, that a working copy was
    /// kept, and how the restore before it failed.
    fn opening_entries(&self) -> Vec<Entry> {
        let code = |code| log::write_code(|entry| entry, code);
        let mut entries = Vec::new();
        if self.wal_reminder_skipped {
            entries.push(code(DiagnosticCode::WAL_REMINDER_SKIPPED));
        }
        match self.health {
            Health::Sound => {}
            Health::HistoryBroken { first_seq } => {
                let broken = Error::ChainBroken { first_seq };
                entries.push(log::write_failure(|entry| entry, &broken));
            }
            Health::Unreadable => entries.push(code(DiagnosticCode::STORE_DAMAGED)),
            Health::RecordsMissing { count } => {
                let missing = DiagnosticCode::from(&Error::RecordsMissing { count });
                entries.push(log::write_count(|entry| entry, missing, count));
            }
        }
        if self.restore == Some(RestoreOutcome::FinishPending) {
            entries.push(code(DiagnosticCode::RESTORE_FINISH_PENDING));
        }
        if self.work_copy == Leftover::Kept {
            let kept = Error::WorkCopyKept { cause: Cause::None };
            entries.push(log::write_failure(|entry| entry, &kept));
        }
        if let Some(reason) = &self.restore_failed {
            entries.push(log::write_failure(|entry| entry, reason));
        }
        entries
    }

    /// The drive cannot read this damaged store's files whole, so it is viewed on the original. Nothing is
    /// written beside it then, no log either (DMG-02; owner, 2027-01-01: "MEEP writes nothing to it").
    fn is_viewed_on_the_original(&self) -> bool {
        self.health != Health::Sound && self.damage.is_none()
    }
}

/// What the restore's part of a start did that the owner is told about (7c2b3; texts Confirmed, D199).
#[derive(Debug, Clone, PartialEq, Eq)]
enum RestoreOutcome {
    /// `restore-undone-at-start`.
    RolledBack,
    /// `restore-finished-at-start`, or `restore-finished-at-start-unverified` (D197).
    RolledForward(KeptCopy),
    /// `restore-finished-read-only`: an F-step is left, so the store is read-only until the next start
    /// finishes it (Z5, W2, DL34 (ii)).
    FinishPending,
}

impl RestoreOutcome {
    /// The owner message. Both finished-at-start messages name the safety copy's folder.
    fn message(&self) -> OwnerMessage {
        let (id, args) = match self {
            RestoreOutcome::RolledBack => (MessageId::RestoreUndoneAtStart, Vec::new()),
            RestoreOutcome::RolledForward(copy) => (
                if copy.verified {
                    MessageId::RestoreFinishedAtStart
                } else {
                    MessageId::RestoreFinishedAtStartUnverified
                },
                vec![("folder", copy.folder.clone())],
            ),
            RestoreOutcome::FinishPending => (MessageId::RestoreFinishedReadOnly, Vec::new()),
        };
        OwnerMessage { id, args }
    }
}

/// What the start-up check found (T079, T080).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Health {
    /// Every page reads and the history verifies: the store opens read-write.
    Sound,
    /// The history does not verify from entry `first_seq` (FR-033, D67-A).
    HistoryBroken { first_seq: u64 },
    /// Some data cannot be read (FR-028, FR-033).
    Unreadable,
    /// The pages read and the history verifies, but it says `count` records should exist whose rows
    /// are gone (#173). The store opens for viewing only.
    RecordsMissing { count: u64 },
}

/// What a page may offer in the session a start opened (FR-028, T104).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offered {
    /// The store is sound and takes changes.
    Everything,
    /// A restore has a step left, so the store is read-only until the next start finishes it (Z5), and nothing
    /// is damaged. Or the store is damaged and its files cannot be copied, which a rescue backup is made from.
    ViewOnly,
    /// The store is damaged: its records can be viewed, and the rescue backup is the only action.
    RescueBackup,
}

impl ReadyStore {
    fn new(store: Store, dir: &Path, data_key: &DataKey) -> Result<ReadyStore, Error> {
        Ok(ReadyStore {
            store,
            damage: None,
            record_wrap: data_key.record_wrap_subkey()?,
            dir: dir.to_path_buf(),
            db_key: data_key.db_key()?,
            diagnostic_key: data_key.diagnostic_key()?,
            diagnostic_cap: SizeCap::default(),
            health: Health::Sound,
            restore: None,
            restore_told: false,
            wal_copies: Vec::new(),
            work_copy: Leftover::Settled,
            wal_reminder_skipped: false,
            restore_failed: None,
        })
    }

    /// The start is over. A restore with a step left is not: only the next start finishes it.
    fn holding(self, lock: StoreLock) -> OpenStore {
        let open = OpenStore { ready: self, lock };
        if open.ready.is_viewed_on_the_original() {
            open.lock.take_no_crash_line();
        } else if !open.restore_finish_pending() {
            open.lock.store_opened();
        }
        open
    }

    /// Record what the restore's part of this start did.
    fn with_restore(mut self, proceed: Proceed) -> ReadyStore {
        self.restore = match proceed {
            Proceed::RolledBack { .. } => Some(RestoreOutcome::RolledBack),
            Proceed::RolledForward { copy, .. } => Some(RestoreOutcome::RolledForward(copy)),
            Proceed::FinishPending => Some(RestoreOutcome::FinishPending),
            Proceed::Normally | Proceed::BesideRecord | Proceed::BesideStrayFolder(_) => None,
        };
        self
    }
}

impl OpenStore {
    /// Closes the store and keeps its lock. The caller releases the store by dropping the lock.
    pub(crate) fn close(self) -> StoreLock {
        let OpenStore { ready, lock } = self;
        drop(ready);
        lock.store_closed();
        lock
    }

    /// The same store, with another size cap for its Diagnostic log (PLAN-28: a setting).
    pub fn with_diagnostic_cap(mut self, cap: SizeCap) -> OpenStore {
        self.ready.diagnostic_cap = cap;
        self
    }

    /// Whether a restore past its commit point is still to be finished, so this store is read-only
    /// until the next start finishes it (Z5, W2; DL34 (ii)).
    pub fn restore_finish_pending(&self) -> bool {
        self.ready.restore == Some(RestoreOutcome::FinishPending)
    }

    /// What a page may offer in this session (FR-028).
    pub fn offered(&self) -> Offered {
        match self.ready.health {
            Health::Sound if self.restore_finish_pending() => Offered::ViewOnly,
            Health::Sound => Offered::Everything,
            Health::HistoryBroken { .. } | Health::Unreadable | Health::RecordsMissing { .. } => {
                match self.ready.damage {
                    Some(_) => Offered::RescueBackup,
                    None => Offered::ViewOnly,
                }
            }
        }
    }

    /// What this opening has to say, as lines of the boot log, by the clock `clock`: for the owner of a damaged store
    /// that is kept for its rescue (`holder.rs`), where no Diagnostic log is open. `into_damaged_session` then says
    /// none of it again.
    pub(crate) fn note_opening(&mut self, clock: &dyn Clock) {
        for entry in self.ready.opening_entries() {
            let DiagnosticEvent::Error(code) = entry.event();
            note_code(&self.ready.dir, &self.lock, code, clock);
        }
        self.ready.restore_failed = None;
    }

    /// A damaged store as the session a rescue backup is made from (`Session::rescue_source`), over the copy
    /// this start made and under the same lock. `validate` gives the features' current warnings (FR-053).
    /// `None` for a store with nothing to rescue, which is closed: ask `offered` first. The code of a failure goes
    /// to standard error, as for `damaged::view`: no log is open. Why a restore before this opening did not go
    /// ahead is a line in the boot log, by the clock `clock`: no Diagnostic log takes it on this way.
    pub fn into_damaged_session(
        self,
        validate: impl Fn(&Record) -> Vec<&'static str>,
        clock: &dyn Clock,
    ) -> Result<Option<Box<Session>>, Error> {
        if let Some(reason) = &self.ready.restore_failed {
            if self.ready.is_viewed_on_the_original() {
                log::last_resort(reason.into());
            } else {
                note_code(&self.ready.dir, &self.lock, reason.into(), clock);
            }
        }
        let Some(damage) = self.ready.damage else {
            return Ok(None);
        };
        drop(self.ready.store);
        let (db_key, wrap) = (self.ready.db_key, self.ready.record_wrap);
        let session = damage
            .into_session(db_key, wrap, self.lock, validate)
            .inspect_err(|error| log::last_resort(DiagnosticCode::from(error)))?;
        Ok(Some(Box::new(session)))
    }

    /// The call that opened this store tells the owner how its own restore ended, so the store shows no
    /// start-up message about it as well.
    pub(crate) fn restore_told(mut self) -> OpenStore {
        self.ready.restore_told = true;
        self
    }

    /// The owner's warnings from the start-up check, including any log copy even for a sound store (T080, FR-033). A
    /// history that does not verify names its first broken entry and says the store is read-only;
    /// unreadable data has its own message, which says so itself (D72-A, PLAN-26).
    pub fn warnings(&self) -> Vec<OwnerMessage> {
        let restore = self
            .ready
            .restore
            .as_ref()
            .filter(|_| !self.ready.restore_told);
        let mut out: Vec<OwnerMessage> = restore.map(RestoreOutcome::message).into_iter().collect();
        if !self.ready.wal_copies.is_empty() {
            out.push(OwnerMessage {
                id: MessageId::WalCopyKept,
                args: vec![("folder", crate::wal::archive::ROOT.to_owned())],
            });
        }
        if self.ready.work_copy == Leftover::Kept {
            out.extend(Error::WorkCopyKept { cause: Cause::None }.message());
        }
        out.extend(self.health_warnings());
        out
    }

    /// Call only after the owner has seen the warning. Keep every copy.
    /// A crash before this call may repeat the warning (#262).
    pub fn acknowledge_wal_warning(&mut self) -> std::io::Result<()> {
        crate::wal::archive::acknowledge(&self.ready.dir, &mut self.ready.wal_copies)
    }

    /// Once every record was read, a broken history or missing records may come with records that do not
    /// read: both are told (FR-033). Unreadable data keeps its one message (D75-A).
    fn health_warnings(&self) -> Vec<OwnerMessage> {
        let found = match (&self.ready.damage, self.ready.health) {
            (_, Health::Unreadable) | (None, _) => Vec::new(),
            (Some(damage), _) => damage.messages(),
        };
        if found.is_empty() {
            self.start_check_warnings()
        } else {
            found
        }
    }

    fn start_check_warnings(&self) -> Vec<OwnerMessage> {
        let message = |id| OwnerMessage {
            id,
            args: Vec::new(),
        };
        match self.ready.health {
            Health::Sound => Vec::new(),
            Health::HistoryBroken { first_seq } => vec![
                OwnerMessage {
                    id: MessageId::HistoryDoesNotVerify,
                    args: vec![("seq", first_seq.to_string())],
                },
                message(MessageId::StoreReadOnly),
            ],
            // D75-A: the rescue backup is not there yet, so the message does not offer it.
            Health::Unreadable => vec![message(MessageId::StoreDamagedReadonlyInterim)],
            Health::RecordsMissing { count } => Error::RecordsMissing { count }
                .message()
                .into_iter()
                .collect(),
        }
    }

    pub fn store(&self) -> &Store {
        &self.ready.store
    }

    /// The record store over this store (T062). It keeps the lock for as long as it lives. A store
    /// that did not pass the start-up check is read-only: every change is refused with
    /// `StoreReadOnly` (D72-A).
    ///
    /// The store gets its Diagnostic log here, and a boot log moves into it (T133). So does a store
    /// open for viewing only: the log is a file beside it, and no file of the store changes (FR-029). One that is
    /// viewed on the original, because the drive fails, has its lines on standard error, and its boot log stays.
    ///
    /// A store that cannot be used after all is closed, and that is one line: in the boot log as for a refused
    /// start, or on standard error when the store is viewed on the original.
    pub fn into_records(self, clock: Arc<dyn Clock>) -> Result<Records, Error> {
        let access = match self.ready.health {
            // Z5: a restore with a step left opens read-only until the next start finishes it.
            Health::Sound if self.restore_finish_pending() => Access::ReadOnly,
            Health::Sound => Access::ReadWrite,
            Health::HistoryBroken { .. } | Health::Unreadable | Health::RecordsMissing { .. } => {
                Access::ReadOnly
            }
        };
        let damaged = self.ready.health != Health::Sound;
        let opening_entries = self.ready.opening_entries();
        let on_the_original = self.ready.is_viewed_on_the_original();
        let records = Records::with_lock(
            self.ready.store,
            self.ready.record_wrap,
            clock.clone(),
            access,
            None,
        )
        .inspect_err(|error| {
            self.lock.store_closed();
            if on_the_original {
                log::last_resort(error.into());
            } else {
                note_code(&self.ready.dir, &self.lock, error.into(), &*clock);
            }
        })?
        .with_failed_check(damaged)
        .holding(self.ready.damage.map(|found| found.into_copy()), self.lock);
        let diagnostics = if on_the_original {
            DiagnosticLog::on_standard_error()
        } else {
            let log = DiagnosticLog::open(
                &self.ready.dir,
                self.ready.diagnostic_key,
                self.ready.diagnostic_cap,
                clock,
            );
            log.take_boot_log(&BootLog::in_folder(&self.ready.dir));
            log
        };
        for entry in opening_entries {
            let DiagnosticEvent::Error(code) = entry.event();
            if !diagnostics.keep(entry) {
                log::last_resort(code);
            }
        }
        Ok(records
            .with_diagnostics(diagnostics)
            .with_snapshot_source(&self.ready.dir, self.ready.db_key))
    }
}

/// The only way from a new store to a writable handle (FR-002, D165, #175).
/// Dropping setup releases the lock but leaves the durable marker for the next start.
/// Neither the key nor the typed text is included in a diagnostic.
///
/// Setup holds the store's lock until the confirmed store takes it over. After a commit that failed it holds
/// none: the holder's own share keeps the folder (`holder`; FR-024, SEC-08).
pub struct FirstRun {
    pending: Option<(OpenStore, RecoveryKey)>,
    shown: bool,
    restarted: bool,
}

/// A mismatch can be retried on this setup. A failed commit closes its store and needs another start.
#[derive(Debug)]
pub enum ConfirmationError {
    NotPending,
    Mismatch(restore::confirm::KeyMismatch),
    Failed(Error),
}

impl FirstRun {
    /// Show this before the new key if the previous setup did not finish.
    pub fn warning(&self) -> Option<MessageId> {
        self.restarted.then_some(MessageId::FirstRunRestarted)
    }

    pub fn prompt(&self) -> MessageId {
        MessageId::FirstRunConfirm
    }

    /// Give up this setup: close its store and keep the lock, so that a last step can still happen under it
    /// (SEC-08, "The order at the end"). The marker stays for the next start. `None` once the confirmed
    /// store has taken the lock over, and after a commit that failed.
    pub fn close(self) -> Option<StoreLock> {
        self.pending.map(|(open, _)| open.close())
    }

    /// Only the first render may borrow the key (including its separate key ID).
    pub fn show_once(&mut self) -> Option<&RecoveryKey> {
        let (_, key) = self.pending.as_ref()?;
        if self.shown {
            return None;
        }
        self.shown = true;
        Some(key)
    }

    /// Whether `show_once` has lent the key.
    pub fn key_was_shown(&self) -> bool {
        self.shown
    }

    /// Which store this setup has made, as long as the setup holds it and its header reads.
    pub(crate) fn store_id(&self) -> Option<StoreId> {
        let (open, _) = self.pending.as_ref()?;
        open.ready.store.header().ok().map(|header| header.store_id)
    }

    /// Compare against this setup's own key, with the same paste and group rules as restore.
    /// A mismatch changes nothing. Only a durable removal releases the store to the caller.
    pub fn confirm_first_run(&mut self, typed: &str) -> Result<OpenStore, ConfirmationError> {
        self.confirm(typed).inspect_err(|error| {
            // No line in a file: the first run is unfinished until this is done.
            if let ConfirmationError::Failed(error) = error {
                log::last_resort(error.into());
            }
        })
    }

    fn confirm(&mut self, typed: &str) -> Result<OpenStore, ConfirmationError> {
        let (_, key) = self
            .pending
            .as_ref()
            .filter(|_| self.shown)
            .ok_or(ConfirmationError::NotPending)?;
        restore::confirm::compare(key, typed).map_err(ConfirmationError::Mismatch)?;
        let (open, _) = self.pending.take().ok_or(ConfirmationError::NotPending)?;
        match commit_confirmation(&open.ready) {
            Ok(()) => Ok(open),
            Err(error) => {
                drop(open.close());
                Err(ConfirmationError::Failed(error))
            }
        }
    }
}

/// What the store itself says of its setup, in `user_version`. Any other value is not this Meep's.
const SETUP_UNCONFIRMED: i64 = 0;
/// `commit_confirmation` writes it.
const SETUP_CONFIRMED: i64 = 1;

fn setup_flag(conn: &rusqlite::Connection) -> rusqlite::Result<i64> {
    sql::query_row(conn, "PRAGMA user_version", [], |row| row.get(0))
}

/// The marker can survive the removal. Commit the owner's match in
/// the encrypted database first, independently of its format version.
fn commit_confirmation(ready: &ReadyStore) -> Result<(), Error> {
    let conn = ready.store.conn();
    crate::shred::failpoint("first.matched")?;
    sql::execute_batch(conn, "PRAGMA user_version = 1").map_err(|e| log_store::store_failed(&e))?;
    crate::shred::failpoint("first.version")?;
    crate::shred::checkpoint(conn)?;
    crate::shred::failpoint("first.confirmed")?;
    remove_durably(&ready.dir, &ready.dir.join(CREATING_FILE))
}

/// How the store was opened.
pub enum Started {
    /// First run: the store remains locked and inaccessible until confirmation (#175).
    Created { setup: FirstRun },
    /// Opened with the key kept on this computer, with no typing (FR-003).
    Opened(OpenStore),
    /// Opened with the recovery key. `keychain_key_stored` says whether a fresh key was put back
    /// on this computer, so the next start needs no typing (FR-004).
    Recovered {
        open: OpenStore,
        keychain_key_stored: bool,
    },
}

/// `Started`, before the lock is handed over.
enum Ready {
    Created {
        store: ReadyStore,
        recovery_key: RecoveryKey,
        restarted: bool,
    },
    Opened(ReadyStore),
    Recovered {
        store: ReadyStore,
        keychain_key_stored: bool,
    },
}

impl Ready {
    /// The end of a start: the opened store takes over the lock.
    fn holding(self, lock: StoreLock) -> Started {
        match self {
            Ready::Created {
                store,
                recovery_key,
                restarted,
            } => Started::Created {
                setup: FirstRun {
                    pending: Some((store.holding(lock), recovery_key)),
                    shown: false,
                    restarted,
                },
            },
            Ready::Opened(store) => Started::Opened(store.holding(lock)),
            Ready::Recovered {
                store,
                keychain_key_stored,
            } => Started::Recovered {
                open: store.holding(lock),
                keychain_key_stored,
            },
        }
    }

    fn with_restore(self, proceed: Proceed) -> Ready {
        match self {
            Ready::Opened(store) => Ready::Opened(store.with_restore(proceed)),
            Ready::Recovered {
                store,
                keychain_key_stored,
            } => Ready::Recovered {
                store: store.with_restore(proceed),
                keychain_key_stored,
            },
            created @ Ready::Created { .. } => created,
        }
    }

    /// Record whether this start kept a working copy (#273).
    fn with_work_copy(mut self, found: Leftover) -> Ready {
        match &mut self {
            Ready::Opened(store)
            | Ready::Recovered { store, .. }
            | Ready::Created { store, .. } => store.work_copy = found,
        }
        self
    }
}

impl Started {
    /// The owner message for how the store was opened, if any (PLAN-26). `Created`'s message goes
    /// with the one-time display of the recovery key, which the shell's first-run page shows
    /// (owner decision D28-C).
    pub fn message(&self) -> Option<OwnerMessage> {
        let id = match self {
            Started::Created { .. } => MessageId::StoreCreatedRecoveryKey,
            Started::Opened(_) => return None,
            Started::Recovered {
                keychain_key_stored: true,
                ..
            } => MessageId::StoreRecoveredNewKey,
            Started::Recovered {
                keychain_key_stored: false,
                ..
            } => MessageId::StoreRecoveredKeyNotStored,
        };
        Some(OwnerMessage {
            id,
            args: Vec::new(),
        })
    }
}

/// Why the store was not opened. No refusal carries anything from the store (FR-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Another running Meep holds the store, or Meep cannot tell (FR-024, FR-035).
    AlreadyOpen,
    /// The key on this computer is missing or does not fit; ask for the recovery key (FR-004).
    NeedsRecoveryKey,
    /// The keychain cannot be reached, so Meep cannot tell whether its key is there (D167 C2 b).
    KeychainUnreachable,
    /// Neither key is available; the store stays closed and there is no way around it (FR-004).
    LostBothKeys,
    /// The recovery key given does not open this store.
    WrongKey,
    /// Any other failure, including a store made by a newer Meep (`StoreTooNew`, D24).
    Failed(Error),
}

impl Refusal {
    /// Whether the recovery key can still open the data, so that a page offers the field for it (FR-004, T162): also
    /// after a wrong key and after "lost", because a key can turn up. An interrupted restore asks for the key of one
    /// of its two stores.
    pub fn asks_for_recovery_key(&self) -> bool {
        matches!(
            self,
            Refusal::NeedsRecoveryKey
                | Refusal::KeychainUnreachable
                | Refusal::LostBothKeys
                | Refusal::WrongKey
                | Refusal::Failed(Error::RestoreCannotTell { .. })
        )
    }

    /// Whether a file of the store could not be read for a reason that can pass, such as a drive that fails for a moment
    /// or another program that holds the file. It says nothing about a recovery key that was typed.
    pub fn may_pass(&self) -> bool {
        use rusqlite::ffi::{SQLITE_BUSY, SQLITE_CANTOPEN, SQLITE_IOERR};
        let Refusal::Failed(Error::StoreOpenFailed { cause }) = self else {
            return false;
        };
        match cause {
            Cause::None => false,
            Cause::Io(kind) => *kind != std::io::ErrorKind::NotFound,
            // The low byte of an extended code is its primary code.
            Cause::Sqlite(code) | Cause::SqliteAt { code, .. } => {
                matches!(code & 0xFF, SQLITE_BUSY | SQLITE_CANTOPEN | SQLITE_IOERR)
            }
        }
    }

    /// The owner message for this refusal (PLAN-26).
    pub fn message(&self) -> OwnerMessage {
        let id = match self {
            Refusal::AlreadyOpen => MessageId::StoreAlreadyOpen,
            Refusal::NeedsRecoveryKey => MessageId::StoreNeedsRecoveryKey,
            Refusal::KeychainUnreachable => MessageId::StoreKeychainUnreachable,
            Refusal::LostBothKeys => MessageId::StoreLostBothKeys,
            Refusal::WrongKey => MessageId::StoreWrongKey,
            Refusal::Failed(e) => {
                return e.message().unwrap_or(OwnerMessage {
                    id: MessageId::InternalError,
                    args: vec![("code", e.diagnostic_code().to_string())],
                });
            }
        };
        OwnerMessage {
            id,
            args: Vec::new(),
        }
    }
}

/// The messages of a recovery prompt: `lead`, which says why the recovery key is asked for (a
/// refusal's message, or a typed key's `FormatError::messages`), then one `recovery-key-id` line
/// per recovery slot, so the key ID is listed at every recovery prompt (FR-056, T152, owner
/// decision D37-A). It reads `store.keys`, and the record of an interrupted restore, which says whose
/// key is asked for. It takes no lock and changes nothing. Showing the prompt is the shell's.
pub fn recovery_prompt(dir: &Path, lead: Vec<OwnerMessage>) -> Result<Vec<OwnerMessage>, Refusal> {
    let ids = match folder_of_the_asked_store(dir) {
        Some(folder) => slots::recovery_key_ids(&folder).map_err(Refusal::Failed)?,
        None => Vec::new(),
    };
    let mut messages = lead;
    messages.extend(ids.iter().map(|id| OwnerMessage {
        id: MessageId::RecoveryKeyId,
        args: vec![("key_id", id.to_string())],
    }));
    Ok(messages)
}

/// The folder with the slot file of the store whose recovery key is asked for. While a restore is unfinished, that is
/// the store its phase names, which can lie set aside. `None` when Meep cannot tell which it is: the ID of another
/// key would send the owner looking for the wrong one.
fn folder_of_the_asked_store(dir: &Path) -> Option<PathBuf> {
    let record = match restore::at_start::read_at_start(&StdFs, dir).ok()? {
        RecordRead::None => return Some(dir.to_path_buf()),
        RecordRead::Valid(record) => record,
        RecordRead::Unreadable | RecordRead::TooNew => return None,
    };
    let asked = match which(record.phase) {
        None => return Some(dir.to_path_buf()),
        Some(Which::Old) => record.old_store_id,
        Some(Which::New) => record.new_store_id,
    };
    let aside = folder_path(dir, RestoreFolder::Old);
    [dir.to_path_buf(), aside]
        .into_iter()
        .find(|folder| slots::read(folder).is_ok_and(|slots| slots.store_id == asked))
}

/// A store folder that this program has checked and locked for a start, as one value: only `try_lock`
/// makes it. Startup and damaged-store inspection consume the folder together with its lock
/// after the test-feature guard has passed. Dropping it releases the store.
pub struct LockedFolder {
    dir: PathBuf,
    lock: StoreLock,
}

impl LockedFolder {
    /// Keep the store, launch parent and launch folder fixed while the
    /// store lock travels through startup, the session and shutdown.
    #[cfg(windows)]
    pub fn holding_folders(mut self, guards: [meep_durable::JudgedFolder; 3]) -> Self {
        self.lock._guards = Some(Arc::new(guards));
        self
    }

    pub(crate) fn into_parts(self) -> (PathBuf, StoreLock) {
        (self.dir, self.lock)
    }

    /// The same folder under the same lock, for one start of its owner (`holder.rs`).
    pub(crate) fn share(&self) -> LockedFolder {
        LockedFolder {
            dir: self.dir.clone(),
            lock: self.lock.share(),
        }
    }

    /// Whether the folder holds the store `id`, as its slot file names it. One that is there and does not read may
    /// be that store's. Without one nobody can open the store there, whichever it is.
    pub(crate) fn may_hold(&self, id: &StoreId) -> bool {
        match slots::read(&self.dir) {
            Ok(slots) => slots.store_id == *id,
            Err(Error::StoreMissing) => false,
            Err(_) => true,
        }
    }

    /// The key IDs of a recovery prompt for the store in this folder, one message each (`recovery_prompt`).
    pub(crate) fn recovery_key_ids(&self) -> Result<Vec<OwnerMessage>, Refusal> {
        recovery_prompt(&self.dir, Vec::new())
    }

    /// The lock, lent to a step that must happen under it, such as writing the launch file.
    pub fn store_lock(&self) -> &StoreLock {
        &self.lock
    }

    /// The lock alone, for a last step under it. The caller releases the store by dropping it.
    pub fn into_lock(self) -> StoreLock {
        self.lock
    }
}

impl fmt::Debug for LockedFolder {
    /// Without the folder: its path can hold a user's name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LockedFolder(..)")
    }
}

/// A start that was refused, with the folder it was refused in, still locked: a page can tell the owner why
/// while nobody else can open the store, and the next try goes on in the same folder (`start_holding`).
/// Dropping it releases the store.
#[derive(Debug)]
pub struct RefusedStart {
    pub refusal: Refusal,
    pub folder: LockedFolder,
}

/// What one try for a store folder found. As `LockOutcome`, with the folder.
#[derive(Debug)]
pub enum FolderOutcome {
    Locked(LockedFolder),
    /// Another running program holds the store.
    Held,
    /// Meep cannot tell whether another program holds the store (FOUND-04 item 3).
    CannotTell(Cause),
}

/// Take the store in `dir`: create it on first run, open it on every later run. It tries the lock
/// once; a start that waits for another Meep to stop (SEC-08) calls `try_lock` itself, as often as it
/// needs, and goes on with `start_holding`. A refusal releases the store.
pub fn start(
    dir: &Path,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
    clock: &dyn Clock,
) -> Result<Started, Refusal> {
    match try_lock(dir)? {
        FolderOutcome::Locked(folder) => {
            start_holding(folder, key_store, recovery, clock).map_err(|refused| refused.refusal)
        }
        FolderOutcome::Held | FolderOutcome::CannotTell(_) => Err(Refusal::AlreadyOpen),
    }
}

/// The first step of a start: make the store folder if there is none, and try its lock once, without
/// waiting. It may be called again after `Held`.
pub fn try_lock(dir: &Path) -> Result<FolderOutcome, Refusal> {
    // FOUND-07 item 3, D13a: a build with a test-only feature changes nothing outside tests, not
    // even the files of an unfinished first run, so the guard comes before anything else.
    crate::test_features::check(&crate::test_features::BuildProfile::current())
        .map_err(Refusal::Failed)?;
    // Every start passes here, so the clock's missing-offset code finds its way to the log (T133).
    crate::diagnostic::connect_clock_sink();
    // Absolute, so that the locked folder stays the same one if the working folder changes.
    let dir = std::path::absolute(dir).map_err(|e| Refusal::Failed(io_failed(&e)))?;
    make_dir(&dir).map_err(Refusal::Failed)?;
    Ok(match lock::acquire(&dir) {
        LockOutcome::Acquired(lock) => FolderOutcome::Locked(LockedFolder { dir, lock }),
        LockOutcome::Held => FolderOutcome::Held,
        LockOutcome::CannotTell(cause) => FolderOutcome::CannotTell(cause),
    })
}

/// The rest of a start, in the folder that `try_lock` locked. A refusal gives the folder back, still locked.
///
/// ```no_run
/// use meep_core::clock::Clock;
/// use meep_storage::{keychain::KeyStore, startup};
/// fn go_on(folder: startup::LockedFolder, keys: &dyn KeyStore, clock: &dyn Clock) {
///     let _ = startup::start_holding(folder, keys, startup::Recovery::NotGiven, clock);
/// }
/// ```
///
/// A lock alone, from `lock::acquire` or from a store that has closed, does not compile:
///
/// ```compile_fail
/// use meep_core::clock::Clock;
/// use meep_storage::{keychain::KeyStore, startup};
/// fn go_on(folder: meep_storage::lock::StoreLock, keys: &dyn KeyStore, clock: &dyn Clock) {
///     let _ = startup::start_holding(folder, keys, startup::Recovery::NotGiven, clock);
/// }
/// ```
pub fn start_holding(
    folder: LockedFolder,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
    clock: &dyn Clock,
) -> Result<Started, Box<RefusedStart>> {
    match start_under(&folder.dir, &folder.lock, key_store, recovery, clock) {
        Ok(ready) => Ok(ready.holding(folder.lock)),
        Err(refusal) => {
            if !is_typing_slip(&refusal, recovery) {
                note_refusal(&folder.dir, &folder.lock, &refusal, clock);
            }
            Err(Box::new(RefusedStart { refusal, folder }))
        }
    }
}

/// Whether the start was refused for the key the owner typed, which leaves no line anywhere (owner, 2027-01-01:
/// "Don't log typing slips"). With a key typed, an interrupted restore is `RestoreCannotTell` only because that key
/// does not open its store (`restore::at_start`). `WrongKey` has no code in the first place (`refusal_code`).
fn is_typing_slip(refusal: &Refusal, recovery: Recovery<'_>) -> bool {
    matches!(recovery, Recovery::Key(_))
        && matches!(refusal, Refusal::Failed(Error::RestoreCannotTell { .. }))
}

/// Write a refused start to the boot log, the only log there is while the store is closed (LOG-01
/// item 3; owner, 2026-12-30 and 2027-01-01: every refused start but one that finds Meep open and one with a
/// mistyped recovery key). The refusal goes to the owner either way.
fn note_refusal(dir: &Path, lock: &StoreLock, refusal: &Refusal, clock: &dyn Clock) {
    if let Some(code) = refusal_code(refusal) {
        note_code(dir, lock, code, clock);
    }
}

/// One line in the boot log, a time and a code. Where no line can be written, beside unfinished work among
/// others, the code goes to standard error.
pub(crate) fn note_code(dir: &Path, lock: &StoreLock, code: DiagnosticCode, clock: &dyn Clock) {
    let noted = !is_unfinished(dir)
        && BootLog::in_folder(dir)
            .append(lock, clock.now(), code)
            .is_ok();
    if !noted {
        log::last_resort(code);
    }
}

/// The code a refusal leaves in a log or on standard error. The three refusals that were never errors have
/// codes of their own. `AlreadyOpen` has none: it is another program's store, and the start writes nothing
/// there. `WrongKey` has none: only a key the owner typed is refused so, and a typing slip is not logged
/// (owner, 2027-01-01: "Don't log typing slips").
pub(crate) fn refusal_code(refusal: &Refusal) -> Option<DiagnosticCode> {
    match refusal {
        Refusal::AlreadyOpen | Refusal::WrongKey => None,
        Refusal::NeedsRecoveryKey => Some(DiagnosticCode::STORE_NEEDS_RECOVERY_KEY),
        Refusal::KeychainUnreachable => Some(DiagnosticCode::STORE_KEYCHAIN_UNREACHABLE),
        Refusal::LostBothKeys => Some(DiagnosticCode::STORE_LOST_BOTH_KEYS),
        Refusal::Failed(error) => Some(DiagnosticCode::from(error)),
    }
}

/// Whether a first run or a restore is unfinished in `dir`, or that cannot be told. Such a folder is
/// evidence for the next start, so nothing is added to it (contracts/ports.md, start-up).
pub(crate) fn is_unfinished(dir: &Path) -> bool {
    lists_any(dir, is_of_unfinished_work)
}

/// Whether a first run is unfinished in `dir`, or that cannot be told. The new store is open while the owner
/// is still to type its key back.
pub(crate) fn is_first_run_unfinished(dir: &Path) -> bool {
    lists_any(dir, |name| name.eq_ignore_ascii_case(CREATING_FILE))
}

/// Whether `dir` lists a name that is `wanted`, or cannot be listed.
fn lists_any(dir: &Path, wanted: impl Fn(&str) -> bool) -> bool {
    let names: std::io::Result<Vec<_>> = std::fs::read_dir(dir).and_then(|items| {
        items
            .map(|item| item.map(|item| item.file_name()))
            .collect()
    });
    match names {
        Ok(names) => names.iter().any(|name| wanted(&name.to_string_lossy())),
        Err(_) => true,
    }
}

/// The marker of a first run, a restore's working folders, and every file in the namespace of its
/// record, read or not. In any letter case, because the file system may not tell them apart.
fn is_of_unfinished_work(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let whole = [
        CREATING_FILE,
        RestoreFolder::Old.name(),
        RestoreFolder::Staging.name(),
    ];
    whole.contains(&name.as_str()) || name.starts_with(restore::record::RECORD_PREFIX)
}

fn start_under(
    dir: &Path,
    lock: &StoreLock,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
    clock: &dyn Clock,
) -> Result<Ready, Refusal> {
    #[cfg(unix)]
    check_link_before_routing(dir)?;
    // Check for competing evidence before either recovery path can sweep it.
    let restarted = first_run_candidate(dir).map_err(Refusal::Failed)?;
    // A missing live database may be in restore.old. Route the restore before any sweep.
    // The key path (Y2 to Y4) takes the recovery key the owner typed, if any; a wrong one is refused as
    // any wrong recovery key is, and changes nothing (M10).
    let proceed = restore::at_start::at_start_with(&StdFs, dir, key_store, recovery).map_err(
        |e| match e {
            // Only a typed key is a wrong one, which leaves no line. Any other failure keeps its own.
            Error::StoreKeyRejected if matches!(recovery, Recovery::Key(_)) => Refusal::WrongKey,
            other => Refusal::Failed(other),
        },
    )?;
    let work_copy = if restarted {
        Leftover::Settled
    } else {
        crate::damaged::at_start(dir, lock).map_err(Refusal::Failed)?
    };
    if restarted {
        // A restore and a first run cannot both own this store. Refuse before
        // cleanup, even if the restore folder happens to be empty (#175, N2).
        match proceed {
            Proceed::Normally => {}
            Proceed::BesideStrayFolder(folder) => {
                return Err(Refusal::Failed(Error::RestoreLeftoverFolder { folder }));
            }
            _ => return Err(Refusal::Failed(Error::RestoreInconsistent)),
        }
        match marked_setup(dir, key_store).ok_or(Refusal::Failed(Error::StoreFirstRunUnproven))? {
            MarkedSetup::Confirmed(id, key) => {
                remove_durably(dir, &dir.join(CREATING_FILE)).map_err(Refusal::Failed)?;
                return checked_open(dir, &key, &id, lock).map(Ready::Opened);
            }
            // Keep the marker across cleanup and re-creation, even if the attempt fails.
            MarkedSetup::Unfinished => {
                remove_first_run_files(dir, key_store).map_err(Refusal::Failed)?
            }
        }
    }
    let has_store = exists(&dir.join(STORE_FILE)).map_err(Refusal::Failed)?;
    let has_slots = exists(&dir.join(slots::SLOTS_FILE)).map_err(Refusal::Failed)?;
    match (has_store, has_slots) {
        // N2, rule 3: never fall through to a new store while a restore artefact is in the folder.
        // A leftover folder is named, so the owner can be offered its removal (7c2b1 item 5).
        (false, false) if proceed.beside_record() => {
            Err(Refusal::Failed(Error::RestoreInconsistent))
        }
        (false, false) if let Proceed::BesideStrayFolder(folder) = proceed => {
            Err(Refusal::Failed(Error::RestoreLeftoverFolder { folder }))
        }
        // A log or shared-memory file with no database beside it was not made by this run, so it
        // is refused before anything is written, and kept (D26).
        (false, false) if has_side_file(dir).map_err(Refusal::Failed)? => {
            Err(Refusal::Failed(Error::StoreExists))
        }
        // A recovery key, given or lost, answers for a store that was here. One that has gone since is not
        // replaced by a new, empty one (T162). The next run of Meep knows nothing of it (known-issues, GONE-01).
        (false, false) if !restarted && !matches!(recovery, Recovery::NotGiven) => {
            Err(Refusal::Failed(Error::StoreMissing))
        }
        (false, false) => create(dir, key_store, clock, restarted),
        (true, true) => {
            let work_copy =
                crate::damaged::settle(dir, lock, work_copy).map_err(Refusal::Failed)?;
            match open(dir, key_store, recovery, clock, lock) {
                Ok(ready) => Ok(ready.with_restore(proceed).with_work_copy(work_copy)),
                // The data file may be the shorter of the two. To send the owner to an older backup then,
                // without a word about the copy, would hide the newer records (#273).
                Err(Refusal::Failed(
                    Error::StoreOpenFailed { cause } | Error::StoreFailed { cause },
                )) if work_copy == Leftover::Kept => {
                    Err(Refusal::Failed(Error::WorkCopyKept { cause }))
                }
                refused => refused,
            }
        }
        // A store without its slots cannot be opened by anyone, and is kept as it is (D26).
        (true, false) => Err(Refusal::Failed(Error::StoreOpenFailed {
            cause: Cause::None,
        })),
        (false, true) => Err(Refusal::Failed(Error::StoreMissing)),
    }
}

/// Open the store again after a restore that did not go ahead, under the lock the restore held (WDP-7c
/// W4, N10, N14): the restore's part of the start first, as every start does, so a Done record a
/// rollback left has its keychain work retried, then the normal open with the key kept on this
/// computer. A store whose files are gone is never created here.
///
/// `failed` is why the restore did not go ahead, or what it left to do. It is a line in the log of the store
/// that opens, unless that opening did what was left. When none opens, it and the refusal are two lines in the
/// boot log, as of a refused start.
pub(crate) fn reopen(
    dir: &Path,
    key_store: &dyn KeyStore,
    clock: &dyn Clock,
    lock: StoreLock,
    failed: Option<&Error>,
) -> Result<OpenStore, Refusal> {
    match reopen_under(dir, key_store, clock, &lock) {
        Ok(mut store) => {
            if !matches!(store.restore, Some(RestoreOutcome::RolledForward(_))) {
                store.restore_failed = failed.cloned();
            }
            Ok(store.holding(lock))
        }
        Err(refusal) => {
            if let Some(reason) = failed {
                note_code(dir, &lock, reason.into(), clock);
            }
            note_refusal(dir, &lock, &refusal, clock);
            Err(refusal)
        }
    }
}

fn reopen_under(
    dir: &Path,
    key_store: &dyn KeyStore,
    clock: &dyn Clock,
    lock: &StoreLock,
) -> Result<ReadyStore, Refusal> {
    #[cfg(unix)]
    check_link_before_routing(dir)?;
    let proceed = restore::at_start::at_start(&StdFs, dir, key_store).map_err(Refusal::Failed)?;
    match open(dir, key_store, Recovery::NotGiven, clock, lock)? {
        Ready::Opened(store) => Ok(store.with_restore(proceed)),
        Ready::Created { .. } | Ready::Recovered { .. } => {
            Err(Refusal::Failed(Error::RestoreInconsistent))
        }
    }
}

#[cfg(unix)]
fn check_link_before_routing(dir: &Path) -> Result<(), Refusal> {
    crate::wal::checked_link(dir).map_err(|e| {
        Refusal::Failed(Error::WalCopyFailed {
            cause: Cause::Io(e.kind()),
        })
    })?;
    Ok(())
}

/// First run. Every key is random; nothing is shown or kept but the recovery key returned.
fn create(
    dir: &Path,
    key_store: &dyn KeyStore,
    clock: &dyn Clock,
    restarted: bool,
) -> Result<Ready, Refusal> {
    if !restarted {
        write_marker(&dir.join(CREATING_FILE)).map_err(Refusal::Failed)?;
        crate::shred::failpoint("first.marker").map_err(Refusal::Failed)?;
    }
    let data_key = DataKey::from_bytes(rand::random());
    let keychain_key = KeychainKey::from_bytes(rand::random());
    let recovery_key = RecoveryKey::generate();
    let mut entry = None;
    let made = make(
        dir,
        key_store,
        &data_key,
        &keychain_key,
        &recovery_key,
        clock,
        &mut entry,
    );
    // Undo what `make` left. On any later failure the marker stays for the next start.
    let store = made.map_err(|e| {
        undo(dir, key_store, entry.as_ref(), restarted);
        Refusal::Failed(e)
    })?;
    Ok(Ready::Created {
        store: ReadyStore::new(store, dir, &data_key).map_err(Refusal::Failed)?,
        recovery_key,
        restarted,
    })
}

/// The steps of a first run, in order. `entry` is set before the keychain is written, so a
/// failure undoes a partial write too.
fn make(
    dir: &Path,
    key_store: &dyn KeyStore,
    data_key: &DataKey,
    keychain_key: &KeychainKey,
    recovery_key: &RecoveryKey,
    clock: &dyn Clock,
    entry: &mut Option<StoreId>,
) -> Result<Store, Error> {
    let store = Store::create(dir, &data_key.db_key()?, clock)?;
    crate::shred::failpoint("first.database")?;
    // Only an empty WAL can be discarded on a restart. SQLite can silently
    // ignore a damaged WAL, so commit genesis to the database before display.
    crate::shred::checkpoint(store.conn())?;
    crate::shred::failpoint("first.checkpoint")?;
    let store_id = store.header()?.store_id;
    slots::create_for_setup(dir, &store_id, data_key, keychain_key, recovery_key, clock)?;
    crate::shred::failpoint("first.slots")?;
    *entry = Some(store_id);
    key_store.set(&store_id, keychain_key)?;
    crate::shred::failpoint("first.keychain")?;
    Ok(store)
}

/// Remove what a failed first run made, in the discard's order. The marker stays when anything could not be
/// removed, so the next start tries again.
fn undo(dir: &Path, key_store: &dyn KeyStore, entry: Option<&StoreId>, restarted: bool) {
    let mut removed = true;
    if let Some(store_id) = entry {
        removed &= key_store.delete(store_id).is_ok();
    }
    removed &= crate::shred::failpoint("first.undo.entry").is_ok();
    removed &= remove_setup_files(dir).is_ok();
    if removed && !restarted && meep_durable::sync_dir(dir).is_ok() {
        let _ = meep_core::failpoint!("first.undo.flushed");
        let _ = remove_durably(dir, &dir.join(CREATING_FILE));
        let _ = meep_core::failpoint!("first.undo.released");
    }
}

/// Only NotFound proves absence. A dangling link is still an entry.
fn entry(path: &Path) -> Result<Option<std::fs::Metadata>, Error> {
    match path.symlink_metadata() {
        Ok(info) => Ok(Some(info)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_failed(&e)),
    }
}

/// Startup under the folder lock (#175, FR-002, N2). Read top to bottom.
///
/// | Evidence | Who answers | Cleanup allowed |
/// | --- | --- | --- |
/// | Invalid marker, or marker plus restore evidence or nonempty copy | Refuse competing evidence | None |
/// | Marker and staged slots (store.keys.new), setup not confirmed | StoreFirstRunUnproven | None |
/// | Marker and no competing evidence | Verify setup after normal routing | Confirmed marker only, or proven empty unfinished files |
/// | No marker, restore record or old/staging folder | Restore router first, even with safety copies | Its own recovery, no sweep without a live database |
/// | Marker with any wal-copies evidence, including an interrupted copy | Refuse setup and explicit discard | None |
/// | No marker, restore or database, retained log pair | Name wal-copies | None |
/// | Same, incomplete evidence | StoreMissing | None |
/// | Empty wal-copies root | Continue | None |
/// | Only temporary restore records, no live files | RestoreInconsistent before writing a marker | None |
/// | No restore or database, nonempty copy folder (even with slots) | Name the folder | None |
/// | No database or live slots, store.keys.new or store.keys.making | StoreMissing | None |
/// | Absent database with leftover slots, WAL or SHM | Refuse incomplete store | None |
/// | No evidence, including empty copy folders alone | First creation | None |
/// | Live database | Open with slots or refuse | A work copy whose files are the live ones or a beginning of them (#273), eligible restore keys under M6b |
fn first_run_candidate(dir: &Path) -> Result<bool, Error> {
    let marked = has_marker(dir)?;
    if !marked && exists(&dir.join(STORE_FILE))? {
        return Ok(false);
    }
    match restore_folder(dir)? {
        Some(folder) if marked => return Err(Error::RestoreLeftoverFolder { folder }),
        Some(_) => return Ok(false),
        None => {}
    }
    if !marked
        && !matches!(
            restore::at_start::read_at_start(&StdFs, dir)?,
            restore::record::RecordRead::None
        )
    {
        return Ok(false);
    }
    check_archives(dir, marked)?;
    let candidate = marked || !exists(&dir.join(slots::SLOTS_FILE))?;
    // A temporary record would conflict with the marker if setup were interrupted.
    if candidate {
        check_restore_records(dir)?;
    }
    check_copies(dir, marked)?;
    if !marked {
        for name in [slots::STAGED_SLOTS, slots::SETUP_SLOTS] {
            if entry(&dir.join(name))?.is_some() {
                return Err(Error::StoreMissing);
            }
        }
    }
    if candidate {
        for name in FIRST_RUN_FILES {
            let path = dir.join(name);
            if let Some(m) = entry(&path)?
                && (!m.is_file()
                    || (marked
                        && name == store::STORE_WAL_FILE
                        && (m.len() != 0 || std::fs::File::open(path).is_err())))
            {
                return Err(if marked {
                    Error::StoreFirstRunUnproven
                } else {
                    Error::StoreMissing
                });
            }
        }
    }
    Ok(marked)
}

/// Whether the first-run marker is there. Setup makes an empty file, so anything else in its place proves nothing.
fn has_marker(dir: &Path) -> Result<bool, Error> {
    match entry(&dir.join(CREATING_FILE))? {
        None => Ok(false),
        Some(marker) if marker.is_file() && marker.len() == 0 => Ok(true),
        Some(_) => Err(Error::StoreFirstRunUnproven),
    }
}

/// The first of the restore's working folders that is there.
fn restore_folder(dir: &Path) -> Result<Option<RestoreFolder>, Error> {
    for folder in [RestoreFolder::Old, RestoreFolder::Staging] {
        if entry(&dir.join(folder.name()))?.is_some() {
            return Ok(Some(folder));
        }
    }
    Ok(None)
}

/// Refuse beside any file in the namespace of the restore's record, temporary ones included.
fn check_restore_records(dir: &Path) -> Result<(), Error> {
    let unlisted = |e: std::io::Error| Error::StoreFolderUnreadable {
        cause: Cause::Io(e.kind()),
    };
    for item in std::fs::read_dir(dir).map_err(unlisted)? {
        let name = item.map_err(unlisted)?.file_name();
        if name
            .to_string_lossy()
            .starts_with(restore::record::RECORD_PREFIX)
        {
            return Err(Error::RestoreInconsistent);
        }
    }
    Ok(())
}

/// Refuse beside a safety or work copy. An empty folder is none.
fn check_copies(dir: &Path, marked: bool) -> Result<(), Error> {
    use meep_core::errors::CopyFolder;
    for folder in [CopyFolder::Safety, CopyFolder::Work] {
        let path = dir.join(folder.name());
        let Some(info) = entry(&path)? else { continue };
        if info.is_dir()
            && std::fs::read_dir(path)
                .and_then(|mut entries| entries.next().transpose())
                .map_err(|e| io_failed(&e))?
                .is_none()
        {
            continue;
        }
        if marked {
            return Err(Error::StoreFirstRunUnproven);
        }
        if info.is_dir() {
            return Err(Error::StoreMissingWithCopy { folder });
        }
        return Err(Error::StoreMissing);
    }
    Ok(())
}

enum MarkedSetup {
    Unfinished,
    Confirmed(StoreId, DataKey),
}

/// Called only after first_run_candidate has checked the marker, side files
/// and competing copies. Only positive evidence permits either action.
/// Reuse the verified key so a second keychain read cannot change the result.
fn marked_setup(dir: &Path, key_store: &dyn KeyStore) -> Option<MarkedSetup> {
    if FIRST_RUN_FILES
        .iter()
        .all(|name| matches!(entry(&dir.join(name)), Ok(None)))
    {
        return Some(MarkedSetup::Unfinished);
    }
    let slots = slots::read(dir).ok()?;
    let key = key_store.get(&slots.store_id).ok()??;
    let data_key = slots::open_keychain_slot(&slots, &key).ok()?;
    let store = open_checked(dir, &data_key, &slots.store_id, Store::open_read_only).ok()?;
    let conn = store.conn();
    match setup_flag(conn).ok()? {
        SETUP_CONFIRMED => Some(MarkedSetup::Confirmed(slots.store_id, data_key)),
        // Setup never makes `STAGED_SLOTS`, so a staged file came from elsewhere: nothing is replaced beside it.
        SETUP_UNCONFIRMED
            if pristine(conn) && matches!(entry(&dir.join(slots::STAGED_SLOTS)), Ok(None)) =>
        {
            Some(MarkedSetup::Unfinished)
        }
        _ => None,
    }
}

fn pristine(conn: &rusqlite::Connection) -> bool {
    pages_read(conn)
        && matches!(log_store::verify_store(conn), Ok(1))
        && matches!(sql::query_row(conn, "SELECT kind FROM change_log WHERE seq = 0", [], |r| r.get::<_, String>(0)), Ok(kind) if kind == log_store::STORE_CREATED)
        && matches!(
            sql::query_row(conn, "SELECT count(*) FROM records NOT INDEXED", [], |r| {
                r.get::<_, i64>(0)
            }),
            Ok(0)
        )
}

/// The owner's explicit "start over" for a first-run marker that start-up could not prove was an
/// unfinished first run (XDL8): remove its keychain entry, its slot file, the store and its side files,
/// then the marker. It takes the store's lock, and it refuses unless the marker is there, so
/// it never deletes a store that is not marked as a first run. It goes on only when nothing speaks for a
/// store in use and every question about that got an answer (`check_discard`); otherwise it changes
/// nothing. Only the shell calls it, after the owner confirms. Like `start`, it runs the test-feature guard
/// first (FOUND-07 item 3, D13a): a build with a test-only feature changes nothing outside tests (Codex P1 on
/// #141).
pub fn discard_unfinished_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
    discard_unfinished_first_run_under(
        dir,
        key_store,
        &crate::test_features::BuildProfile::current(),
    )
    .inspect_err(|error| log::last_resort(error.into()))
}

/// `discard_unfinished_first_run` under the lock that the caller already holds, as after a refused start
/// (`RefusedStart`). The folder stays locked, and the next start goes on in it. `try_lock` has run the
/// test-feature guard.
pub fn discard_unfinished_first_run_holding(
    folder: &LockedFolder,
    key_store: &dyn KeyStore,
) -> Result<(), Error> {
    discard_locked(&folder.dir, &folder.lock, key_store)
        .inspect_err(|error| log::last_resort(error.into()))
}

/// `discard_unfinished_first_run` under `profile`: tests inject the build profile, as they do for
/// `test_features::check`, because they cannot unset the test variable in-process.
pub fn discard_unfinished_first_run_under(
    dir: &Path,
    key_store: &dyn KeyStore,
    profile: &crate::test_features::BuildProfile,
) -> Result<(), Error> {
    crate::test_features::check(profile)?;
    // Absolute, as in `try_lock`: a store in a relative folder does not open, so the discard would refuse.
    let dir = std::path::absolute(dir).map_err(|e| io_failed(&e))?;
    match lock::acquire(&dir) {
        LockOutcome::Acquired(lock) => discard_locked(&dir, &lock, key_store),
        LockOutcome::Held | LockOutcome::CannotTell(_) => Err(Error::StoreReadOnly),
    }
}

/// The discard itself, under the store's lock. Everything that can refuse it comes before the first deletion, and
/// so before the keychain entry goes.
fn discard_locked(dir: &Path, _lock: &StoreLock, key_store: &dyn KeyStore) -> Result<(), Error> {
    check_discard(dir, key_store)?;
    remove_first_run_files(dir, key_store)?;
    meep_durable::sync_dir(dir).map_err(|e| io_failed(&e))?;
    crate::shred::failpoint("first.discard.flushed")?;
    remove_durably(dir, &dir.join(CREATING_FILE))?;
    crate::shred::failpoint("first.discard.released")
}

/// Whether the folder may be discarded as an unfinished first run. Every question must be answered with "no": an
/// answer that cannot be had refuses as a "yes" does.
///
/// | Found | Refused with |
/// | --- | --- |
/// | No marker | NotFound |
/// | Something else in the marker's place | StoreFirstRunUnproven |
/// | A restore's folder or record | As a start refuses it |
/// | A log, safety or work copy | StoreFirstRunUnproven |
/// | A staged slot file, or no plain file in the place of one | StoreFirstRunUnproven |
/// | A Diagnostic log, or slots of different times | StoreFirstRunHoldsData |
/// | A record, or history past the creation | StoreFirstRunHoldsData |
/// | No slot file or no key, and more than a setup writes | StoreFirstRunHoldsData |
/// | A store that opens and says that its setup was confirmed, or a value there that Meep does not know | StoreFirstRunUnproven |
/// | A newer store or slot file | StoreTooNew |
/// | Anything that does not read, or a keychain that gives no answer | StoreFirstRunUnproven |
fn check_discard(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
    if !has_marker(dir)? {
        return Err(Error::NotFound);
    }
    if let Some(folder) = restore_folder(dir)? {
        return Err(Error::RestoreLeftoverFolder { folder });
    }
    check_restore_records(dir)?;
    check_archives(dir, true)?;
    check_copies(dir, true)?;
    check_setup_files(dir)?;
    check_store_unused(dir, key_store)
}

/// Setup makes plain files only, never `STAGED_SLOTS`, and has no Diagnostic log: its file is made with the first
/// entry, and only a store that was given out for use (`OpenStore::into_records`) writes one.
fn check_setup_files(dir: &Path) -> Result<(), Error> {
    for name in FIRST_RUN_FILES {
        let found = entry(&dir.join(name))?;
        if found.is_some_and(|file| name == slots::STAGED_SLOTS || !file.is_file()) {
            return Err(Error::StoreFirstRunUnproven);
        }
    }
    let of_diagnostic_log = |name: &str| {
        name.to_ascii_lowercase()
            .starts_with(crate::diagnostic::DIAGNOSTIC_FILE)
    };
    if lists_any(dir, of_diagnostic_log) {
        return Err(Error::StoreFirstRunHoldsData);
    }
    Ok(())
}

/// Refuse unless the store shows, as far as an unfinished setup lets it be read, that it was never used.
///
/// Two gaps do not refuse by themselves, because a setup that is stopped leaves them: there is no slot file yet,
/// or this computer has no key yet for the one there (also after a discard that was stopped, which removes the key
/// first). Without these two, a stopped setup could never be discarded (FIRST-01). But a sync or a restore can also
/// bring the slots back later, and the recovery key needs no key here, so the store must be no larger than a setup
/// makes it (`check_size`). A key that is there but does not fit, or a keychain that gives no answer, is no such
/// gap.
fn check_store_unused(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
    let unproven = |_: Error| Error::StoreFirstRunUnproven;
    let slots = match slots::read(dir) {
        Ok(slots) => slots,
        Err(Error::StoreMissing) => return check_size(dir),
        Err(Error::StoreTooNew) => return Err(Error::StoreTooNew),
        Err(_) => return Err(Error::StoreFirstRunUnproven),
    };
    // Setup makes both slots at one time. Only a store in use gets a new one, after a recovery.
    let mut times = slots.slots.iter().map(|slot| &slot.created_at);
    let first = times.next();
    if times.any(|time| Some(time) != first) {
        return Err(Error::StoreFirstRunHoldsData);
    }
    // Setup folds the log in before it writes the slots, and SQLite silently ignores a damaged one. So a setup
    // stopped right after the owner's match, before its log is folded in, is refused too (FIRST-01).
    if has_pending_log(dir)? {
        return Err(Error::StoreFirstRunUnproven);
    }
    let Some(key) = key_store.get(&slots.store_id).map_err(unproven)? else {
        return check_size(dir);
    };
    let data_key = slots::open_keychain_slot(&slots, &key).map_err(unproven)?;
    match open_checked(dir, &data_key, &slots.store_id, Store::open_read_only) {
        Ok(store) => check_never_used(store.conn()),
        Err(Refusal::Failed(Error::StoreTooNew)) => Err(Error::StoreTooNew),
        Err(_) => Err(Error::StoreFirstRunUnproven),
    }
}

/// Whether the database's log holds anything.
fn has_pending_log(dir: &Path) -> Result<bool, Error> {
    Ok(file_size(&dir.join(store::STORE_WAL_FILE))? != 0)
}

/// Refuse a store that Meep cannot look into when its database or its log is larger than a setup makes it. Each has
/// its own limit: a stop while the log is folded in leaves both at theirs. A store in use that is still as small
/// passes, and so does a confirmed setup: that its key has matched stands only inside the encrypted database
/// (known-issues, FIRST-01).
fn check_size(dir: &Path) -> Result<(), Error> {
    let database = file_size(&dir.join(STORE_FILE))?;
    let log = file_size(&dir.join(store::STORE_WAL_FILE))?;
    if database > store::NEW_STORE_BYTES || log > store::NEW_STORE_WAL_BYTES {
        return Err(Error::StoreFirstRunHoldsData);
    }
    Ok(())
}

/// The size of a file, 0 when there is none.
fn file_size(path: &Path) -> Result<u64, Error> {
    Ok(entry(path)?.map_or(0, |file| file.len()))
}

/// What a store shows only once it has been used. Each question stops at the first row it finds.
const HAS_RECORD: &str = "SELECT EXISTS (SELECT 1 FROM records NOT INDEXED)";
/// An entry after the creation, or a first entry that is another one.
const HAS_OTHER_ENTRY: &str =
    "SELECT EXISTS (SELECT 1 FROM change_log WHERE seq > 0 OR kind <> 'store_created')";
const HISTORY_ENDS_LATER: &str = "SELECT EXISTS (SELECT 1 FROM change_log_head WHERE seq > 0)";

/// One of the questions above, asked of an open store.
type Question = fn(&rusqlite::Connection) -> rusqlite::Result<bool>;

fn has_record(conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    sql::query_row(conn, HAS_RECORD, [], |row| row.get(0))
}

fn has_other_entry(conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    sql::query_row(conn, HAS_OTHER_ENTRY, [], |row| row.get(0))
}

fn history_ends_later(conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    sql::query_row(conn, HISTORY_ENDS_LATER, [], |row| row.get(0))
}

/// Every question answered with "no", in a store that reads as an unconfirmed setup leaves it: its flag, its pages
/// and its one entry. A confirmed setup can be just as empty, and its marker can still be there.
fn check_never_used(conn: &rusqlite::Connection) -> Result<(), Error> {
    let questions: [Question; 3] = [has_record, has_other_entry, history_ends_later];
    for ask in questions {
        match ask(conn) {
            Ok(false) => {}
            Ok(true) => return Err(Error::StoreFirstRunHoldsData),
            Err(_) => return Err(Error::StoreFirstRunUnproven),
        }
    }
    if !matches!(setup_flag(conn), Ok(SETUP_UNCONFIRMED)) || !pristine(conn) {
        return Err(Error::StoreFirstRunUnproven);
    }
    Ok(())
}

fn check_archives(dir: &Path, marked: bool) -> Result<(), Error> {
    use crate::wal::archive::{self, Evidence};
    match archive::evidence(dir) {
        Ok(Evidence::None) => Ok(()),
        _ if marked => Err(Error::StoreFirstRunUnproven),
        Ok(Evidence::Pair) => Err(Error::StoreMissingWithCopy {
            folder: meep_core::errors::CopyFolder::Wal,
        }),
        _ => Err(Error::StoreMissing),
    }
}

/// Remove only the unfinished files and keychain entry. The caller owns the marker. The discard and a start's own
/// clean-up share these steps, and so their failpoints.
fn remove_first_run_files(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
    // The keychain entry is named by the store id, which only the slot file holds in the clear.
    if let Ok(found) = slots::read(dir) {
        key_store.delete(&found.store_id)?;
    }
    crate::shred::failpoint("first.discard.entry")?;
    remove_setup_files(dir)
}

/// Remove the files of a setup, for the discard, a start's own clean-up and `undo`. Stops at the first failure.
///
/// The slot file goes before the database, flushed by itself. A power cut can bring the keychain entry back, and
/// slots that a key here opens, with no database beside them, are refused by every start and every discard.
fn remove_setup_files(dir: &Path) -> Result<(), Error> {
    remove_durably(dir, &dir.join(slots::SLOTS_FILE))?;
    crate::shred::failpoint("first.discard.slots")?;
    for name in FIRST_RUN_FILES {
        remove_if_present(&dir.join(name))?;
        crate::shred::failpoint("first.discard.file")?;
    }
    Ok(())
}

/// Every later run.
fn open(
    dir: &Path,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
    clock: &dyn Clock,
    lock: &StoreLock,
) -> Result<Ready, Refusal> {
    let slots = slots::read(dir).map_err(Refusal::Failed)?;
    let store_id = slots.store_id;
    let keychain_reachable = match keychain_data_key(&slots, key_store)? {
        FromKeychain::Found(data_key) => {
            let open = checked_open(dir, &data_key, &store_id, lock)?;
            return Ok(Ready::Opened(open));
        }
        FromKeychain::Missing => true,
        FromKeychain::Unreachable => false,
    };
    let recovery_key = match recovery {
        Recovery::NotGiven | Recovery::Lost if !keychain_reachable => {
            return Err(Refusal::KeychainUnreachable);
        }
        Recovery::NotGiven => return Err(Refusal::NeedsRecoveryKey),
        Recovery::Lost => return Err(Refusal::LostBothKeys),
        Recovery::Key(key) => key,
    };
    let data_key = match slots::unwrap_with_recovery(dir, recovery_key) {
        Ok(key) => key,
        Err(Error::StoreKeyRejected) => return Err(Refusal::WrongKey),
        Err(e) => return Err(Refusal::Failed(e)),
    };
    let open = checked_open(dir, &data_key, &store_id, lock)?;
    // D78-A: a store that failed the check is left as it was, key slots included (FR-029 takes
    // precedence over FR-004), so no fresh key is stored and the owner is asked again next time.
    // A keychain that cannot be reached is left alone too: nothing is written to it (D167 C2 b).
    if open.health != Health::Sound || !keychain_reachable {
        return Ok(Ready::Recovered {
            store: open,
            keychain_key_stored: false,
        });
    }
    // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
    // already open; if this fails the owner keeps working and is asked again next time. The key
    // is stored first and the slot rewrapped only after that, so a keychain that cannot take the
    // key leaves the slot as it was, and a key it already holds still opens the store (D27-A).
    // If the key is stored but the slot cannot be rewrapped, the stored key has replaced any
    // earlier one and opens no slot, so the next start asks for the recovery key, which still
    // opens the store; nothing is lost (`recovery_keeps_slot.rs`).
    let fresh = KeychainKey::from_bytes(rand::random());
    let keychain_key_stored = key_store
        .set(&store_id, &fresh)
        .and_then(|()| {
            slots::replace(
                dir,
                &data_key,
                Method::Keychain,
                fresh.expose(),
                None,
                clock,
            )
        })
        .is_ok();
    Ok(Ready::Recovered {
        store: open,
        keychain_key_stored,
    })
}

/// The start-up check runs on a read-only connection before anything can write to the store (T079,
/// FR-029, owner decision D76-B). A store that passes is opened again read-write, and only then may
/// a checkpoint run (D71-A). One that does not is closed and opened again from a private copy, so its
/// files are left as they were (`open_damaged`).
fn checked_open(
    dir: &Path,
    data_key: &DataKey,
    store_id: &StoreId,
    lock: &StoreLock,
) -> Result<ReadyStore, Refusal> {
    let mut store = open_checked(dir, data_key, store_id, Store::open_read_only)?;
    let health = health(&mut store);
    drop(store);
    if health != Health::Sound {
        return open_damaged(dir, data_key, store_id, lock, health);
    }

    #[cfg(test)]
    lock_test::observe(lock_test::Point::Inspect);
    let copy = crate::wal::archive::keep_if_needed(dir, lock).map_err(|e| {
        Refusal::Failed(Error::WalCopyFailed {
            cause: Cause::Io(e.kind()),
        })
    })?;
    // An old reminder is advisory. This start's own verified copy must still be present.
    #[cfg(test)]
    lock_test::observe(lock_test::Point::Reminders);
    let pending = crate::wal::archive::pending(dir);
    let (kept, skipped) = (pending.paths, pending.skipped);
    if let Some(ref path) = copy
        && !kept.contains(path)
    {
        return Err(Refusal::Failed(Error::WalCopyFailed { cause: Cause::None }));
    }
    let _ = meep_core::failpoint!("wal.before_open");
    let store = open_checked(dir, data_key, store_id, Store::open)?;
    let _ = meep_core::failpoint!("wal.after_open");
    if copy.is_some() {
        // A busy reader can defer this. The pair is already retained.
        let _ = crate::shred::checkpoint(store.conn());
    }
    let mut open = ReadyStore::new(store, dir, data_key).map_err(Refusal::Failed)?;
    open.wal_copies = kept;
    open.wal_reminder_skipped = skipped;
    Ok(open)
}

/// T104 (owner, 2026-12-31), FR-028, FR-045: a store whose check found damage is read from a private copy from
/// here on. Every record is read there once; a store of which none can be read is refused.
///
/// When the drive returns an error for part of the originals there is no whole copy to go on from (DMG-02;
/// owner, 2027-01-01: "Open original, view only"). The store
/// then opens read-only on the original, as every damaged store did before there was a copy, so that the
/// records that still read can be seen. Nothing is written to it (FR-029).
fn open_damaged(
    dir: &Path,
    data_key: &DataKey,
    store_id: &StoreId,
    lock: &StoreLock,
    health: Health,
) -> Result<ReadyStore, Refusal> {
    let damage = Damage::read(dir, data_key, lock)?;
    let open = |folder: &Path| open_checked(folder, data_key, store_id, Store::open_read_only);
    let store = match &damage {
        Some(damage) => damage.open(open)?,
        None => open(dir)?,
    };
    let _ = meep_core::failpoint!("damaged.opened");
    let mut open = ReadyStore::new(store, dir, data_key).map_err(Refusal::Failed)?;
    open.damage = damage.map(Box::new);
    open.health = health;
    Ok(open)
}

/// Open the database with the key the slot gave, through `opener`, then check it is the store the
/// slot file belongs to and that this Meep can read its format.
fn open_checked(
    dir: &Path,
    data_key: &DataKey,
    store_id: &StoreId,
    opener: fn(&Path, &DbKey) -> Result<Store, Error>,
) -> Result<Store, Refusal> {
    let db_key = data_key.db_key().map_err(Refusal::Failed)?;
    #[cfg(test)]
    lock_test::observe(lock_test::Point::Open);
    let store = opener(dir, &db_key).map_err(|e| match e {
        // The slot opened, so the key is right for the slot file: this database is not its store.
        Error::StoreKeyRejected => Refusal::Failed(Error::StoreOpenFailed { cause: Cause::None }),
        other => Refusal::Failed(other),
    })?;
    let header = store.header().map_err(Refusal::Failed)?;
    if header.format_version > store::NEWEST_FORMAT_VERSION {
        return Err(Refusal::Failed(Error::StoreTooNew));
    }
    if header.store_id != *store_id {
        return Err(Refusal::Failed(Error::StoreOpenFailed {
            cause: Cause::None,
        }));
    }
    #[cfg(test)]
    lock_test::observe(lock_test::Point::HeaderChecked);
    Ok(store)
}

/// SQLite's checks first, so unreadable data is never reported as a broken history (FR-033), then
/// the history chain (FR-013). Any query that fails counts as unreadable data.
fn health(store: &mut Store) -> Health {
    let conn = store.conn_mut();
    if !pages_read(conn) {
        return Health::Unreadable;
    }
    match log_store::verify_store(conn) {
        Ok(_) => records_health(conn),
        Err(Error::ChainBroken { first_seq }) => Health::HistoryBroken { first_seq },
        Err(_) => Health::Unreadable,
    }
}

/// Only after the pages and the history have both passed: the records the history says should
/// exist must have rows (#173). The same rule judges the view of a damaged store.
fn records_health(conn: &rusqlite::Connection) -> Health {
    match missing_records::missing_records(conn) {
        Ok(None) => Health::Sound,
        Ok(Some(count)) => Health::RecordsMissing { count: count.get() },
        Err(Error::ChainBroken { first_seq }) => Health::HistoryBroken { first_seq },
        Err(_) => Health::Unreadable,
    }
}

/// `cipher_integrity_check` names every page whose authentication fails and is silent on a sound
/// store (research.md, T028); `quick_check` reports `ok` when the structure holds.
fn pages_read(conn: &rusqlite::Connection) -> bool {
    let text = |r: &rusqlite::Row<'_>| r.get::<_, String>(0);
    let cipher = sql::query_rows(conn, "PRAGMA cipher_integrity_check", [], text);
    let quick = sql::query_rows(conn, "PRAGMA quick_check", [], text);
    matches!(cipher, Ok(rows) if rows.is_empty()) && matches!(quick, Ok(rows) if rows == ["ok"])
}

fn make_dir(dir: &Path) -> Result<(), Error> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir).map_err(|e| io_failed(&e))
}

/// Create the first-run marker, durably: its name is flushed into the folder before anything else
/// is made, so a power loss cannot keep a new store and lose the marker (WDP-7c Revision 3, N1).
fn write_marker(path: &Path) -> Result<(), Error> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| io_failed(&e))?;
    file.sync_all().map_err(|e| io_failed(&e))?;
    match path.parent() {
        Some(dir) => meep_durable::sync_dir(dir).map_err(|e| io_failed(&e)),
        None => Ok(()),
    }
}

/// Remove `path` and make the removal durable before returning, on every platform (WDP-7c
/// Revision 3, N1: this was POSIX-only, and Windows skipped the flush).
fn remove_durably(dir: &Path, path: &Path) -> Result<(), Error> {
    meep_durable::remove_durably(dir, path).map_err(|e| io_failed(&e))
}

fn remove_if_present(path: &Path) -> Result<(), Error> {
    meep_durable::remove_if_present(path).map_err(|e| io_failed(&e))
}

/// Whether the database's log or shared-memory file is present in `dir`.
fn has_side_file(dir: &Path) -> Result<bool, Error> {
    Ok(exists(&dir.join("store.db-wal"))? || exists(&dir.join("store.db-shm"))?)
}

fn exists(path: &Path) -> Result<bool, Error> {
    path.try_exists().map_err(|e| io_failed(&e))
}

fn io_failed(e: &std::io::Error) -> Error {
    Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// What the keychain gave for a store's data key.
pub(crate) enum FromKeychain {
    Found(DataKey),
    /// No entry, an entry that is not a key, or a key that does not open the slot (FR-004): the
    /// recovery key is asked for.
    Missing,
    /// The keychain could not be read, so nothing is known about its entry (D167 C2 b).
    Unreachable,
}

/// The data key in the slot file `slots`, through the keychain. The keychain is read once, and its one
/// answer decides: a second read could fail where the first did not, and would then refuse a start that
/// the first answer, or the recovery key, was enough for.
pub(crate) fn keychain_data_key(
    slots: &slots::Slots,
    key_store: &dyn KeyStore,
) -> Result<FromKeychain, Refusal> {
    let keychain_key = match key_store.get(&slots.store_id) {
        Ok(Some(key)) => key,
        // An entry that is not a key counts as lost, as one that does not open the slot does (FR-004).
        Ok(None) | Err(Error::StoreKeyRejected) => return Ok(FromKeychain::Missing),
        Err(_) => return Ok(FromKeychain::Unreachable),
    };
    match slots::open_keychain_slot(slots, &keychain_key) {
        Ok(data_key) => Ok(FromKeychain::Found(data_key)),
        Err(Error::StoreKeyRejected) => Ok(FromKeychain::Missing),
        Err(e) => Err(Refusal::Failed(e)),
    }
}
