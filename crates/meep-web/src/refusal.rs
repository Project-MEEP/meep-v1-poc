//! A refused start, written to standard error (spec 002 T145; FR-035, owner decisions D30-A,
//! D31-A). The owner text keeps its direction isolation marks around values (SEC-05 item 5).

use crate::i18n::render;
use meep_core::messages::OwnerMessage;
use meep_storage::startup::Refusal;
use std::io::Write;
use std::process::ExitCode;

/// The exit code for every refused start (D30-A).
pub const REFUSED_EXIT: u8 = 1;

/// Write the refusal's owner text as one line to `err`, and give the exit code for it.
pub fn report_refusal(refusal: &Refusal, err: &mut dyn Write) -> ExitCode {
    report(&refusal.message(), err)
}

/// Write the owner text of `message`, which ends a start, as one line to `err`, and give the exit code.
pub(crate) fn report(message: &OwnerMessage, err: &mut dyn Write) -> ExitCode {
    write_text(message, err);
    ExitCode::from(REFUSED_EXIT)
}

/// Write the owner text of `message` as one line to `err`.
pub(crate) fn write_text(message: &OwnerMessage, err: &mut dyn Write) {
    // Every message ID has catalog text (tests/i18n.rs); the ID itself is the last resort.
    let text = render(message).unwrap_or_else(|| message.id.as_str().to_string());
    // If standard error cannot be written, the exit code still reports the refusal.
    let _ = err
        .write_all(text.as_bytes())
        .and_then(|()| err.write_all(b"\n"))
        .and_then(|()| err.flush());
}
