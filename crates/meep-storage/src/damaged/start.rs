//! T104, FR-028, FR-045 (owner, 2026-12-31). What a start goes on with once its read-only check of the original
//! has found damage: a private copy of the data file and its log, every record of which has been read.

use super::classify::{Places, copy_result, inspect_with_key};
use super::session::Reader;
use super::{Guard, Inspection, Session, State, WorkingCopy};
use crate::{
    keys::{DataKey, Subkey},
    lock::StoreLock,
    startup::Refusal,
    store::{DbKey, Store},
};
use meep_core::{
    errors::{Cause, Error},
    messages::OwnerMessage,
    ports::Record,
};
use std::{io, path::Path};

/// How a start judges the folder of its copy. macOS judges no folder private yet, so a damaged store is refused
/// there; only its test builds go on, as every test of a damaged store there does. A leftover copy is judged the
/// same way.
pub(super) fn start_folder(path: &Path) -> io::Result<Guard> {
    #[cfg(all(
        target_os = "macos",
        any(feature = "failpoints", feature = "in-memory-key-store")
    ))]
    {
        super::fixture_folder(path)
    }
    #[cfg(not(all(
        target_os = "macos",
        any(feature = "failpoints", feature = "in-memory-key-store")
    )))]
    {
        super::private(path)
    }
}

pub(crate) struct Damage {
    copy: WorkingCopy,
    report: Inspection,
    places: Places,
}

impl Damage {
    /// Copy the closed store in `dir` and read every record of the copy. A store of which none can be read is
    /// refused, and the owner is pointed to the latest backup (FR-028).
    ///
    /// `None` when the drive cannot read the originals whole, so that no copy can be made: other records may
    /// still read, and to refuse would hide them.
    pub(crate) fn read(
        dir: &Path,
        key: &DataKey,
        lock: &StoreLock,
    ) -> Result<Option<Damage>, Refusal> {
        let copy = match WorkingCopy::begin(dir.to_owned(), lock, start_folder) {
            Ok(copy) => copy,
            Err(failure) if failure.is_unread_original() => return Ok(None),
            Err(failure) => return Err(failure.refusal()),
        };
        let mut places = Places::default();
        let inspected = inspect_with_key(dir, copy.path(), key, |_| Vec::new(), &mut places);
        let refusal = match inspected {
            Ok(report) if report.state() != State::Unreadable => {
                return Ok(Some(Damage {
                    copy,
                    report,
                    places,
                }));
            }
            Ok(_) => Refusal::Failed(Error::StoreOpenFailed { cause: Cause::None }),
            Err(refusal) => refusal,
        };
        copy.close().map_err(Refusal::Failed)?;
        Err(refusal)
    }

    /// Open the store from the copy with `open`. A failure of the disk or the folder is the copy's, and is not
    /// told as a data file that cannot be read.
    pub(crate) fn open(
        &self,
        open: impl FnOnce(&Path) -> Result<Store, Refusal>,
    ) -> Result<Store, Refusal> {
        open(self.copy.path()).map_err(|refusal| match refusal {
            Refusal::Failed(error) => {
                Refusal::Failed(copy_result::<()>(Err(error.clone())).err().unwrap_or(error))
            }
            other => other,
        })
    }

    pub(crate) fn messages(&self) -> Vec<OwnerMessage> {
        self.report.messages()
    }

    pub(crate) fn into_copy(self) -> WorkingCopy {
        self.copy
    }

    pub(crate) fn into_session(
        self,
        db: DbKey,
        wrap: Subkey,
        lock: StoreLock,
        validate: impl Fn(&Record) -> Vec<&'static str>,
    ) -> Result<Session, Error> {
        let places = self.places;
        let reader = Reader { places, db, wrap };
        Session::over(self.copy, self.report, reader, lock, validate)
    }
}
