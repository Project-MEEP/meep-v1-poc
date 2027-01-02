//! The scripts of Meep's pages (010:FR-040, SEC-05): each as the file that Meep gives and as the hash that a page
//! names in its tag. Both come from the one text here, so they cannot differ.
//!
//! A browser asks for a script after the page, in a request of its own. If Meep closes in between, another program
//! can answer there. With `integrity` in the tag (W3C Subresource Integrity) the browser runs only the text that the
//! page expects. Without it, the other program's script would run in a page that holds the form token, and for a
//! moment the recovery key. A script that does not fit does not run, and the forms stay off.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use data_encoding::BASE64;
use sha2::{Digest, Sha256};

pub(crate) struct Script {
    /// Its address under the random part, as a tag names it.
    name: &'static str,
    text: &'static str,
}

pub(crate) const PAGE_CHECK: Script = Script {
    name: "page_check.js",
    text: include_str!("page_check.js"),
};

pub(crate) const SHOWN_ONCE: Script = Script {
    name: "shown_once.js",
    text: include_str!("shown_once.js"),
};

pub(crate) const PRINT_BUTTON: Script = Script {
    name: "print_button.js",
    text: include_str!("print_button.js"),
};

impl Script {
    /// The file.
    pub(crate) fn answer(&self) -> Response {
        let kind = [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")];
        (kind, self.text).into_response()
    }

    /// The value of the tag's `integrity`.
    fn integrity(&self) -> String {
        let hash = Sha256::digest(self.text);
        format!("sha256-{}", BASE64.encode(&hash))
    }
}

/// The `integrity` of the script `name`; `None` when Meep has no such script.
pub(crate) fn integrity_of(name: &str) -> Option<String> {
    let scripts = [PAGE_CHECK, SHOWN_ONCE, PRINT_BUTTON];
    let script = scripts.iter().find(|script| script.name == name)?;
    Some(script.integrity())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published hash of "abc" (FIPS 180-4's example), in base64, in the form of the standard.
    #[test]
    fn the_integrity_is_the_hash_of_the_text_in_base64() {
        let script = Script {
            name: "a.js",
            text: "abc",
        };
        let expected = "sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=";
        assert_eq!(script.integrity(), expected);
        assert_eq!(integrity_of("a.js"), None);
    }
}
