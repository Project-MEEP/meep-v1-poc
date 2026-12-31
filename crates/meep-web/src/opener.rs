//! The program that shows a file in the patient's browser (spec 002, SHELL work order slice 2;
//! D133-A, F15, FR-052). Only a file path goes in: `explorer.exe` on Windows, `open` on macOS,
//! `xdg-open` on Linux. The path is one argument of its own, never joined into a command line,
//! and never passed to a shell.
//!
//! The path is on the command line, and on Linux other accounts can read command lines: the path
//! must hold nothing secret (FR-052). A web address is refused for the same reason.
//!
//! Open question for the acceptance run: whether a comma in a Windows path is safe for
//! `explorer.exe`, which uses commas in its own options.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How long `open_file` waits for the opener itself. `xdg-open` may run the browser in the
/// foreground, so the wait ends here and a named thread reaps the process later.
pub const WAIT_LIMIT: Duration = Duration::from_secs(5);

/// How often the opener is checked while it is waited for.
const POLL: Duration = Duration::from_millis(25);

/// The systems Meep knows an opener for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Windows,
    MacOs,
    Linux,
}

impl System {
    /// The system this build runs on. Every system that is not Windows or macOS gets `xdg-open`.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// The two environment values that decide where the opener is looked for.
#[derive(Debug, Clone, Default)]
pub struct Environment {
    /// `SystemRoot`: the Windows folder.
    pub system_root: Option<OsString>,
    /// `PATH`.
    pub path: Option<OsString>,
}

impl Environment {
    /// The values of this process.
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            system_root: std::env::var_os("SystemRoot"),
            path: std::env::var_os("PATH"),
        }
    }
}

/// A program and its arguments, ready to start. Only this module starts one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenerCommand {
    pub system: System,
    /// An absolute path, except on Linux, where it is `xdg-open`, looked up in `path_env`.
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The `PATH` the program is looked up in, when it is not an absolute path.
    pub path_env: Option<OsString>,
}

/// Why the opener did not run, or did not succeed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenerError {
    /// The text is not the absolute path of a file (a web address, a relative path, a network
    /// path, empty).
    NotAFilePath,
    /// Linux: `PATH` is unset or holds no absolute entry. Nothing was started: an empty `PATH`
    /// would make the system look in the current folder.
    NoSearchPath,
    /// The operating system could not start the program (it is missing, or not allowed). Nothing
    /// was started: the caller may try again.
    CannotStart(io::ErrorKind),
    /// The opener ran and reported that it could not open the file.
    Failed,
    /// The opener **was started**, but what became of it is not known: looking at it failed, or it
    /// still ran after the wait limit and no thread could be started to wait for it. The caller
    /// must not launch it again. The child was handed to the reaper thread, or, when that thread
    /// could not be started, checked once more and reaped if it had ended; if it still ran, it
    /// stays a zombie on Unix until Meep ends.
    OutcomeUnknown,
}

/// The program and arguments that open `path` on `system`. Pure: nothing is started.
///
/// The programs are named by absolute path, because Rust looks beside the running program first
/// and a file put there would run instead. On Linux `xdg-open` comes from `PATH` (it has no fixed
/// place), reduced to its absolute entries: an empty or relative entry means the current folder,
/// and an empty `PATH` is no better, because glibc then also searches the current folder. With no
/// absolute entry left, the answer is an error.
///
/// # Errors
/// `NotAFilePath` when `path` is not the absolute path of a file on `system`; `NoSearchPath` on
/// Linux when `PATH` has no absolute entry.
pub fn opener_command(
    system: System,
    environment: &Environment,
    path: &Path,
) -> Result<OpenerCommand, OpenerError> {
    if !is_file_path(system, path) {
        return Err(OpenerError::NotAFilePath);
    }
    let (program, path_env) = match system {
        System::Windows => (windows_explorer(environment), None),
        System::MacOs => (PathBuf::from("/usr/bin/open"), None),
        System::Linux => (
            PathBuf::from("xdg-open"),
            Some(absolute_path_entries(environment).ok_or(OpenerError::NoSearchPath)?),
        ),
    };
    let args = vec![path.as_os_str().to_owned()];
    Ok(OpenerCommand {
        system,
        program,
        args,
        path_env,
    })
}

/// Starts the current system's opener on `path`.
///
/// `Ok` means the opener was **started** and, if its end was observed before the deadline
/// (`WAIT_LIMIT` from before the start), it did not report a failure. It does not mean a page was
/// shown. Not told apart: a failure that comes after the deadline, and an opener ended by a signal
/// (a failure for `open` only). Failures are the codes `exit_is_failure` names; on Windows none.
///
/// A build with the test-only feature `testing` panics here and starts nothing, so that no test opens
/// a window on somebody's screen. No release build can have that feature (FOUND-07; `lib.rs`).
///
/// # Errors
/// `NotAFilePath`, `NoSearchPath`, `CannotStart`, `Failed` or `OutcomeUnknown`.
pub fn open_file(path: &Path) -> Result<(), OpenerError> {
    #[cfg(feature = "testing")]
    fail_the_test_that_got_here();
    let command = opener_command(System::current(), &Environment::from_process(), path)?;
    run(&command, WAIT_LIMIT)
}

/// Before the path is even looked at, so that the check of this needs no file that could open.
#[cfg(feature = "testing")]
#[allow(clippy::panic)] // ERR-01: test-only code, which no release build has
fn fail_the_test_that_got_here() {
    panic!("a test reached the real browser opener: give it a stand-in");
}

/// Whether the opener's exit code means it failed. Windows: never, whatever the code (`explorer.exe`
/// returns 1 on success, and 126 and 127 mean nothing there). macOS: any code but 0, and an end by
/// a signal. Linux: exactly the codes 1 to 4 (`xdg-open`'s own failures), 126 and 127 (the program
/// could not be run or was not found); every other code, and an end by a signal, is not.
#[must_use]
pub const fn exit_is_failure(system: System, code: Option<i32>) -> bool {
    match system {
        System::Windows => false,
        System::MacOs => !matches!(code, Some(0)),
        System::Linux => matches!(code, Some(1..=4 | 126 | 127)),
    }
}

/// What one look at the opener showed.
enum Poll {
    Running,
    Exited(Option<i32>),
}

/// How the wait ended.
#[derive(Debug, PartialEq, Eq)]
enum Watched {
    Exited(Option<i32>),
    /// The limit passed first. A status that shows up at or after the limit is not taken: the
    /// answer must not depend on how late the caller got to look.
    StillRunning,
}

/// Looks at the opener until it ends or `limit` has passed. The clock, the look and the pause are
/// parameters so the boundary can be tested without waiting. The time is read after each look,
/// before its status is accepted.
fn watch(
    limit: Duration,
    mut elapsed: impl FnMut() -> Duration,
    mut look: impl FnMut() -> io::Result<Poll>,
    mut pause: impl FnMut(),
) -> io::Result<Watched> {
    loop {
        let seen = look()?;
        let past_limit = elapsed() >= limit;
        match seen {
            Poll::Exited(code) if !past_limit => return Ok(Watched::Exited(code)),
            _ if past_limit => return Ok(Watched::StillRunning),
            _ => pause(),
        }
    }
}

/// Starts `command` with the standard library, without a shell, and waits up to `wait_limit`,
/// counted from before the start, for the opener itself to return. If it still runs then, a thread
/// named `meep-opener-reaper` waits for it, so no zombie stays, and the answer is `Ok`.
#[allow(clippy::zombie_processes)] // the reaper waits for a child that outlives the limit
fn run(command: &OpenerCommand, wait_limit: Duration) -> Result<(), OpenerError> {
    let mut process = Command::new(&command.program);
    process
        .args(&command.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(path_env) = &command.path_env {
        process.env("PATH", path_env);
    }
    let started = Instant::now();
    // `CannotStart` comes from the spawn alone: nothing is running if it fails.
    let child = process
        .spawn()
        .map_err(|e| OpenerError::CannotStart(e.kind()))?;
    supervise(
        child,
        command.system,
        wait_limit,
        || started.elapsed(),
        look_at_child,
        || thread::sleep(POLL),
        start_thread,
    )
}

/// One look at a started opener.
fn look_at_child(child: &mut Child) -> io::Result<Poll> {
    child
        .try_wait()
        .map(|status| status.map_or(Poll::Running, |status| Poll::Exited(status.code())))
}

/// Waits for a started `child` (see `watch`) and turns the end into the answer. From here on the
/// opener is running, so `CannotStart` is not an answer: when a look fails, the child goes to the
/// reaper and the answer is `OutcomeUnknown`, also when the reaper then works; when the limit
/// passes, the child goes to the reaper and the answer is `Ok`.
fn supervise(
    mut child: Child,
    system: System,
    limit: Duration,
    elapsed: impl FnMut() -> Duration,
    mut look: impl FnMut(&mut Child) -> io::Result<Poll>,
    pause: impl FnMut(),
    start: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
) -> Result<(), OpenerError> {
    match watch(limit, elapsed, || look(&mut child), pause) {
        Err(_) => {
            let _ = hand_to_reaper(child, start);
            Err(OpenerError::OutcomeUnknown)
        }
        Ok(Watched::Exited(code)) if exit_is_failure(system, code) => Err(OpenerError::Failed),
        Ok(Watched::Exited(_)) => Ok(()),
        Ok(Watched::StillRunning) => hand_to_reaper(child, start),
    }
}

/// Starts the named thread that waits for the opener.
fn start_thread(job: Box<dyn FnOnce() + Send>) -> io::Result<()> {
    thread::Builder::new()
        .name(String::from("meep-opener-reaper"))
        .spawn(job)
        .map(|_reaper| ())
}

/// Hands a running `child` to a thread that waits for it. If `start` cannot start the thread, the
/// child is checked once more and reaped if it ended; if it still runs it stays unreaped until
/// Meep ends, and the answer is `OutcomeUnknown`.
fn hand_to_reaper(
    child: Child,
    start: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
) -> Result<(), OpenerError> {
    let shared = Arc::new(Mutex::new(child));
    let for_thread = Arc::clone(&shared);
    let job = Box::new(move || {
        if let Ok(mut child) = for_thread.lock() {
            let _ = child.wait();
        }
    });
    match start(job) {
        Ok(()) => Ok(()),
        Err(_) => {
            if let Ok(mut child) = shared.lock() {
                let _ = child.try_wait();
            }
            Err(OpenerError::OutcomeUnknown)
        }
    }
}

/// `explorer.exe` in the Windows folder: `SystemRoot` when it is an absolute drive path, else
/// `C:\Windows`.
fn windows_explorer(environment: &Environment) -> PathBuf {
    let root = environment
        .system_root
        .as_ref()
        .map(|root| root.to_string_lossy().into_owned())
        .filter(|root| is_drive_path(root))
        .unwrap_or_else(|| String::from("C:\\Windows"));
    let root = root.trim_end_matches(['\\', '/']);
    PathBuf::from(format!("{root}\\explorer.exe"))
}

/// The `PATH` entries that are absolute, joined again; `None` when there is none (or `PATH` is
/// unset, or the entries cannot be joined).
fn absolute_path_entries(environment: &Environment) -> Option<OsString> {
    let mut kept = Vec::new();
    if let Some(path) = &environment.path {
        for entry in std::env::split_paths(path) {
            if entry.to_string_lossy().starts_with('/') {
                kept.push(entry);
            }
        }
    }
    if kept.is_empty() {
        return None;
    }
    std::env::join_paths(kept).ok()
}

/// `X:\` or `X:/` and what follows: a Windows path on a drive. Network paths (`\\server\share`,
/// `\\?\`, `\\.\`) are not.
fn is_drive_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// An absolute file path in `system`'s own notation, judged by its text so the answer does not
/// depend on the system the tests run on. A web address is never one.
fn is_file_path(system: System, path: &Path) -> bool {
    let text = path.to_string_lossy();
    if text.contains("://") {
        return false;
    }
    match system {
        System::Windows => is_drive_path(&text),
        System::MacOs | System::Linux => text.starts_with('/'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Runs `watch` with a scripted clock and scripted looks; returns the answer and the pauses.
    fn scripted(limit_secs: f64, steps: &[(f64, Option<Option<i32>>)]) -> (Watched, usize) {
        let mut clock: VecDeque<Duration> = steps
            .iter()
            .map(|(t, _)| Duration::from_secs_f64(*t))
            .collect();
        let mut looks: VecDeque<Option<Option<i32>>> = steps.iter().map(|(_, s)| *s).collect();
        let mut pauses = 0;
        let answer = watch(
            Duration::from_secs_f64(limit_secs),
            || clock.pop_front().unwrap(),
            || {
                Ok(match looks.pop_front().unwrap() {
                    Some(code) => Poll::Exited(code),
                    None => Poll::Running,
                })
            },
            || pauses += 1,
        )
        .unwrap();
        (answer, pauses)
    }

    #[test]
    fn a_status_before_the_limit_is_taken() {
        assert_eq!(
            scripted(5.0, &[(4.999, Some(Some(2)))]),
            (Watched::Exited(Some(2)), 0)
        );
    }

    #[test]
    fn a_status_at_the_limit_is_not_taken() {
        assert_eq!(
            scripted(5.0, &[(5.0, Some(Some(2)))]),
            (Watched::StillRunning, 0)
        );
    }

    #[test]
    fn a_status_after_the_limit_is_not_taken() {
        assert_eq!(
            scripted(5.0, &[(6.0, Some(Some(0)))]),
            (Watched::StillRunning, 0)
        );
    }

    #[test]
    fn a_running_opener_is_looked_at_again_until_the_limit() {
        let steps = [(1.0, None), (3.0, None), (5.0, None)];
        assert_eq!(scripted(5.0, &steps), (Watched::StillRunning, 2));
    }

    #[test]
    fn an_opener_that_ends_on_a_later_look_is_taken() {
        let steps = [(1.0, None), (2.0, Some(None))];
        assert_eq!(scripted(5.0, &steps), (Watched::Exited(None), 1));
    }

    /// No test may open a window. The path is one that the opener refuses, so without the stop this
    /// test fails and still opens nothing.
    #[test]
    #[should_panic(expected = "a test reached the real browser opener")]
    fn a_test_build_never_starts_the_real_opener() {
        let _ = open_file(Path::new("not-an-absolute-path.html"));
    }

    #[cfg(unix)]
    fn shell_stand_in(script: &str) -> OpenerCommand {
        OpenerCommand {
            system: System::Linux,
            program: PathBuf::from("/bin/sh"),
            args: vec![OsString::from("-c"), OsString::from(script)],
            path_env: None,
        }
    }

    #[test]
    fn a_missing_opener_is_an_error_not_a_panic() {
        let command = OpenerCommand {
            system: System::Linux,
            program: PathBuf::from("/meep-no-such-opener-program"),
            args: vec![OsString::from("/srv/meep/launch.html")],
            path_env: None,
        };
        let result = run(&command, Duration::from_secs(1));
        assert!(matches!(result, Err(OpenerError::CannotStart(_))));
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_exit_code_comes_back_as_failed() {
        for script in ["exit 2", "exit 126", "exit 127"] {
            let result = run(&shell_stand_in(script), Duration::from_secs(5));
            assert_eq!(result, Err(OpenerError::Failed), "{script}");
        }
        assert_eq!(
            run(&shell_stand_in("exit 0"), Duration::from_secs(5)),
            Ok(())
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_opener_does_not_hold_the_caller_past_the_limit() {
        // A real watchdog: the call runs on its own thread, and the test fails if it has not
        // answered within 3 seconds, although the stand-in runs for 4.
        let (sender, receiver) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let result = run(&shell_stand_in("sleep 4"), Duration::from_millis(200));
            let _ = sender.send(result);
        });
        let result = receiver
            .recv_timeout(Duration::from_secs(3))
            .expect("run did not answer within the watchdog time");
        assert_eq!(result, Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn run_looks_the_program_up_in_the_path_env_it_is_given() {
        let command = |path_env: &str| OpenerCommand {
            system: System::Linux,
            program: PathBuf::from("sh"),
            args: vec![OsString::from("-c"), OsString::from("exit 0")],
            path_env: Some(OsString::from(path_env)),
        };
        assert_eq!(
            run(&command("/bin:/usr/bin"), Duration::from_secs(5)),
            Ok(())
        );
        assert_eq!(
            run(&command("/meep-no-such-folder"), Duration::from_secs(5)),
            Err(OpenerError::CannotStart(io::ErrorKind::NotFound))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_reaper_thread_that_cannot_start_is_not_watched() {
        let child = Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .spawn()
            .unwrap();
        let result = hand_to_reaper(child, |_job| Err(io::Error::other("no thread")));
        assert_eq!(result, Err(OpenerError::OutcomeUnknown));
    }

    #[cfg(unix)]
    #[test]
    fn a_reaper_thread_that_starts_waits_for_the_child() {
        let child = Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .spawn()
            .unwrap();
        let result = hand_to_reaper(child, start_thread);
        assert_eq!(result, Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_look_is_not_cannot_start_and_the_child_goes_to_clean_up() {
        let child = Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .spawn()
            .unwrap();
        let handed_over = std::cell::Cell::new(false);
        let result = supervise(
            child,
            System::Linux,
            Duration::from_secs(5),
            || Duration::ZERO,
            |_child| Err(io::Error::other("look failed")),
            || (),
            |job| {
                handed_over.set(true);
                job();
                Ok(())
            },
        );
        assert_eq!(result, Err(OpenerError::OutcomeUnknown));
        assert!(handed_over.get(), "the child was not handed to clean-up");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_reaper_leaves_no_zombie() {
        let child = Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .spawn()
            .unwrap();
        let pid = child.id();
        let result = hand_to_reaper(child, |job| {
            job();
            Ok(())
        });
        assert_eq!(result, Ok(()));
        // A child that was not waited for stays in /proc as a zombie.
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
    }
}
