//! A start of Meep, to the sign-in or to its end without one (spec 002 T139, T145; FR-024, FR-035,
//! FR-052, SEC-08; SHELL work order slice 10).
//!
//! The browser is a test double. The server, guard, sign-in and locks are real.
//! The full real-file scenario runs on Linux. Windows exercises the real
//! writer and cleanup under the lock in a separate test.
//!
//! macOS is left out, but for the one test of it, because Meep does not launch there. No assertion
//! prints a request, an answer or a secret.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(not(target_os = "macos"))]
mod support;

use meep_core::errors::Error;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::startup::Refusal;
use meep_web::i18n::render;
use meep_web::opener::System;
use meep_web::refusal::REFUSED_EXIT;
use meep_web::start::take_store_lock;
use meep_web::start_failure::StartFailure;
use meep_web::start_failure::testing::tell_with;
use std::path::PathBuf;
use std::process::ExitCode;

/// Every failure of a start, the text and the values it is told with, and whether a page shows it.
fn each_failure() -> Vec<(StartFailure, MessageId, Vec<&'static str>, bool)> {
    use MessageId::{
        InternalError, StartFolderRefused, StartNoAddress, StartNoBrowser, StartNoSignIn,
        StartNotOnMacs, StoreAlreadyOpen, StoreVersionTooNew,
    };
    let folder = StartFailure::FolderRefused(PathBuf::from("made-up-folder"));
    let too_new = StartFailure::Refused(Refusal::Failed(Error::StoreTooNew));
    let already_open = StartFailure::Refused(Refusal::AlreadyOpen);
    vec![
        (StartFailure::NotOnMacs, StartNotOnMacs, vec![], false),
        (already_open, StoreAlreadyOpen, vec![], true),
        (too_new, StoreVersionTooNew, vec![], true),
        (
            StartFailure::NoAddress,
            StartNoAddress,
            vec!["E-WEB-NO-ADDRESS"],
            true,
        ),
        (
            StartFailure::PortNotExclusive,
            StartNoAddress,
            vec!["E-WEB-PORT-NOT-EXCLUSIVE"],
            true,
        ),
        (
            StartFailure::NoRandom,
            InternalError,
            vec!["E-WEB-NO-RANDOM"],
            true,
        ),
        (
            StartFailure::NoLock,
            InternalError,
            vec!["E-LAUNCH-NO-LOCK"],
            true,
        ),
        (
            folder,
            StartFolderRefused,
            vec!["made-up-folder", "E-LAUNCH-FOLDER-REFUSED"],
            false,
        ),
        (
            StartFailure::FolderNotJudged,
            InternalError,
            vec!["E-LAUNCH-FOLDER-NOT-JUDGED"],
            false,
        ),
        (
            StartFailure::NoBrowser,
            StartNoBrowser,
            vec!["E-LAUNCH-NO-BROWSER"],
            false,
        ),
        (StartFailure::NoSignIn, StartNoSignIn, vec![], true),
    ]
}

/// What `tell` does on a computer where no other Meep was opened meanwhile.
fn told(failure: &StartFailure, reopened: bool) -> (String, ExitCode, Option<OwnerMessage>) {
    let (mut err, mut page) = (Vec::new(), None);
    let show = |message: &OwnerMessage| page = Some(message.clone());
    let code = tell_with(failure, &mut err, || reopened, show);
    (String::from_utf8(err).unwrap(), code, page)
}

/// D30-A, FR-035: one line of the owner's text, and exit code 1. The page says the same.
#[test]
fn each_start_error_exits_1() {
    for (failure, id, values, on_a_page) in each_failure() {
        let message = failure.message();
        assert_eq!(message.id, id, "{failure:?}");
        let given: Vec<&str> = message.args.iter().map(|(_, value)| &value[..]).collect();
        assert_eq!(given, values, "{failure:?}");
        let (line, code, page) = told(&failure, false);
        assert_eq!(line, render(&message).unwrap() + "\n", "{failure:?}");
        assert_eq!(code, ExitCode::from(REFUSED_EXIT), "{failure:?}");
        assert_eq!(page, on_a_page.then_some(message), "{failure:?}");
    }
}

/// SEC-08, "The closing message": beside a Meep that was opened again the page would be wrong.
#[test]
fn closing_message_stays_off_the_screen_when_the_lock_is_held() {
    let (line, code, page) = told(&StartFailure::NoSignIn, true);
    assert!(!line.is_empty());
    assert_eq!(code, ExitCode::from(REFUSED_EXIT));
    assert_eq!(page, None);
    // "Meep may already be open" is about that very Meep, so it shows.
    let already_open = StartFailure::Refused(Refusal::AlreadyOpen);
    assert!(told(&already_open, true).2.is_some());
}

/// D203, Q7: before anything is touched.
#[test]
fn on_a_mac_meep_refuses_to_launch() {
    let root = tempfile::tempdir().unwrap();
    let (store, launch) = (root.path().join("store"), root.path().join("launch"));
    let refused = take_store_lock(System::MacOs, &store, &launch, || {});
    assert_eq!(refused.err(), Some(StartFailure::NotOnMacs));
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    for system in [System::Windows, System::Linux] {
        assert!(matches!(
            take_store_lock(system, &store, &launch, || {}),
            Ok(Some(_))
        ));
    }
}

#[cfg(not(target_os = "macos"))]
mod launched {
    use super::support::{Ask, Meep, exchange_raw, launch as dummy_meep, origin, parse};
    use super::*;
    use axum::routing::get;
    use axum::{Extension, Router};
    use meep_core::clock::SystemClock;
    use meep_core::ids::StoreId;
    use meep_storage::holder::{Stage, StoreHolder};
    use meep_storage::keychain::{KeyStore, KeychainKey};
    use meep_storage::lock::{self, LockOutcome, StoreLock};
    use meep_storage::records::Records;
    use meep_storage::startup::{self, FolderOutcome, Recovery, Started};
    use meep_web::address::{BindError, bind_fresh};
    use meep_web::launch::testing::{Carried, begin_with_clock, carried};
    use meep_web::launch::{Exchange, LaunchPass, TokenEnd};
    use meep_web::launch_page::testing::page_for;
    use meep_web::opener::OpenerError;
    use meep_web::server::LAST_ANSWERS_TIME;
    use meep_web::session::{FORM_TOKEN_FIELD, FormToken};
    use meep_web::start::testing::launch_on;
    use meep_web::start::{Computer, HeldStore, Launched, NotWritten, OpenMeep, WrittenFile};
    use meep_web::start_failure::StoreEnd;
    use std::collections::HashSet;
    use std::fs;
    use std::io::{self, Read, Write};
    use std::net::{SocketAddr, SocketAddrV4, TcpStream};
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tokio::sync::oneshot;

    const PAGE: &str = "a made-up page of an open Meep";

    /// What happened, in order.
    #[derive(Clone, Default)]
    struct Events(Arc<Mutex<Vec<String>>>);

    impl Events {
        fn add(&self, event: impl Into<String>) {
            self.0.lock().unwrap().push(event.into());
        }

        fn all(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    /// The token's clock, in milliseconds after the launch.
    #[derive(Clone, Default)]
    struct Clock(Arc<AtomicU64>);

    impl Clock {
        fn set_seconds(&self, after_launch: u64) {
            self.0.store(after_launch * 1000, Ordering::SeqCst);
        }

        fn begin(&self) -> (Exchange, LaunchPass) {
            let (start, passed) = (Instant::now(), Arc::clone(&self.0));
            let now = move || start + Duration::from_millis(passed.load(Ordering::SeqCst));
            begin_with_clock(now).unwrap()
        }
    }

    /// A place for one start: a store folder and a launch folder, side by side.
    struct Place {
        root: tempfile::TempDir,
        events: Events,
        clock: Clock,
    }

    fn place() -> Place {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("store")).unwrap();
        let launch = root.path().join("launch");
        fs::create_dir(&launch).unwrap();
        // Private, as Meep makes it: a second start refuses a launch folder that others can read.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&launch, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Place {
            root,
            events: Events::default(),
            clock: Clock::default(),
        }
    }

    impl Place {
        fn store_folder(&self) -> PathBuf {
            self.root.path().join("store")
        }

        fn launch_file(&self) -> PathBuf {
            let name = format!("meep-launch-{}.html", "a1".repeat(32));
            self.root.path().join("launch").join(name)
        }

        fn is_locked(&self) -> bool {
            matches!(lock::acquire(&self.store_folder()), LockOutcome::Held)
        }

        /// A store that says when it closes, and what was still there then.
        fn store(&self) -> SpyStore {
            let LockOutcome::Acquired(lock) = lock::acquire(&self.store_folder()) else {
                panic!("the lock is free");
            };
            SpyStore {
                lock,
                file: self.launch_file(),
                events: self.events.clone(),
            }
        }
    }

    struct SpyStore {
        lock: StoreLock,
        file: PathBuf,
        events: Events,
    }

    impl HeldStore for SpyStore {
        fn with_lock<T>(&self, step: impl FnOnce(&StoreLock) -> T) -> Option<T> {
            Some(step(&self.lock))
        }

        fn close_asked(&self) -> bool {
            false
        }

        fn close(self) -> Option<StoreLock> {
            let file = if self.file.exists() { "there" } else { "gone" };
            self.events.add(format!("store closed, file {file}"));
            Some(self.lock)
        }
    }

    /// The launch file of a test. Its removal fails as often as `failures` says.
    struct SpyFile {
        path: PathBuf,
        store_folder: PathBuf,
        failures: Arc<AtomicUsize>,
        events: Events,
    }

    impl WrittenFile for SpyFile {
        fn path(&self) -> &Path {
            &self.path
        }

        fn remove(&self, _lock: &StoreLock) -> io::Result<()> {
            let held = matches!(lock::acquire(&self.store_folder), LockOutcome::Held);
            let one_less = |left: usize| left.checked_sub(1);
            if self
                .failures
                .try_update(Ordering::SeqCst, Ordering::SeqCst, one_less)
                .is_ok()
            {
                self.events.add(format!("file stays, lock held: {held}"));
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            self.events.add(format!("file removed, lock held: {held}"));
            fs::remove_file(&self.path)
        }
    }

    /// What the browser finds in the launch file, and where Meep is.
    struct Opened {
        address: SocketAddrV4,
        file: Carried,
    }

    /// What a browser reads from the launch file, which is therefore written before it is shown.
    fn read_launch_file(path: &Path) -> Opened {
        let page = fs::read_to_string(path).unwrap();
        let value_of = |attribute: &str| {
            let after = page.split(&format!("{attribute}=\"")).nth(1).unwrap();
            after.split('"').next().unwrap().to_string()
        };
        Opened {
            address: value_of("data-host").parse().unwrap(),
            file: Carried {
                path: value_of("data-path"),
                token: value_of("data-token"),
                proof_key: value_of("data-proof-key"),
            },
        }
    }

    /// A launch on the test's computer. `open` stands for the opener.
    struct Setup {
        place: Place,
        failures: Arc<AtomicUsize>,
    }

    fn setup() -> Setup {
        Setup {
            place: place(),
            failures: Arc::default(),
        }
    }

    impl Setup {
        fn computer(
            &self,
            open: impl FnOnce(Opened) -> Result<(), OpenerError> + Send + 'static,
        ) -> Computer {
            let begun = self.place.clock.begin();
            let file = SpyFile {
                path: self.place.launch_file(),
                store_folder: self.place.store_folder(),
                failures: Arc::clone(&self.failures),
                events: self.place.events.clone(),
            };
            Computer {
                begin: Box::new(move || Ok((Arc::new(begun.0), begun.1))),
                write: Box::new(move |_lock, pass, address| {
                    fs::write(&file.path, page_for(pass, address)).unwrap();
                    Ok(Box::new(file))
                }),
                open: Box::new(move |path| open(read_launch_file(path))),
            }
        }

        async fn launch(
            &self,
            open: impl FnOnce(Opened) -> Result<(), OpenerError> + Send + 'static,
        ) -> Launched<SpyStore> {
            let bound = bind_fresh(&mut HashSet::new()).await;
            let store = self.place.store();
            in_time(launch_on(bound, store, pages(), self.computer(open))).await
        }
    }

    /// Far longer than any launch here takes: one that never ends fails its test.
    async fn in_time<T>(work: impl Future<Output = T>) -> T {
        let ended = tokio::time::timeout(Duration::from_secs(20), work).await;
        ended.expect("it does not end")
    }

    fn pages() -> Router {
        Router::new().route("/", get(|| async { PAGE }))
    }

    /// Runs `work` for the browser, on the opener's own thread.
    fn block_on<T>(work: impl Future<Output = T>) -> T {
        tokio::runtime::Handle::current().block_on(work)
    }

    /// The sign-in that the page of the launch file sends, and the request that follows it. It gives the
    /// request for the start page, as the browser that signed in sends it.
    async fn sign_in(opened: &Opened) -> Option<Ask> {
        let ask = sign_in_form(opened).await;
        let received = exchange_raw(SocketAddr::V4(opened.address), ask.raw()).await;
        let reply = parse(&received.ok()?);
        if reply.status != 200 {
            return None;
        }
        let cookie = reply.header("set-cookie")?.split(';').next()?.to_string();
        let start = reply
            .body_text()
            .split("url=")
            .nth(1)?
            .split('"')
            .next()?
            .to_string();
        Some(Ask {
            method: "GET".into(),
            target: start,
            cookies: vec![cookie.into_bytes()],
            lines: Vec::new(),
            body: String::new(),
            ..ask
        })
    }

    async fn sign_in_form(opened: &Opened) -> Ask {
        // Only what a sign-in needs is this launch's: its address and what its file carries.
        let dummy = dummy_meep(&mut HashSet::new()).await;
        Meep {
            address: opened.address,
            file: opened.file.clone(),
            ..dummy
        }
        .sign_in()
    }

    async fn is_open(address: SocketAddrV4, page: &Ask) -> bool {
        let received = exchange_raw(SocketAddr::V4(address), page.raw()).await;
        received.is_ok_and(|raw| parse(&raw).body_text() == PAGE)
    }

    fn opened<S: HeldStore>(launched: Launched<S>) -> OpenMeep<S> {
        match launched {
            Launched::Open(open) => open,
            Launched::Stopped { failure, .. } => panic!("stopped: {failure:?}"),
        }
    }

    fn stopped<S: HeldStore>(launched: Launched<S>) -> StartFailure {
        match launched {
            Launched::Open(_) => panic!("it is open"),
            Launched::Stopped { failure, store } => {
                assert_eq!(store, StoreEnd::Released);
                failure
            }
        }
    }

    /// SEC-08, N2: at 60 seconds, and not before, Meep stops: the store closes while the file is still
    /// there, then the file goes under the lock, then the lock is free.
    #[tokio::test(flavor = "multi_thread")]
    async fn after_60_seconds_without_a_launch_meep_stops() {
        let setup = setup();
        let clock = setup.place.clock.clone();
        let (at, seen) = oneshot::channel();
        let launched = setup.launch(move |opened| {
            clock.set_seconds(59);
            // Two looks later Meep still answers.
            std::thread::sleep(Duration::from_millis(200));
            assert!(TcpStream::connect(opened.address).is_ok());
            assert!(at.send(opened).is_ok());
            clock.set_seconds(60);
            Ok(())
        });
        assert_eq!(stopped(launched.await), StartFailure::NoSignIn);
        let opened = seen.await.unwrap();
        assert_eq!(
            setup.place.events.all(),
            ["store closed, file there", "file removed, lock held: true"]
        );
        assert!(!setup.place.is_locked());
        assert!(sign_in(&opened).await.is_none(), "nobody can sign in");
    }

    /// The name the contract gives to the same rule, with a file that cannot be removed: it does not
    /// keep Meep running, nor the store.
    #[tokio::test(flavor = "multi_thread")]
    async fn stops_and_releases_the_store_when_no_exchange_came() {
        let setup = setup();
        setup.failures.store(usize::MAX, Ordering::SeqCst);
        let clock = setup.place.clock.clone();
        let launched = setup.launch(move |_| {
            clock.set_seconds(60);
            Ok(())
        });
        assert_eq!(stopped(launched.await), StartFailure::NoSignIn);
        assert_eq!(
            setup.place.events.all(),
            ["store closed, file there", "file stays, lock held: true"]
        );
        assert!(!setup.place.is_locked());
    }

    /// The file goes at once, and Meep goes on, also well past the 60 seconds, until it is closed.
    #[tokio::test(flavor = "multi_thread")]
    async fn keeps_running_when_the_exchange_came() {
        for signed_in_at in [0, 59] {
            let setup = setup();
            let clock = setup.place.clock.clone();
            let (at, seen) = oneshot::channel();
            let launched = setup.launch(move |opened| {
                clock.set_seconds(signed_in_at);
                let page = block_on(sign_in(&opened)).expect("signed in");
                clock.set_seconds(3600);
                assert!(at.send((opened.address, page)).is_ok());
                Ok(())
            });
            let mut meep = opened(launched.await);
            let (address, page) = seen.await.unwrap();
            assert_eq!(setup.place.events.all(), ["file removed, lock held: true"]);
            assert!(is_open(address, &page).await);
            let ended = tokio::time::timeout(Duration::from_millis(200), meep.run()).await;
            assert!(ended.is_err(), "Meep goes on");
            assert!(is_open(address, &page).await);
            assert!(setup.place.is_locked());

            assert_eq!(meep.close().await, StoreEnd::Released);
            assert!(!is_open(address, &page).await);
            assert!(!setup.place.is_locked());
        }
    }

    /// A used file that could not be removed at once is tried again while Meep is open.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_used_launch_file_is_removed_later_when_it_could_not_go_at_once() {
        let setup = setup();
        setup.failures.store(2, Ordering::SeqCst);
        let launched = setup.launch(|opened| {
            assert!(block_on(sign_in(&opened)).is_some());
            Ok(())
        });
        let mut meep = opened(launched.await);
        assert!(setup.place.launch_file().exists());
        tokio::select! {
            () = meep.run() => panic!("nobody asked for the end"),
            () = in_time(async {
                while setup.place.launch_file().exists() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }) => {}
        }
        let stays = "file stays, lock held: true";
        assert_eq!(
            setup.place.events.all(),
            [stays, stays, "file removed, lock held: true"]
        );
        assert!(setup.place.is_locked());
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stuck_used_file_does_not_block_new_launches() {
        let setup = setup();
        setup.failures.store(1000, Ordering::SeqCst);
        let dir = setup.place.root.path().join("launch");
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let (tx, rx) = oneshot::channel();
        let mut meep = opened(
            setup
                .launch(move |opened| {
                    let tab = block_on(sign_in(&opened)).unwrap();
                    assert!(tx.send((opened.address, tab)).is_ok());
                    Ok(())
                })
                .await,
        );
        let (address, tab) = rx.await.unwrap();
        let request = dir.join(format!("meep-show-{}.request", "ca".repeat(32)));
        let file = dir.join(format!("meep-launch-{}.html", "ca".repeat(32)));
        fs::write(&request, []).unwrap();
        let scenario = async {
            while request.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(setup.place.launch_file().exists());
            assert!(is_open(address, &tab).await);
            assert!(sign_in(&read_launch_file(&file)).await.is_some());
        };
        tokio::select! {_=meep.run()=>panic!("stopped"),done=tokio::time::timeout(Duration::from_secs(5),scenario)=>done.unwrap()}
        assert_eq!(meep.close().await, StoreEnd::Released);
        assert!(!file.exists());
    }

    /// The opener says that nothing was shown: the launch is given up at once, with that reason and not
    /// the one for a browser that stayed silent.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_browser_that_does_not_open_ends_the_start_with_its_own_reason() {
        let setup = setup();
        let launched = setup.launch(|_| Err(OpenerError::Failed)).await;
        assert_eq!(stopped(launched), StartFailure::NoBrowser);
        assert_eq!(
            setup.place.events.all(),
            ["store closed, file there", "file removed, lock held: true"]
        );
        assert!(!setup.place.is_locked());
    }

    /// A browser that signed in is not thrown out because the opener reports a failure afterwards.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_sign_in_counts_more_than_a_failed_opener() {
        let setup = setup();
        let launched = setup.launch(|opened| {
            assert!(block_on(sign_in(&opened)).is_some());
            Err(OpenerError::Failed)
        });
        let meep = opened(launched.await);
        assert!(setup.place.is_locked());
        assert_eq!(meep.close().await, StoreEnd::Released);
    }

    /// A panic of the opener is not swallowed: the launch fails at once with its message, and does not wait
    /// 60 seconds to say `NoSignIn`. Only under `testing` (`surface_panic`).
    #[tokio::test(flavor = "multi_thread")]
    #[should_panic(expected = "the opener broke")]
    async fn an_opener_that_panics_fails_the_launch_at_once() {
        let setup = setup();
        let _ = setup.launch(|_| panic!("the opener broke")).await;
    }

    /// The opener was started and nothing more is known: the browser may have the page, so Meep waits
    /// for the token's end.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_opener_whose_end_is_unknown_does_not_end_the_start() {
        let setup = setup();
        let clock = setup.place.clock.clone();
        let (at, seen) = oneshot::channel();
        let launch = setup.launch(move |opened| {
            assert!(at.send(opened).is_ok());
            Err(OpenerError::OutcomeUnknown)
        });
        let browser = async {
            let opened = seen.await.unwrap();
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(TcpStream::connect(opened.address).is_ok());
            clock.set_seconds(60);
        };
        let (launched, ()) = tokio::join!(launch, browser);
        assert_eq!(stopped(launched), StartFailure::NoSignIn);
    }

    /// The launch file could not be written. Whatever is left of it can still hold the token, so nobody
    /// reaches Meep any more when the store closes, and the leftover goes last, as a whole file would.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_that_was_not_written_ends_the_start() {
        let setup = setup();
        let bound = bind_fresh(&mut HashSet::new()).await;
        let store = setup.place.store();
        let refused = StartFailure::FolderRefused(PathBuf::from("made-up"));
        let failure = refused.clone();
        let mut computer = setup.computer(|_| panic!("there is nothing to show"));
        // The clock stands at 0 throughout, so only a retire can end this token.
        let (exchange, pass) = setup.place.clock.begin();
        let exchange = Arc::new(exchange);
        let kept_exchange = Arc::clone(&exchange);
        computer.begin = Box::new(move || Ok((exchange, pass)));
        let write = computer.write;
        let kept: Arc<Mutex<Option<Opened>>> = Arc::default();
        let leaked = Arc::clone(&kept);
        computer.write = Box::new(move |lock, pass, address| {
            *leaked.lock().unwrap() = Some(Opened {
                address,
                file: carried(&pass),
            });
            Err(NotWritten {
                failure,
                leftover: write(lock, pass, address).ok(),
            })
        });
        // While the store closes, somebody who has read the leftover tries to sign in.
        let late = Arc::clone(&kept);
        let (closing, clone) = (setup.place.events.clone(), store);
        let store = ClosingStore {
            inner: clone,
            at_close: Box::new(move || {
                let opened = late.lock().unwrap().take().unwrap();
                let connected = TcpStream::connect(opened.address).is_ok();
                closing.add(format!("connected: {connected}"));
            }),
        };
        let launched = launch_on(bound, store, pages(), computer).await;
        assert_eq!(stopped(launched), refused);
        assert_eq!(kept_exchange.end_if_due(), TokenEnd::NoExchange);
        assert_eq!(
            setup.place.events.all(),
            [
                "connected: false",
                "store closed, file there",
                "file removed, lock held: true"
            ]
        );
        assert!(!setup.place.launch_file().exists());
        assert!(!setup.place.is_locked());
    }

    /// A store that runs a look of the test's own when it closes.
    struct ClosingStore {
        inner: SpyStore,
        at_close: Box<dyn FnOnce() + Send + Sync>,
    }

    impl HeldStore for ClosingStore {
        fn with_lock<T>(&self, step: impl FnOnce(&StoreLock) -> T) -> Option<T> {
            self.inner.with_lock(step)
        }

        fn close_asked(&self) -> bool {
            self.inner.close_asked()
        }

        fn close(self) -> Option<StoreLock> {
            (self.at_close)();
            self.inner.close()
        }
    }

    /// N3: no address, no launch. The store closes, and no file was ever there.
    #[tokio::test]
    async fn without_an_address_the_store_closes_and_nothing_is_written() {
        for (error, failure) in [
            (BindError::NoFreshAddress, StartFailure::NoAddress),
            (BindError::UnsupportedPlatform, StartFailure::NotOnMacs),
        ] {
            let setup = setup();
            let computer = setup.computer(|_| panic!("there is nothing to show"));
            let launched = launch_on(Err(error), setup.place.store(), pages(), computer).await;
            assert_eq!(stopped(launched), failure);
            assert_eq!(setup.place.events.all(), ["store closed, file gone"]);
            assert!(!setup.place.is_locked());
        }
    }

    /// The known limit of issue #260: a program on this computer that keeps every connection busy keeps
    /// the owner's browser waiting. Nothing is lost by it: Meep still stops at the end of the token,
    /// with the store closed, and says so.
    #[tokio::test(flavor = "multi_thread")]
    async fn silent_connections_in_every_slot_keep_the_browser_out_but_not_the_stop() {
        let setup = setup();
        let clock = setup.place.clock.clone();
        let (at, seen) = oneshot::channel();
        let launched = setup.launch(move |opened| {
            let began = Instant::now();
            let silent: Vec<TcpStream> = (0..meep_web::server::MAX_CONNECTIONS)
                .map(|_| TcpStream::connect(opened.address).unwrap())
                .collect();
            let form = block_on(sign_in_form(&opened));
            let mut browser = TcpStream::connect(opened.address).unwrap();
            browser.write_all(&form.raw()).unwrap();
            // Far more time than an answer takes, and far less than a silent connection may last.
            browser
                .set_read_timeout(Some(Duration::from_millis(500)))
                .unwrap();
            let waiting = browser.read(&mut [0; 1]).unwrap_err().kind();
            clock.set_seconds(60);
            assert!(at.send((silent, browser, waiting, began)).is_ok());
            Ok(())
        });
        assert_eq!(stopped(launched.await), StartFailure::NoSignIn);
        let (silent, mut browser, waiting, began) = seen.await.unwrap();
        assert!(
            began.elapsed() < meep_web::server::HEADER_READ_TIMEOUT,
            "the stop ends the silent connections, not their own limit"
        );
        assert!(
            matches!(waiting, io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut),
            "{waiting:?}"
        );
        assert!(!setup.place.is_locked());
        browser
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let answer = browser.read(&mut [0; 1]);
        assert!(!matches!(answer, Ok(1..)), "no answer came after the stop");
        drop(silent);
    }

    /// FR-045, T103: a cleanup refusal goes through the same page and stderr path as other starts.
    #[test]
    fn leftover_copy_refusal_reaches_the_owner() {
        let home = place();
        let store = home.store_folder();
        fs::write(store.join("store.db"), b"present").unwrap();
        let work = store.join(".meep-damaged");
        fs::create_dir(&work).unwrap();
        fs::write(work.join("unknown"), b"leave alone").unwrap();
        let locked = take_store_lock(
            System::current(),
            &store,
            &home.root.path().join("launch"),
            || {},
        )
        .unwrap();
        let refusal =
            startup::start_holding(locked.unwrap(), &NoKeys, Recovery::NotGiven, &SystemClock)
                .err()
                .expect("an unknown entry stops cleanup")
                .refusal;
        let Refusal::Failed(error) = &refusal else {
            panic!("expected a cleanup failure");
        };
        assert_eq!(error.diagnostic_code(), "E-WORK-COPY-CLEANUP-FAILED");
        let (line, code, page) = told(&StartFailure::from(refusal), false);
        assert_eq!(code, ExitCode::from(REFUSED_EXIT));
        let message = page.expect("owner page");
        assert_eq!(message.id, MessageId::WorkCopyCleanupFailed);
        assert_eq!(message.args, vec![("folder", ".meep-damaged".to_owned())]);
        assert_eq!(line, render(&message).unwrap() + "\n");
        assert!(line.contains("Close other programs that may be using it, then start Meep again."));
        assert!(work.join("unknown").is_file());
    }

    #[test]
    fn missing_store_with_an_earlier_copy_names_only_the_folder_and_preserves_it() {
        for folder in [".meep-damaged", "safety"] {
            let home = place();
            let store = home.store_folder();
            let copy = store.join(folder);
            fs::create_dir(&copy).unwrap();
            for file in ["store.db", "store.keys"] {
                fs::write(copy.join(file), file).unwrap();
            }
            let locked = take_store_lock(
                System::current(),
                &store,
                &home.root.path().join("launch"),
                || {},
            )
            .unwrap();
            let refusal =
                startup::start_holding(locked.unwrap(), &NoKeys, Recovery::NotGiven, &SystemClock)
                    .err()
                    .expect("no first start over a copy")
                    .refusal;
            let Refusal::Failed(error) = &refusal else {
                panic!("missing store")
            };
            assert_eq!(error.diagnostic_code(), "E-STORE-MISSING-WITH-COPY");
            let (line, code, page) = told(&StartFailure::from(refusal), false);
            assert_eq!(code, ExitCode::from(REFUSED_EXIT));
            let msg = page.unwrap();
            assert_eq!(msg.id.as_str(), "store-missing-with-copy");
            assert_eq!(msg.args, vec![("folder", folder.to_owned())]);
            assert_eq!(
                line,
                format!(
                    "Your data file is missing, but an earlier copy is still here: \u{2068}{folder}\u{2069}. Meep did not open, change or delete anything. Keep this folder.\n"
                )
            );
            assert_eq!(fs::read_dir(&copy).unwrap().count(), 2);
            for file in ["store.db", "store.keys"] {
                assert_eq!(fs::read(copy.join(file)).unwrap(), file.as_bytes());
                assert!(!store.join(file).exists());
            }
            assert!(!store.join("store.creating").exists());
        }
    }

    #[test]
    fn a_second_start_cannot_sweep_the_first_starts_copy() {
        let home = place();
        let store = home.store_folder();
        let launch = home.root.path().join("launch");
        let held = take_store_lock(System::current(), &store, &launch, || {}).unwrap();
        let work = store.join(".meep-damaged");
        fs::create_dir(&work).unwrap();
        let copy = work.join("store.db");
        fs::write(&copy, b"in use").unwrap();
        let other = take_store_lock(System::current(), &store, &launch, || {});
        assert!(matches!(
            other,
            Err(StartFailure::Refused(Refusal::AlreadyOpen))
        ));
        assert_eq!(fs::read(copy).unwrap(), b"in use");
        drop(held);
    }

    /// Keys of a store that is made once and never opened again.
    struct NoKeys;

    impl KeyStore for NoKeys {
        fn get(&self, _: &StoreId) -> Result<Option<KeychainKey>, Error> {
            Ok(None)
        }
        fn set(&self, _: &StoreId, _: &KeychainKey) -> Result<(), Error> {
            Ok(())
        }
        fn delete(&self, _: &StoreId) -> Result<(), Error> {
            Ok(())
        }
    }

    fn real_records(store_folder: &Path, launch_folder: &Path) -> Arc<Records> {
        let locked = take_store_lock(System::current(), store_folder, launch_folder, || {})
            .unwrap()
            .unwrap();
        let clock = Arc::new(SystemClock);
        let started = startup::start_holding(locked, &NoKeys, Recovery::NotGiven, clock.as_ref());
        let Ok(Started::Created { mut setup }) = started else {
            panic!("a new store");
        };
        let printed = setup.show_once().unwrap().printed();
        let open = setup.confirm_first_run(&printed).unwrap();
        Arc::new(open.into_records(clock).unwrap())
    }

    /// The holder of a start in the store folder of `setup`, whatever is in it.
    fn holder_in(setup: &Setup) -> Arc<StoreHolder> {
        let Ok(FolderOutcome::Locked(folder)) = startup::try_lock(&setup.place.store_folder())
        else {
            panic!("the lock is free");
        };
        let holder = StoreHolder::start(folder, Arc::new(NoKeys), Arc::new(SystemClock));
        Arc::new(holder)
    }

    /// A launch on `held` that nobody signs in to: the store is held while the browser opens and until the
    /// launch file is gone, and free after that.
    async fn ends_released<S: HeldStore>(setup: &Setup, held: S) {
        let clock = setup.place.clock.clone();
        let store_folder = setup.place.store_folder();
        let computer = setup.computer(move |_| {
            assert!(matches!(lock::acquire(&store_folder), LockOutcome::Held));
            clock.set_seconds(60);
            Ok(())
        });
        let bound = bind_fresh(&mut HashSet::new()).await;
        let launched = in_time(launch_on(bound, held, pages(), computer)).await;
        assert_eq!(stopped(launched), StartFailure::NoSignIn);
        assert_eq!(setup.place.events.all(), ["file removed, lock held: true"]);
        assert!(!setup.place.is_locked());
    }

    /// FR-002, FR-024 (break: the holder lends no lock, so the launch ends with `NoLock`).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_launch_runs_under_the_lock_of_an_unfinished_setup() {
        let setup = setup();
        let holder = holder_in(&setup);
        assert_eq!(holder.stage(), Stage::Setup { key_shown: false });
        ends_released(&setup, holder).await;
    }

    /// FR-024 (break: a refused start releases the store before its page is served).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_launch_runs_under_the_lock_of_a_refused_start() {
        let setup = setup();
        let marker = setup.place.store_folder().join("store.creating");
        fs::write(marker, b"unexpected").unwrap();
        let holder = holder_in(&setup);
        let refusal = Refusal::Failed(Error::StoreFirstRunUnproven);
        assert_eq!(holder.stage(), Stage::Refused(refusal));
        ends_released(&setup, holder).await;
    }

    /// A launch on `holder` with `pages`, signed in to. It gives the open Meep, its address and the request for
    /// the start page.
    async fn signed_in_to(
        setup: &Setup,
        holder: &Arc<StoreHolder>,
        pages: Router,
    ) -> (OpenMeep<Arc<StoreHolder>>, SocketAddrV4, Ask) {
        let (at, seen) = oneshot::channel();
        let computer = setup.computer(move |opened| {
            let page = block_on(sign_in(&opened)).expect("signed in");
            assert!(at.send((opened.address, page)).is_ok());
            Ok(())
        });
        let bound = bind_fresh(&mut HashSet::new()).await;
        let launched = launch_on(bound, Arc::clone(holder), pages, computer);
        let meep = opened(in_time(launched).await);
        let (address, page) = seen.await.unwrap();
        (meep, address, page)
    }

    /// A start page that gives its form token, and a form that asks for the end and answers long after Meep has
    /// heard it. The answer says whether the store was still this Meep's until then.
    fn closing_pages(setup: &Setup, holder: &Arc<StoreHolder>) -> Router {
        let (holder, folder) = (Arc::clone(holder), setup.place.store_folder());
        let start =
            |Extension(token): Extension<FormToken>| async move { token.field_value().to_owned() };
        let close = move || async move {
            holder.ask_to_close();
            tokio::time::sleep(Duration::from_millis(1500)).await;
            match lock::acquire(&folder) {
                LockOutcome::Held => PAGE,
                _ => "the store was free before the answer",
            }
        };
        Router::new().route("/", get(start).post(close))
    }

    /// T161, SEC-08, "The order at the end" (breaks: `run` does not hear the page; the server cuts its answers
    /// off; the store closes first; a silent connection holds the end up): the answer of the page that closes
    /// Meep reaches the browser, and then the store is closed and its lock released, once.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_last_answer_arrives_before_the_store_is_free() {
        let setup = setup();
        let holder = holder_in(&setup);
        let pages = closing_pages(&setup, &holder);
        let (mut meep, address, page) = signed_in_to(&setup, &holder, pages).await;
        let start = exchange_raw(SocketAddr::V4(address), page.raw()).await;
        let token = parse(&start.unwrap()).body_text();
        let form = Ask {
            method: "POST".into(),
            lines: vec![format!("Origin: {}", origin(address))],
            body: format!("{FORM_TOKEN_FIELD}={token}"),
            ..page
        };
        let silent = TcpStream::connect(address).unwrap();
        let closing = tokio::spawn(async move { is_open(address, &form).await });
        in_time(meep.run()).await;
        let began = Instant::now();
        assert_eq!(in_time(meep.close()).await, StoreEnd::Released);
        assert!(began.elapsed() < LAST_ANSWERS_TIME);
        assert!(closing.await.unwrap(), "the last answer arrived, in time");
        assert!(!setup.place.is_locked());
        assert!(!setup.place.store_folder().join("store.db-wal").exists());
        assert_eq!(holder.stage(), Stage::Closed);
        assert!(holder.close().is_none(), "the lock is given away once");
        drop(silent);
    }

    /// 010:FR-040, SEC-08 (breaks: the port is free before the last proof is given; only the proof is withheld, and
    /// a page with the key of the proofs is not): once the port is free another program can take it and pass a
    /// page's question on, over a connection on which it began a request before. Meep refuses what ends by then.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_request_that_ends_after_the_port_is_free_is_refused() {
        let setup = setup();
        let holder = holder_in(&setup);
        let (meep, address, page) = signed_in_to(&setup, &holder, pages()).await;
        let query = format!("page-check?number={}", "0".repeat(32));
        let question = Ask {
            target: page.target.clone() + &query,
            ..page.clone()
        };
        let mut held = Vec::new();
        for ask in [&question, &page] {
            let whole = ask.raw();
            let answer = exchange_raw(SocketAddr::V4(address), whole.clone()).await;
            assert_eq!(parse(&answer.unwrap()).status, 200, "while Meep is open");
            let mut stream = TcpStream::connect(address).unwrap();
            // With an empty line first, which a server skips (RFC 9112 section 2.2): on Windows, a filter between
            // programs can keep the beginning of a request back until its head is whole (seen 2027-01-01).
            stream.write_all(b"\r\n").unwrap();
            stream.write_all(&whole[..whole.len() - 2]).unwrap();
            held.push(stream);
        }
        let mut silent = TcpStream::connect(address).unwrap();
        silent
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        // A whole request on a later connection is answered, so the others were accepted.
        assert!(is_open(address, &page).await);

        let closing = tokio::spawn(meep.close());
        // Meep lets a connection go that has sent nothing, and only after it has given up the port.
        assert_eq!(silent.read(&mut [0]).unwrap(), 0);
        for mut stream in held {
            stream.write_all(b"\r\n").unwrap();
            let mut answer = Vec::new();
            stream.read_to_end(&mut answer).unwrap();
            assert_eq!(parse(&answer).status, 403);
        }
        assert_eq!(in_time(closing).await.unwrap(), StoreEnd::Released);
    }

    /// What Meep sends to a client that waits longer than `in_time` does. A client that gave up first would end
    /// the request itself, and so hide a Meep that waits for ever.
    fn sent_to_a_patient_client(address: SocketAddrV4, raw: &[u8]) -> Vec<u8> {
        let mut stream = TcpStream::connect(address).unwrap();
        let patience = Duration::from_secs(30);
        stream.set_read_timeout(Some(patience)).unwrap();
        stream.write_all(raw).unwrap();
        let mut received = Vec::new();
        // The connection is closed or reset, as the system does it.
        if let Err(error) = stream.read_to_end(&mut received) {
            let gave_up = [io::ErrorKind::WouldBlock, io::ErrorKind::TimedOut];
            assert!(!gave_up.contains(&error.kind()), "Meep did not end it");
        }
        received
    }

    /// SEC-08 (breaks: no limit on the last answers, or no time for them): a page that never answers does not keep
    /// Meep open.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_answer_that_never_comes_does_not_keep_the_store() {
        let setup = setup();
        let holder = holder_in(&setup);
        let (asked, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let never = move || async move {
            assert!(asked.send(()).is_ok());
            std::future::pending::<&'static str>().await
        };
        let pages = Router::new().route("/", get(never));
        let (meep, address, page) = signed_in_to(&setup, &holder, pages).await;
        let waiting =
            tokio::task::spawn_blocking(move || sent_to_a_patient_client(address, &page.raw()));
        in_time(heard.recv()).await.expect("the page is asked");
        let began = Instant::now();
        assert_eq!(in_time(meep.close()).await, StoreEnd::Released);
        assert!(began.elapsed() >= LAST_ANSWERS_TIME);
        assert!(!setup.place.is_locked());
        assert!(waiting.await.unwrap().is_empty(), "no byte of an answer");
    }

    /// Pages that hold the store, as real pages will.
    fn pages_of(records: &Arc<Records>) -> Router {
        let records = Arc::clone(records);
        Router::new().route(
            "/",
            get(move || async move {
                assert!(records.store_lock().is_some());
                PAGE
            }),
        )
    }

    /// With a real store that the pages share: a connection that is still open at the end holds the
    /// router, and with it the store. The stop ends it, so the store closes and is free.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_connection_that_stays_open_does_not_keep_the_store_open() {
        let setup = setup();
        let folder = setup.place.store_folder();
        let records = real_records(&folder, &setup.place.root.path().join("launch"));
        let (log, pages) = (folder.join("store.db-wal"), pages_of(&records));
        assert!(log.exists() && setup.place.is_locked());
        let clock = setup.place.clock.clone();
        let (at, seen) = oneshot::channel();
        let computer = setup.computer(move |opened| {
            let mut half = TcpStream::connect(opened.address).unwrap();
            half.write_all(b"GET / HTTP/1.1\r\n").unwrap();
            // A whole request on a later connection is answered, so the first was accepted.
            assert!(sign_in_is_refused(&opened));
            clock.set_seconds(60);
            assert!(at.send(half).is_ok());
            Ok(())
        });
        let bound = bind_fresh(&mut HashSet::new()).await;
        let launched = in_time(launch_on(bound, records, pages, computer)).await;
        assert_eq!(stopped(launched), StartFailure::NoSignIn);
        assert!(!setup.place.is_locked());
        assert!(!log.exists(), "the store is closed");
        drop(seen.await.unwrap());
    }

    /// Something besides the pages still uses the store. The launch does not claim that it closed: the
    /// file stays, and the lock is still this program's until the last user is gone.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_store_that_is_still_used_is_not_called_closed() {
        let setup = setup();
        let folder = setup.place.store_folder();
        let records = real_records(&folder, &setup.place.root.path().join("launch"));
        let (user, pages) = (Arc::clone(&records), pages_of(&records));
        let clock = setup.place.clock.clone();
        let computer = setup.computer(move |_| {
            clock.set_seconds(60);
            Ok(())
        });
        let bound = bind_fresh(&mut HashSet::new()).await;
        let launched = in_time(launch_on(bound, records, pages, computer)).await;
        let Launched::Stopped { failure, store } = launched else {
            panic!("it is open");
        };
        assert_eq!(failure, StartFailure::NoSignIn);
        assert_eq!(store, StoreEnd::StillHeld);
        assert!(setup.place.launch_file().exists());
        assert!(setup.place.is_locked());
        drop(user);
        assert!(!setup.place.is_locked());
    }

    fn sign_in_is_refused(opened: &Opened) -> bool {
        let wrong = Opened {
            address: opened.address,
            file: Carried {
                token: "0".repeat(64),
                ..opened.file.clone()
            },
        };
        block_on(sign_in(&wrong)).is_none()
    }

    /// Meep's own launch file, on a system where the folder can be judged. Only the browser is the
    /// test's. Never run yet (2026-12-28): it was written on Windows, and CI is the first to run it.
    #[cfg(target_os = "linux")]
    mod real_file {
        use super::*;
        use meep_web::launch_file::has_waiting_launch;
        use std::os::unix::fs::PermissionsExt;
        use std::time::SystemTime;

        #[tokio::test(flavor = "multi_thread")]
        async fn the_real_launch_file_signs_a_browser_in_and_goes() {
            let place = place();
            let launch_folder = place.root.path().join("launch");
            fs::set_permissions(&launch_folder, fs::Permissions::from_mode(0o700)).unwrap();
            let records = real_records(&place.store_folder(), &launch_folder);
            let pages = pages_of(&records);
            let folder = launch_folder.clone();
            let computer = Computer {
                open: Box::new(move |path| {
                    assert!(has_waiting_launch(&folder, SystemTime::now()));
                    let opened = read_launch_file(path);
                    assert!(block_on(sign_in(&opened)).is_some());
                    Ok(())
                }),
                ..Computer::real(launch_folder.clone())
            };
            let bound = bind_fresh(&mut HashSet::new()).await;
            let meep = opened(in_time(launch_on(bound, records, pages, computer)).await);
            assert_eq!(fs::read_dir(&launch_folder).unwrap().count(), 0);
            assert!(place.is_locked());
            assert_eq!(meep.close().await, StoreEnd::Released);
            assert!(!place.is_locked());
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[tokio::test(flavor = "multi_thread")]
    async fn another_launch_keeps_both_tabs_and_clears_other_requests() {
        let place = place();
        let folder = place.root.path().join("launch");
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let records = real_records(&place.store_folder(), &folder);
        let pages = pages_of(&records);
        let (send, first) = oneshot::channel();
        let computer = Computer {
            open: Box::new(move |path| {
                let opened = read_launch_file(path);
                let page = block_on(sign_in(&opened)).unwrap();
                assert!(send.send((opened, page)).is_ok());
                Ok(())
            }),
            ..Computer::real(folder.clone())
        };
        let mut meep = opened(
            in_time(launch_on(
                bind_fresh(&mut HashSet::new()).await,
                records,
                pages,
                computer,
            ))
            .await,
        );
        let (old, tab) = first.await.unwrap();
        let request = folder.join(format!("meep-show-{}.request", "ab".repeat(32)));
        let file = folder.join(format!("meep-launch-{}.html", "ab".repeat(32)));
        let other = folder.join(format!("meep-show-{}.request", "cd".repeat(32)));
        let wrong = folder.join("meep-show-short.request");
        fs::write(&request, []).unwrap();
        fs::write(&wrong, []).unwrap();
        let scenario = async {
            while request.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let next = read_launch_file(&file);
            assert!(
                next.file.path != old.file.path
                    && next.file.token != old.file.token
                    && next.file.proof_key != old.file.proof_key
            );
            assert!(sign_in(&old).await.is_none());
            fs::write(&other, []).unwrap();
            tokio::time::sleep(Duration::from_millis(650)).await;
            assert!(other.exists());
            let new_tab = sign_in(&next).await.unwrap();
            assert!(is_open(old.address, &tab).await && is_open(next.address, &new_tab).await);
            assert!(sign_in(&next).await.is_none());
            while file.exists() || other.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(wrong.exists());
        };
        tokio::select! { _=meep.run()=>panic!("stopped"),done=tokio::time::timeout(Duration::from_secs(5),scenario)=>done.unwrap()}
        assert_eq!(meep.close().await, StoreEnd::Released);
    }

    /// Exercise the real writer and its cleanup without a listener or a browser.
    #[cfg(windows)]
    #[test]
    fn on_windows_the_real_launch_file_is_written_and_removed_under_lock() {
        let place = place();
        let launch = place.root.path().join("Meep").join("launch");
        let store = place.store();
        let computer = Computer::real(launch.clone());
        let (_exchange, pass) = place.clock.begin();
        let address = SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 12345);
        let Ok(file) = (computer.write)(&store.lock, pass, address) else {
            panic!("the launch file could not be written");
        };
        assert!(file.path().is_file());
        assert!(fs::rename(&launch, launch.with_file_name("moved")).is_err());
        file.remove(&store.lock).unwrap();
        assert_eq!(fs::read_dir(&launch).unwrap().count(), 0);
        assert!(place.is_locked());
        drop(store);
        assert!(!place.is_locked());
    }
}

#[cfg(windows)]
fn first_start_paths(root: &std::path::Path) -> (PathBuf, PathBuf, PathBuf) {
    use meep_web::store_dir::{Platform, store_dir_for};
    let store = store_dir_for(Platform::Windows, |name| {
        (name == "LOCALAPPDATA").then(|| root.as_os_str().to_owned())
    })
    .unwrap();
    let parent = root.join("Meep");
    assert_eq!(store, parent.join("store"));
    let launch = parent.join("launch");
    (parent, store, launch)
}

#[cfg(windows)]
fn grant_inherited_read(folder: &std::path::Path) {
    let program =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/icacls.exe");
    assert!(
        std::process::Command::new(program)
            .arg(folder)
            .args(["/grant", "*S-1-1-0:(OI)(IO)R"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[cfg(windows)]
#[test]
fn unsafe_store_is_named_before_lock_and_new_launch_folder_stays_empty() {
    let temp = tempfile::tempdir().unwrap();
    let (_, store, launch) = first_start_paths(temp.path());
    std::fs::create_dir_all(&store).unwrap();
    grant_inherited_read(&store);
    assert!(!launch.exists());
    let refusal = take_store_lock(System::Windows, &store, &launch, || panic!("no wait"));
    assert_eq!(
        refusal.err(),
        Some(StartFailure::FolderRefused(store.clone()))
    );
    assert!(!store.join("store.lock").exists());
    assert!(std::fs::read_dir(launch).unwrap().next().is_none());
}

#[cfg(windows)]
#[test]
fn unsafe_parent_or_launch_folder_refuses_before_lock_or_cleanup() {
    use std::fs;
    for parent in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let (meep, store, launch) = first_start_paths(temp.path());
        fs::create_dir_all(&launch).unwrap();
        let folder = if parent { &meep } else { &launch };
        grant_inherited_read(folder);
        let old = launch.join("existing");
        fs::write(&old, b"keep").unwrap();
        let refusal = take_store_lock(System::Windows, &store, &launch, || panic!("no wait"));
        assert_eq!(
            refusal.err(),
            Some(StartFailure::FolderRefused(folder.clone()))
        );
        assert!(!store.exists());
        assert_eq!(fs::read(old).unwrap(), b"keep");
    }
}

#[cfg(windows)]
#[test]
fn clean_windows_start_creates_meep_before_store_and_keeps_the_launch_guard() {
    let temp = tempfile::tempdir().unwrap();
    let (meep, store, launch) = first_start_paths(temp.path());
    assert!(!meep.exists());
    let held = take_store_lock(System::Windows, &store, &launch, || {}).unwrap();
    assert!(store.join("store.lock").is_file());
    let moved = meep.join("moved");
    assert!(std::fs::rename(&launch, &moved).is_err());
    drop(held);
    std::fs::rename(&launch, &moved).unwrap();
}
