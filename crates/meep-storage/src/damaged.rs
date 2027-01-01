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
    io::{self, BufRead, ErrorKind},
    path::Path,
};

/// The database's rollback journal. Meep's stores use a log instead, so there is normally none.
const JOURNAL: &str = "store.db-journal";
/// How much of a file is compared at a time.
const BLOCK: usize = 64 * 1024;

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
    /// `Kept`, and an original does not read either.
    KeptUnread,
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
    /// Whether an original is there and could not be read whole, so there is no copy to go on from.
    fn is_unread_original(&self) -> bool {
        matches!(self.step, Step::Source | Step::KeptUnread)
            && self.io.kind() != ErrorKind::NotFound
    }

    /// Whether the check of the originals met a read error, and not files that differ.
    fn is_unread_again(&self) -> bool {
        matches!(self.step, Step::Verify) && self.io.kind() != ErrorKind::InvalidData
    }

    fn refusal(self) -> Refusal {
        let cause = Cause::Io(self.io.kind());
        let error = match self.step {
            Step::Build => Error::TestBuildRefused,
            Step::Lock => return Refusal::AlreadyOpen,
            Step::Source if self.io.kind() == ErrorKind::NotFound => Error::StoreMissing,
            Step::Source => Error::StoreOpenFailed { cause },
            Step::Leftover => Error::WorkCopyCleanupFailed { cause },
            Step::Kept | Step::KeptUnread => Error::WorkCopyKept { cause: Cause::None },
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
        // Asked before the live files are read, so a copy is named also when they do not read.
        let kept = holds_more(&path, &dir);
        let before = Originals::read(&dir).map_err(|io| Failure {
            step: if kept { Step::KeptUnread } else { Step::Source },
            io,
        })?;
        if kept {
            return Err(Failure {
                step: Step::Kept,
                io: ErrorKind::AlreadyExists.into(),
            });
        }
        let mut copy = Self {
            dir,
            path,
            before,
            check,
            active: false,
            guard: None,
        };
        if let Err(failure) = copy.fill() {
            match copy.finish() {
                // An original that did not read may fail again as it is checked: the first failure says why.
                Err(again) if failure.is_unread_original() && again.is_unread_again() => {}
                other => other?,
            }
            return Err(failure);
        }
        Ok(copy)
    }

    /// The folder the copy is in.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Remove the copy and check that the originals are as they were.
    pub(crate) fn close(mut self) -> Result<(), Error> {
        self.finish().map_err(|failure| match failure.refusal() {
            Refusal::Failed(error) => error,
            _ => Error::StoreFailed { cause: Cause::None },
        })
    }

    fn fill(&mut self) -> Result<(), Failure> {
        if self.before.db.is_none() || self.before.slots.is_none() {
            return Err(Failure {
                step: Step::Source,
                io: ErrorKind::NotFound.into(),
            });
        }
        sweep(&self.path, self.check, self.guard.take()).map_err(|io| Failure {
            step: Step::Leftover,
            io,
        })?;
        self.guard = (self.check)(&self.path).map_err(|io| Failure {
            step: Step::Folder,
            io,
        })?;
        self.active = true;
        self.before.copy(&self.dir, &self.path)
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
        meep_core::failpoint!("damaged.hash")?;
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

    fn copy(&self, dir: &Path, work: &Path) -> Result<(), Failure> {
        for (name, expected) in [(DB, self.db), (WAL, self.wal)] {
            let mut source = expected
                .map(|_| Original::open(&dir.join(name)))
                .transpose()
                .map_err(|io| Failure {
                    step: Step::Source,
                    io,
                })?;
            copy_one(source.as_mut(), &work.join(name), expected).map_err(|io| Failure {
                step: match source {
                    Some(Original { failed: true, .. }) => Step::Source,
                    _ => Step::Copy,
                },
                io,
            })?;
        }
        Ok(())
    }
}

/// An original while it is copied. It remembers whether reading it failed, which is another failure than one of
/// the copy's disk.
struct Original {
    file: fs::File,
    failed: bool,
}

impl Original {
    fn open(path: &Path) -> io::Result<Original> {
        let file = fs::File::open(path)?;
        Ok(Original {
            file,
            failed: false,
        })
    }
}

impl io::Read for Original {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = meep_core::failpoint!("damaged.read")
            .and_then(|()| io::Read::read(&mut self.file, buffer));
        self.failed = matches!(&read, Err(e) if e.kind() != ErrorKind::Interrupted);
        read
    }
}

fn copy_one(source: Option<&mut Original>, to: &Path, expected: Option<Hash>) -> io::Result<()> {
    if let Some(source) = source {
        let mut target = meep_durable::create_owner_only(to)?;
        meep_core::failpoint!("damaged.created")?;
        io::copy(source, &mut target)?;
    }
    if hash(to)? != expected {
        return Err(ErrorKind::InvalidData.into());
    }
    meep_core::failpoint!("damaged.copied")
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
    /// There was none, it was removed, or there is no live data to compare it with. Or the live data cannot be
    /// read now, and a later start that can read it settles the copy.
    Settled,
    /// It holds something the live data does not, or cannot be read, so it stays and the owner is told (#273).
    Kept,
    /// The live data could not be read, so the copy stays for now. `settle` tries once more (DMG-02).
    Unread,
}

/// Whether the working copy in `work` holds anything that the live data in `dir` does not (#273; owner,
/// 2026-12-31). Each of its files must be the same as the live file, or a beginning of it as a check that was
/// cut off while copying leaves it. Lengths say too little: after later saves, or damage at equal length, the
/// live file is as long and not the same. What cannot be read counts as more, so it is kept. The shared
/// index is not compared: it holds no data, and SQLite rebuilds it (D77-A).
fn holds_more(work: &Path, dir: &Path) -> bool {
    // `sweep` answers for anything but a folder. Without live data there is nothing to compare with.
    let is_folder = work.symlink_metadata().is_ok_and(|meta| meta.is_dir());
    let no_live_data = matches!(regular(&dir.join(DB)), Ok(None));
    is_folder
        && !no_live_data
        && ![DB, WAL, JOURNAL]
            .iter()
            .all(|name| is_beginning_of(&work.join(name), &dir.join(name)).unwrap_or(false))
}

/// Whether the live file begins with all that the copy holds. A file that is not there holds nothing. Both are
/// read a block at a time, and a link is an error, never followed.
fn is_beginning_of(copy: &Path, live: &Path) -> io::Result<bool> {
    let Some(found) = regular(copy)? else {
        return Ok(true);
    };
    if regular(live)?.is_none() {
        return Ok(found.len() == 0);
    }
    let mut copy = io::BufReader::with_capacity(BLOCK, fs::File::open(copy)?);
    let mut live = io::BufReader::with_capacity(BLOCK, fs::File::open(live)?);
    loop {
        let wanted = copy.fill_buf()?;
        if wanted.is_empty() {
            return Ok(true);
        }
        let there = live.fill_buf()?;
        let both = wanted.len().min(there.len());
        if both == 0 || wanted.get(..both) != there.get(..both) {
            return Ok(false);
        }
        copy.consume(both);
        live.consume(both);
    }
}

/// After restore routing, before opening. The working copy may be the last database.
pub(crate) fn at_start(dir: &Path, _held: &StoreLock) -> Result<Leftover, Error> {
    let cleanup = |e: io::Error| Error::WorkCopyCleanupFailed {
        cause: Cause::Io(e.kind()),
    };
    let work = dir.join(WORK);
    match work.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Leftover::Settled),
        other => {
            other.map_err(cleanup)?;
        }
    }
    if holds_more(&work, dir) {
        return Ok(Leftover::Kept);
    }
    // A drive that cannot read the originals now must not keep the owner from the records that still read: the
    // copy stays where it is, and the start goes on (DMG-02).
    let Ok(before) = Originals::read(dir) else {
        return Ok(Leftover::Unread);
    };
    if before.db.is_none() {
        return Ok(Leftover::Settled);
    }
    let result = sweep(&work, start::start_folder, None).map_err(cleanup);
    before
        .verify(dir)
        .map_err(|e| Error::StoreOriginalChanged {
            cause: Cause::Io(e.kind()),
        })?;
    result.map(|()| Leftover::Settled)
}

/// Right before the store opens: the sweep once more, by the rule of `at_start`, for a start that could not read
/// the originals then. If that still cannot read, the start goes on with the copy where it is (DMG-02).
pub(crate) fn settle(dir: &Path, held: &StoreLock, found: Leftover) -> Result<Leftover, Error> {
    if found != Leftover::Unread {
        return Ok(found);
    }
    Ok(match at_start(dir, held)? {
        Leftover::Unread => Leftover::Settled,
        again => again,
    })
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
        if !(matches!(name, DB | WAL | SHM | JOURNAL)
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
