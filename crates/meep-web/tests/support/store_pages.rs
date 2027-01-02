//! A real store for the tests of its pages, with a keychain in memory, and what a test reads from a page.
#![allow(clippy::panic)]

use meep_core::clock::SystemClock;
use meep_core::errors::{Cause, Error};
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::holder::StoreHolder;
use meep_storage::keychain::{InMemoryKeyStore, KeyStore, KeychainKey};
use meep_storage::startup::{self, FolderOutcome};
use meep_web::i18n::render;
use meep_web::sync_folder::SyncCheck;
use meep_web::sync_folder::testing::answered;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// The in-memory keychain, shared by the threads of a server.
#[derive(Default)]
pub struct Keys {
    kept: Mutex<InMemoryKeyStore>,
    is_unreachable: AtomicBool,
}

impl Keys {
    /// A keychain that gives no answer.
    pub fn unreachable() -> Arc<Keys> {
        Arc::new(Keys {
            is_unreachable: AtomicBool::new(true),
            ..Keys::default()
        })
    }

    fn reach(&self) -> Result<MutexGuard<'_, InMemoryKeyStore>, Error> {
        if self.is_unreachable.load(Ordering::SeqCst) {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        Ok(self.kept.lock().unwrap())
    }
}

impl KeyStore for Keys {
    fn get(&self, id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        self.reach()?.get(id)
    }
    fn set(&self, id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
        self.reach()?.set(id, key)
    }
    fn delete(&self, id: &StoreId) -> Result<(), Error> {
        self.reach()?.delete(id)
    }
}

pub fn start_in(folder: &Path, keys: &Arc<Keys>) -> Arc<StoreHolder> {
    let Ok(FolderOutcome::Locked(locked)) = startup::try_lock(folder) else {
        panic!("the lock is free");
    };
    let keys: Arc<Keys> = Arc::clone(keys);
    Arc::new(StoreHolder::start(locked, keys, Arc::new(SystemClock)))
}

/// What stands between the first `before` and the next `after` of the page.
pub fn between<'a>(page: &'a str, before: &str, after: &str) -> Option<&'a str> {
    Some(page.split_once(before)?.1.split_once(after)?.0)
}

/// The recovery key that a page shows.
pub fn key_on(page: &str) -> Option<String> {
    between(page, "<code dir=\"ltr\">", "</code>").map(str::to_owned)
}

/// The text of a message as a page shows it: the engine writes some marks as numbers.
pub fn shown(message: &OwnerMessage) -> String {
    render(message).unwrap().replace('\'', "&#39;")
}

/// The same for a message without values.
pub fn words(id: MessageId) -> String {
    let args = Vec::new();
    shown(&OwnerMessage { id, args })
}

pub fn says(page: &str, id: MessageId) -> bool {
    page.contains(&words(id))
}

/// What the check for a sync folder can have said when a page is made, and whether the page then warns: inside one,
/// not inside, no answer.
pub fn sync_checks() -> [(SyncCheck, bool); 3] {
    [
        (answered(true), true),
        (answered(false), false),
        (SyncCheck::default(), false),
    ]
}

/// D163: the page warns once, above its heading, or not at all.
pub fn assert_warns_of_sync(page: &str, warns: bool, what: &str) {
    let warning = format!("<p>{}</p>", words(MessageId::StoreInSyncFolder));
    let (above, below) = page.split_once("<h1>").expect("a heading");
    assert_eq!(
        above.matches(&warning).count(),
        usize::from(warns),
        "{what}"
    );
    assert!(!says(below, MessageId::StoreInSyncFolder), "{what}");
}
