//! The browser opener (SHELL work order slice 2; D133-A, F15, FR-052): the right program for each
//! system, the path as one argument, only a file path accepted, and a missing program an error.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_web::opener::{OpenerCommand, OpenerError, System, opener_command, run};
use std::ffi::OsString;
use std::path::Path;

const WINDOWS_FILE: &str = "C:\\Users\\Pat Example\\Meep\\launch.html";
const UNIX_FILE: &str = "/home/pat/Meep/launch.html";

#[test]
fn each_system_gets_its_opener() {
    let cases = [
        (System::Windows, WINDOWS_FILE, "explorer.exe"),
        (System::MacOs, UNIX_FILE, "open"),
        (System::Linux, UNIX_FILE, "xdg-open"),
    ];
    for (system, file, program) in cases {
        let command = opener_command(system, Path::new(file)).unwrap();
        assert_eq!(command.program, program, "{system:?}");
    }
}

#[test]
fn the_path_is_one_argument_with_a_space_and_an_ampersand() {
    let cases = [
        (System::Windows, "C:\\Users\\Pat & Sam\\My Meep\\launch.html"),
        (System::MacOs, "/Users/pat/My Meep & Co/launch.html"),
        (System::Linux, "/home/pat/My Meep & Co/launch.html"),
    ];
    for (system, file) in cases {
        let command = opener_command(system, Path::new(file)).unwrap();
        assert_eq!(command.args, vec![OsString::from(file)], "{system:?}");
    }
}

#[test]
fn only_a_file_path_is_accepted() {
    let refused = [
        (System::Windows, "https://example.test/launch"),
        (System::Windows, "file:///C:/Users/pat/launch.html"),
        (System::Windows, "launch.html"),
        (System::Windows, ""),
        (System::MacOs, "https://example.test/launch"),
        (System::MacOs, "launch.html"),
        (System::Linux, "http://127.0.0.2:8080/launch"),
        (System::Linux, "file:///home/pat/launch.html"),
        (System::Linux, "../launch.html"),
        (System::Linux, ""),
    ];
    for (system, text) in refused {
        assert_eq!(
            opener_command(system, Path::new(text)),
            Err(OpenerError::NotAFilePath),
            "{system:?} {text:?}"
        );
    }
}

#[test]
fn a_missing_opener_is_an_error_not_a_panic() {
    let command = OpenerCommand {
        program: "meep-no-such-opener-program",
        args: vec![OsString::from(UNIX_FILE)],
    };
    assert!(matches!(run(&command), Err(OpenerError::CannotStart(_))));
}
