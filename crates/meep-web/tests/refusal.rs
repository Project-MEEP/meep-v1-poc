//! A refused start is written to standard error as one line of owner text, and the program exits
//! with code 1 (spec 002 T145; FR-035, owner decisions D30-A, D31-A).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::errors::Error;
use meep_storage::startup::Refusal;
use meep_web::refusal::{REFUSED_EXIT, report_refusal};
use std::io::{self, Write};
use std::process::ExitCode;

fn reported(refusal: &Refusal) -> (String, ExitCode) {
    let mut err = Vec::new();
    let code = report_refusal(refusal, &mut err);
    (String::from_utf8(err).unwrap(), code)
}

#[test]
fn each_refusal_is_one_line_of_its_owner_text_and_exit_code_1() {
    let cases = [
        (
            Refusal::AlreadyOpen,
            "Meep may already be open. If it isn't, restart your computer and try again.\n",
        ),
        (
            Refusal::NeedsRecoveryKey,
            "Meep cannot find the key it keeps on this computer. Enter your recovery key to open your data.\n",
        ),
        (
            Refusal::KeychainUnreachable,
            "Meep cannot reach this computer's keychain right now, so it cannot open your data automatically. Your data is safe. Restart your computer and try again, or enter your recovery key.\n",
        ),
        (
            Refusal::LostBothKeys,
            "Your data cannot be opened without a key, and there is no way around this. If you have an owner backup, you can restore it into a new store.\n",
        ),
        (
            Refusal::WrongKey,
            "That key does not open this store. Check it and try again.\n",
        ),
        (
            Refusal::Failed(Error::StoreTooNew),
            "This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed.\n",
        ),
        // A value keeps its direction isolation marks (SEC-05 item 5).
        (
            Refusal::Failed(Error::StoreExists),
            "Something went wrong inside Meep. If this keeps happening, report this code: \u{2068}E-STORE-EXISTS\u{2069}\n",
        ),
    ];
    for (refusal, expected) in cases {
        let (text, code) = reported(&refusal);
        assert_eq!(text, expected);
        assert_eq!(text.matches('\n').count(), 1);
        assert_eq!(code, ExitCode::from(REFUSED_EXIT));
    }
    assert_eq!(REFUSED_EXIT, 1);
}

/// Standard error that cannot be written still gives exit code 1.
#[test]
fn an_unwritable_standard_error_still_exits_1() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("closed"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("closed"))
        }
    }
    assert_eq!(
        report_refusal(&Refusal::AlreadyOpen, &mut Broken),
        ExitCode::from(REFUSED_EXIT)
    );
}
