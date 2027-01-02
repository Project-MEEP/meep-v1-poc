//! A real store for the tests of its pages, with a keychain in memory, and what a test reads from a page.
#![allow(clippy::panic)]

use meep_core::clock::SystemClock;
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::holder::StoreHolder;
use meep_storage::keychain::{InMemoryKeyStore, KeyStore, KeychainKey};
use meep_storage::startup::{self, FolderOutcome};
use meep_web::i18n::render;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The in-memory keychain, shared by the threads of a server.
#[derive(Default)]
pub struct Keys(Mutex<InMemoryKeyStore>);

impl KeyStore for Keys {
    fn get(&self, id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        self.0.lock().unwrap().get(id)
    }
    fn set(&self, id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
        self.0.lock().unwrap().set(id, key)
    }
    fn delete(&self, id: &StoreId) -> Result<(), Error> {
        self.0.lock().unwrap().delete(id)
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

/// The text of a message without values, as a page shows it: the engine writes some marks as numbers.
pub fn words(id: MessageId) -> String {
    let args = Vec::new();
    let text = render(&OwnerMessage { id, args }).unwrap();
    text.replace('\'', "&#39;")
}

pub fn says(page: &str, id: MessageId) -> bool {
    page.contains(&words(id))
}
