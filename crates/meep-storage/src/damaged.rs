//! T103, PLAN-20. The store's lock is held from before the copy is made until it is removed and the originals
//! are verified. Classification opens only the verified copy and returns no writable handle.
//! The explicit T104 viewing entry consumes a LockedFolder. A start checks the original read-only and makes
//! the copy only when it finds damage (owner, 2026-12-31): `start`.
//! macOS remains unjudged. No writable store or ordinary backup source escapes. A session gives a
//! rescue backup its source (T105), which the ordinary writer refuses.

mod classify;
mod old_history;
mod rescue;
mod session;
mod start;
#[cfg(feature = "failpoints")]
pub use classify::classify_fixture;
pub use classify::{Inspection, State, Unlock, classify};
pub use rescue::DamagedSnapshot;
#[cfg(any(feature = "failpoints", feature = "in-memory-key-store"))]
pub use session::view_fixture;
pub use session::{Session, View, view};
pub(crate) use start::Damage;

use crate::lock::{self, LockOutcome, StoreLock};
use crate::restore::fs::{RestoreFs, StdFs};
use crate::slots::SLOTS_FILE;
use crate::startup::Refusal;
use crate::store::{STORE_FILE as DB, STORE_SHM_FILE as SHM, STORE_WAL_FILE as WAL};
use meep_core::errors::{Cause, Error, WORK_COPY_FOLDER as WORK};
use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
};

type Hash = [u8; 32];
type Guard = Option<meep_durable::JudgedFolder>;
type CheckFolder = fn(&Path) -> io::Result<Guard>;

/// Exercise the real folder judgement with a synthetic store. Only tests
/// receive the copy path. Product callers receive a classification.
#[cfg(feature = "failpoints")]
pub fn with_working_copy(
    dir: &Path,
    inspect: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    run(dir, private, inspect).map_err(|failure| failure.io)
}

fn private(path: &Path) -> io::Result<Guard> {
    #[cfg(target_os = "macos")]
    {
        let _ = path;
        Err(ErrorKind::PermissionDenied.into())
    }
    #[cfg(not(target_os = "macos"))]
    meep_durable::private_folder(path)
        .map(Some)
        .map_err(|error| match error {
            meep_durable::PrivateFolderError::Io(e) => e,
            _ => ErrorKind::PermissionDenied.into(),
        })
}

/// Synthetic fixtures only. Windows uses the real guard even in these tests.
#[cfg(feature = "failpoints")]
pub fn with_fixture_copy(
    dir: &Path,
    inspect: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    run(dir, fixture_folder, inspect).map_err(|failure| failure.io)
}

#[cfg(any(feature = "failpoints", feature = "in-memory-key-store"))]
fn fixture_folder(path: &Path) -> io::Result<Guard> {
    #[cfg(windows)]
    {
        private(path)
    }
    #[cfg(not(windows))]
    {
        if !path.try_exists()? {
            fs::create_dir(path)?;
        }
        Ok(None)
    }
}

enum Step {
    Build,
    Lock,
    Source,
    Leftover,
    Kept,
    Folder,
    Copy,
    Remove,
    Verify,
}

struct Failure {
    step: Step,
    io: io::Error,
}

impl Failure {
    fn refusal(self) -> Refusal {
        let cause = Cause::Io(self.io.kind());
        let error = match self.step {
            Step::Build => Error::TestBuildRefused,
            Step::Lock => return Refusal::AlreadyOpen,
            Step::Source if self.io.kind() == ErrorKind::NotFound => Error::StoreMissing,
            Step::Source => Error::StoreOpenFailed { cause },
            Step::Leftover => Error::WorkCopyCleanupFailed { cause },
            Step::Kept => Error::WorkCopyKept { cause: Cause::None },
            Step::Folder | Step::Copy if self.io.kind() == ErrorKind::StorageFull => {
                Error::WorkCopyNoSpace { cause }
            }
            Step::Folder => Error::WorkCopyFolderRefused { cause },
            Step::Copy => Error::WorkCopyFailed { cause },
            Step::Remove => Error::WorkCopyRemoveFailed { cause },
            Step::Verify => Error::StoreOriginalChanged { cause },
        };
        Refusal::Failed(error)
    }
}

fn run<T>(
    dir: &Path,
    check: CheckFolder,
    inspect: impl FnOnce(&Path) -> io::Result<T>,
) -> Result<T, Failure> {
    crate::test_features::check(&crate::test_features::BuildProfile::current()).map_err(|_| {
        Failure {
            step: Step::Build,
            io: ErrorKind::PermissionDenied.into(),
        }
    })?;
    let LockOutcome::Acquired(lock) = lock::acquire(dir) else {
        return Err(Failure {
            step: Step::Lock,
            io: ErrorKind::WouldBlock.into(),
        });
    };
    let mut copy = WorkingCopy::begin(dir.to_owned(), &lock, check)?;
    let result = inspect(&copy.path).map_err(|io| Failure {
        step: Step::Copy,
        io,
    });
    copy.finish()?;
    result
}

/// The private copy of a store's files. Whoever holds it holds the store's lock for longer, and has closed
/// every connection to the copy before it goes. Explicit close reports errors. A dropped copy
/// still attempts cleanup, and the next start sweeps interrupted work.
pub(crate) struct WorkingCopy {
    dir: std::path::PathBuf,
    path: std::path::PathBuf,
    before: Originals,
    check: CheckFolder,
    active: bool,
    guard: Guard,
}

impl WorkingCopy {
    fn begin(
        dir: std::path::PathBuf,
        _held: &StoreLock,
        check: CheckFolder,
    ) -> Result<Self, Failure> {
        let path = dir.join(WORK);
        let before = Originals::read(&dir).map_err(|io| Failure {
            step: Step::Source,
            io,
        })?;
        let mut copy = Self {
            dir,
            path,
            before,
            check,
            active: false,
            guard: None,
        };
        if let Err(failure) = copy.fill() {
            copy.finish()?;
            return Err(failure);
        }
        Ok(copy)
    }

    /// The folder the copy is in.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Remove the copy and check that the originals are as they were.
    pub(crate) fn close(mut self) -> Result<(), Refusal> {
        self.finish().map_err(Failure::refusal)
    }

    fn fill(&mut self) -> Result<(), Failure> {
        if self.before.db.is_none() || self.before.slots.is_none() {
            return Err(Failure {
                step: Step::Source,
                io: ErrorKind::NotFound.into(),
            });
        }
        let leftover = |io| Failure {
            step: Step::Leftover,
            io,
        };
        if holds_more(&self.path, &self.dir).map_err(leftover)? {
            return Err(Failure {
                step: Step::Kept,
                io: ErrorKind::AlreadyExists.into(),
            });
        }
        sweep(&self.path, self.check, self.guard.take()).map_err(leftover)?;
        self.guard = (self.check)(&self.path).map_err(|io| Failure {
            step: Step::Folder,
            io,
        })?;
        self.active = true;
        self.before
            .copy(&self.dir, &self.path)
            .map_err(|io| Failure {
                step: Step::Copy,
                io,
            })
    }

    fn finish(&mut self) -> Result<(), Failure> {
        let removed = if std::mem::take(&mut self.active) {
            sweep(&self.path, self.check, self.guard.take()).map_err(|io| Failure {
                step: Step::Remove,
                io,
            })
        } else {
            Ok(())
        };
        self.before.verify(&self.dir).map_err(|io| Failure {
            step: Step::Verify,
            io,
        })?;
        removed
    }
}

impl Drop for WorkingCopy {
    fn drop(&mut self) {
        if self.active {
            let _ = self.finish();
        }
    }
}

#[derive(PartialEq)]
struct Originals {
    db: Option<Hash>,
    wal: Option<Hash>,
    slots: Option<Hash>,
    staged: Option<Hash>,
    index_len: Option<u64>,
}

impl Originals {
    fn read(dir: &Path) -> io::Result<Self> {
        Ok(Self {
            db: hash(&dir.join(DB))?,
            wal: hash(&dir.join(WAL))?,
            slots: hash(&dir.join(SLOTS_FILE))?,
            staged: hash(&dir.join("store.keys.new"))?,
            index_len: regular(&dir.join(SHM))?.map(|meta| meta.len()),
        })
    }

    fn verify(&self, dir: &Path) -> io::Result<()> {
        if self != &Self::read(dir)? {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    fn copy(&self, dir: &Path, work: &Path) -> io::Result<()> {
        for (name, expected) in [(DB, self.db), (WAL, self.wal)] {
            if expected.is_some() {
                let mut source = fs::File::open(dir.join(name))?;
                let mut target = meep_durable::create_owner_only(&work.join(name))?;
                meep_core::failpoint!("damaged.created")?;
                io::copy(&mut source, &mut target)?;
            }
            if hash(&work.join(name))? != expected {
                return Err(ErrorKind::InvalidData.into());
            }
            meep_core::failpoint!("damaged.copied")?;
        }
        Ok(())
    }
}

/// What stands at `path`, without opening or following it: a file, nothing, or an error for anything else.
pub(crate) fn regular(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => Ok(Some(meta)),
        Ok(_) => Err(ErrorKind::InvalidData.into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn hash(path: &Path) -> io::Result<Option<Hash>> {
    if regular(path)?.is_none() {
        return Ok(None);
    }
    StdFs.sha256(path).map(Some)
}

/// What a start did with the working copy an earlier check left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leftover {
    /// There was none, it was removed, or there is no live data to compare it with.
    Settled,
    /// It holds more than the live data, so it stays and the owner is told (#273).
    Kept,
}

/// Whether the working copy in `work` holds more than the live data in `dir`: its database or its log is
/// longer (#273; owner, 2026-12-31). A file that is not there has no length. Nothing is opened or followed.
fn holds_more(work: &Path, dir: &Path) -> io::Result<bool> {
    match work.symlink_metadata() {
        Ok(meta) if meta.is_dir() => {}
        // `sweep` answers for anything else that stands there.
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    }
    let length = |path: &Path| Ok::<u64, io::Error>(regular(path)?.map_or(0, |file| file.len()));
    for name in [DB, WAL] {
        if length(&work.join(name))? > length(&dir.join(name))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// After restore routing, before opening. The working copy may be the last database.
pub(crate) fn at_start(dir: &Path, _held: &StoreLock) -> Result<Leftover, Error> {
    let cleanup = |e: io::Error| Error::WorkCopyCleanupFailed {
        cause: Cause::Io(e.kind()),
    };
    let original = |e: io::Error| Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    };
    let work = dir.join(WORK);
    match work.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Leftover::Settled),
        other => {
            other.map_err(cleanup)?;
        }
    }
    let before = Originals::read(dir).map_err(original)?;
    if before.db.is_none() {
        return Ok(Leftover::Settled);
    }
    if holds_more(&work, dir).map_err(cleanup)? {
        return Ok(Leftover::Kept);
    }
    let result = sweep(&work, private, None).map_err(cleanup);
    before
        .verify(dir)
        .map_err(|e| Error::StoreOriginalChanged {
            cause: Cause::Io(e.kind()),
        })?;
    result.map(|()| Leftover::Settled)
}

// Only the exact empty probes made by older meep-durable builds. Both
// numbers used Display, with no sign or leading zero. The counter starts at 0.
fn legacy_probe(name: &str) -> bool {
    let Some((pid, count)) = name
        .strip_prefix(".meep-owner-probe-")
        .and_then(|tail| tail.split_once('-'))
    else {
        return false;
    };
    pid.parse::<u32>()
        .is_ok_and(|n| n != 0 && n.to_string() == pid)
        && count.parse::<u64>().is_ok_and(|n| n.to_string() == count)
}

// Validate every entry before deleting any. Never recursively remove an unknown tree. Only under the store's
// lock, which `at_start` and `WorkingCopy::begin` ask for.
fn sweep(work: &Path, check: CheckFolder, held: Guard) -> io::Result<()> {
    let guard = match work.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Ok(meta) if meta.is_dir() => match held {
            Some(g) => Some(g),
            None => check(work)?,
        },
        Ok(_) => return Err(ErrorKind::InvalidData.into()),
        Err(e) => return Err(e),
    };
    let mut files = Vec::new();
    for entry in fs::read_dir(work)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().ok_or(ErrorKind::InvalidData)?;
        if !entry.file_type()?.is_file() {
            return Err(ErrorKind::InvalidData.into());
        }
        if !(matches!(name, DB | WAL | SHM | "store.db-journal")
            || legacy_probe(name) && entry.metadata()?.len() == 0)
        {
            return Err(ErrorKind::InvalidData.into());
        }
        files.push(entry.path());
    }
    for file in files {
        meep_durable::remove_if_present(&file)?;
        meep_core::failpoint!("damaged.removed")?;
    }
    #[cfg(windows)]
    drop(guard);
    #[cfg(not(windows))]
    let _ = guard;
    meep_durable::remove_empty_dir_durably(work.parent().ok_or(ErrorKind::InvalidInput)?, work)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mismatch_is_rejected_before_inspection() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        for name in [DB, SLOTS_FILE] {
            fs::write(dir.join(name), b"synthetic").unwrap();
        }
        let result = run::<()>(
            dir,
            |work| {
                if !work.exists() {
                    fs::create_dir(work)?;
                    fs::write(work.parent().unwrap().join(DB), b"external edit")?;
                }
                Ok(None)
            },
            |_| panic!("must not inspect a mismatched copy"),
        );
        assert_eq!(result.unwrap_err().io.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn failed_second_copy_removes_partial_database() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        for name in [DB, WAL, SLOTS_FILE] {
            fs::write(dir.join(name), b"synthetic").unwrap();
        }
        let result = run::<()>(
            dir,
            |work| {
                if !work.exists() {
                    fs::create_dir(work)?;
                    // Simulate a collision when create_new reaches the second file.
                    fs::write(work.join(WAL), b"collision")?;
                }
                Ok(None)
            },
            |_| panic!("inspection after a copy failure"),
        );
        assert_eq!(result.unwrap_err().io.kind(), ErrorKind::AlreadyExists);
        assert!(!dir.join(WORK).exists());
        for name in [DB, WAL, SLOTS_FILE] {
            assert_eq!(fs::read(dir.join(name)).unwrap(), b"synthetic");
        }
    }
}
