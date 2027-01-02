//! The server shell (spec 002 T113 as amended by D203; FR-020, FR-021). It puts the guard in front
//! of a router and serves it on the listener from `address::bind_fresh`. The address is not
//! printed: a typed address has no session cookie (SHELL work order, clause table, T113).
//!
//! Serve limits (#243, review item I7, F4). Three limits work together:
//! - at most `MAX_CONNECTIONS` connections are served at once;
//! - each connection has `HEADER_READ_TIMEOUT` to deliver the head of a request;
//! - each connection lives at most `CONNECTION_TIME_LIMIT` from accept to its end, and is never
//!   kept alive for a second request.
//!
//! A cap alone is worse than none: a local program that opens that many connections and says
//! nothing would hold every slot for good. The header timeout frees a slot held by a silent or
//! slow head. It does not free a slot held by requests that are admitted, so the connection limit
//! (and no keep-alive) bounds every connection whatever it sends or leaves unread. `axum::serve`
//! gives hyper no timer, so hyper's own header limit would never run there; this module runs the
//! accept loop itself on hyper-util's HTTP/1 builder and hands it hyper-util's Tokio timer.
//!
//! What stays open (said plainly): the limits bound each connection, not the length of the
//! queue. Connections past the cap wait in the operating system's queue (about 128 places); a
//! local program that fills the 64 slots costs the owner's browser up to `CONNECTION_TIME_LIMIT`
//! per refill, and one that keeps refilling them keeps the browser waiting for as long as it
//! does. Past the queue the operating system refuses new connections. Limits per program are out
//! of scope (Meep cannot tell local programs apart).

use crate::guard::{Guard, guard};
use crate::launch::Exchange;
use crate::page_check;
use crate::session::Session;
use axum::Router;
use axum::middleware::from_fn_with_state;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto::Builder;
use hyper_util::service::TowerToHyperService;
use std::future::pending;
use std::net::SocketAddrV4;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;

/// The most connections served at the same time. The owner's browser holds a handful per tab (a
/// browser opens up to six per host) and FR-024 allows several tabs, so 64 is about ten tabs with
/// room to spare; a socket is cheap, so there is no reason to go lower. The brief's starting
/// value (SHELL S2, slice 4). Connections past the cap are not served until a slot is free; they
/// wait in the operating system's queue (see the module text for its end).
pub const MAX_CONNECTIONS: usize = 64;

/// How long a connection has to deliver the head (request line and headers) of a request,
/// counted from when the server starts waiting for it. It is a deadline for the whole head, not a
/// pause between bytes, so a client that sends one byte at a time is cut off too. A browser on
/// this computer sends a head within milliseconds; 10 seconds is the brief's starting value and
/// leaves room for a machine that is stalled. A head that times out is closed with no reply.
pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// The longest a connection lives, from accept to its end, whatever it does: a request every few
/// seconds, or answers that are never read (a client that does not read keeps the write pending,
/// and hyper does not time a pending write). 30 seconds is a chosen default, not measured. Every
/// route today is a small page, or a file of the technical log: up to about 10 MB (estimate), sent to
/// this same computer. A later route that needs longer (a stream, a big download) has to change this
/// knowingly, not work around it. The limit also assumes that handlers give the thread
/// back: a handler that blocks its thread stops the timer from firing, and work a handler spawns
/// lives on after the connection and its slot are gone.
pub const CONNECTION_TIME_LIMIT: Duration = Duration::from_secs(30);

/// How long a server that closes waits for the answers it has begun. An answer that takes longer is cut off:
/// a browser that does not read must not keep Meep open. A chosen default, not measured.
pub const LAST_ANSWERS_TIME: Duration = Duration::from_secs(5);

/// The pause after `accept` fails for a reason other than one connection going away (for example
/// no file handles left), so the loop does not spin. The pause `axum::serve` uses.
const ACCEPT_RETRY_PAUSE: Duration = Duration::from_secs(1);

/// The serve limits. The program runs with `Limits::STANDARD` and cannot choose others: only the
/// crate's own tests can hand in shorter times (`testing::serve_with`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Connections served at once (see `MAX_CONNECTIONS`). Zero would serve nothing.
    pub max_connections: usize,
    /// Time to deliver one request head (see `HEADER_READ_TIMEOUT`).
    pub header_read_timeout: Duration,
    /// Life of one connection from accept to its end (see `CONNECTION_TIME_LIMIT`).
    pub connection_time_limit: Duration,
}

impl Limits {
    /// The limits the program runs with.
    pub const STANDARD: Limits = Limits {
        max_connections: MAX_CONNECTIONS,
        header_read_timeout: HEADER_READ_TIMEOUT,
        connection_time_limit: CONNECTION_TIME_LIMIT,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// A router with the guard in front of it, the only thing `serve` and `serve_with` take. Only
/// `guarded` makes one, and no route can be added to it, so a route that is served without the
/// request checks does not compile. It has no `Debug`: a router's shows its addresses, and they
/// hold the random part.
///
/// ```no_run
/// use meep_web::{launch::Exchange, server::{guarded, serve}, session::Session};
/// # use std::{net::SocketAddrV4, sync::Arc};
/// # use tokio::net::TcpListener;
/// async fn run(
///     listener: TcpListener,
///     pages: axum::Router,
///     at: SocketAddrV4,
///     session: Session,
///     exchange: Arc<Exchange>,
/// ) {
///     let _ = serve(listener, guarded(pages, at, session, exchange)).await;
/// }
/// ```
///
/// The same without `guarded`:
///
/// ```compile_fail
/// use meep_web::server::serve;
/// # use tokio::net::TcpListener;
/// async fn run(listener: TcpListener, pages: axum::Router) {
///     let _ = serve(listener, pages).await;
/// }
/// ```
pub struct Guarded {
    router: Router,
    /// The guard in front of `router`, for the server that closes.
    guard: Guard,
}

/// `pages` under this launch's random part (`/` becomes `/<random>/`), with the request checks and
/// the security headers in front of every route and the fallback. No CORS layer is added, ever
/// (SEC-05). `exchange` gives this launch's session to the browser that brings its launch token;
/// the guard answers that one address itself, so no page can take it over. It is shared with the
/// caller, who asks it how the token ended.
///
/// The page check's two addresses (`page_check.rs`) are added here, so every Meep answers them; `pages` must
/// not have them too.
///
/// What this does not catch: a page that changes data on a GET or HEAD. The guard asks for the form
/// token by the method, so a page must change data only on the other methods.
///
/// The router that knows the random part is the fallback of an outer one without routes, and the
/// guard is a layer of the outer one. A layer wraps what its router has already chosen. On the
/// inner router the guard would therefore run only after the path had been matched against the
/// random part, by a compare that is not constant in time (F5), and a refusal on a page's address
/// would carry that page's `Allow` header.
pub fn guarded(
    pages: Router,
    address: SocketAddrV4,
    session: Session,
    exchange: Arc<Exchange>,
) -> Guarded {
    renewable(pages, address, session, exchange).0
}

pub(crate) fn renewable(
    pages: Router,
    address: SocketAddrV4,
    session: Session,
    exchange: Arc<Exchange>,
) -> (Guarded, crate::launch::Current) {
    let pages = pages.merge(page_check::routes());
    let inner = Router::new().nest(&session.address_prefix(), pages);
    let router = Router::new().fallback_service(inner);
    let state = Guard::new(address, session, exchange);
    let current = state.current();
    let guarded = Guarded {
        router: router.layer(from_fn_with_state(state.clone(), guard)),
        guard: state,
    };
    (guarded, current)
}

/// Serves the guarded `router` on `listener` under `Limits::STANDARD`. It does not return: an
/// accept error is tried again after a pause.
pub async fn serve(listener: TcpListener, router: Guarded) -> std::io::Result<()> {
    serve_with(listener, router, Limits::STANDARD).await
}

/// Serves under `limits` and does not return.
async fn serve_with(listener: TcpListener, router: Guarded, limits: Limits) -> std::io::Result<()> {
    serve_until(listener, router, limits, pending()).await;
    Ok(())
}

/// How a server ends. Either way it takes no new connection.
#[derive(Clone, Copy)]
pub(crate) enum End {
    /// Requests on their way are cut off.
    AtOnce,
    /// Every request that the guard has admitted gets its page, within `LAST_ANSWERS_TIME`: the last page of a
    /// Meep that closes is such an answer. One that is complete only later gets the refusal.
    AfterLastAnswers,
}

/// A server in a task of its own that can be ended.
pub(crate) struct Server {
    stop: oneshot::Sender<End>,
    task: JoinHandle<()>,
}

impl Server {
    /// Serves as `serve` does.
    pub(crate) fn start(listener: TcpListener, router: Guarded) -> Self {
        let (stop, stopped) = oneshot::channel();
        // A server that is dropped has nobody left to wait for an answer.
        let stopped = async { stopped.await.unwrap_or(End::AtOnce) };
        let task = tokio::spawn(serve_until(listener, router, Limits::STANDARD, stopped));
        Self { stop, task }
    }

    /// Ends the server as `how` says. When this returns, the port is free, no connection is left, and
    /// nothing here holds the router or what its pages hold.
    pub(crate) async fn end(self, how: End) {
        let _ = self.stop.send(how);
        let _ = self.task.await;
    }
}

/// Serves the guarded `router` on `listener` under `limits` until `stop` is ready. Then it admits no further
/// request, and only after that closes the listener and, as `stop` says, every connection. It returns when the last
/// one is gone.
async fn serve_until(
    listener: TcpListener,
    router: Guarded,
    limits: Limits,
    stop: impl Future<Output = End>,
) {
    let mut connections = JoinSet::new();
    let (finishing, _) = watch::channel(false);
    let end = tokio::select! {
        () = accept_all(&listener, &router, limits, &mut connections, &finishing) => End::AtOnce,
        end = stop => end,
    };
    // First: from the moment the port is free, another program can have it.
    router.guard.refuse_then_free(listener);
    if let End::AfterLastAnswers = end {
        finishing.send_replace(true);
        let last_answers = async { while connections.join_next().await.is_some() {} };
        let _ = timeout(LAST_ANSWERS_TIME, last_answers).await;
    }
    connections.shutdown().await;
}

/// Waits until the server `finishing` belongs to takes no new requests.
async fn told_to_finish(mut finishing: watch::Receiver<bool>) {
    let _ = finishing.wait_for(|told| *told).await;
}

/// Accepts connections and serves each in a task of `connections`. It does not return (unless the
/// slot counter were closed, which nothing does): an accept error is tried again after a pause.
///
/// HTTP/1 only, and the builder is told so: it does not read the first bytes to look for an
/// HTTP/2 preface, a step that has no timeout of its own and would let a silent connection stay
/// for ever. `hyper-util`'s `http2` feature is not enabled (the lock file has no `h2` crate), so
/// an HTTP/2 request is never served as one. Keep-alive is off: each connection serves one
/// request and ends.
///
/// A slot is taken before the next connection is accepted, so a full server leaves the rest in
/// the operating system's queue. The slot is given back when the connection ends, whichever way.
///
/// Once `finishing` is true, a connection that has sent nothing ends, and any other ends after its answer.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that serves, and only a guarded router"
)]
async fn accept_all(
    listener: &TcpListener,
    guarded: &Guarded,
    limits: Limits,
    connections: &mut JoinSet<()>,
    finishing: &watch::Sender<bool>,
) {
    let slots = Arc::new(Semaphore::new(limits.max_connections));
    loop {
        let Ok(slot) = Arc::clone(&slots).acquire_owned().await else {
            // The semaphore is never closed; if it were, nothing could be served.
            return;
        };
        // Forget the connections that have ended; otherwise the set would grow with each one.
        while connections.try_join_next().is_some() {}
        let stream = match listener.accept().await {
            Ok((stream, _peer)) => stream,
            Err(error) if connection_went_away(&error) => continue,
            Err(_) => {
                tokio::time::sleep(ACCEPT_RETRY_PAUSE).await;
                continue;
            }
        };
        // The deadline is taken here, at accept, not when the task starts running.
        let deadline = tokio::time::Instant::now() + limits.connection_time_limit;
        let service = TowerToHyperService::new(guarded.router.clone());
        let finish = told_to_finish(finishing.subscribe());
        connections.spawn(async move {
            let mut builder = Builder::new(TokioExecutor::new()).http1_only();
            builder
                .http1()
                .timer(TokioTimer::new())
                .header_read_timeout(limits.header_read_timeout)
                .keep_alive(false);
            let served = async {
                let mut connection = pin!(builder.serve_connection(TokioIo::new(stream), service));
                tokio::select! {
                    _ = &mut connection => return,
                    () = finish => connection.as_mut().graceful_shutdown(),
                }
                let _ = connection.await;
            };
            // A connection that times out or fails is dropped, which closes it. A head that times
            // out gets no reply; hyper itself answers a malformed head with 400 or 431, before
            // the guard sees it, and the guard's one refusal covers the rest (FR-033).
            let _ = tokio::time::timeout_at(deadline, served).await;
            drop(slot);
        });
    }
}

/// An error of `accept` that concerns only the one connection that was being accepted.
fn connection_went_away(error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{ConnectionAborted, ConnectionReset};
    matches!(error.kind(), ConnectionAborted | ConnectionReset)
}

/// Serving under other limits, for this crate's own server tests. Only under the test-only feature
/// `testing`, which no release build can have (FOUND-07; `lib.rs`): the program always runs with
/// `Limits::STANDARD`.
#[cfg(feature = "testing")]
pub mod testing {
    use super::{Guarded, Limits};
    use tokio::net::TcpListener;

    pub async fn serve_with(
        listener: TcpListener,
        router: Guarded,
        limits: Limits,
    ) -> std::io::Result<()> {
        super::serve_with(listener, router, limits).await
    }
}
