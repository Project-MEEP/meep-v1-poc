//! What the launch file says (spec 002 T139, launch file part; FR-052, FOUND-11, SEC-08; SHELL work
//! order slice 8): the page the owner's browser opens from disk to get into Meep.
//!
//! The page is `launch_page.html`. It asks whoever answers at the launch address for the proof that
//! only this Meep can give (`launch_proof.rs`), checks it itself, and only then makes the form that
//! brings the launch token. The form stands in a second page that takes this one's place in the
//! browser's history, so Back does not lead to a used launch file (owner, 2026-12-28); a browser that
//! declines this signs in too, but keeps the launch file in its history. Without a valid proof the page
//! sends no token and shows the owner's text for that. Its markup alone sends nothing, so with
//! JavaScript off nothing leaves it, and the text for that case stands in it from the start.
//!
//! The script is the same in every launch file. What differs stands in the attributes of the script's
//! element, escaped like every value here. `start.rs` calls this; the program does not yet.

use crate::i18n::render;
use crate::launch::LaunchPass;
use crate::launch_file::{LaunchFileError, Written, write_launch_file};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::lock::StoreLock;
use std::net::SocketAddrV4;
use std::path::Path;

/// The page, with a place such as `[[host]]` for each value.
const PAGE: &str = include_str!("launch_page.html");

/// Writes this launch's page as the launch file (`write_launch_file` says how and where). `address`
/// is the one Meep listens on.
///
/// The pass is used up here, whether or not the file could be written: after this call the launch
/// file is the only place that holds the token and the proof key as text. (Their bytes in memory are
/// dropped, not overwritten.)
///
/// # Errors
///
/// The launch file was not written whole and safe, and the pass is gone. The caller has to:
/// 1. **Retire the `Exchange` that belongs to the pass** (`Exchange::retire`). It does not know of the
///    failure and takes the token for the rest of its 60 seconds, and a file that stayed may hold that
///    token in a form that can be read.
/// 2. **Try the removal again** when the error, `LaunchFileError::Write` or `NotOwnerOnly`, comes with
///    `Cleanup::Remains`: the file is still there, and its handle has `remove`. Nothing else tries
///    again before the next start.
/// 3. **Begin anew** for another try, with a new `Exchange` and its pass.
///
/// ```no_run
/// use meep_web::{launch::LaunchPass, launch_page::write_launch_page};
/// # use {meep_storage::lock::StoreLock, std::net::SocketAddrV4, std::path::Path};
/// fn once(lock: &StoreLock, folder: &Path, pass: LaunchPass, address: SocketAddrV4) {
///     let _ = write_launch_page(lock, folder, pass, address);
/// }
/// ```
///
/// A second file from the same pass does not compile:
///
/// ```compile_fail
/// use meep_web::{launch::LaunchPass, launch_page::write_launch_page};
/// # use {meep_storage::lock::StoreLock, std::net::SocketAddrV4, std::path::Path};
/// fn twice(lock: &StoreLock, folder: &Path, pass: LaunchPass, address: SocketAddrV4) {
///     let _ = write_launch_page(lock, folder, pass, address);
///     let _ = write_launch_page(lock, folder, pass, address);
/// }
/// ```
pub fn write_launch_page<'l>(
    lock: &'l StoreLock,
    folder: &Path,
    pass: LaunchPass,
    address: SocketAddrV4,
) -> Result<Written<'l>, LaunchFileError<'l>> {
    let page = page_for(pass, address);
    write_launch_file(lock, folder, page.as_bytes())
}

/// The page for one launch. It takes the pass by value, so the page is all that is left of it.
pub(crate) fn page_for(pass: LaunchPass, address: SocketAddrV4) -> String {
    let needs_javascript = text_of(MessageId::LaunchNeedsJavascript);
    let check_failed = text_of(MessageId::LaunchCheckFailed);
    let host = address.to_string();
    let values = [
        ("[[needs-javascript]]", needs_javascript.as_str()),
        ("[[check-failed]]", check_failed.as_str()),
        ("[[host]]", host.as_str()),
        ("[[path]]", pass.path.as_str()),
        ("[[token]]", pass.token.as_str()),
        ("[[proof-key]]", pass.proof_key.as_str()),
    ];
    values
        .iter()
        .fold(PAGE.to_string(), |page, (place, value)| {
            put(&page, place, value)
        })
}

/// `page` with `value` in its `place`, escaped.
fn put(page: &str, place: &str, value: &str) -> String {
    page.replace(place, &escaped(value))
}

/// `text` as it may stand in an element or in an attribute between double quotes.
pub(crate) fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// The owner's text for `id`, which takes no values.
fn text_of(id: MessageId) -> String {
    let message = OwnerMessage {
        id,
        args: Vec::new(),
    };
    // Every message ID has catalog text (tests/i18n.rs); the ID itself is the last resort.
    render(&message).unwrap_or_else(|| id.as_str().to_string())
}

/// The page as a text, for this crate's own tests. Only under the test-only feature `testing`, which
/// no release build can have (FOUND-07; `lib.rs`).
#[cfg(feature = "testing")]
pub mod testing {
    use crate::launch::LaunchPass;
    use std::net::SocketAddrV4;

    pub fn page_for(pass: LaunchPass, address: SocketAddrV4) -> String {
        super::page_for(pass, address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SEC-05 item 2. The values of today need no escaping; this holds for those of tomorrow.
    #[test]
    fn values_are_escaped() {
        let hostile = "\"><script>a='1'&b</script>";
        assert_eq!(
            put("<p title=\"[[x]]\">[[x]]</p>", "[[x]]", hostile),
            "<p title=\"&quot;&gt;&lt;script&gt;a=&#39;1&#39;&amp;b&lt;/script&gt;\">\
             &quot;&gt;&lt;script&gt;a=&#39;1&#39;&amp;b&lt;/script&gt;</p>"
        );
    }
}
