//! T104, T142. Viewing is explicit until startup can require a private copy.
//! The only feature port is RecordStore. No snapshot source, ledger, key
//! custody, restore sink or write connection is handed out.

use super::classify::{Place, Places, data_key, inspect_with_key};
use super::{CheckFolder, Failure, Inspection, State, Unlock, WorkingCopy, private};
use crate::{
    keys::Subkey,
    records,
    startup::{LockedFolder, Refusal},
    store::{DbKey, Store},
};
use meep_core::{
    errors::Error,
    ids::{AccountId, RecordId},
    messages::OwnerMessage,
    ports::{ApplyError, Change, Envelope, Event, Provenance, Record, RecordStore},
};
use std::sync::{Mutex, MutexGuard};
use time::OffsetDateTime;

/// Only partial damage or a broken history opens a view. All other outcomes
/// release the lock after cleanup. A later open must check again under its lock.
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

#[cfg(feature = "failpoints")]
pub fn view_fixture(
    folder: LockedFolder,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<View, Refusal> {
    open(folder, super::fixture_folder, unlock, validate)
}

fn open(
    folder: LockedFolder,
    check: CheckFolder,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<View, Refusal> {
    let (dir, lock) = folder.into_parts();
    let mut copy = WorkingCopy::begin(dir, lock, check).map_err(Failure::refusal)?;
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

struct Reader {
    places: Places,
    db: DbKey,
    wrap: Subkey,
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
pub struct Session {
    copy: WorkingCopy,
    inner: Mutex<Contents>,
}

impl Session {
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

    /// Explicit close reports any cleanup or original-file verification failure.
    pub fn close(mut self) -> Result<(), Refusal> {
        self.copy.finish().map_err(Failure::refusal)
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
        let store = Store::open_read_only(&self.copy.path, &reader.db)?;
        let account: AccountId = store.header()?.account_id;
        if by_row {
            let key = place.key_row.ok_or(Error::Unreadable { id })?;
            records::read_by_rowid(&reader.wrap, account, store.conn(), id, place.row, key)
        } else {
            records::read_in(&reader.wrap, account, store.conn(), id)
        }
    }
}

impl RecordStore for Session {
    fn read(&self, id: RecordId) -> Result<Record, Error> {
        let mut contents = self.contents();
        let Contents { reader, report } = &mut *contents;
        let Some(&place) = reader.places.get(&id) else {
            return Err(if report.unreadable.contains(&id) {
                Error::Unreadable { id }
            } else {
                Error::NotFound
            });
        };
        if let Ok(record) = self
            .fetch(reader, id, place, place.via_row)
            .or_else(|_| self.fetch(reader, id, place, !place.via_row))
        {
            return Ok(record);
        }
        reader.places.remove(&id);
        report.readable.retain(|known| *known != id);
        report.warnings.retain(|(known, _)| *known != id);
        report.unreadable.push(id);
        Err(Error::Unreadable { id })
    }

    fn list(&self, prefix: Option<&str>) -> Vec<Envelope> {
        let ids = self.contents().report.readable.clone();
        let mut rows: Vec<_> = ids
            .into_iter()
            .filter_map(|id| self.read(id).ok())
            .map(|r| r.envelope)
            .filter(|e| prefix.is_none_or(|p| e.address.has_prefix(p)))
            .collect();
        rows.sort_by_key(|e| (e.created_at, e.id));
        rows
    }

    fn save(&self, _: &str, _: Vec<u8>, _: Provenance, _: Vec<Event>) -> Result<Envelope, Error> {
        Err(Error::StoreReadOnly)
    }
    fn update(
        &self,
        _: RecordId,
        _: OffsetDateTime,
        _: Vec<u8>,
        _: Vec<Event>,
    ) -> Result<Envelope, Error> {
        Err(Error::StoreReadOnly)
    }
    fn delete(&self, _: RecordId, _: Vec<Event>) -> Result<(), Error> {
        Err(Error::StoreReadOnly)
    }
    fn apply(&self, _: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        Err(ApplyError {
            index: None,
            error: Error::StoreReadOnly,
        })
    }
}
