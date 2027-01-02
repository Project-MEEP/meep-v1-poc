//! The trial program of the runs in real browsers (spec 002 T139, SHELL S2 slice 11; `local-access.md`,
//! "Tests"). It starts Meep as the program will: the real `take_store_lock`, `start_holding` and `launch`,
//! over a made-up store. Built only with the test-only feature `browser-trial`, so a release build never
//! holds it (FOUND-07). `docs/testing/browser-launch-runs.md` says how it is used.
//!
//! **It stays away from the owner's Meep.**
//! - Folders: everything is in one new temporary folder, which it removes at the end. It never asks where
//!   the real folders are.
//! - Keychain: the store's key goes to `NoKeychain`, which keeps nothing. The store opens once.
//! - Browser: the real opener would show the launch file in the owner's own browser. So Meep runs in a
//!   second process, in whose environment the opener finds a stand-in: a copy of this program, which only
//!   notes the name of the file. Whoever drives the run opens the file in a browser with a profile of its
//!   own. Without the stand-in in its place the second process refuses before it starts anything.
//!
//! Usage: `browser_trial`. It writes one JSON object a line on standard output, each with an `event`, and
//! reads commands from standard input: `again` opens Meep a second time, `stop` or the end of the input
//! closes it. The other form, `--inside <folder>`, is the second process.
#![forbid(unsafe_code)]

use axum::Router;
use axum::response::Html;
use axum::routing::get;
use meep_core::clock::{Clock, SystemClock};
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::records::Records;
use meep_storage::startup::{self, LockedFolder, Recovery, Started};
use meep_web::opener::{Environment, System, opener_command};
use meep_web::start::{Launched, launch, take_store_lock};
use meep_web::start_failure::{StartFailure, StoreEnd, tell};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// How the name of the temporary folder begins. The second process works in no other folder.
const FOLDER_PREFIX: &str = "meep-browser-trial-";

/// The argument that makes this program the second process.
const INSIDE: &str = "--inside";

/// What Windows itself loads into a program by the path `%SystemRoot%\system32`: the library behind every
/// socket (without it error 10106), and the one behind `CryptAcquireContextW`, from which the linked OpenSSL
/// takes its random numbers (without it no store opens).
const SYSTEM_LIBRARIES: [&str; 2] = ["mswsock.dll", "rsaenh.dll"];

/// The arguments could not be read, or the second process was not started as it has to be.
const EXIT_REFUSED: u8 = 2;

/// How often the first process looks for a file the stand-in noted, and for the end of a Meep.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// How long a Meep that was told to stop may take. A start that waits for the lock does not listen.
const TIME_TO_STOP: Duration = Duration::from_secs(10);

/// The pages of the open Meep. The field is for the line about typed text in an old tab.
const START_PAGE: &str = "<!doctype html><html lang=\"en\"><title>Meep trial: start</title>\
    <h1>Made-up start page</h1><p><a href=\"second\">Second page</a></p>\
    <label>Type something <textarea></textarea></label></html>";
const SECOND_PAGE: &str = "<!doctype html><html lang=\"en\"><title>Meep trial: second</title>\
    <h1>Made-up second page</h1><p><a href=\"./\">Start page</a></p></html>";

fn main() -> ExitCode {
    meep_storage::crash_line::install();
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    if is_stand_in() {
        return ended(note_opened_file(&arguments));
    }
    match arguments.as_slice() {
        [] => ended(run_trial()),
        [flag, root] if flag == INSIDE => be_meep(&Place::at(Path::new(root))),
        _ => refuse("unknown arguments"),
    }
}

fn ended(result: io::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say("failed", &[("reason", error.kind().to_string().as_str())]);
            ExitCode::FAILURE
        }
    }
}

fn refuse(reason: &str) -> ExitCode {
    say("refused", &[("reason", reason)]);
    ExitCode::from(EXIT_REFUSED)
}

/// One line on standard output, written whole, because two processes share it. Nobody may be reading any
/// more, and then there is nothing to do about it.
fn say(event: &str, details: &[(&str, &str)]) {
    let mut fields = Map::new();
    for (name, value) in [("event", event)].iter().chain(details) {
        fields.insert((*name).to_string(), Value::from(*value));
    }
    let line = format!("{}\n", Value::Object(fields));
    let mut out = io::stdout().lock();
    let _ = out.write_all(line.as_bytes()).and_then(|()| out.flush());
}

/// The temporary folder of one trial.
struct Place {
    root: PathBuf,
}

impl Place {
    fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    fn store(&self) -> PathBuf {
        self.root.join("store")
    }

    fn launch_folder(&self) -> PathBuf {
        self.root.join("launch")
    }

    /// Where the second process looks for the opener: its Windows folder, or its whole `PATH`.
    fn system_folder(&self) -> PathBuf {
        self.root.join("system")
    }

    /// An empty file for each file the stand-in was given, under the same name.
    fn opened_folder(&self) -> PathBuf {
        self.root.join("opened")
    }

    fn stand_in(&self) -> PathBuf {
        let name = if cfg!(windows) {
            "explorer.exe"
        } else {
            "xdg-open"
        };
        self.system_folder().join(name)
    }

    fn furnish(&self) -> io::Result<()> {
        fs::create_dir(self.system_folder())?;
        fs::create_dir(self.opened_folder())?;
        fs::copy(std::env::current_exe()?, self.stand_in())?;
        if cfg!(windows) {
            self.copy_system_libraries()?;
        }
        Ok(())
    }

    /// The second process, whose `SystemRoot` is the system folder here, finds this computer's own
    /// `SYSTEM_LIBRARIES` in it.
    fn copy_system_libraries(&self) -> io::Result<()> {
        let windows = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
        let from = Path::new(&windows).join("system32");
        let to = self.system_folder().join("system32");
        fs::create_dir(&to)?;
        for library in SYSTEM_LIBRARIES {
            fs::copy(from.join(library), to.join(library))?;
        }
        Ok(())
    }

    /// Whether this is a folder that `run_trial` made, and not, for example, the owner's own.
    fn is_made_by_a_trial(&self) -> bool {
        let named = self.root.file_name().and_then(|name| name.to_str());
        named.is_some_and(|name| name.starts_with(FOLDER_PREFIX))
            && self.root.parent() == Some(std::env::temp_dir().as_path())
    }

    /// Whether the opener that `environment` leads to is the stand-in of this place. It asks the product's
    /// own rule, so a change of that rule shows here as a refusal, never as a window.
    fn opener_is_stand_in(&self, environment: &Environment) -> bool {
        let file = self.launch_folder().join("made-up.html");
        let Ok(command) = opener_command(System::current(), environment, &file) else {
            return false;
        };
        let program = match &command.path_env {
            Some(only_folder) => Path::new(only_folder).join(&command.program),
            None => command.program,
        };
        program == self.stand_in() && program.is_file()
    }

    fn start_meep(&self) -> io::Result<Child> {
        let leads_to_opener = if cfg!(windows) { "SystemRoot" } else { "PATH" };
        Command::new(std::env::current_exe()?)
            .arg(INSIDE)
            .arg(&self.root)
            .env(leads_to_opener, self.system_folder())
            .stdin(Stdio::piped())
            .spawn()
    }

    /// Says each file that the stand-in was given and that was not said yet.
    fn say_opened(&self, said: &mut HashSet<OsString>) -> io::Result<()> {
        for entry in fs::read_dir(self.opened_folder())? {
            let name = entry?.file_name();
            let file = self.launch_folder().join(&name).display().to_string();
            if said.insert(name) {
                say("opened", &[("file", file.as_str())]);
            }
        }
        Ok(())
    }
}

// The stand-in for the opener.

/// Whether this process runs the copy that stands in for the opener.
fn is_stand_in() -> bool {
    std::env::current_exe().is_ok_and(|program| {
        let name = program.file_stem().and_then(|name| name.to_str());
        matches!(name, Some("explorer" | "xdg-open"))
    })
}

fn note_opened_file(arguments: &[OsString]) -> io::Result<()> {
    let program = std::env::current_exe()?;
    let root = program.parent().and_then(Path::parent);
    let name = arguments
        .first()
        .and_then(|file| Path::new(file).file_name());
    let (Some(root), Some(name)) = (root, name) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    fs::write(Place::at(root).opened_folder().join(name), "")
}

// The first process.

enum Order {
    Again,
    Stop,
}

fn run_trial() -> io::Result<()> {
    let folder = tempfile::Builder::new().prefix(FOLDER_PREFIX).tempdir()?;
    let place = Place::at(folder.path());
    place.furnish()?;
    let mut running = vec![place.start_meep()?];
    let outcome = follow(&place, &mut running);
    for meep in running {
        stop(meep)?;
    }
    folder.close()?;
    say("removed", &[]);
    outcome
}

/// Until the order to stop, or until no Meep runs any more.
fn follow(place: &Place, running: &mut Vec<Child>) -> io::Result<()> {
    let orders = read_orders();
    let mut said = HashSet::new();
    loop {
        match orders.recv_timeout(LOOK_AGAIN) {
            Ok(Order::Again) => running.push(place.start_meep()?),
            Ok(Order::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        running.retain_mut(still_runs);
        // After the look at the processes: what an ended one had opened is said too.
        place.say_opened(&mut said)?;
        if running.is_empty() {
            return Ok(());
        }
    }
}

/// Says how a Meep ended. One that crashed says nothing itself, and this process then ends without an error.
fn still_runs(meep: &mut Child) -> bool {
    match meep.try_wait() {
        Ok(None) => true,
        Ok(Some(status)) => {
            say("ended", &[("status", status.to_string().as_str())]);
            false
        }
        Err(_) => false,
    }
}

fn read_orders() -> Receiver<Order> {
    let (sender, orders) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let order = match line.trim() {
                "again" => Order::Again,
                "stop" => Order::Stop,
                _ => continue,
            };
            if sender.send(order).is_err() {
                return;
            }
        }
    });
    orders
}

/// The end of its input tells a Meep to stop.
fn stop(mut meep: Child) -> io::Result<()> {
    drop(meep.stdin.take());
    let told = Instant::now();
    while told.elapsed() < TIME_TO_STOP {
        if meep.try_wait()?.is_some() {
            return Ok(());
        }
        thread::sleep(LOOK_AGAIN);
    }
    meep.kill()?;
    meep.wait().map(|_| ())
}

// The second process: a start of Meep, in the order of `start.rs`.

fn be_meep(place: &Place) -> ExitCode {
    if cfg!(feature = "testing") {
        return refuse("built with the feature `testing`, which has no opener");
    }
    if !place.is_made_by_a_trial() {
        return refuse("not a folder of a trial");
    }
    if !place.opener_is_stand_in(&Environment::from_process()) {
        return refuse("the opener is not the stand-in");
    }
    match start(place) {
        Ok(code) => code,
        Err((failure, store_end)) => {
            let reason = format!("{failure:?}");
            say(
                "stopped",
                &[("reason", reason.as_str()), ("store", name_of(store_end))],
            );
            let (store, launch_folder) = (place.store(), place.launch_folder());
            tell(
                &failure,
                store_end,
                &store,
                &launch_folder,
                &mut io::stderr(),
            )
        }
    }
}

fn start(place: &Place) -> Result<ExitCode, (StartFailure, StoreEnd)> {
    let launch_folder = place.launch_folder();
    let say_waiting = || say("waiting", &[]);
    let locked = take_store_lock(
        System::current(),
        &place.store(),
        &launch_folder,
        say_waiting,
    )
    .map_err(|failure| (failure, StoreEnd::Released))?;
    let Some(locked) = locked else {
        say("answered", &[]);
        return Ok(ExitCode::SUCCESS);
    };
    let Some(records) = open_made_up_store(locked)? else {
        return Ok(refuse("the made-up store did not open"));
    };
    let Ok(runtime) = tokio::runtime::Runtime::new() else {
        return Ok(refuse("no runtime"));
    };
    runtime.block_on(serve(records, &launch_folder))
}

/// A new store, whose recovery key is typed back at once. `None` for what cannot happen to a new store.
fn open_made_up_store(
    locked: LockedFolder,
) -> Result<Option<Arc<Records>>, (StartFailure, StoreEnd)> {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let started = startup::start_holding(locked, &NoKeychain, Recovery::NotGiven, clock.as_ref())
        .map_err(|refusal| (StartFailure::from(refusal), StoreEnd::Released))?;
    let Started::Created { mut setup } = started else {
        return Ok(None);
    };
    let Some(typed) = setup.show_once().map(|key| key.printed()) else {
        return Ok(None);
    };
    let Ok(open) = setup.confirm_first_run(&typed) else {
        return Ok(None);
    };
    Ok(open.into_records(clock).ok().map(Arc::new))
}

/// The launch, and the open Meep until the end of the input.
async fn serve(
    records: Arc<Records>,
    launch_folder: &Path,
) -> Result<ExitCode, (StartFailure, StoreEnd)> {
    let mut stop = end_of_input();
    let pages = pages(&records);
    let launched = tokio::select! {
        launched = launch(records, pages, launch_folder) => launched,
        _ = &mut stop => return Ok(ExitCode::SUCCESS),
    };
    let mut open = match launched {
        Launched::Open(open) => open,
        Launched::Stopped { failure, store } => return Err((failure, store)),
    };
    say("signed-in", &[]);
    tokio::select! {
        _ = open.run() => {}
        _ = &mut stop => {}
    }
    say("closed", &[("store", name_of(open.close().await))]);
    Ok(ExitCode::SUCCESS)
}

fn end_of_input() -> oneshot::Receiver<()> {
    let (sender, ended) = oneshot::channel();
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        let _ = sender.send(());
    });
    ended
}

/// Two pages that hold the store, as real pages will. Each says that it was asked for: only a request
/// that brings the cookie gets this far.
fn pages(records: &Arc<Records>) -> Router {
    Router::new()
        .route("/", page("start", START_PAGE, records))
        .route("/second", page("second", SECOND_PAGE, records))
}

fn page(
    name: &'static str,
    text: &'static str,
    records: &Arc<Records>,
) -> axum::routing::MethodRouter {
    let records = Arc::clone(records);
    get(move || async move {
        let locked = if records.store_lock().is_some() {
            "locked"
        } else {
            "not locked"
        };
        say("page", &[("name", name), ("store", locked)]);
        Html(text)
    })
}

fn name_of(end: StoreEnd) -> &'static str {
    match end {
        StoreEnd::Released => "released",
        StoreEnd::StillHeld => "still held",
    }
}

/// Stands where the operating system's keychain would. The store is made once and never opened again, so
/// nobody misses its key.
struct NoKeychain;

impl KeyStore for NoKeychain {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn trial_folder() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix(FOLDER_PREFIX)
            .tempdir()
            .unwrap()
    }

    /// The owner's own browser never opens: only an environment that leads to the stand-in, with the
    /// stand-in there, is taken. There is none on a Mac, whose opener has a fixed place.
    #[test]
    fn only_the_stand_in_is_taken_for_the_opener() {
        let folder = trial_folder();
        let place = Place::at(folder.path());
        let system_folder = Some(place.system_folder().into_os_string());
        let changed = Environment {
            system_root: system_folder.clone(),
            path: system_folder,
        };
        assert!(!place.opener_is_stand_in(&changed), "nothing is there yet");
        fs::create_dir(place.system_folder()).unwrap();
        fs::write(place.stand_in(), "").unwrap();
        let on_a_mac = cfg!(target_os = "macos");
        assert_eq!(place.opener_is_stand_in(&changed), !on_a_mac);
        assert!(!place.opener_is_stand_in(&Environment::from_process()));
    }

    #[test]
    fn only_a_folder_of_a_trial_is_used() {
        let folder = trial_folder();
        assert!(Place::at(folder.path()).is_made_by_a_trial());
        let elsewhere = folder.path().join(format!("{FOLDER_PREFIX}made-up"));
        assert!(!Place::at(&elsewhere).is_made_by_a_trial());
        let other_name = std::env::temp_dir().join("Meep");
        assert!(!Place::at(&other_name).is_made_by_a_trial());
    }

    /// This test build has `testing`, whose opener panics, so the trial has to refuse it.
    #[test]
    fn a_build_with_the_feature_testing_is_refused_before_anything_is_made() {
        let folder = trial_folder();
        let code = be_meep(&Place::at(folder.path()));
        assert_eq!(code, ExitCode::from(EXIT_REFUSED));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
