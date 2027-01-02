//! T104, T142. A damaged store open for viewing, by an explicit inspection or from a start that found damage.
//! Listing is fallible, so this view cannot implement RecordStore. No snapshot source, ledger, key
//! custody, restore sink or write connection is handed out.

use super::classify::{Place, Places, data_key, inspect_with_key};
use super::{CheckFolder, Failure, Inspection, State, Unlock, WorkingCopy, private};
use crate::{
    keys::Subkey,
    lock::StoreLock,
    records,
    startup::{LockedFolder, Refusal, note_code, refusal_code},
    store::{DbKey, Store},
};
use meep_core::{
    clock::Clock,
    errors::Error,
    ids::{AccountId, RecordId},
    log::{self, DiagnosticCode},
    messages::OwnerMessage,
    ports::{ApplyError, Change, Envelope, Event, Provenance, Record},
    rescue::Missing,
};
use std::num::NonZeroU64;
use std::sync::{Mutex, MutexGuard};
use time::OffsetDateTime;

/// Only partial damage or a broken history opens a view. All other outcomes
/// release the lock after cleanup. A later open must check again under its lock.
#[must_use = "close an opened session explicitly"]
pub enum View {
    Healthy,
    Unreadable(Inspection),
    Damaged(Box<Session>),
}

/// Inspect an existing store under the start lock. Do not use a healthy
/// answer as permission to open an original without checking it again.
pub fn view(
    folder: LockedFolder,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<View, Refusal> {
    open(folder, private, unlock, validate)
}

#[cfg(any(feature = "failpoints", feature = "in-memory-key-store"))]
pub fn view_fixture(
    folder: LockedFolder,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<View, Refusal> {
    open(folder, super::fixture_folder, unlock, validate)
}

/// `open_checked`; a refusal's code goes to standard error, because no log is open and no clock is at hand
/// (contracts/logging.md, "Failed actions").
fn open(
    folder: LockedFolder,
    check: CheckFolder,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<View, Refusal> {
    open_checked(folder, check, unlock, validate).inspect_err(say)
}

fn say(refusal: &Refusal) {
    if let Some(code) = refusal_code(refusal) {
        log::last_resort(code);
    }
}

fn open_checked(
    folder: LockedFolder,
    check: CheckFolder,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<View, Refusal> {
    let (dir, lock) = folder.into_parts();
    inspect_restore(&dir, &unlock).map_err(Refusal::Failed)?;
    match dir.join(crate::startup::CREATING_FILE).symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(Refusal::Failed(Error::StoreFirstRunUnproven)),
    }
    let mut copy = WorkingCopy::begin(dir, &lock, check).map_err(Failure::refusal)?;
    let (report, reader) = match inspect(&copy, unlock, validate) {
        Ok(checked) => checked,
        Err(error) => {
            copy.finish().map_err(Failure::refusal)?;
            return Err(error);
        }
    };
    match report.state() {
        State::ReadOnly => Ok(View::Damaged(Box::new(Session {
            copy,
            inner: Mutex::new(Contents { report, reader }),
            lock,
        }))),
        State::Healthy => {
            copy.finish().map_err(Failure::refusal)?;
            Ok(View::Healthy)
        }
        State::Unreadable => {
            copy.finish().map_err(Failure::refusal)?;
            Ok(View::Unreadable(report))
        }
    }
}

fn inspect(
    copy: &WorkingCopy,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<(Inspection, Reader), Refusal> {
    let key = data_key(&copy.dir, unlock)?;
    let mut places = Places::default();
    let report = inspect_with_key(&copy.dir, &copy.path, &key, validate, &mut places)?;
    let reader = Reader {
        places,
        db: key.db_key().map_err(Refusal::Failed)?,
        wrap: key.record_wrap_subkey().map_err(Refusal::Failed)?,
    };
    Ok((report, reader))
}

pub(super) struct Reader {
    pub(super) places: Places,
    pub(super) db: DbKey,
    pub(super) wrap: Subkey,
}

struct Contents {
    report: Inspection,
    reader: Reader,
}

/// A damaged session cannot provide an ordinary backup snapshot.
///
/// ```compile_fail
/// use meep_storage::damaged::Session;
/// fn backup(session: &Session) { let _ = session.snapshot(); }
/// ```
/// Call close to report cleanup or original verification errors. Drop is
/// best effort only. A copy left after failed removal is swept at next start.
#[must_use = "call close to check cleanup and the original files"]
pub struct Session {
    copy: WorkingCopy,
    inner: Mutex<Contents>,
    /// Last, so that the copy is gone before the store is released (fields drop in order).
    lock: StoreLock,
}

impl Session {
    /// The session over a copy that is already made and inspected (`Damage`), with the features' current
    /// warnings for the records that read (FR-053).
    pub(super) fn over(
        copy: WorkingCopy,
        report: Inspection,
        reader: Reader,
        lock: StoreLock,
        validate: impl Fn(&Record) -> Vec<&'static str>,
    ) -> Result<Session, Error> {
        let ids = report.readable.clone();
        let session = Session {
            copy,
            inner: Mutex::new(Contents { report, reader }),
            lock,
        };
        for id in ids {
            match session.read(id) {
                Ok(record) => {
                    let found = validate(&record).into_iter().map(|rule| (id, rule));
                    session.contents().report.warnings.extend(found);
                }
                // `read` has moved it to the unreadable ones.
                Err(Error::Unreadable { .. }) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(session)
    }

    fn contents(&self) -> MutexGuard<'_, Contents> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn messages(&self) -> Vec<OwnerMessage> {
        self.contents().report.messages()
    }
    pub fn unreadable(&self) -> Vec<RecordId> {
        self.contents().report.unreadable.clone()
    }
    pub fn warnings(&self) -> Vec<(RecordId, &'static str)> {
        self.contents().report.warnings.clone()
    }

    /// How many records the history says are gone (#173), where it could say.
    pub(super) fn missing(&self) -> Missing {
        let report = &self.contents().report;
        if report.missing_checked {
            Missing::Counted(report.missing.map_or(0, NonZeroU64::get))
        } else {
            Missing::NotChecked
        }
    }

    /// Whether part of the data file failed its checks, so records may be lost that nothing names.
    pub(super) fn failed_check(&self) -> bool {
        self.contents().report.failed_check
    }

    /// A fresh read-only connection to the working copy.
    pub(super) fn open_copy(&self) -> Result<Store, Error> {
        Store::inspect_copy(&self.copy.path, &self.contents().reader.db)
    }

    /// Explicit close reports any cleanup or original-file verification failure.
    pub fn close(mut self) -> Result<(), Refusal> {
        self.copy
            .finish()
            .map_err(Failure::refusal)
            .inspect_err(say)
    }

    /// One line in the boot log: this view has no Diagnostic log, and it holds the store's lock.
    pub(super) fn note(&self, code: DiagnosticCode, clock: &dyn Clock) {
        note_code(&self.copy.dir, &self.lock, code, clock);
    }

    // Use a separate connection on retry. A failed SQLite page read may
    // affect subsequent queries even when the other access path is intact.
    fn fetch(
        &self,
        reader: &Reader,
        id: RecordId,
        place: Place,
        by_row: bool,
    ) -> Result<Record, Error> {
        let store = Store::inspect_copy(&self.copy.path, &reader.db)?;
        let account: AccountId = store.header()?.account_id;
        if by_row {
            let key = place.key_row.ok_or(Error::Unreadable { id })?;
            records::read_by_rowid(&reader.wrap, account, store.conn(), id, place.row, key)
        } else {
            records::read_in(&reader.wrap, account, store.conn(), id)
        }
    }
}

impl Session {
    pub fn read(&self, id: RecordId) -> Result<Record, Error> {
        let mut contents = self.contents();
        let Contents { reader, report } = &mut *contents;
        let Some(&place) = reader.places.get(&id) else {
            return Err(if report.unreadable.contains(&id) {
                Error::Unreadable { id }
            } else {
                Error::NotFound
            });
        };
        let first = super::classify::copy_result(self.fetch(reader, id, place, place.via_row));
        if let Ok(Some(record)) = first {
            return Ok(record);
        }
        let second = super::classify::copy_result(self.fetch(reader, id, place, !place.via_row));
        if let Ok(Some(record)) = second {
            return Ok(record);
        }
        // Either failure could be transient. Neither one may shrink the rescue set.
        first?;
        second?;
        reader.places.remove(&id);
        report.readable.retain(|known| *known != id);
        report.warnings.retain(|(known, _)| *known != id);
        report.unreadable.push(id);
        Err(Error::Unreadable { id })
    }

    pub fn list(&self, prefix: Option<&str>) -> Result<Vec<Envelope>, Error> {
        let ids = self.contents().report.readable.clone();
        let mut rows = Vec::new();
        for id in ids {
            match self.read(id) {
                Ok(r) if prefix.is_none_or(|p| r.envelope.address.has_prefix(p)) => {
                    rows.push(r.envelope)
                }
                Ok(_) | Err(Error::Unreadable { .. }) => {}
                Err(error) => return Err(error),
            }
        }
        rows.sort_by_key(|e| (e.created_at, e.id));
        Ok(rows)
    }

    pub fn save(
        &self,
        _: &str,
        _: Vec<u8>,
        _: Provenance,
        _: Vec<Event>,
    ) -> Result<Envelope, Error> {
        Err(Error::StoreReadOnly)
    }
    pub fn update(
        &self,
        _: RecordId,
        _: OffsetDateTime,
        _: Vec<u8>,
        _: Vec<Event>,
    ) -> Result<Envelope, Error> {
        Err(Error::StoreReadOnly)
    }
    pub fn delete(&self, _: RecordId, _: Vec<Event>) -> Result<(), Error> {
        Err(Error::StoreReadOnly)
    }
    pub fn apply(&self, _: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        Err(ApplyError {
            index: None,
            error: Error::StoreReadOnly,
        })
    }
}

// Use the same pure routing table as start. Inspection never executes
// rollback, roll-forward or even the housekeeping after a completed restore.
fn inspect_restore(dir: &std::path::Path, unlock: &Unlock<'_>) -> Result<(), Error> {
    use crate::restore::{
        fs::StdFs,
        observe::observe,
        record::RecordRead,
        route::{Action, ComputerIdRead, KeychainState, route},
    };
    let record = crate::restore::at_start::read_at_start(&StdFs, dir)?;
    // As at a start: with a record found, whatever fails in looking is the restore's (#164, D199).
    let observed = observe(&StdFs, dir, &record).map_err(|e| match record {
        RecordRead::None => e,
        _ => crate::restore::at_start::failed_at_start(e),
    })?;
    let (computer, chain) = match (&record, unlock) {
        (RecordRead::Valid(_), Unlock::Keychain(keys)) => match keys.computer_id() {
            Ok(Some(id)) => (ComputerIdRead::Found(id), KeychainState::Available),
            Ok(None) => (ComputerIdRead::Missing, KeychainState::Available),
            Err(_) => (ComputerIdRead::Missing, KeychainState::Unavailable),
        },
        _ => (ComputerIdRead::Missing, KeychainState::Unavailable),
    };
    match route(&record, &observed, computer, chain) {
        Action::OpenNormally | Action::LeaveStrayFolder { .. } | Action::FinishDone => Ok(()),
        Action::RefuseOldStranded { folder } => Err(Error::RestoreOldStranded { folder }),
        Action::RefuseRecordUnreadable => Err(Error::RestoreRecordUnreadable),
        Action::RefuseTooNew => Err(Error::RestoreTooNew),
        Action::RefuseOtherComputer => Err(Error::RestoreOtherComputer),
        Action::RefuseInconsistent | Action::RollBack | Action::RollForward => {
            Err(Error::RestoreInconsistent)
        }
        Action::AskRecoveryKey(which) => Err(Error::RestoreCannotTell {
            which: Some(crate::restore::at_start::key_for(which)),
        }),
    }
}
