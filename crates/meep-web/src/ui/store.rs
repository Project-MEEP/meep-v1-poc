//! How a page asks the one owner of the store, and where it sends the browser when it has nothing to show.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use meep_storage::holder::StoreHolder;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

/// Asks the holder on a thread that may wait for the disk. An error is a panic there, in a debug build only.
pub(crate) async fn ask<T: Send + 'static>(
    holder: Arc<StoreHolder>,
    question: impl FnOnce(&StoreHolder) -> T + Send + 'static,
) -> Result<T, StatusCode> {
    spawn_blocking(move || question(&holder))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

/// For a question that takes long, such as a page of a full technical log: as `ask`, and one at a time, by the one
/// permit of `turn`. A second request waits for the first. It gives up its wait when its browser is gone, because
/// the server then drops it, so a reload key held down leaves no row of questions behind. One that has begun goes
/// on to its end and keeps its turn until then, also when nobody waits for it any more.
pub(crate) async fn ask_in_turn<T: Send + 'static>(
    turn: Arc<Semaphore>,
    question: impl FnOnce() -> T + Send + 'static,
) -> Result<T, StatusCode> {
    // The semaphore is never closed; if it were, nobody would get a turn.
    let permit = turn
        .acquire_owned()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    spawn_blocking(move || {
        let _permit = permit;
        question()
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

/// To `start_page`, which shows whatever the store's stage is. Relative, so that no address of this launch stands
/// in a header.
pub(crate) fn to_the_start_page() -> Response {
    Redirect::to("./").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use tokio::sync::oneshot;
    use tokio::task::yield_now;

    /// (Breaks: the permit stays with the request and not with the question, so a second one begins beside the
    /// first; a request that is gone is asked all the same.)
    #[tokio::test]
    async fn one_question_at_a_time_and_none_for_a_request_that_is_gone() {
        let turn = Arc::new(Semaphore::new(1));
        let (begun, has_begun) = oneshot::channel();
        let (end, may_end) = mpsc::channel::<()>();
        let first = tokio::spawn(ask_in_turn(Arc::clone(&turn), move || {
            begun.send(()).unwrap();
            may_end.recv().unwrap();
        }));
        has_begun.await.unwrap();
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());
        assert_eq!(turn.available_permits(), 0, "the first still reads");

        let was_asked = Arc::new(AtomicBool::new(false));
        let asked = Arc::clone(&was_asked);
        let second = tokio::spawn(ask_in_turn(Arc::clone(&turn), move || {
            asked.store(true, Ordering::SeqCst);
        }));
        // The one thread of this test runs the second request up to its wait.
        yield_now().await;
        second.abort();
        assert!(second.await.unwrap_err().is_cancelled());

        end.send(()).unwrap();
        assert_eq!(ask_in_turn(Arc::clone(&turn), || 3).await, Ok(3));
        assert!(!was_asked.load(Ordering::SeqCst));
        assert_eq!(turn.available_permits(), 1);
    }
}
