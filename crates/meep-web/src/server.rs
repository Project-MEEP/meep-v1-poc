//! The server shell (spec 002 T113 as amended by D203; FR-020, FR-021). It puts the guard in front
//! of a router and serves it on the listener from `address::bind_fresh`. The address is not
//! printed: a typed address has no session cookie (SHELL work order, clause table, T113).

use crate::guard::{Guard, guard};
use axum::Router;
use axum::middleware::from_fn_with_state;
use std::net::SocketAddrV4;
use tokio::net::TcpListener;

/// `router` with the request checks and the security headers in front of every route and the
/// fallback. Call it last, after every route is added: a route added afterwards is not guarded.
/// No CORS layer is added, ever (SEC-05).
pub fn guarded(router: Router, address: SocketAddrV4) -> Router {
    router.layer(from_fn_with_state(Guard::new(address), guard))
}

/// Serves `router` on `listener` until the listener fails. HTTP/1 only: `axum`'s `http2` feature
/// is not enabled (the lock file has no `h2` crate), so an HTTP/2 request is never served as one.
pub async fn serve(listener: TcpListener, router: Router) -> std::io::Result<()> {
    axum::serve(listener, router).await
}
