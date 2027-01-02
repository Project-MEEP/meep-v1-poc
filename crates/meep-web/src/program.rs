//! The whole program: one start of Meep, its pages, and its end (spec 002 T161; FR-002, FR-024, FR-035, SEC-08).
//!
//! **`main` does not call this yet.** Nothing in the program may serve a page before the runs in real browsers have
//! passed (T139; `contracts/local-access.md`, "Tests"; `docs/testing/browser-launch-runs.md`). Then `main` ends
//! with `meep_web::program::run()`.
//!
//! The order:
//! 1. The server's threads. Without them the store is not touched.
//! 2. The store's lock. A start that finds another Meep gets its page from that one and is done.
//! 3. The store. Whatever comes of it, the holder keeps the lock. A refusal is written to standard error at once,
//!    and its page shows it too.
//! 4. The launch, and the open Meep until a page asks for its end.
//!
//! **The exit code** is 0 for a Meep that was open, also one that only the recovery key opened, or that had another one
//! answer. It is 1 (`REFUSED_EXIT`) for a start without a sign-in, and for a store that was refused and stayed so, also
//! after "Close Meep" on the page that said why. It is 1 too for a setup whose last step failed; standard error then
//! says why at the end. What came of a typed recovery key stands on its page only.
//!
//! **The browser's opener can outlast Meep:** it may run for as long as the browser does. So nothing waits for its
//! thread at the end.

use crate::opener::System;
use crate::refusal::{report, report_refusal};
use crate::start::{Computer, Launched, launch_with, take_store_lock};
use crate::start_failure::{StartFailure, StoreEnd, tell, tell_waiting};
use crate::store_dir::{launch_folder_beside, store_dir};
use crate::ui::store::ask;
use crate::{first_run, recovery_page, start_page};
use axum::Router;
use meep_core::clock::SystemClock;
use meep_storage::holder::{Stage, StoreHolder};
use meep_storage::keychain::{KeyStore, OsKeyStore};
use meep_storage::startup::Refusal;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use tokio::runtime::Runtime;

/// Starts Meep with the owner's data on this computer, and returns when it has closed. It blocks its thread.
pub fn run() -> ExitCode {
    let err = &mut io::stderr();
    let Some(store) = store_dir() else {
        return report(&StartFailure::NoDataFolder.message(), err);
    };
    let place = Place::of(store);
    let computer = Computer::real(place.launch_folder.clone());
    run_at(&place, Arc::new(OsKeyStore::new()), computer, err)
}

/// Every page of Meep, over the store of `holder`.
pub fn pages(holder: &Arc<StoreHolder>) -> Router {
    start_page::pages(Arc::clone(holder))
        .merge(first_run::pages(Arc::clone(holder)))
        .merge(recovery_page::pages(Arc::clone(holder)))
}

/// Where one start finds its two folders.
struct Place {
    store: PathBuf,
    launch_folder: PathBuf,
}

impl Place {
    fn of(store: PathBuf) -> Self {
        let launch_folder = launch_folder_beside(&store);
        Self {
            store,
            launch_folder,
        }
    }

    fn tell(&self, failure: &StartFailure, store_end: StoreEnd, err: &mut dyn Write) -> ExitCode {
        tell(failure, store_end, &self.store, &self.launch_folder, err)
    }
}

fn run_at(
    place: &Place,
    keys: Arc<dyn KeyStore + Send + Sync>,
    computer: Computer,
    err: &mut dyn Write,
) -> ExitCode {
    let Ok(runtime) = Runtime::new() else {
        return place.tell(&StartFailure::NoRuntime, StoreEnd::Released, err);
    };
    let say_waiting = || tell_waiting(&place.launch_folder, err);
    let locked = take_store_lock(
        System::current(),
        &place.store,
        &place.launch_folder,
        say_waiting,
    );
    let folder = match locked {
        Ok(Some(folder)) => folder,
        // The other Meep has shown its page.
        Ok(None) => return ExitCode::SUCCESS,
        Err(failure) => return place.tell(&failure, StoreEnd::Released, err),
    };
    let holder = Arc::new(StoreHolder::start(folder, keys, Arc::new(SystemClock)));
    let refused = match holder.stage() {
        Stage::Refused(refusal) => Some(report_refusal(&refusal, err)),
        _ => None,
    };
    let served = runtime.block_on(serve(holder, computer));
    runtime.shutdown_background();
    match served {
        Ok(at_the_end) => match (refused, at_the_end) {
            (_, None) => ExitCode::SUCCESS,
            (Some(told), Some(_)) => told,
            (None, Some(refusal)) => report_refusal(&refusal, err),
        },
        Err((failure, store_end)) => place.tell(&failure, store_end, err),
    }
}

/// The launch, and the open Meep until a page has asked for its end.
/// It gives why no store was open then, if none was.
///
/// # Errors
/// Why nobody signed in, and whether the store is closed.
async fn serve(
    holder: Arc<StoreHolder>,
    computer: Computer,
) -> Result<Option<Refusal>, (StartFailure, StoreEnd)> {
    let pages = pages(&holder);
    let asked = Arc::clone(&holder);
    match launch_with(holder, pages, computer).await {
        Launched::Open(mut open) => {
            open.run().await;
            // Before the store closes, which ends what it can say.
            let refusal = ask(asked, StoreHolder::refusal).await.ok().flatten();
            // A store that is still held closes with the program, which ends now.
            let _ = open.close().await;
            Ok(refusal)
        }
        Launched::Stopped { failure, store } => Err((failure, store)),
    }
}

/// The program on the test's own computer. Only under the test-only feature `testing`, which no release build can
/// have (FOUND-07; `lib.rs`).
#[cfg(feature = "testing")]
pub mod testing {
    use super::{Arc, Computer, ExitCode, KeyStore, PathBuf, Place, Write};

    /// A start with the store in the folder `store`. A failure that shows a page panics here, as the opener of a
    /// test build does.
    pub fn run_at(
        store: PathBuf,
        keys: Arc<dyn KeyStore + Send + Sync>,
        computer: Computer,
        err: &mut dyn Write,
    ) -> ExitCode {
        super::run_at(&Place::of(store), keys, computer, err)
    }
}
