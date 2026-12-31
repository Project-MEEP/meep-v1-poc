//! The line a panic leaves (ERR-01 item 1, LOG-01 item 3; contracts/logging.md, "A panic"): the time,
//! `E-PANIC` and the place in Meep's own code. Never the message, a backtrace or a path of the computer.
//!
//! It always goes to the boot log, also while the store is open: the Diagnostic log may be locked by the
//! very thread that panicked. The next start moves it into the Diagnostic log. It is written only while
//! this program holds the store's lock, and not beside an unfinished first run or restore, as a refused
//! start's line is not. Where no line can be written, the code and the place go to standard error.
//!
//! In a release build the process ends when the hook returns (`panic = "abort"`), so a second thread that
//! panics meanwhile waits a little for the first one's line.

use crate::boot_log::BootLog;
use crate::startup::is_unfinished;
use meep_core::clock::{Clock, SystemClock};
use meep_core::log::{self, Place};
use meep_core::panic_hook;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::Duration;

/// The store folder whose lock this program holds.
type Held = Mutex<Option<PathBuf>>;

static HELD: Held = Mutex::new(None);

/// How often, and how far apart, a crash line tries for `HELD`: one second in all.
const TRIES: u32 = 100;
const BETWEEN_TRIES: Duration = Duration::from_millis(10);

/// Every panic of this program from here on leaves its line, and the default hook, which prints the
/// message, is gone. The program calls it before anything else.
pub fn install() {
    panic_hook::install(|place| {
        if !write_line(&HELD, place) {
            log::last_resort_panic(place);
        }
    });
}

/// This runs in the panic hook, so nothing in it may panic: that would end the process and print a message.
fn write_line(held: &Held, place: &Place) -> bool {
    let Some(held) = try_for_a_while(held) else {
        return false;
    };
    held.as_deref().is_some_and(|dir| {
        !is_unfinished(dir)
            && BootLog::in_folder(dir)
                .append_panic(SystemClock.now(), place.clone())
                .is_ok()
    })
}

/// Never waits for ever: nothing says that the thread which holds it can still go on.
fn try_for_a_while(held: &Held) -> Option<MutexGuard<'_, Option<PathBuf>>> {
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
            *held = Some(dir.to_path_buf());
        }
        CrashFolder(dir.to_path_buf())
    }
}

/// It waits for a line that is being written, so the store's lock is not released under it.
impl Drop for CrashFolder {
    fn drop(&mut self) {
        if let Ok(mut held) = HELD.lock()
            && held.as_ref() == Some(&self.0)
        {
            *held = None;
        }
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
        std::thread::spawn(move || sender.send(write_line(&held, &Place::of(None))));
        written
    }

    fn held_folder() -> (tempfile::TempDir, Arc<Held>) {
        let dir = tempfile::tempdir().unwrap();
        let held = Arc::new(Mutex::new(Some(dir.path().to_path_buf())));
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
}
