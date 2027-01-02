//! Why a start ended without an open Meep, and how the owner is told (spec 002 T145; FR-035, R10, N2, N3,
//! SEC-08; owner decision D30-A). Every failure has one text from the catalog. It goes
//! to standard error, and to a small page in the browser when a page can still be of use; the program
//! then ends with `REFUSED_EXIT`.

use crate::address::BindError;
use crate::launch_file::LaunchFileError;
use crate::message_page;
use crate::opener::OpenerError;
use crate::random::RandomError;
use crate::refusal::{report, write_text};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::lock::{self, LockOutcome};
use meep_storage::startup::Refusal;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

/// How long a Meep that nobody signed in to waits, after it has released the store, before it looks
/// whether another start has opened (SEC-08, "The closing message").
const PAUSE_BEFORE_LOOK: Duration = Duration::from_secs(3);

/// The diagnostic codes of a start (`contracts/diagnostic-codes.md`). Permanent once shipped.
mod codes {
    pub const NO_ADDRESS: &str = "E-WEB-NO-ADDRESS";
    pub const PORT_NOT_EXCLUSIVE: &str = "E-WEB-PORT-NOT-EXCLUSIVE";
    pub const NO_RANDOM: &str = "E-WEB-NO-RANDOM";
    pub const NO_BROWSER: &str = "E-LAUNCH-NO-BROWSER";
    pub const FOLDER_REFUSED: &str = "E-LAUNCH-FOLDER-REFUSED";
    pub const FOLDER_NOT_JUDGED: &str = "E-LAUNCH-FOLDER-NOT-JUDGED";
    pub const NO_LOCK: &str = "E-LAUNCH-NO-LOCK";
    pub const NO_DATA_FOLDER: &str = "E-LAUNCH-NO-DATA-FOLDER";
    pub const NO_RUNTIME: &str = "E-WEB-NO-RUNTIME";
}

/// Whether this program has let go of its store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "a store that is still held is not closed, and its last holder in this program releases it"]
pub enum StoreEnd {
    /// The store is closed and its lock released, or this start never had it.
    Released,
    /// Something in this program still used the store, so the launch did not close it. It closes and
    /// its lock comes free when the last holder lets it go, at the latest when the program ends.
    StillHeld,
}

/// Why a start ended without an open Meep.
#[derive(Clone, PartialEq, Eq)]
pub enum StartFailure {
    /// Meep does not launch on macOS yet (D203, Q7).
    NotOnMacs,
    /// This computer does not say where programs keep their data (`store_dir`).
    NoDataFolder,
    /// The operating system did not give the server its threads.
    NoRuntime,
    /// The store was not opened.
    Refused(Refusal),
    /// No fresh address could be opened (N3).
    NoAddress,
    /// Windows did not give the port to Meep alone (L4).
    PortNotExclusive,
    /// The operating system gave no random bytes (L2, I6).
    NoRandom,
    /// The launch file could not be written into this folder, or the folder is not private.
    FolderRefused(PathBuf),
    /// The launch folder could not be judged private. macOS lacks a folder check.
    FolderNotJudged,
    /// The caller's store has no lock to write the launch file under: a fault in Meep.
    NoLock,
    /// The browser could not be opened.
    NoBrowser,
    /// No browser signed in within the token's 60 seconds (SEC-08).
    NoSignIn,
}

impl fmt::Debug for StartFailure {
    /// Without the launch folder: its path can hold a user's name. Only the owner's text names it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotOnMacs => "NotOnMacs",
            Self::NoDataFolder => "NoDataFolder",
            Self::NoRuntime => "NoRuntime",
            Self::Refused(refusal) => return write!(f, "Refused({refusal:?})"),
            Self::NoAddress => "NoAddress",
            Self::PortNotExclusive => "PortNotExclusive",
            Self::NoRandom => "NoRandom",
            Self::FolderRefused(_) => "FolderRefused(..)",
            Self::FolderNotJudged => "FolderNotJudged",
            Self::NoLock => "NoLock",
            Self::NoBrowser => "NoBrowser",
            Self::NoSignIn => "NoSignIn",
        })
    }
}

impl From<Refusal> for StartFailure {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<RandomError> for StartFailure {
    fn from(_: RandomError) -> Self {
        Self::NoRandom
    }
}

impl From<BindError> for StartFailure {
    fn from(error: BindError) -> Self {
        match error {
            BindError::NoFreshAddress => Self::NoAddress,
            BindError::UnsupportedPlatform => Self::NotOnMacs,
            BindError::ExclusivePortNotSet => Self::PortNotExclusive,
            BindError::RandomSource(error) => error.into(),
        }
    }
}

/// Where the text is shown, beside standard error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Page,
    /// The page would need the very thing that failed. On a Mac, where nothing may be made and no page
    /// can be written yet, neither.
    Nothing,
    /// A page, unless another start has opened Meep in the meantime.
    PageUnlessReopened,
}

impl StartFailure {
    /// Why the launch file in `folder` could not be written.
    pub(crate) fn of_file(error: &LaunchFileError<'_>, folder: &Path) -> Self {
        match error {
            LaunchFileError::Random(_) => Self::NoRandom,
            LaunchFileError::FolderNotJudged => Self::FolderNotJudged,
            LaunchFileError::Folder(_)
            | LaunchFileError::AlreadyExists { .. }
            | LaunchFileError::NotOwnerOnly { .. }
            | LaunchFileError::Write { .. } => Self::FolderRefused(folder.to_path_buf()),
        }
    }

    /// Why the launch file in `folder` could not be opened. `None` when the browser may still have it:
    /// then only the token's time tells.
    pub(crate) fn of_opener(error: OpenerError, folder: &Path) -> Option<Self> {
        match error {
            // A folder that is not on a drive of this computer: the browser is not at fault.
            OpenerError::NotAFilePath => Some(Self::FolderRefused(folder.to_path_buf())),
            OpenerError::NoSearchPath | OpenerError::CannotStart(_) | OpenerError::Failed => {
                Some(Self::NoBrowser)
            }
            OpenerError::OutcomeUnknown => None,
        }
    }

    /// The owner's text for this failure.
    pub fn message(&self) -> OwnerMessage {
        let with_code = |id, code: &str| OwnerMessage {
            id,
            args: vec![("code", code.to_string())],
        };
        let plain = |id| OwnerMessage {
            id,
            args: Vec::new(),
        };
        match self {
            Self::NotOnMacs => plain(MessageId::StartNotOnMacs),
            Self::NoDataFolder => with_code(MessageId::InternalError, codes::NO_DATA_FOLDER),
            Self::NoRuntime => with_code(MessageId::InternalError, codes::NO_RUNTIME),
            Self::Refused(refusal) => refusal.message(),
            Self::NoAddress => with_code(MessageId::StartNoAddress, codes::NO_ADDRESS),
            Self::PortNotExclusive => {
                with_code(MessageId::StartNoAddress, codes::PORT_NOT_EXCLUSIVE)
            }
            Self::NoRandom => with_code(MessageId::InternalError, codes::NO_RANDOM),
            Self::FolderRefused(folder) => OwnerMessage {
                id: MessageId::StartFolderRefused,
                args: vec![
                    ("folder", folder.display().to_string()),
                    ("code", codes::FOLDER_REFUSED.to_string()),
                ],
            },
            Self::FolderNotJudged => with_code(MessageId::InternalError, codes::FOLDER_NOT_JUDGED),
            Self::NoLock => with_code(MessageId::InternalError, codes::NO_LOCK),
            Self::NoBrowser => with_code(MessageId::StartNoBrowser, codes::NO_BROWSER),
            Self::NoSignIn => plain(MessageId::StartNoSignIn),
        }
    }

    fn screen(&self) -> Screen {
        match self {
            Self::NotOnMacs
            | Self::NoDataFolder
            | Self::NoBrowser
            | Self::FolderRefused(_)
            | Self::FolderNotJudged => Screen::Nothing,
            Self::NoSignIn => Screen::PageUnlessReopened,
            Self::Refused(_)
            | Self::NoRuntime
            | Self::NoAddress
            | Self::PortNotExclusive
            | Self::NoRandom
            | Self::NoLock => Screen::Page,
        }
    }
}

/// Tells the owner why the start of the store in `store` ended, and gives the program's exit code. The
/// text goes to `err` at once. After a start that nobody signed in to, a page follows 3 seconds later,
/// and only if no other Meep has the store by then: the owner may have opened Meep again, and the page
/// would be wrong beside it (SEC-08).
///
/// `store_end` is what the launch gave, or `Released` for a start that never had the store. A lock this
/// program still holds would look like another Meep's. No other can have opened then, so nothing is
/// looked at and the page shows.
///
/// It blocks its thread.
pub fn tell(
    failure: &StartFailure,
    store_end: StoreEnd,
    store: &Path,
    launch_folder: &Path,
    err: &mut dyn Write,
) -> ExitCode {
    tell_after(failure, store_end, store, err, |message| {
        // The text is on `err` already, and there is no other place to show it.
        let _ = message_page::show(launch_folder, message);
    })
}

fn tell_after(
    failure: &StartFailure,
    store_end: StoreEnd,
    store: &Path,
    err: &mut dyn Write,
    show: impl FnOnce(&OwnerMessage),
) -> ExitCode {
    let reopened = || {
        store_end == StoreEnd::Released && {
            thread::sleep(PAUSE_BEFORE_LOOK);
            is_held(store)
        }
    };
    tell_with(failure, err, reopened, show)
}

/// Tells the owner that this start waits for another Meep to close: on `err`, and as a page. It is no
/// failure, so it gives no exit code. The browser may take a few seconds, in which nobody tries the lock.
pub fn tell_waiting(launch_folder: &Path, err: &mut dyn Write) {
    tell_waiting_with(err, |message| {
        // The text is on `err` already, and there is no other place to show it.
        let _ = message_page::show(launch_folder, message);
    });
}

fn tell_waiting_with(err: &mut dyn Write, show: impl FnOnce(&OwnerMessage)) {
    let message = waiting_message();
    write_text(&message, err);
    show(&message);
}

fn waiting_message() -> OwnerMessage {
    OwnerMessage {
        id: MessageId::StartWaiting,
        args: Vec::new(),
    }
}

/// One look at the store's lock. A lock the look gets is released before this returns.
fn is_held(store: &Path) -> bool {
    matches!(lock::acquire(store), LockOutcome::Held)
}

fn tell_with(
    failure: &StartFailure,
    err: &mut dyn Write,
    reopened: impl FnOnce() -> bool,
    show: impl FnOnce(&OwnerMessage),
) -> ExitCode {
    let message = failure.message();
    let code = report(&message, err);
    let shows = match failure.screen() {
        Screen::Page => true,
        Screen::Nothing => false,
        Screen::PageUnlessReopened => !reopened(),
    };
    if shows {
        show(&message);
    }
    code
}

/// `tell` with the test's own look and page, for this crate's own tests. Only under the test-only
/// feature `testing`, which no release build can have (FOUND-07; `lib.rs`).
#[cfg(feature = "testing")]
pub mod testing {
    use super::{ExitCode, OwnerMessage, StartFailure, Write};

    pub fn tell_with(
        failure: &StartFailure,
        err: &mut dyn Write,
        reopened: impl FnOnce() -> bool,
        show: impl FnOnce(&OwnerMessage),
    ) -> ExitCode {
        super::tell_with(failure, err, reopened, show)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_file::Cleanup;
    use meep_durable::PrivateFolderError;
    use std::io;
    use std::time::Instant;

    fn folder() -> PathBuf {
        PathBuf::from("made-up")
    }

    #[test]
    fn each_failure_of_the_launch_file_is_told_apart() {
        let refused = StartFailure::FolderRefused(folder());
        let write = LaunchFileError::Write {
            source: io::Error::from(io::ErrorKind::StorageFull),
            cleanup: Cleanup::Removed,
            old_files: Vec::new(),
        };
        let not_owner_only = LaunchFileError::NotOwnerOnly {
            cleanup: Cleanup::Removed,
            old_files: Vec::new(),
        };
        let taken = LaunchFileError::AlreadyExists {
            old_files: Vec::new(),
        };
        let shut_out = LaunchFileError::Folder(PrivateFolderError::OwnerShutOut(0o500));
        for error in [write, not_owner_only, taken, shut_out] {
            assert_eq!(StartFailure::of_file(&error, &folder()), refused);
        }
        let not_judged = StartFailure::of_file(&LaunchFileError::FolderNotJudged, &folder());
        assert_eq!(not_judged, StartFailure::FolderNotJudged);
    }

    /// Only an opener that surely showed nothing ends the start. `OutcomeUnknown` may have shown it.
    #[test]
    fn an_opener_whose_end_is_unknown_is_no_failure() {
        let of = |error| StartFailure::of_opener(error, &folder());
        assert_eq!(of(OpenerError::OutcomeUnknown), None);
        for error in [
            OpenerError::NoSearchPath,
            OpenerError::CannotStart(io::ErrorKind::NotFound),
            OpenerError::Failed,
        ] {
            assert_eq!(of(error), Some(StartFailure::NoBrowser));
        }
        let elsewhere = of(OpenerError::NotAFilePath);
        assert_eq!(elsewhere, Some(StartFailure::FolderRefused(folder())));
    }

    #[test]
    fn each_failure_of_the_address_is_told_apart() {
        for (error, failure) in [
            (BindError::NoFreshAddress, StartFailure::NoAddress),
            (BindError::UnsupportedPlatform, StartFailure::NotOnMacs),
            (
                BindError::ExclusivePortNotSet,
                StartFailure::PortNotExclusive,
            ),
        ] {
            assert_eq!(StartFailure::from(error), failure);
        }
    }

    /// SEC-08, "The closing message", with the real look at the lock. A lock the look got is free again
    /// before the page shows, or the next start would meet it. On Linux a child that another test launches
    /// at that moment has a copy of the look's lock until its exec, so the whole message is tried again for a
    /// while; a lock that the look keeps fails at the end of it.
    #[test]
    fn closing_message_shows_as_a_page_when_the_lock_is_free_or_cannot_be_told() {
        let root = tempfile::tempdir().unwrap();
        let shows = |store: &Path| {
            let (mut err, mut shown) = (Vec::new(), None);
            let look = || is_held(store);
            let code = tell_with(&StartFailure::NoSignIn, &mut err, look, |_| {
                shown = Some(lock::acquire(store));
            });
            assert_eq!(code, ExitCode::from(crate::refusal::REFUSED_EXIT));
            assert!(!err.is_empty());
            shown
        };
        const FREE_DEADLINE: Duration = Duration::from_secs(10);
        let start = Instant::now();
        let free = loop {
            match shows(root.path()) {
                Some(LockOutcome::Acquired(lock)) => break lock,
                other => assert!(
                    start.elapsed() < FREE_DEADLINE,
                    "no page with a free lock within {FREE_DEADLINE:?}: {other:?}"
                ),
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(shows(root.path()).is_none(), "held");
        drop(free);
        let cannot_tell = shows(&root.path().join("no-such-store"));
        assert!(matches!(cannot_tell, Some(LockOutcome::CannotTell(_))));
    }

    /// A store this program could not close: its own lock is not another Meep's, so the page shows, and
    /// without the 3 seconds. With the same lock in another Meep's hands it does not.
    #[test]
    fn a_lock_this_program_still_holds_is_not_taken_for_another_meeps() {
        let root = tempfile::tempdir().unwrap();
        let _held = lock::acquire(root.path());
        let shows = |store_end| {
            let mut shown = false;
            let show = |_: &OwnerMessage| shown = true;
            let failure = StartFailure::NoSignIn;
            let code = tell_after(
                &failure,
                store_end,
                root.path(),
                &mut Vec::<u8>::new(),
                show,
            );
            assert_eq!(code, ExitCode::from(crate::refusal::REFUSED_EXIT));
            shown
        };
        let began = Instant::now();
        assert!(shows(StoreEnd::StillHeld));
        assert!(began.elapsed() < PAUSE_BEFORE_LOOK);
        assert!(!shows(StoreEnd::Released));
    }

    #[test]
    fn debug_does_not_show_the_launch_folder() {
        let shown = format!("{:?}", StartFailure::FolderRefused(folder()));
        assert_eq!(shown, "FolderRefused(..)");
        let refusal = StartFailure::Refused(Refusal::AlreadyOpen);
        assert_eq!(format!("{refusal:?}"), "Refused(AlreadyOpen)");
    }

    /// D203: a start on a Mac touches nothing, and saying so makes no folder for the page either.
    #[test]
    fn a_refusal_on_a_mac_makes_no_folder() {
        let root = tempfile::tempdir().unwrap();
        let launch_folder = root.path().join("launch");
        let mut err = Vec::new();
        let code = tell(
            &StartFailure::NotOnMacs,
            StoreEnd::Released,
            root.path(),
            &launch_folder,
            &mut err,
        );
        assert_eq!(code, ExitCode::from(crate::refusal::REFUSED_EXIT));
        assert!(!err.is_empty());
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_wait_is_told_in_one_line_and_as_a_page() {
        let (mut err, mut shown) = (Vec::new(), None);
        tell_waiting_with(&mut err, |message| shown = Some(message.clone()));
        let text = crate::i18n::render(&waiting_message()).unwrap();
        assert_eq!(String::from_utf8(err).unwrap(), text + "\n");
        assert_eq!(shown, Some(waiting_message()));
    }

    /// The same through `tell_waiting` itself, with the real page. The opener of a test build panics once the page is
    /// written, so no browser opens. Not on macOS, where the folder is not judged and no page is written. (Breaks: the
    /// page left out, or written into another folder; the text not on `err`.)
    #[cfg(all(feature = "testing", not(target_os = "macos")))]
    #[test]
    fn a_wait_puts_its_page_into_the_launch_folder() {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("Meep");
        assert!(meep_durable::private_folder(&parent).is_ok());
        let launch_folder = parent.join("launch");
        let mut err = Vec::new();
        let told = catch_unwind(AssertUnwindSafe(|| tell_waiting(&launch_folder, &mut err)));
        assert!(told.is_err(), "the browser was not asked for");
        let text = crate::i18n::render(&waiting_message()).unwrap();
        let page = std::fs::read_to_string(launch_folder.join("meep-message.html")).unwrap();
        assert!(page.contains(&crate::launch_page::escaped(&text)));
        assert_eq!(String::from_utf8(err).unwrap(), text + "\n");
    }

    /// The whole of it on this computer. The store is held, so nothing is shown. A fault in this opens no
    /// browser either: the opener of a test build panics.
    #[test]
    fn the_look_comes_3_seconds_after_the_text() {
        let root = tempfile::tempdir().unwrap();
        let nowhere = root.path().join("no-such-folder").join("launch");
        let _other = lock::acquire(root.path());
        let (mut err, began) = (Vec::new(), Instant::now());
        let code = tell(
            &StartFailure::NoSignIn,
            StoreEnd::Released,
            root.path(),
            &nowhere,
            &mut err,
        );
        assert!(began.elapsed() >= Duration::from_secs(3));
        assert_eq!(code, ExitCode::from(crate::refusal::REFUSED_EXIT));
        assert!(!err.is_empty());
    }
}
