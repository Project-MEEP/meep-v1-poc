//! Start-up (spec 002 T051; FR-001, FR-002, FR-003, FR-004, R5, PLAN-14, PLAN-15, FOUND-12, D25).
//! One call takes the one-running-copy lock, then creates the store on first run or opens it on
//! every later run. A first run makes a random data key, a random keychain wrapping key and a
//! recovery key; the store is encrypted with the database key derived from the data key, the
//! data key is wrapped once per unlock method in `store.keys`, the keychain wrapping key goes to
//! the `KeyStore`, and the recovery key is returned once, to be shown and dropped (FR-002). A
//! later run opens silently through the keychain slot (FR-003). When the keychain has no key, or
//! its key does not open the slot, the recovery key opens the store and a fresh keychain key is
//! put back (FR-004). With neither key the store stays closed; there is no other way in (FR-004).
//! A store or slot file made by a newer Meep is refused and left unchanged (D24).
//!
//! A first run writes `store.creating` before it makes anything and removes it, durably, before it
//! returns the recovery key. A start that finds the file knows a first run stopped before the
//! owner saw the recovery key, so it removes what that run made, keychain entry included, and
//! starts again (owner decision D26). Nothing here logs, prints or formats text; owner messages
//! are message IDs (PLAN-26).
//!
//! After clearing any stale private copy under the lock, every start routes what an
//! interrupted restore may have left (`restore::at_start`; WDP-7c Revision 5 section 3): a record
//! or restore folder it cannot account for refuses the start and changes nothing, and while any
//! restore artefact is in the folder no new store is made (N2).
//!
//! Every later run checks the store before handing it over (T079, FR-034, FOUND-04): SQLite's page
//! and structure checks, then the history chain (`verify`, FR-013). A store that passes both opens
//! read-write. One whose history does not verify, or whose data cannot be read, opens read-only
//! with the matching warning (T080, FR-033, owner decision D72-A); the rescue backup of User
//! Story 5 is offered there later. Nothing is left to clear after a hard stop: the lock is the
//! operating system's and goes with the process (FR-034).

use crate::keychain::{KeyStore, KeychainKey};
use crate::keys::{DataKey, Subkey};
use crate::lock::{self, LockOutcome, StoreLock};
use crate::log_store;
use crate::records::{Access, Records};
use crate::recovery::RecoveryKey;
use crate::restore::{
    self,
    at_start::{KeptCopy, Proceed},
    fs::StdFs,
};
use crate::slots::{self, Method};
use crate::sql;
use crate::store::{self, DbKey, Store};
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error};
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Present only while a first run is being made (owner decision D26).
pub const CREATING_FILE: &str = "store.creating";

/// The store's database file (data-model.md file names).
const STORE_FILE: &str = "store.db";

/// What a first run makes, removed again when that run did not finish.
const MADE_BY_A_FIRST_RUN: [&str; 4] = [
    STORE_FILE,
    "store.db-wal",
    "store.db-shm",
    slots::SLOTS_FILE,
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
    store: Store,
    record_wrap: Subkey,
    dir: PathBuf,
    db_key: DbKey,
    lock: StoreLock,
    health: Health,
    /// What the restore's part of this start did, if the owner is to be told (7c2b3).
    restore: Option<RestoreOutcome>,
    /// The call that opened this store tells the owner how its restore ended, so `warnings` does not.
    restore_told: bool,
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
}

impl OpenStore {
    fn new(
        store: Store,
        dir: &Path,
        data_key: &DataKey,
        lock: StoreLock,
    ) -> Result<OpenStore, Error> {
        Ok(OpenStore {
            store,
            record_wrap: data_key.record_wrap_subkey()?,
            dir: dir.to_path_buf(),
            db_key: data_key.db_key()?,
            lock,
            health: Health::Sound,
            restore: None,
            restore_told: false,
        })
    }

    /// Whether a restore past its commit point is still to be finished, so this store is read-only
    /// until the next start finishes it (Z5, W2; DL34 (ii)).
    pub fn restore_finish_pending(&self) -> bool {
        self.restore == Some(RestoreOutcome::FinishPending)
    }

    /// The call that opened this store tells the owner how its own restore ended, so the store shows no
    /// start-up message about it as well.
    pub(crate) fn restore_told(self) -> OpenStore {
        OpenStore {
            restore_told: true,
            ..self
        }
    }

    /// Record what the restore's part of this start did.
    fn with_restore(mut self, proceed: Proceed) -> OpenStore {
        self.restore = match proceed {
            Proceed::RolledBack { .. } => Some(RestoreOutcome::RolledBack),
            Proceed::RolledForward { copy, .. } => Some(RestoreOutcome::RolledForward(copy)),
            Proceed::FinishPending => Some(RestoreOutcome::FinishPending),
            Proceed::Normally | Proceed::BesideRecord | Proceed::BesideStrayFolder(_) => None,
        };
        self
    }

    /// The owner's warnings from the start-up check, empty for a sound store (T080, FR-033). A
    /// history that does not verify names its first broken entry and says the store is read-only;
    /// unreadable data has its own message, which says so itself (D72-A, PLAN-26).
    pub fn warnings(&self) -> Vec<OwnerMessage> {
        let restore = self.restore.as_ref().filter(|_| !self.restore_told);
        let mut out: Vec<OwnerMessage> = restore.map(RestoreOutcome::message).into_iter().collect();
        out.extend(self.health_warnings());
        out
    }

    fn health_warnings(&self) -> Vec<OwnerMessage> {
        let message = |id| OwnerMessage {
            id,
            args: Vec::new(),
        };
        match self.health {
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
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The record store over this store (T062). It keeps the lock for as long as it lives. A store
    /// that did not pass the start-up check is read-only: every change is refused with
    /// `StoreReadOnly` (D72-A).
    pub fn into_records(self, clock: Arc<dyn Clock>) -> Result<Records, Error> {
        let access = match self.health {
            // Z5: a restore with a step left opens read-only until the next start finishes it.
            Health::Sound if self.restore_finish_pending() => Access::ReadOnly,
            Health::Sound => Access::ReadWrite,
            Health::HistoryBroken { .. } | Health::Unreadable => Access::ReadOnly,
        };
        let damaged = self.health != Health::Sound;
        Records::with_lock(self.store, self.record_wrap, clock, access, Some(self.lock)).map(
            |records| {
                records
                    .with_snapshot_source(&self.dir, self.db_key)
                    .with_failed_check(damaged)
            },
        )
    }
}

/// How the store was opened.
pub enum Started {
    /// First run: a new store. The recovery key is returned this one time, to be shown to the
    /// owner and dropped; Meep keeps it nowhere (FR-002).
    Created {
        open: OpenStore,
        recovery_key: RecoveryKey,
    },
    /// Opened with the key kept on this computer, with no typing (FR-003).
    Opened(OpenStore),
    /// Opened with the recovery key. `keychain_key_stored` says whether a fresh key was put back
    /// on this computer, so the next start needs no typing (FR-004).
    Recovered {
        open: OpenStore,
        keychain_key_stored: bool,
    },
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
/// decision D37-A). It reads `store.keys` only, takes no lock and changes nothing. Showing the
/// prompt is the shell's.
pub fn recovery_prompt(dir: &Path, lead: Vec<OwnerMessage>) -> Result<Vec<OwnerMessage>, Refusal> {
    let ids = slots::recovery_key_ids(dir).map_err(Refusal::Failed)?;
    let mut messages = lead;
    messages.extend(ids.iter().map(|id| OwnerMessage {
        id: MessageId::RecoveryKeyId,
        args: vec![("key_id", id.to_string())],
    }));
    Ok(messages)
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
        self.lock._guards = Some(guards);
        self
    }

    pub(crate) fn into_parts(self) -> (PathBuf, StoreLock) {
        (self.dir, self.lock)
    }
}

impl fmt::Debug for LockedFolder {
    /// Without the folder: its path can hold a user's name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LockedFolder(..)")
    }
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
/// needs, and goes on with `start_holding`.
pub fn start(
    dir: &Path,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
    clock: &dyn Clock,
) -> Result<Started, Refusal> {
    match try_lock(dir)? {
        FolderOutcome::Locked(folder) => start_holding(folder, key_store, recovery, clock),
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
    // Absolute, so that the locked folder stays the same one if the working folder changes.
    let dir = std::path::absolute(dir).map_err(|e| Refusal::Failed(io_failed(&e)))?;
    make_dir(&dir).map_err(Refusal::Failed)?;
    Ok(match lock::acquire(&dir) {
        LockOutcome::Acquired(lock) => FolderOutcome::Locked(LockedFolder { dir, lock }),
        LockOutcome::Held => FolderOutcome::Held,
        LockOutcome::CannotTell(cause) => FolderOutcome::CannotTell(cause),
    })
}

/// The rest of a start, in the folder that `try_lock` locked.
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
) -> Result<Started, Refusal> {
    let LockedFolder { dir, lock } = folder;
    let dir = dir.as_path();
    // First of all: a private copy that an earlier check of a damaged store left behind.
    crate::damaged::at_start(dir, &lock).map_err(Refusal::Failed)?;
    // WDP-7c Revision 5 section 3: what a restore left is routed first, before the first-run marker
    // and the store files are looked at; a refusal there has changed nothing.
    // The key path (Y2 to Y4) takes the recovery key the owner typed, if any; a wrong one is refused as
    // any wrong recovery key is, and changes nothing (M10).
    let proceed = restore::at_start::at_start_with(&StdFs, dir, key_store, recovery).map_err(
        |e| match e {
            Error::StoreKeyRejected => Refusal::WrongKey,
            other => Refusal::Failed(other),
        },
    )?;
    if exists(&dir.join(CREATING_FILE)).map_err(Refusal::Failed)? {
        clean_up_first_run(dir, key_store).map_err(Refusal::Failed)?;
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
        (false, false) => create(dir, key_store, clock, lock),
        (true, true) => open(dir, key_store, recovery, clock, lock).map(|started| match started {
            Started::Opened(open) => Started::Opened(open.with_restore(proceed)),
            Started::Recovered {
                open,
                keychain_key_stored,
            } => Started::Recovered {
                open: open.with_restore(proceed),
                keychain_key_stored,
            },
            created @ Started::Created { .. } => created,
        }),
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
pub(crate) fn reopen(
    dir: &Path,
    key_store: &dyn KeyStore,
    clock: &dyn Clock,
    lock: StoreLock,
) -> Result<OpenStore, Refusal> {
    let proceed = restore::at_start::at_start(&StdFs, dir, key_store).map_err(Refusal::Failed)?;
    match open(dir, key_store, Recovery::NotGiven, clock, lock)? {
        Started::Opened(open) => Ok(open.with_restore(proceed)),
        Started::Created { .. } | Started::Recovered { .. } => {
            Err(Refusal::Failed(Error::RestoreInconsistent))
        }
    }
}

/// First run. Every key is random; nothing is shown or kept but the recovery key returned.
fn create(
    dir: &Path,
    key_store: &dyn KeyStore,
    clock: &dyn Clock,
    lock: StoreLock,
) -> Result<Started, Refusal> {
    let marker = dir.join(CREATING_FILE);
    write_marker(&marker).map_err(Refusal::Failed)?;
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
    )
    .and_then(|store| {
        // The marker goes, durably, before the recovery key is returned; until then a later start
        // treats this run as unfinished (D26).
        remove_durably(dir, &marker).map(|()| store)
    });
    match made.and_then(|store| OpenStore::new(store, dir, &data_key, lock)) {
        Ok(open) => Ok(Started::Created { open, recovery_key }),
        Err(e) => {
            undo(dir, key_store, entry.as_ref());
            Err(Refusal::Failed(e))
        }
    }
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
    let store_id = store.header()?.store_id;
    slots::create(dir, &store_id, data_key, keychain_key, recovery_key, clock)?;
    *entry = Some(store_id);
    key_store.set(&store_id, keychain_key)?;
    Ok(store)
}

/// Remove what a failed first run made. The marker stays when anything could not be removed, so
/// the next start tries again.
fn undo(dir: &Path, key_store: &dyn KeyStore, entry: Option<&StoreId>) {
    let mut removed = true;
    if let Some(store_id) = entry {
        removed &= key_store.delete(store_id).is_ok();
    }
    for name in MADE_BY_A_FIRST_RUN {
        removed &= remove_if_present(&dir.join(name)).is_ok();
    }
    if removed {
        let _ = remove_if_present(&dir.join(CREATING_FILE));
    }
}

/// A first run stopped before the owner saw the recovery key: remove what it made (D26), but only
/// a store PROVEN to be that unfinished first run (`proven_first_run`). Anything less, for example
/// a marker copied or synced back beside a live store, is `StoreFirstRunUnproven`, and nothing is
/// opened or deleted (no-data-loss review XDL8). The owner may then discard it explicitly
/// (`discard_unfinished_first_run`).
fn clean_up_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
    if !proven_first_run(dir, key_store) {
        return Err(Error::StoreFirstRunUnproven);
    }
    remove_first_run(dir, key_store)
}

/// Whether the store beside a first-run marker is provably an unfinished first run, with nothing an
/// owner could have saved: either nothing was made yet (no store file, no slot file and no side
/// files), or this computer's keychain key opens it, read-only, and it holds no records and no log
/// entry past its first. Any doubt (no key here, a slot file or store that does not read, records,
/// history) is "not proven", because deleting is the one thing that cannot be undone.
fn proven_first_run(dir: &Path, key_store: &dyn KeyStore) -> bool {
    let present = |name: &str| dir.join(name).try_exists().unwrap_or(true);
    if MADE_BY_A_FIRST_RUN.iter().all(|name| !present(name)) {
        return true;
    }
    let Ok(Some(data_key)) = slots::unwrap_with_keychain(dir, key_store) else {
        return false;
    };
    let Ok(db_key) = data_key.db_key() else {
        return false;
    };
    let Ok(store) = Store::open_read_only(dir, &db_key) else {
        return false;
    };
    let records = sql::query_row(store.conn(), "SELECT count(*) FROM records", [], |r| {
        r.get::<_, i64>(0)
    });
    let head = log_store::head(store.conn()).map(|h| h.map(|h| h.seq));
    // Every saved record also adds a log entry, so "no records" alone is backed by "no history".
    let no_records = matches!(records, Ok(0));
    let at_first_entry = matches!(head, Ok(None | Some(0)));
    no_records && at_first_entry
}

/// The owner's explicit "start over" for a first-run marker that start-up could not prove was an
/// unfinished first run (XDL8): remove the store, its side files, its slot file and its keychain
/// entry, then the marker. It takes the store's lock, and it refuses unless the marker is there, so
/// it never deletes a store that is not marked as a first run. Only the shell calls it, after the
/// owner confirms. Like `start`, it runs the test-feature guard first (FOUND-07 item 3, D13a): a
/// build with a test-only feature changes nothing outside tests (Codex P1 on #141).
pub fn discard_unfinished_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
    discard_unfinished_first_run_under(
        dir,
        key_store,
        &crate::test_features::BuildProfile::current(),
    )
}

/// `discard_unfinished_first_run` under `profile`: tests inject the build profile, as they do for
/// `test_features::check`, because they cannot unset the test variable in-process.
pub fn discard_unfinished_first_run_under(
    dir: &Path,
    key_store: &dyn KeyStore,
    profile: &crate::test_features::BuildProfile,
) -> Result<(), Error> {
    crate::test_features::check(profile)?;
    let _lock = match lock::acquire(dir) {
        LockOutcome::Acquired(lock) => lock,
        LockOutcome::Held | LockOutcome::CannotTell(_) => return Err(Error::StoreReadOnly),
    };
    if !exists(&dir.join(CREATING_FILE))? {
        return Err(Error::NotFound);
    }
    remove_first_run(dir, key_store)
}

/// Remove what a first run made, keychain entry included, then the marker (D26).
fn remove_first_run(dir: &Path, key_store: &dyn KeyStore) -> Result<(), Error> {
    // The keychain entry is named by the store id, which only the slot file holds in the clear.
    if let Ok(found) = slots::read(dir) {
        key_store.delete(&found.store_id)?;
    }
    for name in MADE_BY_A_FIRST_RUN {
        remove_if_present(&dir.join(name))?;
    }
    remove_durably(dir, &dir.join(CREATING_FILE))
}

/// Every later run.
fn open(
    dir: &Path,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
    clock: &dyn Clock,
    lock: StoreLock,
) -> Result<Started, Refusal> {
    let slots = slots::read(dir).map_err(Refusal::Failed)?;
    let store_id = slots.store_id;
    let keychain_reachable = match keychain_data_key(&slots, key_store)? {
        FromKeychain::Found(data_key) => {
            let open = checked_open(dir, &data_key, &store_id, lock)?;
            return Ok(Started::Opened(open));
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
        return Ok(Started::Recovered {
            open,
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
    Ok(Started::Recovered {
        open,
        keychain_key_stored,
    })
}

/// The start-up check runs on a read-only connection before anything can write to the store (T079,
/// FR-029, owner decision D76-B). A store that passes is opened again read-write, and only then may
/// a checkpoint run (D71-A); one that does not stays on the read-only connection, so its files are
/// left as they were.
fn checked_open(
    dir: &Path,
    data_key: &DataKey,
    store_id: &StoreId,
    lock: StoreLock,
) -> Result<OpenStore, Refusal> {
    let mut store = open_checked(dir, data_key, store_id, Store::open_read_only)?;
    let health = health(&mut store);
    if health == Health::Sound {
        drop(store);
        store = open_checked(dir, data_key, store_id, Store::open)?;
    }
    let mut open = OpenStore::new(store, dir, data_key, lock).map_err(Refusal::Failed)?;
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
    let store = opener(dir, &db_key).map_err(|e| match e {
        // The slot opened, so the key is right for the slot file: this database is not its store.
        Error::StoreKeyRejected => Refusal::Failed(Error::StoreOpenFailed { cause: Cause::None }),
        other => Refusal::Failed(other),
    })?;
    let header = store.header().map_err(Refusal::Failed)?;
    if header.format_version > store::FORMAT_VERSION {
        return Err(Refusal::Failed(Error::StoreTooNew));
    }
    if header.store_id != *store_id {
        return Err(Refusal::Failed(Error::StoreOpenFailed {
            cause: Cause::None,
        }));
    }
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
        Ok(_) => Health::Sound,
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
