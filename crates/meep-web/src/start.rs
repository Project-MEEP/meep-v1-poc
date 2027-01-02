//! One start of Meep, from the store's lock to the sign-in or to the end without one (spec 002 T139,
//! T145; FR-024, FR-052, SEC-08; SHELL work order slice 10). `program.rs` is the caller.
//!
//! The order of a start:
//! 1. `take_store_lock` returns the locked store or completes a second start without opening the store.
//! 2. The caller starts in that locked folder (`StoreHolder::start`) and makes the pages. Whatever comes of
//!    it, an open store, an unfinished setup or a refusal, the holder keeps the lock, and the launch and the
//!    pages share it (`HeldStore`).
//! 3. `launch`: an address, the token, the server, the launch file, the browser, and the wait for the
//!    sign-in. It ends with an open Meep, or with the reason and whether the store is closed.
//! 4. `start_failure::tell` for a reason, which also gives the exit code.
//!
//! **How a launch ends without a sign-in** (`wind_down`; SEC-08, "The order at the end"):
//! 1. The token is dead, so nobody can sign in to a Meep that is closing.
//! 2. The server ends with all its connections, so no page holds the store any more.
//! 3. The store closes.
//! 4. The launch file goes. It tells a second start that the lock will come free, so it stays until the
//!    store is closed; and it goes under the lock, so that it can never be the next start's file.
//! 5. The lock is released. A file that cannot be removed does not keep it: its token is dead, and the
//!    next start removes it as an old one.
//!
//! An open Meep that closes (`OpenMeep::close`) ends in the same order. Only step 2 differs: the answers that
//! have begun still reach the browser, the one of the page that asked for the end among them.
//!
//! If something still uses the store at step 3, it cannot close. Then steps 4 and 5 do not happen, the
//! launch says so (`StoreEnd::StillHeld`), and the store closes and comes free when its last holder lets it
//! go, at the latest when the program ends.
//!
//! **Why it ended.** `TokenEnd::NoExchange` comes after the 60 seconds and after `Exchange::retire`. Only
//! the first is `StartFailure::NoSignIn`; whoever retires here returns the failure it retired for.

use crate::address::{BindError, bind_fresh};
use crate::launch::{Exchange, LaunchPass, TokenEnd};
use crate::launch_file::KeptLaunchFile;
use crate::launch_page::write_launch_page;
use crate::opener::{OpenerError, System, open_file};
use crate::random::RandomError;
use crate::second_start::start_or_show;
use crate::server::{End, Server, renewable};
use crate::session::Session;
use crate::show_request::Running;
use crate::start_failure::{StartFailure, StoreEnd};
use axum::Router;
use meep_storage::holder::StoreHolder;
use meep_storage::lock::StoreLock;
use meep_storage::records::Records;
use meep_storage::startup::LockedFolder;
use std::collections::HashSet;
use std::io;
use std::net::SocketAddrV4;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
#[cfg(feature = "testing")]
use tokio::task::JoinError;
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::sleep;

/// How often a launch looks whether the token has ended and whether the opener has returned.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// How often the open Meep checks for requests or a token ending.
const CHECK_REQUESTS: Duration = Duration::from_millis(500);

/// The first step of a start: the locked folder of the store in `store`. It blocks its thread while it
/// waits for an answer or a free store, up to 70 seconds plus the final try and browser call. On a Mac it refuses
/// before it touches anything (D203, Q7). Only while a sign counts, after 3 seconds,
/// the program can show `start_failure::tell_waiting` once via `say_waiting`.
///
/// `Ok(None)` is a completed second start. Exit successfully without opening the store.
/// # Errors
/// Refuses unsupported platforms, unavailable folders, an uncertain lock, an unanswered request,
/// a failed random source or a known failure to open the browser.
pub fn take_store_lock(
    system: System,
    store: &Path,
    launch_folder: &Path,
    say_waiting: impl FnMut(),
) -> Result<Option<LockedFolder>, StartFailure> {
    if system == System::MacOs {
        return Err(StartFailure::NotOnMacs);
    }
    // The wait itself looks for a launch file. Judge before even that look.
    #[cfg(windows)]
    let held = {
        // A first start has neither Meep nor its two children.
        let [parent, launch] = crate::launch_folders::guard_at(launch_folder)
            .map_err(|(path, _)| StartFailure::FolderRefused(path.to_owned()))?
            .into_pair();
        let store_guard = meep_durable::private_folder(store)
            .map_err(|_| StartFailure::FolderRefused(store.to_owned()))?;
        [store_guard, parent, launch]
    };
    let Some(locked) = start_or_show(store, launch_folder, say_waiting, open_file)? else {
        return Ok(None);
    };
    #[cfg(windows)]
    let locked = locked.holding_folders(held);
    Ok(Some(locked))
}

/// What holds the store's lock while a launch serves its pages.
pub trait HeldStore {
    /// Runs `step`, which must happen under the lock. `None` when there is no lock to lend.
    fn with_lock<T>(&self, step: impl FnOnce(&StoreLock) -> T) -> Option<T>;

    /// Whether a page has asked for the end of Meep.
    fn close_asked(&self) -> bool;

    /// Closes the store and gives the lock back. `None` when something still uses the store: then it is
    /// not closed yet. It closes and its lock comes free when the last holder lets it go, at the latest
    /// when the program ends.
    fn close(self) -> Option<StoreLock>;
}

/// The one owner of the store, as the program's launch and its pages share it.
impl HeldStore for Arc<StoreHolder> {
    fn with_lock<T>(&self, step: impl FnOnce(&StoreLock) -> T) -> Option<T> {
        StoreHolder::with_lock(self, step)
    }

    fn close_asked(&self) -> bool {
        StoreHolder::close_asked(self)
    }

    fn close(self) -> Option<StoreLock> {
        StoreHolder::close(&self)
    }
}

/// The record store alone, as the browser trial's pages share it. None of them asks for the end.
impl HeldStore for Arc<Records> {
    fn with_lock<T>(&self, step: impl FnOnce(&StoreLock) -> T) -> Option<T> {
        self.store_lock().map(step)
    }

    fn close_asked(&self) -> bool {
        false
    }

    fn close(self) -> Option<StoreLock> {
        Arc::into_inner(self).and_then(Records::close)
    }
}

/// A launch file on the disk.
pub trait WrittenFile: Send + Sync {
    fn path(&self) -> &Path;
    /// Removes the file under the lock it was written under. Trying again is safe.
    fn remove(&self, lock: &StoreLock) -> io::Result<()>;
}

impl WrittenFile for KeptLaunchFile {
    fn path(&self) -> &Path {
        KeptLaunchFile::path(self)
    }

    fn remove(&self, lock: &StoreLock) -> io::Result<()> {
        KeptLaunchFile::remove(self, lock)
    }
}

/// The launch file was not written whole. `leftover` is a file that could not be removed again.
pub struct NotWritten {
    pub failure: StartFailure,
    pub leftover: Option<Box<dyn WrittenFile>>,
}

type Begin = dyn FnOnce() -> Result<(Arc<Exchange>, LaunchPass), RandomError> + Send;
type Write = dyn FnOnce(&StoreLock, LaunchPass, SocketAddrV4) -> Result<Box<dyn WrittenFile>, NotWritten>
    + Send;
type Open = dyn FnOnce(&Path) -> Result<(), OpenerError> + Send;

/// What a launch asks of the computer. The program has one, `Computer::real`; only this crate's own
/// tests can hand in another (`testing::launch_on`, `program::testing::run_at`).
pub struct Computer {
    /// Makes the token, whose 60 seconds start then.
    pub begin: Box<Begin>,
    /// Writes the launch file.
    pub write: Box<Write>,
    /// Shows the launch file in the browser. It may block its thread.
    pub open: Box<Open>,
}

impl Computer {
    /// This computer, with its launch files in `launch_folder`.
    pub fn real(launch_folder: PathBuf) -> Self {
        Self {
            begin: Box::new(|| {
                Exchange::begin().map(|(exchange, pass)| (Arc::new(exchange), pass))
            }),
            write: Box::new(move |lock, pass, address| {
                write_kept_file(lock, &launch_folder, pass, address)
            }),
            open: Box::new(open_file),
        }
    }
}

/// Old launch files that could not be removed are not reported: their tokens are dead, and the next
/// start tries again.
fn write_kept_file(
    lock: &StoreLock,
    folder: &Path,
    pass: LaunchPass,
    address: SocketAddrV4,
) -> Result<Box<dyn WrittenFile>, NotWritten> {
    match write_launch_page(lock, folder, pass, address) {
        Ok(written) => Ok(Box::new(written.file.keep())),
        Err(error) => Err(NotWritten {
            failure: StartFailure::of_file(&error, folder),
            leftover: error
                .leftover()
                .map(|file| Box::new(file) as Box<dyn WrittenFile>),
        }),
    }
}

/// How a launch ended.
pub enum Launched<S: HeldStore> {
    /// A browser has signed in, and Meep goes on.
    Open(OpenMeep<S>),
    /// Nobody can sign in any more. Whether the store is closed and its lock released is in `store`.
    Stopped {
        failure: StartFailure,
        store: StoreEnd,
    },
}

/// What a launch has started so far, and what therefore has to end.
#[derive(Default)]
struct Begun {
    server: Option<Server>,
    running: Option<Running>,
    file: Option<Box<dyn WrittenFile>>,
    used: Vec<Box<dyn WrittenFile>>,
}

/// A Meep that a browser has signed in to. Dropping it ends the server, but not in the order of `close`.
pub struct OpenMeep<S: HeldStore> {
    store: S,
    begun: Begun,
}

impl<S: HeldStore> OpenMeep<S> {
    /// Keep the same pages and session. A later timeout ends just that
    /// launch. No await splits publication from saving the removal handle.
    /// It returns when a page has asked for the end, within one check: then call `close`.
    pub async fn run(&mut self) {
        loop {
            sleep(CHECK_REQUESTS).await;
            if self.store.close_asked() {
                return;
            }
            self.retry_cleanup();
            if self.begun.file.is_some() {
                if !self.begun.running.as_mut().is_some_and(Running::finished) {
                    continue;
                }
                self.remove_used_file();
            }
            if let Some(running) = &mut self.begun.running {
                let answered = self.store.with_lock(|lock| running.answer(lock));
                self.begun.file = answered
                    .flatten()
                    .map(|file| Box::new(file) as Box<dyn WrittenFile>);
            }
        }
    }

    /// Ends the server after its last answers, closes the store and releases it, unless something still uses
    /// the store.
    pub async fn close(self) -> StoreEnd {
        wind_down(self.store, self.begun, End::AfterLastAnswers).await
    }

    // A dead token's file may be busy. Keep its cleanup independent
    // of the one current exchange, including while another tab signs in.
    fn remove_used_file(&mut self) {
        if let Some(file) = self.begun.file.take()
            && self.store.with_lock(|lock| file.remove(lock).is_ok()) != Some(true)
        {
            self.begun.used.push(file);
        }
    }

    fn retry_cleanup(&mut self) {
        let used = &mut self.begun.used;
        self.store
            .with_lock(|lock| used.retain(|file| file.remove(lock).is_err()));
    }
}

/// Opens Meep in the owner's browser: serves `pages` on a fresh address, writes the launch file into
/// `launch_folder`, shows it, and waits until a browser signs in or the token's 60 seconds are over.
///
/// `store` is all that may keep the store open, apart from `pages`: whatever else holds on to it keeps
/// it from closing.
pub async fn launch<S: HeldStore>(store: S, pages: Router, launch_folder: &Path) -> Launched<S> {
    let computer = Computer::real(launch_folder.to_path_buf());
    launch_with(store, pages, computer).await
}

/// The same on the given `computer`.
pub(crate) async fn launch_with<S: HeldStore>(
    store: S,
    pages: Router,
    computer: Computer,
) -> Launched<S> {
    let bound = bind_fresh(&mut HashSet::new()).await;
    launch_on(bound, store, pages, computer).await
}

async fn launch_on<S: HeldStore>(
    bound: Result<(TcpListener, SocketAddrV4), BindError>,
    store: S,
    pages: Router,
    computer: Computer,
) -> Launched<S> {
    let mut begun = Begun::default();
    match sign_in(bound, &store, pages, computer, &mut begun).await {
        Ok(()) => {
            let mut open = OpenMeep { store, begun };
            open.remove_used_file();
            Launched::Open(open)
        }
        Err(failure) => {
            let store = wind_down(store, begun, End::AtOnce).await;
            Launched::Stopped { failure, store }
        }
    }
}

/// Everything up to the sign-in. After an error the token is dead or was never handed out.
async fn sign_in<S: HeldStore>(
    bound: Result<(TcpListener, SocketAddrV4), BindError>,
    store: &S,
    pages: Router,
    computer: Computer,
    begun: &mut Begun,
) -> Result<(), StartFailure> {
    let (listener, address) = bound?;
    let session = Session::generate()?;
    // Directly before the file is written: a second start reads the file's date as the token's.
    let Computer { begin, write, open } = computer;
    let (exchange, pass) = begin()?;
    let (router, current) = renewable(pages, address, session, Arc::clone(&exchange));
    begun.server = Some(Server::start(listener, router));

    let written = store.with_lock(|lock| write(lock, pass, address));
    let path = match written.ok_or(StartFailure::NoLock)? {
        Ok(file) => begun.file.insert(file).path().to_path_buf(),
        Err(not_written) => {
            // No browser was given the file, so a sign-in could only be somebody else's: Meep stops
            // whatever the answer is.
            exchange.retire();
            begun.file = not_written.leftover;
            return Err(not_written.failure);
        }
    };
    let folder = path.parent().ok_or(StartFailure::NoLock)?.to_owned();
    let opening = spawn_blocking(move || {
        open(&path).map_err(|error| {
            let folder = path.parent().unwrap_or(&path);
            StartFailure::of_opener(error, folder)
        })
    });
    wait_for_sign_in(&exchange, opening).await?;
    begun.running = Some(Running::signed_in(folder, address, current));
    Ok(())
}

/// Waits for the end of the token. The opener is watched beside it, because it may run for as long as
/// the browser does. The time is the exchange's own: nothing here counts the 60 seconds a second time.
async fn wait_for_sign_in(
    exchange: &Exchange,
    opening: JoinHandle<Result<(), Option<StartFailure>>>,
) -> Result<(), StartFailure> {
    let mut opening = Some(opening);
    loop {
        if let Some(opened) = opening.take_if(|opening| opening.is_finished()) {
            let opened = opened.await;
            #[cfg(feature = "testing")]
            let opened = surface_panic(opened);
            // A browser that signed in before the opener failed was opened all the same.
            if let Ok(Err(Some(failure))) = opened
                && exchange.retire() == TokenEnd::NoExchange
            {
                return Err(failure);
            }
        }
        match exchange.end_if_due() {
            TokenEnd::NotYet { left } => sleep(left.min(LOOK_AGAIN)).await,
            TokenEnd::Exchanged => return Ok(()),
            TokenEnd::NoExchange => return Err(StartFailure::NoSignIn),
        }
    }
}

/// Under `testing` only: a panic of the opener goes on in the waiting task, so a test fails at once with
/// the panic's own message and not after the token's 60 seconds with `NoSignIn`. A release build never
/// has this (FOUND-07; `lib.rs`): it ends at the panic itself (`panic = "abort"`).
#[cfg(feature = "testing")]
fn surface_panic<T>(joined: Result<T, JoinError>) -> Result<T, JoinError> {
    match joined {
        Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
        other => other,
    }
}

/// The end of a Meep, in the order the module text explains.
async fn wind_down<S: HeldStore>(store: S, begun: Begun, end: End) -> StoreEnd {
    if let Some(running) = begun.running {
        running.retire();
    }
    if let Some(server) = begun.server {
        server.end(end).await;
    }
    // Without the lock the file stays: it goes with the next start, once the store is free.
    let Some(lock) = store.close() else {
        return StoreEnd::StillHeld;
    };
    for file in begun.file.into_iter().chain(begun.used) {
        let _ = file.remove(&lock);
    }
    drop(lock);
    StoreEnd::Released
}

/// A launch on the test's own computer. Only under the test-only feature `testing`, which no release
/// build can have (FOUND-07; `lib.rs`).
#[cfg(feature = "testing")]
pub mod testing {
    use super::{BindError, Computer, HeldStore, Launched, Router, SocketAddrV4, TcpListener};

    pub async fn launch_on<S: HeldStore>(
        bound: Result<(TcpListener, SocketAddrV4), BindError>,
        store: S,
        pages: Router,
        computer: Computer,
    ) -> Launched<S> {
        super::launch_on(bound, store, pages, computer).await
    }
}

// SEC-08 point 7. A later unused launch expires without ending Meep.
#[cfg(all(test, feature = "testing", any(windows, target_os = "linux")))]
#[tokio::test]
async fn run_removes_the_later_file_on_expiry() {
    use crate::launch::{Current, testing::begin_with_clock};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Instant;
    struct Store(StoreLock);
    impl HeldStore for Store {
        fn with_lock<T>(&self, step: impl FnOnce(&StoreLock) -> T) -> Option<T> {
            Some(step(&self.0))
        }
        fn close_asked(&self) -> bool {
            false
        }
        fn close(self) -> Option<StoreLock> {
            Some(self.0)
        }
    }
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("launch");
    let _guards = crate::launch_folders::guard(&folder).unwrap();
    let meep_storage::lock::LockOutcome::Acquired(lock) = meep_storage::lock::acquire(root.path())
    else {
        panic!()
    };
    let seconds = Arc::new(AtomicU64::new(0));
    let clock = seconds.clone();
    let zero = Instant::now();
    let (exchange, pass) =
        begin_with_clock(move || zero + Duration::from_secs(clock.load(Ordering::SeqCst))).unwrap();
    let address = "127.0.0.1:12345".parse().unwrap();
    let page = crate::launch_page::page_for(pass, address);
    let file = crate::launch_file::write_launch_file(&lock, &folder, page.as_bytes())
        .unwrap()
        .file
        .keep();
    let path = file.path().to_owned();
    let current = Current::first(exchange.into());
    let running = Running::signed_in(folder, address, current.clone()).with_pending_launch();
    let mut open = OpenMeep {
        store: Store(lock),
        begun: Begun {
            running: Some(running),
            file: Some(Box::new(file)),
            ..Begun::default()
        },
    };
    seconds.store(59, Ordering::SeqCst);
    let observe = async {
        sleep(CHECK_REQUESTS * 2).await;
        assert!(path.exists());
        seconds.store(60, Ordering::SeqCst);
        while path.exists() {
            sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(current.get().end_if_due(), TokenEnd::NoExchange);
    };
    tokio::select! {
        _ = open.run() => panic!("session ended"),
        done = tokio::time::timeout(Duration::from_secs(5), observe) => done.unwrap(),
    }
    assert_eq!(open.close().await, StoreEnd::Released);
}
