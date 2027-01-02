//! The secrets of one launch and the checks against them (spec 002 T111 and T114 parts;
//! FR-021, FR-024, FR-052, D135-A, D203; SHELL work order F4, F5, F6, F14): the random part every
//! page address starts with, the cookie, the form token of every change, and the key of the page check.
//!
//! Each is its own 256-bit value from the operating system's random source, and a request's value
//! is compared with Meep's own, never with another value of the same request: a made-up cookie
//! with a form token to match is worth nothing (F6). They live in memory only and end with the
//! program (D135-A), so nothing from one launch opens the next.
//!
//! Nothing outside this crate can read the random part or the cookie out of a `Session`: the exchange
//! (`launch.rs`), inside this crate, is the one place that hands the cookie to a browser that has none
//! (FR-052). The form token goes only into the forms of pages that require that cookie (FOUND-11), never into
//! an address, a link or a GET form (an addition of the security review, still Proposed in FOUND-11). So the
//! guard gives it (`FormToken`) to the page of a request that brought the cookie, and to nothing else. No page
//! has a form yet. The key of the page check (`page_check.rs`) goes the same way; no request brings it back.
//! The exception is the module `testing`, which exists only under the test-only feature of that
//! name (FOUND-07).

use crate::launch_proof::{PAGE_LABEL, ProofKey};
use crate::random::{RandomError, Secret};
use axum::http::{HeaderMap, header};
use cookie::{Cookie, SameSite};
use std::fmt;
use std::sync::Arc;
use subtle::ConstantTimeEq;

/// The cookie's name. It holds no port: cookies ignore ports, so a port in it protects nothing
/// (F14).
pub const COOKIE_NAME: &str = "meep_session";

/// The name of the form field that carries the form token.
pub const FORM_TOKEN_FIELD: &str = "form_token";

/// A secret as the text a browser sends back: lower-case hex digits, two for each byte, so it
/// stands unchanged in a path, a cookie and a form. Its `Debug` shows nothing of it (SEC-07).
pub(crate) struct SecretText(String);

impl SecretText {
    /// A new one from the operating system's random source.
    pub(crate) fn generate() -> Result<Self, RandomError> {
        Secret::generate().map(|secret| Self::of(&secret))
    }

    /// The text of a secret that something else keeps as bytes.
    pub(crate) fn of(secret: &Secret) -> Self {
        Self(hex(secret.as_bytes()))
    }

    /// Whether `given` is this secret, in a time that does not depend on where the two differ
    /// (F5). A value of another length is refused at once: the length is no secret.
    pub(crate) fn matches(&self, given: &[u8]) -> bool {
        self.0.as_bytes().ct_eq(given).into()
    }

    /// The digits, for the code that hands the secret to the browser.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// `/<digits>/`: the secret as the random part of an address.
    pub(crate) fn as_path(&self) -> String {
        ["/", &self.0, "/"].concat()
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretText(..)")
    }
}

/// This session's form token, for the forms of a page. A page takes it from its request
/// (`axum::Extension<FormToken>`), where only the guard puts it. Its `Debug` shows nothing of it (SEC-07).
#[derive(Debug, Clone)]
pub struct FormToken(Arc<SecretText>);

impl FormToken {
    /// The value of the hidden field `FORM_TOKEN_FIELD` of a POST form. Never for a log (SEC-07), nor for an
    /// address, a link or a GET form (still Proposed in FOUND-11).
    pub fn field_value(&self) -> &str {
        self.0.as_str()
    }
}

/// The secrets of one launch. It has no `Clone`, and its `Debug` shows none of them.
#[derive(Debug)]
pub struct Session {
    path: SecretText,
    cookie: SecretText,
    form_token: FormToken,
    page_key: Arc<ProofKey>,
}

impl Session {
    /// New secrets from the operating system. A failing source is a start error (L2, I6).
    pub fn generate() -> Result<Self, RandomError> {
        Ok(Self {
            path: SecretText::generate()?,
            cookie: SecretText::generate()?,
            form_token: FormToken(Arc::new(SecretText::generate()?)),
            page_key: Arc::new(ProofKey::generate(PAGE_LABEL)?),
        })
    }

    /// `/<random>/`: what every page address of this launch starts with, and the cookie's `Path`.
    pub(crate) fn address_prefix(&self) -> String {
        self.path.as_path()
    }

    /// Whether `path` lies under this launch's random part. `/<random>` without the slash after it
    /// does not: a browser sends no cookie there (F5).
    pub(crate) fn owns_path(&self, path: &str) -> bool {
        path.strip_prefix('/')
            .and_then(|rest| rest.split_once('/'))
            .is_some_and(|(first, _)| self.path.matches(first.as_bytes()))
    }

    /// Whether one of the request's cookies is this launch's. Every cookie of the name is looked
    /// at: another program can plant one of the same name on this computer, and the browser then
    /// sends both. Read as bytes, so a planted cookie that is not text hides nothing either.
    pub(crate) fn has_cookie(&self, headers: &HeaderMap) -> bool {
        headers
            .get_all(header::COOKIE)
            .iter()
            .flat_map(|line| line.as_bytes().split(|byte| *byte == b';'))
            .filter_map(|pair| value_of(pair.trim_ascii(), COOKIE_NAME))
            .any(|value| self.cookie.matches(value))
    }

    /// For the guard, which gives it only to the page of a request with this session's cookie.
    pub(crate) fn form_token(&self) -> FormToken {
        self.form_token.clone()
    }

    /// For the guard, which gives it only to the page of a request with this session's cookie.
    pub(crate) fn page_key(&self) -> Arc<ProofKey> {
        Arc::clone(&self.page_key)
    }

    /// Whether `form`, the body of a form as it was sent, carries this launch's form token in
    /// exactly one `form_token` field. The name and the token hold no character that a browser
    /// writes in another way in a form, so the field is looked for as it stands.
    pub(crate) fn has_form_token(&self, form: &[u8]) -> bool {
        let mut given = form
            .split(|byte| *byte == b'&')
            .filter_map(|field| value_of(field, FORM_TOKEN_FIELD));
        match (given.next(), given.next()) {
            (Some(value), None) => self.form_token.0.matches(value),
            _ => false,
        }
    }

    /// The `Set-Cookie` value that gives a browser this session. `HttpOnly` and `SameSite=Strict`,
    /// sent only under the random part, no `Domain`, and no end time: it lasts as long as Meep runs
    /// (FR-052, D135-A). `Secure` as well, although Meep serves plain http: an address in
    /// 127.0.0.0/8 counts as trustworthy (W3C Secure Contexts, section 3.1). In a trial
    /// against a stand-in for Meep, Chrome and Edge on Windows kept such a cookie and sent it back
    /// there. Firefox, Linux and Meep itself are not tested yet: slice 11.
    pub(crate) fn set_cookie(&self) -> String {
        Cookie::build((COOKIE_NAME, self.cookie.0.as_str()))
            .path(self.address_prefix())
            .http_only(true)
            .secure(true)
            .same_site(SameSite::Strict)
            .build()
            .to_string()
    }
}

/// `bytes` as lower-case hex digits, two for each byte.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The value of `pair` when it is `<name>=<value>`.
pub(crate) fn value_of<'a>(pair: &'a [u8], name: &str) -> Option<&'a [u8]> {
    pair.strip_prefix(name.as_bytes())?.strip_prefix(b"=")
}

/// What a browser holds after sign-in, for this crate's own server tests. Only under the test-only
/// feature `testing`, which no release build can have (FOUND-07; `lib.rs`).
#[cfg(feature = "testing")]
pub mod testing {
    use super::Session;

    /// One launch's secrets, readable. No `Debug`, so that a failing test prints none of them.
    #[derive(Clone)]
    pub struct SignedIn {
        /// `/<random>/`.
        pub address_prefix: String,
        /// The whole `Set-Cookie` value.
        pub set_cookie: String,
        pub form_token: String,
        pub page_key: String,
    }

    pub fn signed_in(session: &Session) -> SignedIn {
        SignedIn {
            address_prefix: session.address_prefix(),
            set_cookie: session.set_cookie(),
            form_token: session.form_token.field_value().to_owned(),
            page_key: session.page_key.as_text().as_str().to_owned(),
        }
    }
}
