//! The one owner of the store in a running Meep (spec 002 T161; FR-002, FR-024, SEC-08). The launch and every
//! page share one `StoreHolder` and only ask it: show the key, confirm it, try again, discard, close. One
//! request acts at a time; the others wait for it and then meet the state it left.
//!
//! **Every call can wait for the disk**, its own or that of the step before it; only `ask_to_close` and
//! `close_asked` never do. So a page calls the others in `tokio::task::spawn_blocking`: on a thread of the
//! server, a slow disk would hold up the other pages and the server's time limits.
//!
//! **The folder stays locked** from `start` to `close`, whatever happens in between. The holder keeps a share of
//! the lock for itself and gives each start another one, so a start, a setup or a store that fails takes only
//! its own share with it. The next try goes on in the same folder.
//!
//! **A panic in the middle of a step.** In a release build it ends the program, and the operating system
//! releases the lock. Where a panic unwinds, in a debug build or a test, the state's lock is poisoned and is not
//! entered again (ERR-01): every step is refused, `stage` says that the store failed, and the folder stays
//! locked until the last owner of the holder lets it go. Such a holder cannot be closed in order: `close` gives
//! `None`.

use crate::keychain::KeyStore;
use crate::lock::StoreLock;
use crate::records::Records;
use crate::recovery::RecoveryKey;
use crate::startup::{
    self, ConfirmationError, FirstRun, LockedFolder, Offered, OpenStore, Recovery, Refusal, Started,
};
use meep_core::clock::Clock;
use meep_core::errors::{Cause, Error};
use meep_core::ids::StoreId;
use meep_core::messages::OwnerMessage;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Where the store stands, for a page that has to choose what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// No store is open, and this is why.
    Refused(Refusal),
    /// The recovery key is still to be typed back. `key_shown`: it was lent already (`show_key`), so it is never
    /// shown again.
    Setup { key_shown: bool },
    /// The records are open and take changes.
    Open,
    /// The records are open to look at only, and `notices` says why (`Offered::ViewOnly`).
    ViewOnly,
    /// The store is damaged, and the rescue backup is the only action (FR-028, `Offered::RescueBackup`).
    Damaged,
    /// Closed, or about to close: nothing is begun any more.
    Closed,
}

/// Why an unfinished setup was not discarded.
#[derive(Debug, PartialEq, Eq)]
pub enum DiscardError {
    /// No start was refused because of a setup that it could not prove unfinished (`StoreFirstRunUnproven`).
    /// After any other refusal the folder may hold a confirmed store, which `retry` can still open.
    NotRefused,
    /// The owner has typed this setup's key back, so the setup is theirs to keep, whatever a later start says of it.
    Confirmed,
    /// The discard refused or failed, as `startup::discard_unfinished_first_run_holding` says.
    Failed(Error),
}

enum State {
    Refused {
        refusal: Refusal,
        /// The store whose setup the owner has confirmed while this holder had it, and which did not open then.
        /// A setup made again has another ID, so this never speaks for that one.
        confirmed: Option<StoreId>,
    },
    Setup(Box<FirstRun>),
    Open {
        records: Box<Records>,
        view_only: bool,
        notices: Vec<OwnerMessage>,
    },
    /// Not yet records: only the opened store itself can still become the session that a rescue backup is made
    /// from (`OpenStore::into_damaged_session`).
    Damaged {
        open: Box<OpenStore>,
        notices: Vec<OwnerMessage>,
    },
    Closed,
}

impl State {
    fn refused(refusal: Refusal) -> State {
        let confirmed = None;
        State::Refused { refusal, confirmed }
    }

    /// The same, and if it is refused, the store of `earlier` stays the confirmed one.
    fn remembering(self, earlier: Option<StoreId>) -> State {
        match self {
            State::Refused { refusal, .. } => State::Refused {
                refusal,
                confirmed: earlier,
            },
            other => other,
        }
    }

    fn stage(&self) -> Stage {
        match self {
            State::Refused { refusal, .. } => Stage::Refused(refusal.clone()),
            State::Setup(setup) => Stage::Setup {
                key_shown: setup.key_was_shown(),
            },
            State::Open {
                view_only: true, ..
            } => Stage::ViewOnly,
            State::Open { .. } => Stage::Open,
            State::Damaged { .. } => Stage::Damaged,
            State::Closed => Stage::Closed,
        }
    }

    fn notices(&self) -> Vec<OwnerMessage> {
        match self {
            State::Setup(setup) => {
                let args = Vec::new();
                let warning = setup.warning().map(|id| OwnerMessage { id, args });
                warning.into_iter().collect()
            }
            State::Open { notices, .. } | State::Damaged { notices, .. } => notices.clone(),
            State::Refused { .. } | State::Closed => Vec::new(),
        }
    }
}

/// What the store counts as once a step has panicked.
fn after_a_panic() -> Refusal {
    Refusal::Failed(Error::StoreFailed { cause: Cause::None })
}

/// The owner of the store. See the module text.
pub struct StoreHolder {
    /// Before the folder, so that the store closes before the last share of its lock goes: fields drop in this
    /// order. Where both are locked, this one is first.
    state: Mutex<State>,
    /// `None` once `close` has given the lock away. Never locked while other code runs.
    folder: Mutex<Option<LockedFolder>>,
    closing: AtomicBool,
    keys: Arc<dyn KeyStore + Send + Sync>,
    clock: Arc<dyn Clock>,
}

impl StoreHolder {
    /// Starts in the locked `folder` with the key kept on this computer, and holds whatever comes of it.
    pub fn start(
        folder: LockedFolder,
        keys: Arc<dyn KeyStore + Send + Sync>,
        clock: Arc<dyn Clock>,
    ) -> StoreHolder {
        let mut holder = StoreHolder {
            state: Mutex::new(State::Closed),
            folder: Mutex::new(Some(folder)),
            closing: AtomicBool::new(false),
            keys,
            clock,
        };
        let started = holder.started(Recovery::NotGiven);
        holder.state = Mutex::new(started);
        holder
    }

    /// Why no store is open. Unlike `stage` it still says so once the end is asked for, until `close`. It waits for a
    /// step that is under way.
    pub fn refusal(&self) -> Option<Refusal> {
        match self.state.lock() {
            Err(_) => Some(after_a_panic()),
            Ok(state) => match &*state {
                State::Refused { refusal, .. } => Some(refusal.clone()),
                _ => None,
            },
        }
    }

    /// Waits for a step that is under way.
    pub fn stage(&self) -> Stage {
        match self.state.lock() {
            Err(_) => Stage::Refused(after_a_panic()),
            Ok(_) if self.close_asked() => Stage::Closed,
            Ok(state) => state.stage(),
        }
    }

    /// What the start has to tell the owner beside its stage: that an earlier setup did not finish, how the
    /// store was opened, and the warnings of the start-up check. A refusal has its own message.
    pub fn notices(&self) -> Vec<OwnerMessage> {
        self.enter().map_or_else(Vec::new, |state| state.notices())
    }

    /// The ID of each recovery key that opens the data, one message each, while the start is refused for want of a key
    /// (FR-056). Empty at any other time, and when the IDs cannot be read: the next try then says why.
    pub fn recovery_key_ids(&self) -> Vec<OwnerMessage> {
        let Some(state) = self.enter() else {
            return Vec::new();
        };
        match &*state {
            State::Refused { refusal, .. } if refusal.asks_for_recovery_key() => self
                .share()
                .and_then(|folder| folder.recovery_key_ids().ok())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Lends the new recovery key to `show`, the first time only (FR-002). `None` in a second tab, after a
    /// reload, and when there is no setup.
    ///
    /// `show` runs while the holder is locked, so it must not call the holder: that would wait for itself for
    /// ever. It only takes what the page needs from the key.
    pub fn show_key<T>(&self, show: impl FnOnce(&RecoveryKey) -> T) -> Option<T> {
        let mut state = self.enter()?;
        let State::Setup(setup) = &mut *state else {
            return None;
        };
        setup.show_once().map(show)
    }

    /// Finishes the setup with the key as the owner typed it, and opens the records. A mismatch changes nothing.
    /// After any other failure the start counts as refused, and `retry` goes on from there.
    ///
    /// # Errors
    /// `NotPending` when there is no setup to finish, as for a second click, or its key was never shown.
    pub fn confirm(&self, typed: &str) -> Result<(), ConfirmationError> {
        let mut state = self.enter().ok_or(ConfirmationError::NotPending)?;
        let State::Setup(setup) = &mut *state else {
            return Err(ConfirmationError::NotPending);
        };
        let confirmed = setup.store_id();
        let opened = match setup.confirm_first_run(typed) {
            Ok(open) => Ok(open),
            Err(ConfirmationError::Failed(error)) => Err(error),
            Err(try_again) => return Err(try_again),
        };
        let opened = opened.and_then(|open| self.opened(open, Vec::new()));
        match opened {
            Ok(open) => {
                *state = open;
                Ok(())
            }
            Err(error) => {
                let refusal = Refusal::Failed(error.clone());
                *state = State::Refused { refusal, confirmed };
                Err(ConfirmationError::Failed(error))
            }
        }
    }

    /// Starts again after a refused start, and says where that led. In any other stage it does nothing.
    ///
    /// Where the recovery key is asked for and the store could not be read for a reason that can pass
    /// (`Refusal::may_pass`), it says so and the stage stays as it was, so the owner can try the key again. Not for an
    /// interrupted restore: this start may have moved it on, and then its question is out of date.
    pub fn retry(&self, recovery: Recovery<'_>) -> Stage {
        let Some(mut state) = self.enter() else {
            return self.stage();
        };
        let State::Refused { refusal, confirmed } = &*state else {
            return state.stage();
        };
        let asks = refusal.asks_for_recovery_key() && !matches!(refusal, Refusal::Failed(_));
        let next = self.started(recovery).remembering(*confirmed);
        let led_to = next.stage();
        let may_pass = matches!(&led_to, Stage::Refused(refusal) if refusal.may_pass());
        if !(asks && may_pass) {
            *state = next;
        }
        led_to
    }

    /// Discards an unfinished setup that a start refused as unproven, after the owner has confirmed it
    /// (FIRST-01). It starts nothing: `retry` does.
    ///
    /// Never the setup whose key has matched. The commit of the match can fail and leave the setup's marker, and a
    /// retry without an answer from the keychain then calls the setup unproven. `retry` can still open it. After a
    /// restart of Meep the store itself says so (`startup`, `check_never_used`), but only where its slot file and
    /// this computer's key open it; without them a small one is discarded (known-issues, FIRST-01).
    ///
    /// # Errors
    /// As `DiscardError` says. Nothing is deleted when the discard refuses.
    pub fn discard(&self) -> Result<(), DiscardError> {
        let state = self.enter().ok_or(DiscardError::NotRefused)?;
        let unproven = Refusal::Failed(Error::StoreFirstRunUnproven);
        if state.stage() != Stage::Refused(unproven) {
            return Err(DiscardError::NotRefused);
        }
        let folder = self.share().ok_or(DiscardError::NotRefused)?;
        if let State::Refused {
            confirmed: Some(store),
            ..
        } = &*state
            && folder.may_hold(store)
        {
            return Err(DiscardError::Confirmed);
        }
        startup::discard_unfinished_first_run_holding(&folder, &*self.keys)
            .map_err(DiscardError::Failed)
    }

    /// Asks for the end of Meep. It waits for nothing, so the page that asks can still answer. From here on no
    /// step is begun; one that is under way ends first. The launch then calls `close`.
    pub fn ask_to_close(&self) {
        self.closing.store(true, Ordering::Release);
    }

    pub fn close_asked(&self) -> bool {
        self.closing.load(Ordering::Acquire)
    }

    /// Runs `step` under the store's lock, such as writing the launch file. `None` once the lock is given away.
    pub fn with_lock<T>(&self, step: impl FnOnce(&StoreLock) -> T) -> Option<T> {
        let folder = self.share()?;
        Some(step(folder.store_lock()))
    }

    /// Closes the store, once a step under way has ended, and gives its lock away for the last steps under it
    /// (SEC-08, "The order at the end"). Dropping the lock releases the folder. `None` the second time, and after
    /// a panic.
    pub fn close(&self) -> Option<StoreLock> {
        self.ask_to_close();
        let mut state = self.state.lock().ok()?;
        match mem::replace(&mut *state, State::Closed) {
            State::Setup(setup) => drop(setup.close()),
            State::Open { records, .. } => drop(records.close()),
            State::Damaged { open, .. } => drop(open.close()),
            State::Refused { .. } | State::Closed => {}
        }
        let folder = self.folder.lock().ok()?.take();
        folder.map(LockedFolder::into_lock)
    }

    /// The state, for a step that may begin. `None` when Meep closes, and after a panic in an earlier step.
    fn enter(&self) -> Option<MutexGuard<'_, State>> {
        // ERR-01: a poisoned lock is not entered.
        let state = self.state.lock().ok()?;
        (!self.close_asked()).then_some(state)
    }

    fn share(&self) -> Option<LockedFolder> {
        let folder = self.folder.lock().ok()?;
        folder.as_ref().map(LockedFolder::share)
    }

    /// One start in the folder, to the state it ends in.
    fn started(&self, recovery: Recovery<'_>) -> State {
        let Some(folder) = self.share() else {
            return State::Closed;
        };
        let started = match startup::start_holding(folder, &*self.keys, recovery, &*self.clock) {
            Ok(started) => started,
            Err(refused) => return State::refused(refused.refusal),
        };
        let how = started.message().into_iter().collect();
        let open = match started {
            Started::Created { setup } => return State::Setup(Box::new(setup)),
            Started::Opened(open) | Started::Recovered { open, .. } => open,
        };
        self.opened(open, how)
            .unwrap_or_else(|error| State::refused(Refusal::Failed(error)))
    }

    /// What becomes of a store that has opened: its records, or the damaged store as it is. `notices` already
    /// holds how it was opened. Why a damaged one can only be rescued is a line in the boot log: it has no other log.
    fn opened(&self, mut open: OpenStore, mut notices: Vec<OwnerMessage>) -> Result<State, Error> {
        notices.extend(open.warnings());
        let view_only = match open.offered() {
            Offered::Everything => false,
            Offered::ViewOnly => true,
            Offered::RescueBackup => {
                open.note_opening(&*self.clock);
                let open = Box::new(open);
                return Ok(State::Damaged { open, notices });
            }
        };
        let records = open.into_records(Arc::clone(&self.clock))?;
        Ok(State::Open {
            records: Box::new(records),
            view_only,
            notices,
        })
    }
}
