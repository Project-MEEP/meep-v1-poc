//! The whole program (spec 002 T161; FR-002, FR-024, FR-035, SEC-08): a start with its own launch file, a browser
//! that signs in and presses the buttons of the pages it gets, the end, and the next start. The store, the lock, the
//! launch file, the server and the pages are real. Only the keychain is in memory, and the browser is the test.
//!
//! A start that fails and shows a page for it is not here: the opener of a test build panics (`start.rs` tests the
//! texts). Nor are the codes that the storage crate writes to the real standard error when no log takes them
//! (`log::last_resort`): `End::err` holds only what the program itself says. Seeing them takes a child process in a
//! test file of its own, as `failed_actions_stderr.rs` in the storage crate has. Nor is a second start beside an open Meep (`start.rs`, `second_start.rs`).
//!
//! Every key here is made by the test and opens nothing else. No failing test prints one.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(not(target_os = "macos"))]

mod support;

use meep_core::messages::MessageId;
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::lock::{self, LockOutcome};
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::CREATING_FILE;
use meep_web::opener::OpenerError;
use meep_web::program::testing::run_at;
use meep_web::refusal::REFUSED_EXIT;
use meep_web::session::FORM_TOKEN_FIELD;
use meep_web::start::Computer;
use meep_web::store_dir::launch_folder_beside;
use std::fs;
use std::net::SocketAddrV4;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use support::browser::{read_launch_file, sign_in};
use support::store_pages::{Keys, assert_warns_of_sync, between, key_on, says};
use support::{Ask, Reply, origin, send};

/// Far longer than any start here takes: one that never ends fails its test.
const LIMIT: Duration = Duration::from_secs(60);

/// A computer without Meep's data: an empty data folder, and a keychain that outlives each start.
struct Home {
    data: tempfile::TempDir,
    keys: Arc<Keys>,
    /// Stands in for the check whether the store is in a sync folder.
    in_sync_folder: Arc<dyn Fn(&Path) -> bool + Send + Sync>,
}

/// How one run of the program ended.
struct End {
    code: ExitCode,
    /// What it wrote to standard error.
    err: String,
}

impl Home {
    fn new() -> Home {
        Home {
            data: tempfile::tempdir().unwrap(),
            keys: Arc::default(),
            in_sync_folder: Arc::new(|_| false),
        }
    }

    fn store(&self) -> PathBuf {
        self.data.path().join("Meep").join("store")
    }

    fn launch_files(&self) -> usize {
        fs::read_dir(launch_folder_beside(&self.store()))
            .unwrap()
            .count()
    }

    fn is_locked(&self) -> bool {
        matches!(lock::acquire(&self.store()), LockOutcome::Held)
    }

    /// Runs the program on a thread of its own, with `open` as the opener.
    fn run(
        &self,
        open: impl FnOnce(&Path) -> Result<(), OpenerError> + Send + 'static,
    ) -> Receiver<End> {
        let (ended, end) = channel();
        let (store, keys) = (self.store(), Arc::clone(&self.keys));
        let in_sync_folder = Arc::clone(&self.in_sync_folder);
        thread::spawn(move || {
            let computer = Computer {
                open: Box::new(open),
                ..Computer::real(launch_folder_beside(&store))
            };
            let mut err = Vec::new();
            let check = move |store: &Path| in_sync_folder(store);
            let code = run_at(store, keys, computer, check, &mut err);
            let err = String::from_utf8(err).unwrap();
            let _ = ended.send(End { code, err });
        });
        end
    }

    /// One start, in whose browser the owner does `visit`, which has to close Meep.
    fn start<T: Send + 'static>(&self, visit: impl FnOnce(&Tab) -> T + Send + 'static) -> (T, End) {
        let (seen, sight) = channel();
        let end = self.run(move |file| {
            let _ = seen.send(visit(&Tab::signed_in_with(file)));
            Ok(())
        });
        // A failed assertion in the browser ends the channel, so this ends at once and not with the time.
        let seen = sight.recv_timeout(LIMIT).expect("the browser's part");
        let end = end.recv_timeout(LIMIT).expect("the program ends");
        assert!(!self.is_locked(), "the store is free after the end");
        assert_eq!(self.launch_files(), 0, "no launch file stays");
        (seen, end)
    }
}

/// A browser tab that has signed in. It runs on the opener's thread.
struct Tab {
    address: SocketAddrV4,
    /// The request for the start page.
    start: Ask,
}

impl Tab {
    fn signed_in_with(launch_file: &Path) -> Tab {
        let opened = read_launch_file(launch_file);
        let start = block_on(sign_in(&opened)).expect("signed in");
        Tab {
            address: opened.address,
            start,
        }
    }

    fn get(&self, page: &str) -> String {
        let ask = Ask {
            target: self.start.target.clone() + page,
            ..self.start.clone()
        };
        let reply = block_on(send(self.address, ask.raw()));
        assert_eq!(reply.status, 200);
        reply.body_text()
    }

    /// The start page once it warns of a sync folder. The check runs beside the start, so the first page can be earlier.
    fn get_warned(&self) -> String {
        for _ in 0..600 {
            let page = self.get("");
            if says(&page, MessageId::StoreInSyncFolder) {
                return page;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("no warning");
    }

    /// Sends the form of `page` with this `action`, and `typed` in the field for the key.
    fn press(&self, page: &str, action: &str, typed: &str) -> Reply {
        let form = between(page, &format!(" action=\"{action}\""), "</form>").expect("the form");
        let token = between(form, "name=\"form_token\" value=\"", "\"").expect("its token");
        let ask = Ask {
            method: "POST".into(),
            target: self.start.target.clone() + action,
            lines: vec![format!("Origin: {}", origin(self.address))],
            body: format!(
                "{FORM_TOKEN_FIELD}={token}&recovery_key={}",
                typed.replace(' ', "+")
            ),
            ..self.start.clone()
        };
        block_on(send(self.address, ask.raw()))
    }

    /// The button "Show my recovery key" of the start page. It gives the page with the key, and the key.
    fn show_key(&self) -> (String, String) {
        let page = self.press(&self.get(""), "setup-key", "").body_text();
        let key = key_on(&page).expect("the key");
        (page, key)
    }

    /// The button "Finish setup" of `page` with the right `key`.
    fn finish(&self, page: &str, key: &str) {
        let reply = self.press(page, "setup", key);
        assert_eq!(reply.status, 303);
        assert_eq!(reply.header("location"), Some("./"));
    }

    /// The button "Close Meep" of `page`.
    fn close(&self, page: &str) {
        let last = self.press(page, "close", "");
        assert_eq!(last.status, 200);
        assert!(says(&last.body_text(), MessageId::MeepClosed));
    }
}

fn block_on<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Handle::current().block_on(work)
}

fn assert_ended_well(end: &End) {
    assert_eq!(end.code, ExitCode::SUCCESS);
    assert_eq!(end.err, "");
}

/// T161, FR-002, FR-024 (breaks: the setup does not reach the store that the next start opens; the program goes on
/// after "Close Meep"; its last page does not arrive; another exit code than 0).
#[test]
fn a_first_start_sets_meep_up_and_the_next_one_opens_it() {
    let home = Home::new();
    let ((), end) = home.start(|tab| {
        let (page, key) = tab.show_key();
        tab.finish(&page, &key);
        let open = tab.get("");
        assert!(says(&open, MessageId::MeepOpen));
        tab.close(&open);
    });
    assert_ended_well(&end);
    for _ in 0..2 {
        let ((), end) = home.start(|tab| {
            let page = tab.get("");
            assert!(says(&page, MessageId::MeepOpen));
            assert!(!says(&page, MessageId::FirstRunTitle));
            tab.close(&page);
        });
        assert_ended_well(&end);
    }
}

/// FR-002, #175 (breaks: a setup that was left at one of its steps cannot be begun again, or the next start shows or
/// takes the old key).
#[test]
fn a_setup_that_is_left_at_any_step_begins_again() {
    for step in ["before the key", "with the key", "after a mismatch"] {
        let home = Home::new();
        let (old, end) = home.start(move |tab| {
            if step == "before the key" {
                tab.close(&tab.get(""));
                return None;
            }
            let (mut page, key) = tab.show_key();
            if step == "after a mismatch" {
                page = tab.press(&page, "setup", "1").body_text();
                assert!(says(&page, MessageId::FirstRunKeyShownBefore));
            }
            tab.close(&page);
            Some(key)
        });
        assert_ended_well(&end);
        let ((), end) = home.start(move |tab| {
            let (page, key) = tab.show_key();
            if let Some(old) = old {
                assert!(old != key, "{step}");
                assert_eq!(tab.press(&page, "setup", &old).status, 200, "{step}");
            }
            tab.finish(&page, &key);
            tab.close(&tab.get(""));
        });
        assert_ended_well(&end);
    }
}

/// D30-A, FR-035 (breaks: a refused start ends without its page; standard error says nothing; exit code 0, also
/// after "Close Meep").
#[test]
fn a_refused_store_is_told_on_a_page_and_by_the_exit_code() {
    let home = Home::new();
    // A start makes the folders, as private as Meep makes them.
    let ((), _) = home.start(|tab| tab.close(&tab.get("")));
    for entry in fs::read_dir(home.store()).unwrap() {
        fs::remove_file(entry.unwrap().path()).unwrap();
    }
    fs::write(home.store().join(CREATING_FILE), b"unexpected").unwrap();
    let ((), end) = home.start(|tab| {
        let page = tab.get("");
        assert!(says(&page, MessageId::StoreFirstRunUnproven));
        tab.close(&page);
    });
    assert_eq!(end.code, ExitCode::from(REFUSED_EXIT));
    assert!(says(&end.err, MessageId::StoreFirstRunUnproven));
    assert_eq!(end.err.lines().count(), 1);
    let kept = fs::read(home.store().join(CREATING_FILE)).unwrap();
    assert_eq!(kept, b"unexpected");
}

/// A computer whose setup is finished and whose keychain has lost the key since, and the recovery key.
fn without_its_key() -> (Home, String) {
    let mut home = Home::new();
    let (key, _) = home.start(|tab| {
        let (page, key) = tab.show_key();
        tab.finish(&page, &key);
        tab.close(&tab.get(""));
        key
    });
    home.keys = Arc::default();
    (home, key)
}

/// T162, FR-004, D30-A (breaks: the right key opens the data only after a restart, or the next start asks again; a
/// Meep that was open ends with exit code 1; a key typed wrong leaves a line on standard error).
#[test]
fn the_recovery_key_opens_the_data_in_the_same_run() {
    let (home, key) = without_its_key();
    let ((), end) = home.start(move |tab| {
        let asked = tab.get("");
        assert!(says(&asked, MessageId::StoreNeedsRecoveryKey));
        let other = RecoveryKey::from_bytes([0x18; 32]).printed();
        let wrong = tab.press(&asked, "recovery", &other).body_text();
        assert!(says(&wrong, MessageId::StoreWrongKey));
        assert_eq!(tab.press(&wrong, "recovery", &key).status, 303);
        let open = tab.get("");
        assert!(says(&open, MessageId::MeepOpen));
        assert!(says(&open, MessageId::StoreRecoveredNewKey));
        tab.close(&open);
    });
    assert_eq!(end.code, ExitCode::SUCCESS);
    assert!(says(&end.err, MessageId::StoreNeedsRecoveryKey));
    assert_eq!(end.err.lines().count(), 1, "{}", end.err);
    let ((), end) = home.start(|tab| {
        let page = tab.get("");
        assert!(says(&page, MessageId::MeepOpen));
        tab.close(&page);
    });
    assert_ended_well(&end);
}

/// T162, D30-A (breaks: a store that stayed closed ends with exit code 0; standard error says more than why the start
/// was refused, such as that a typed key was wrong).
#[test]
fn a_store_that_no_key_opened_ends_as_a_refused_start() {
    let (home, _) = without_its_key();
    let ((), end) = home.start(|tab| {
        let asked = tab.get("");
        assert_eq!(tab.press(&asked, "recovery-lost", "").status, 303);
        let lost = tab.get("");
        assert!(says(&lost, MessageId::StoreLostBothKeys));
        let other = RecoveryKey::from_bytes([0x18; 32]).printed();
        let wrong = tab.press(&lost, "recovery", &other).body_text();
        tab.close(&wrong);
    });
    assert_eq!(end.code, ExitCode::from(REFUSED_EXIT));
    assert!(says(&end.err, MessageId::StoreNeedsRecoveryKey));
    assert_eq!(end.err.lines().count(), 1, "{}", end.err);
}

/// D30-A, FR-002 (breaks: a setup whose last step fails ends with exit code 0; standard error says nothing). A folder
/// in the marker's place cannot be removed as the marker is.
#[test]
fn a_setup_whose_last_step_fails_ends_as_a_refused_start() {
    let home = Home::new();
    let marker = home.store().join(CREATING_FILE);
    let ((), end) = home.start(move |tab| {
        let (page, key) = tab.show_key();
        fs::remove_file(&marker).unwrap();
        fs::create_dir(&marker).unwrap();
        tab.finish(&page, &key);
        let failed = tab.get("");
        assert!(says(&failed, MessageId::StoreUnreadable));
        tab.close(&failed);
    });
    assert_eq!(end.code, ExitCode::from(REFUSED_EXIT));
    assert_eq!(end.err.lines().count(), 1, "{}", end.err);
}

/// SEC-08, D30-A (breaks: a start without a browser goes on, keeps the store or its launch file, or ends with exit
/// code 0; the next start cannot open).
#[test]
fn a_start_without_a_browser_ends_and_leaves_the_store_free() {
    let home = Home::new();
    let end = home.run(|_| Err(OpenerError::Failed));
    let end = end.recv_timeout(LIMIT).expect("the program ends");
    assert_eq!(end.code, ExitCode::from(REFUSED_EXIT));
    assert!(end.err.contains("E-LAUNCH-NO-BROWSER"));
    assert!(!home.is_locked());
    assert_eq!(home.launch_files(), 0);
    let ((), end) = home.start(|tab| {
        let (page, key) = tab.show_key();
        tab.finish(&page, &key);
        tab.close(&tab.get(""));
    });
    assert_ended_well(&end);
}

/// D163, LOG-01 (breaks: the program does not check, checks another folder or more than once; the warning is a refusal
/// or changes the exit code; standard error says anything).
#[test]
fn a_store_in_a_sync_folder_is_warned_of_and_works() {
    let mut home = Home::new();
    let checks = Arc::new(AtomicUsize::new(0));
    let (counted, expected) = (Arc::clone(&checks), home.store());
    home.in_sync_folder = Arc::new(move |store| {
        counted.fetch_add(1, Ordering::SeqCst);
        store == expected
    });
    let ((), end) = home.start(|tab| {
        tab.get_warned();
        let (page, key) = tab.show_key();
        tab.finish(&page, &key);
        let open = tab.get("");
        assert!(says(&open, MessageId::MeepOpen));
        assert_warns_of_sync(&open, true, "open");
        tab.close(&open);
    });
    assert_ended_well(&end);
    assert_eq!(checks.load(Ordering::SeqCst), 1);
}

/// D163 (breaks: a check that gets no answer, as from a dead network drive, holds up the start, a page or the end, or
/// counts as a find).
#[test]
fn a_check_without_an_answer_holds_nothing_up() {
    let mut home = Home::new();
    let (answer, wait) = channel::<()>();
    let wait = Mutex::new(wait);
    home.in_sync_folder = Arc::new(move |_| wait.lock().unwrap().recv().is_ok());
    let ((), end) = home.start(|tab| {
        let page = tab.get("");
        assert_warns_of_sync(&page, false, "no answer");
        tab.close(&page);
    });
    assert_ended_well(&end);
    // Until here the check was waiting.
    drop(answer);
}

/// D163, D30-A, LOG-01 (breaks: a refused start does not warn; standard error or the boot log, which is plain text, says
/// more than the refusal).
#[test]
fn the_warning_leaves_no_line_in_the_log_or_on_standard_error() {
    let (mut home, _) = without_its_key();
    home.in_sync_folder = Arc::new(|_| true);
    let ((), end) = home.start(|tab| {
        let page = tab.get_warned();
        assert!(says(&page, MessageId::StoreNeedsRecoveryKey));
        tab.close(&page);
    });
    assert_eq!(end.code, ExitCode::from(REFUSED_EXIT));
    assert!(says(&end.err, MessageId::StoreNeedsRecoveryKey));
    assert_eq!(end.err.lines().count(), 1);
    let log = fs::read_to_string(home.store().join(BOOT_FILE)).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(
        log.trim_end().ends_with(" E-STORE-NEEDS-RECOVERY-KEY"),
        "{log}"
    );
    let folder = home.data.path().file_name().unwrap().to_str().unwrap();
    for told in [&end.err, &log] {
        assert!(!told.contains(folder));
    }
}
