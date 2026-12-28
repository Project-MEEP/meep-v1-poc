//! The server shell (spec 002 T113 as amended by D203; FR-020, FR-021). It puts the guard in front
//! of a router and serves it on the listener from `address::bind_fresh`. The address is not
//! printed: a typed address has no session cookie (SHELL work order, clause table, T113).

use crate::guard::{Guard, guard};
use crate::session::Session;
use axum::Router;
use axum::middleware::from_fn_with_state;
use std::net::SocketAddrV4;
use tokio::net::TcpListener;

/// A router with the guard in front of it, the only thing `serve` takes. Only `guarded` makes one,
/// and no route can be added to it, so a route that is served without the request checks does not
/// compile. It has no `Debug`: a router's shows its addresses, and they hold the random part.
///
/// ```no_run
/// use meep_web::{server::{guarded, serve}, session::Session};
/// # use std::net::SocketAddrV4;
/// # use tokio::net::TcpListener;
/// async fn run(listener: TcpListener, pages: axum::Router, at: SocketAddrV4, session: Session) {
///     let _ = serve(listener, guarded(pages, at, session)).await;
/// }
/// ```
///
/// The same without `guarded`:
///
/// ```compile_fail
/// use meep_web::{server::{guarded, serve}, session::Session};
/// # use std::net::SocketAddrV4;
/// # use tokio::net::TcpListener;
/// async fn run(listener: TcpListener, pages: axum::Router, at: SocketAddrV4, session: Session) {
///     let _ = serve(listener, pages).await;
/// }
/// ```
pub struct Guarded(Router);

/// `pages` under this launch's random part (`/` becomes `/<random>/`), with the request checks and
/// the security headers in front of every route and the fallback. No CORS layer is added, ever
/// (SEC-05).
///
/// What this does not catch: a page that changes data on a GET or HEAD. The guard asks for the form
/// token by the method, so a page must change data only on the other methods.
///
/// The router that knows the random part is the fallback of an outer one without routes, and the
/// guard is a layer of the outer one. A layer wraps what its router has already chosen. On the
/// inner router the guard would therefore run only after the path had been matched against the
/// random part, by a compare that is not constant in time (F5), and a refusal on a page's address
/// would carry that page's `Allow` header.
pub fn guarded(pages: Router, address: SocketAddrV4, session: Session) -> Guarded {
    let inner = Router::new().nest(&session.address_prefix(), pages);
    let router = Router::new().fallback_service(inner);
    Guarded(router.layer(from_fn_with_state(Guard::new(address, session), guard)))
}

/// Serves the guarded pages on `listener` until the listener fails. HTTP/1 only: `axum`'s `http2`
/// feature is not enabled (the lock file has no `h2` crate), so an HTTP/2 request is never served
/// as one.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that serves, and only a guarded router"
)]
pub async fn serve(listener: TcpListener, Guarded(router): Guarded) -> std::io::Result<()> {
    axum::serve(listener, router).await
}
