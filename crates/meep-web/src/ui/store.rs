//! How a page asks the one owner of the store, and where it sends the browser when it has nothing to show.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use meep_storage::holder::StoreHolder;
use std::sync::Arc;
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

/// To `start_page`, which shows whatever the store's stage is. Relative, so that no address of this launch stands
/// in a header.
pub(crate) fn to_the_start_page() -> Response {
    Redirect::to("./").into_response()
}
