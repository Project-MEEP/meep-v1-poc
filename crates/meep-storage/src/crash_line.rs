//! The line a panic leaves (ERR-01 item 1, LOG-01 item 3; contracts/logging.md, "A panic"): the time,
//! `E-PANIC` and the place in Meep's own code. Never the message, a backtrace or a path of the computer.
//!
//! It always goes to the boot log, also while the store is open: the Diagnostic log may be locked by the
//! very thread that panicked. The next start moves it into the Diagnostic log. It is written only while
//! this program holds the store's lock, and not beside an unfinished first run or restore, as a refused
//! start's line is not. While the store is open, no restore has a step left, so what one left beside it holds
//! no line back (owner, 2026-12-31: a finished restore, an undone one, and a folder with no restore record).
//! Where no line can be written, the code and the place go to standard error.
//!
//! In a release build the process ends when the hook returns (`panic = "abort"`), so a second thread that
//! panics meanwhile waits a little for the first one's line.

use crate::boot_log::BootLog;
use crate::startup::{is_first_run_unfinished, is_unfinished};
use meep_core::log::{self, Place};
use meep_core::panic_hook;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, SystemTime};
use time::OffsetDateTime;

/// The store folder whose lock this program holds.
type Held = Mutex<Option<Folder>>;

struct Folder {
    dir: PathBuf,
    /// The store in it is open, and no restore of it has a step left.
    store_open: bool,
}

impl Folder {
    fn may_take_a_line(&self) -> bool {
        if self.store_open {
            !is_first_run_unfinished(&self.dir)
        } else {
            !is_unfinished(&self.dir)
        }
    }
}

static HELD: Held = Mutex::new(None);

/// How often, and how far apart, a crash line tries for `HELD`: one second in all. It limits only this wait;
/// a disk or a standard error that does not answer can take longer.
const TRIES: u32 = 100;
const BETWEEN_TRIES: Duration = Duration::from_millis(10);

/// Every panic of this program from here on leaves its line, and the default hook, which prints the
/// message, is gone. The program calls it before anything else.
pub fn install() {
    panic_hook::install(|place| {
        if !write_line(&HELD, utc(SystemTime::now()), place) {
            log::last_resort_panic(place);
        }
    });
}

/// This runs in the panic hook, so nothing in it may panic: that would end the process and print a message.
/// With no time there is no line.
fn write_line(held: &Held, at: Option<OffsetDateTime>, place: &Place) -> bool {
    let (Some(at), Some(held)) = (at, try_for_a_while(held)) else {
        return false;
    };
    held.as_ref().is_some_and(|folder| {
        folder.may_take_a_line()
            && BootLog::in_folder(&folder.dir)
                .append_panic(at, place.clone())
                .is_ok()
    })
}

/// The computer's clock in whole seconds of UTC, `None` before 1970 and after the year 9999, where
/// `SystemClock` panics.
fn utc(clock: SystemTime) -> Option<OffsetDateTime> {
    let since_1970 = clock.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    let seconds = i64::try_from(since_1970.as_secs()).ok()?;
    OffsetDateTime::from_unix_timestamp(seconds).ok()
}

/// Never waits for ever: nothing says that the thread which holds it can still go on.
fn try_for_a_while(held: &Held) -> Option<MutexGuard<'_, Option<Folder>>> {
    for _ in 0..TRIES {
        match held.try_lock() {
            Ok(held) => return Some(held),
            Err(TryLockError::WouldBlock) => std::thread::sleep(BETWEEN_TRIES),
            // ERR-01: a poisoned lock is not entered.
            Err(TryLockError::Poisoned(_)) => return None,
        }
    }
    None
}

/// Part of a store's lock: while it is there, a crash line may go to the boot log in its folder. The
/// program never holds two stores' locks at once. If it did, only the last one's folder would be known.
pub(crate) struct CrashFolder(PathBuf);

impl CrashFolder {
    pub(crate) fn of(dir: &Path) -> CrashFolder {
        if let Ok(mut held) = HELD.lock() {
            *held = Some(Folder {
                dir: dir.to_path_buf(),
                store_open: false,
            });
        }
        CrashFolder(dir.to_path_buf())
    }

    pub(crate) fn set_store_open(&self, store_open: bool) {
        if let Ok(mut held) = HELD.lock()
            && let Some(folder) = held.as_mut().filter(|folder| folder.dir == self.0)
        {
            folder.store_open = store_open;
        }
    }

    /// No crash line goes to this folder any more. It waits for a line that is being written.
    pub(crate) fn forget(&self) {
        if let Ok(mut held) = HELD.lock()
            && held.as_ref().is_some_and(|folder| folder.dir == self.0)
        {
            *held = None;
        }
    }
}

/// So the store's lock is not released under a line that is being written.
impl Drop for CrashFolder {
    fn drop(&mut self) {
        self.forget();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::boot_log::BOOT_FILE;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, channel};

    /// `write_line` on a thread of its own: one that waited for ever would hold up only itself.
    fn write_in_thread(held: &Arc<Held>) -> Receiver<bool> {
        let (sender, written) = channel();
        let held = Arc::clone(held);
        let now = utc(SystemTime::now());
        std::thread::spawn(move || sender.send(write_line(&held, now, &Place::of(None))));
        written
    }

    fn held_folder() -> (tempfile::TempDir, Arc<Held>) {
        let dir = tempfile::tempdir().unwrap();
        let held = Arc::new(Mutex::new(Some(Folder {
            dir: dir.path().to_path_buf(),
            store_open: false,
        })));
        (dir, held)
    }

    #[test]
    fn a_lock_that_is_never_released_costs_the_line_and_not_the_program() {
        let (dir, held) = held_folder();
        let kept = held.lock().unwrap();
        let written = write_in_thread(&held).recv_timeout(Duration::from_secs(30));
        assert_eq!(written, Ok(false));
        drop(kept);
        assert!(!dir.path().join(BOOT_FILE).exists());
    }

    #[test]
    fn a_lock_that_is_soon_released_is_waited_for() {
        let (dir, held) = held_folder();
        let kept = held.lock().unwrap();
        let written = write_in_thread(&held);
        std::thread::sleep(BETWEEN_TRIES * 5);
        drop(kept);
        assert_eq!(written.recv_timeout(Duration::from_secs(30)), Ok(true));
        assert!(dir.path().join(BOOT_FILE).exists());
    }

    /// The last second of the year 9999. The `time` crate's own conversion panics after it.
    const LAST_SECOND: u64 = 253_402_300_799;

    #[test]
    fn a_clock_that_is_far_off_costs_the_line_and_not_the_program() {
        let after = |seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        assert_eq!(utc(after(0)), Some(OffsetDateTime::UNIX_EPOCH));
        assert!(utc(after(LAST_SECOND)).is_some());
        for off in [
            after(LAST_SECOND + 1),
            SystemTime::UNIX_EPOCH - Duration::from_secs(1),
        ] {
            assert_eq!(utc(off), None);
        }
        let (dir, held) = held_folder();
        assert!(!write_line(&held, None, &Place::of(None)));
        assert!(!dir.path().join(BOOT_FILE).exists());
    }
}
