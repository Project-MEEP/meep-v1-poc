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
use std::process::{Command, Stdio};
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

/// A program and its arguments, ready to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenerCommand {
    pub system: System,
    /// An absolute path, except on Linux, where it is `xdg-open`, looked up in `path_env`.
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The `PATH` the program is looked up in, when it is not an absolute path.
    pub path_env: Option<OsString>,
}

/// Why the opener did not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenerError {
    /// The text is not the absolute path of a file (a web address, a relative path, a network
    /// path, empty).
    NotAFilePath,
    /// The operating system could not start the program (it is missing, or not allowed).
    CannotStart(io::ErrorKind),
    /// The opener ran and reported that it could not open the file.
    Failed,
}

/// The program and arguments that open `path` on `system`. Pure: nothing is started.
///
/// The programs are named by absolute path, because Rust looks beside the running program first
/// and a file put there would run instead. On Linux `xdg-open` comes from `PATH` (it has no fixed
/// place), without the empty and relative entries, which would mean the current folder.
///
/// # Errors
/// `NotAFilePath` when `path` is not the absolute path of a file on `system`.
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
            Some(absolute_path_entries(environment)),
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

/// Opens `path` with the current system's opener.
///
/// # Errors
/// `NotAFilePath`, `CannotStart` when the opener cannot be started, or `Failed`.
pub fn open_file(path: &Path) -> Result<(), OpenerError> {
    let command = opener_command(System::current(), &Environment::from_process(), path)?;
    run(&command, WAIT_LIMIT)
}

/// Whether the opener's exit code means it failed. `xdg-open` uses 1 to 4 for its failures and
/// `open` uses non-zero; `explorer.exe` returns 1 on success, so its code says nothing. No code
/// (the program was ended by a signal) is a failure for `open` only.
#[must_use]
pub const fn exit_is_failure(system: System, code: Option<i32>) -> bool {
    match system {
        System::Windows => false,
        System::MacOs => !matches!(code, Some(0)),
        System::Linux => matches!(code, Some(1..=4)),
    }
}

/// Starts `command` with the standard library, without a shell, and waits up to `wait_limit` for
/// the opener itself to return. If it still runs then, the answer is `Ok` and a thread named
/// `meep-opener-reaper` waits for it, so no zombie stays.
///
/// # Errors
/// `CannotStart` when the program cannot be started or waited for; `Failed` when it exits with
/// a failing code (`exit_is_failure`).
#[allow(clippy::zombie_processes)] // the reaper thread waits for a child that outlives the limit
pub fn run(command: &OpenerCommand, wait_limit: Duration) -> Result<(), OpenerError> {
    let mut process = Command::new(&command.program);
    process
        .args(&command.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(path_env) = &command.path_env {
        process.env("PATH", path_env);
    }
    let mut child = process
        .spawn()
        .map_err(|e| OpenerError::CannotStart(e.kind()))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if exit_is_failure(command.system, status.code()) {
                    Err(OpenerError::Failed)
                } else {
                    Ok(())
                };
            }
            Ok(None) => {}
            Err(e) => return Err(OpenerError::CannotStart(e.kind())),
        }
        if started.elapsed() >= wait_limit {
            break;
        }
        thread::sleep(POLL);
    }
    thread::Builder::new()
        .name(String::from("meep-opener-reaper"))
        .spawn(move || {
            let _ = child.wait();
        })
        .map(|_reaper| ())
        .map_err(|e| OpenerError::CannotStart(e.kind()))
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

/// The `PATH` entries that are absolute. An empty entry or a relative one means the current
/// folder, where a planted `xdg-open` could sit.
fn absolute_path_entries(environment: &Environment) -> OsString {
    let mut kept = Vec::new();
    if let Some(path) = &environment.path {
        for entry in std::env::split_paths(path) {
            if entry.to_string_lossy().starts_with('/') {
                kept.push(entry);
            }
        }
    }
    std::env::join_paths(kept).unwrap_or_default()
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
