//! The response headers on every answer Meep gives, refusals and errors included (spec 002 T111
//! headers part, T147; FR-021, FR-057, SEC-05 item 3 as amended by D203's clause table).

use axum::http::{HeaderMap, HeaderName, HeaderValue, header};

/// The page policy: Meep's own origin only, never framed, forms only to Meep, no `<base>`.
pub const CONTENT_SECURITY_POLICY: &str =
    "default-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'";

/// The four headers, with their exact values.
pub const SECURITY_HEADERS: [(HeaderName, &str); 4] = [
    (header::CACHE_CONTROL, "no-store"),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY),
    (header::REFERRER_POLICY, "same-origin"),
];

/// Sets the four headers, replacing any value an inner route gave, and removes every
/// `Access-Control-*` header: Meep sends no CORS headers at all (SEC-05).
pub fn apply(headers: &mut HeaderMap) {
    for (name, value) in SECURITY_HEADERS {
        headers.insert(name, HeaderValue::from_static(value));
    }
    let cors: Vec<HeaderName> = headers
        .keys()
        .filter(|name| name.as_str().starts_with("access-control-"))
        .cloned()
        .collect();
    for name in cors {
        headers.remove(name);
    }
}
