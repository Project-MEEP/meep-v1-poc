//! The browser opener (SHELL work order slice 2; D133-A, F15, FR-052): the right program for each
//! system, named by absolute path; the path as one argument; only a local file path accepted; the
//! exit rule; and a wait that ends.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_web::opener::{
    Environment, OpenerCommand, OpenerError, System, exit_is_failure, opener_command, run,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

const WINDOWS_FILE: &str = "D:\\Meep Files\\launch.html";
const UNIX_FILE: &str = "/srv/meep/launch.html";

fn environment() -> Environment {
    Environment {
        system_root: Some(OsString::from("D:\\Win")),
        path: Some(std::env::join_paths(["/usr/bin", "/opt/bin"]).unwrap()),
    }
}

fn command_for(system: System, file: &str) -> OpenerCommand {
    opener_command(system, &environment(), Path::new(file)).unwrap()
}

#[test]
fn each_system_gets_its_opener() {
    assert_eq!(
        command_for(System::Windows, WINDOWS_FILE).program,
        PathBuf::from("D:\\Win\\explorer.exe")
    );
    assert_eq!(
        command_for(System::MacOs, UNIX_FILE).program,
        PathBuf::from("/usr/bin/open")
    );
    assert_eq!(
        command_for(System::Linux, UNIX_FILE).program,
        PathBuf::from("xdg-open")
    );
}

#[test]
fn explorer_is_taken_from_the_windows_folder() {
    let cases = [
        (None, "C:\\Windows\\explorer.exe"),
        (Some("Windows"), "C:\\Windows\\explorer.exe"),
        (Some("\\\\server\\share"), "C:\\Windows\\explorer.exe"),
        (Some("D:\\Win\\"), "D:\\Win\\explorer.exe"),
    ];
    for (root, expected) in cases {
        let environment = Environment {
            system_root: root.map(OsString::from),
            path: None,
        };
        let command = opener_command(System::Windows, &environment, Path::new(WINDOWS_FILE));
        assert_eq!(
            command.unwrap().program,
            PathBuf::from(expected),
            "{root:?}"
        );
    }
}

#[test]
fn linux_looks_for_xdg_open_only_in_absolute_path_entries() {
    let environment = Environment {
        system_root: None,
        path: Some(std::env::join_paths(["/usr/bin", "", "bin", "./tools", "/opt/bin"]).unwrap()),
    };
    let command = opener_command(System::Linux, &environment, Path::new(UNIX_FILE)).unwrap();
    assert_eq!(
        command.path_env,
        Some(std::env::join_paths(["/usr/bin", "/opt/bin"]).unwrap())
    );
}

#[test]
fn the_path_is_one_argument_with_a_space_and_an_ampersand() {
    let cases = [
        (System::Windows, "D:\\Pat & Sam\\My Meep\\launch.html"),
        (System::MacOs, "/srv/My Meep & Co/launch.html"),
        (System::Linux, "/srv/My Meep & Co/launch.html"),
    ];
    for (system, file) in cases {
        let command = command_for(system, file);
        assert_eq!(command.args, vec![OsString::from(file)], "{system:?}");
    }
}

#[test]
fn only_a_file_path_is_accepted() {
    let refused = [
        (System::Windows, "https://example.test/launch"),
        (System::Windows, "file:///srv/meep/launch.html"),
        (System::Windows, "launch.html"),
        (System::Windows, ""),
        // Absolute in form; only the web-address check refuses these.
        (System::Windows, "D:\\Meep\\https://example.test/launch"),
        (System::MacOs, "https://example.test/launch"),
        (System::MacOs, "launch.html"),
        (System::MacOs, "/srv/meep/https://example.test/launch"),
        (System::Linux, "http://127.0.0.2:8080/launch"),
        (System::Linux, "file:///srv/meep/launch.html"),
        (System::Linux, "../launch.html"),
        (System::Linux, ""),
        (System::Linux, "/srv/meep/https://example.test/launch"),
    ];
    for (system, text) in refused {
        assert_eq!(
            opener_command(system, &environment(), Path::new(text)),
            Err(OpenerError::NotAFilePath),
            "{system:?} {text:?}"
        );
    }
}

#[test]
fn a_network_path_is_refused_on_windows() {
    let refused = [
        "\\\\server\\share\\launch.html",
        "\\\\?\\D:\\Meep\\launch.html",
        "\\\\.\\D:\\Meep\\launch.html",
        "//server/share/launch.html",
    ];
    for text in refused {
        assert_eq!(
            opener_command(System::Windows, &environment(), Path::new(text)),
            Err(OpenerError::NotAFilePath),
            "{text:?}"
        );
    }
}

#[test]
fn windows_exit_codes_say_nothing() {
    for code in [Some(0), Some(1), Some(2), None] {
        assert!(!exit_is_failure(System::Windows, code), "{code:?}");
    }
}

#[test]
fn on_macos_only_zero_is_success() {
    assert!(!exit_is_failure(System::MacOs, Some(0)));
    for code in [Some(1), Some(2), Some(127), None] {
        assert!(exit_is_failure(System::MacOs, code), "{code:?}");
    }
}

#[test]
fn on_linux_xdg_open_codes_1_to_4_are_failures() {
    assert!(!exit_is_failure(System::Linux, Some(0)));
    for code in [Some(1), Some(2), Some(3), Some(4)] {
        assert!(exit_is_failure(System::Linux, code), "{code:?}");
    }
    assert!(!exit_is_failure(System::Linux, Some(5)));
}

#[test]
fn a_missing_opener_is_an_error_not_a_panic() {
    let command = OpenerCommand {
        system: System::Linux,
        program: PathBuf::from("/meep-no-such-opener-program"),
        args: vec![OsString::from(UNIX_FILE)],
        path_env: None,
    };
    let result = run(&command, Duration::from_secs(1));
    assert!(matches!(result, Err(OpenerError::CannotStart(_))));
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

#[cfg(unix)]
#[test]
fn a_failing_exit_code_comes_back_as_failed() {
    let result = run(&shell_stand_in("exit 2"), Duration::from_secs(5));
    assert_eq!(result, Err(OpenerError::Failed));
}

#[cfg(unix)]
#[test]
fn a_slow_opener_does_not_hold_the_caller_past_the_limit() {
    // A real watchdog: the call runs on its own thread, and the test fails if it has not
    // answered within 3 seconds, although the stand-in runs for 4.
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = run(&shell_stand_in("sleep 4"), Duration::from_millis(200));
        let _ = sender.send(result);
    });
    let result = receiver
        .recv_timeout(Duration::from_secs(3))
        .expect("run did not answer within the watchdog time");
    assert_eq!(result, Ok(()));
}
