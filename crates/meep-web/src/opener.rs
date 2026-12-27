//! The program that shows a file in the patient's browser (spec 002, SHELL work order slice 2;
//! D133-A, F15, FR-052). Only a file path goes in: `explorer.exe` on Windows, `open` on macOS,
//! `xdg-open` on Linux. The path is one argument of its own, never joined into a command line,
//! and never passed to a shell. Nothing secret belongs on a command line (FR-052), so a web
//! address, which could carry one, is refused.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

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

/// A program and its arguments, ready to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenerCommand {
    pub program: &'static str,
    pub args: Vec<OsString>,
}

/// Why the opener did not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenerError {
    /// The text is not the absolute path of a file (a web address, a relative path, empty).
    NotAFilePath,
    /// The operating system could not start the program (it is missing, or not allowed).
    CannotStart(io::ErrorKind),
}

/// The program and arguments that open `path` on `system`. Pure: nothing is started.
///
/// # Errors
/// `NotAFilePath` when `path` is not the absolute path of a file on `system`.
pub fn opener_command(system: System, path: &Path) -> Result<OpenerCommand, OpenerError> {
    if !is_file_path(system, path) {
        return Err(OpenerError::NotAFilePath);
    }
    let program = match system {
        System::Windows => "explorer.exe",
        System::MacOs => "open",
        System::Linux => "xdg-open",
    };
    let args = vec![path.as_os_str().to_owned()];
    Ok(OpenerCommand { program, args })
}

/// Opens `path` with the current system's opener.
///
/// # Errors
/// `NotAFilePath`, or `CannotStart` when the opener cannot be started.
pub fn open_file(path: &Path) -> Result<(), OpenerError> {
    run(&opener_command(System::current(), path)?)
}

/// Starts `command` with the standard library, without a shell, and waits for the opener itself
/// to return (not for the browser). Its exit code is not judged: `explorer.exe` reports 1 on
/// success.
///
/// # Errors
/// `CannotStart` when the program cannot be started or waited for.
pub fn run(command: &OpenerCommand) -> Result<(), OpenerError> {
    let mut child = Command::new(command.program)
        .args(&command.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| OpenerError::CannotStart(e.kind()))?;
    child
        .wait()
        .map(|_status| ())
        .map_err(|e| OpenerError::CannotStart(e.kind()))
}

/// An absolute file path in `system`'s own notation, judged by its text so the answer does not
/// depend on the system the tests run on. A web address is never one.
fn is_file_path(system: System, path: &Path) -> bool {
    let text = path.to_string_lossy();
    if text.contains("://") {
        return false;
    }
    match system {
        System::Windows => {
            let bytes = text.as_bytes();
            let drive = bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'\\' || bytes[2] == b'/');
            drive || text.starts_with("\\\\")
        }
        System::MacOs | System::Linux => text.starts_with('/'),
    }
}
