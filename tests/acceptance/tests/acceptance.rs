//! Given/When/Then acceptance tests (spec 002 T053, T070 and later; ENG-02). Each feature file in
//! `features/` runs against synthetic stores in temporary folders, with an in-memory key store
//! standing in for the keychain. Scenarios tagged `@needs-first-run-page` wait on the shell's
//! first-run page (T161) and are not run yet.
#![forbid(unsafe_code)]
// ERR-01: this is test code. With `harness = false` it is not built with `cfg(test)`, so the
// test-code allowances of clippy.toml do not reach it on their own.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use cucumber::{World, given, then, when};
use meep_core::address::Address;
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::detail::DetailValue;
use meep_core::errors::Error;
use meep_core::ids::{RecordId, StoreId};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Actor, KeyCustody, Outcome as EntryOutcome, Provenance, RecordStore};
use meep_storage::keychain::{InMemoryKeyStore, KeyStore};
use meep_storage::lock::LOCK_FILE;
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{self, OpenStore, Recovery, Refusal, Started};
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};
use tempfile::TempDir;

/// The tag of scenarios that need the shell's first-run page (T161).
const NEEDS_FIRST_RUN_PAGE: &str = "needs-first-run-page";
/// The first 16 bytes of every unencrypted SQLite file.
const PLAIN_SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";
/// The address the deletion scenarios save at (a fixture address).
const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
/// Synthetic content that must not survive a deletion anywhere a step can look.
const SENTINEL: &str = "SENTINEL-T070-synthetic-record-content";
/// The input a feature keys for a purpose value.
const PURPOSE_INPUT: &[u8] = b"synthetic purpose input";
/// The date a deletion logs: the clock's day, with no time of day (R8).
const DELETION_DATE: &str = "2026-11-30T00:00:00Z";
/// The owner's page on deleting a record (T070, FR-010).
const DELETION_PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/deletion.md");

/// What a start gave.
enum Outcome {
    Created,
    Opened,
    Recovered { keychain_key_stored: bool },
    Refused,
}

/// One scenario's computer: a store folder, its key store, and what Meep has done so far.
#[derive(World)]
#[world(init = Self::new)]
struct Computer {
    folder: TempDir,
    keys: InMemoryKeyStore,
    /// The store's recovery key, as the first run gave it.
    recovery_key: Option<RecoveryKey>,
    /// The program running with the store open, if any. It holds the store's lock.
    running: Option<OpenStore>,
    /// Every file in the store folder but the lock, as the last Given step left them.
    files_before: Vec<(PathBuf, Vec<u8>)>,
    outcome: Option<Outcome>,
    message: Option<OwnerMessage>,
    /// The other computer a copy of the store was taken to.
    other: Option<(TempDir, InMemoryKeyStore)>,
    /// The running program's record store, once a step asked for it. It holds the store's lock.
    records: Option<Records>,
    /// The record a step saved, and the alias the change log names it by.
    saved: Option<(RecordId, String)>,
    /// The purpose a feature asked for, and the value it was given.
    purpose_value: Option<(String, Vec<u8>)>,
}

impl fmt::Debug for Computer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Computer")
    }
}

impl Computer {
    fn new() -> Computer {
        Computer {
            folder: tempfile::tempdir().expect("temporary folder"),
            keys: InMemoryKeyStore::new(),
            recovery_key: None,
            running: None,
            files_before: Vec::new(),
            outcome: None,
            message: None,
            other: None,
            records: None,
            saved: None,
            purpose_value: None,
        }
    }

    fn dir(&self) -> PathBuf {
        self.folder.path().join("store")
    }

    /// A new run of Meep: the program before it, if any, has ended.
    fn start(&mut self, recovery: Recovery<'_>) {
        self.records = None;
        self.running = None;
        self.start_beside_the_running_one(recovery);
    }

    /// A run of Meep while the program before it may still hold the store.
    fn start_beside_the_running_one(&mut self, recovery: Recovery<'_>) {
        let result = startup::start(&self.dir(), &self.keys, recovery, &clock());
        let (outcome, message, open, key) = take_apart(result);
        if open.is_some() {
            self.running = open;
        }
        if key.is_some() {
            self.recovery_key = key;
        }
        self.outcome = Some(outcome);
        self.message = message;
    }

    /// A new run of Meep that opens the store and hands it to its record store, with the sample
    /// address registered (registration is per run, D47-A).
    fn start_with_records(&mut self) {
        self.start(Recovery::NotGiven);
        assert!(matches!(self.outcome, Some(Outcome::Opened)));
        let open = self.running.take().expect("an open store");
        let records = open.into_records(Arc::new(clock())).unwrap();
        records
            .register_address(Address::parse(NOTES).unwrap())
            .unwrap();
        self.records = Some(records);
    }

    fn records(&self) -> &Records {
        self.records.as_ref().expect("a running record store")
    }

    fn saved(&self) -> (RecordId, String) {
        self.saved.clone().expect("a saved record")
    }

    fn snapshot(&mut self) {
        self.files_before = files_but_the_lock(&self.dir());
    }

    fn store_id(&self) -> StoreId {
        meep_storage::slots::read(&self.dir())
            .expect("store.keys")
            .store_id
    }
}

/// A start's outcome, its message, the open store and the first run's recovery key.
fn take_apart(
    result: Result<Started, Refusal>,
) -> (
    Outcome,
    Option<OwnerMessage>,
    Option<OpenStore>,
    Option<RecoveryKey>,
) {
    match result {
        Ok(started) => {
            let message = started.message();
            match started {
                Started::Created { open, recovery_key } => {
                    (Outcome::Created, message, Some(open), Some(recovery_key))
                }
                Started::Opened(open) => (Outcome::Opened, message, Some(open), None),
                Started::Recovered {
                    open,
                    keychain_key_stored,
                } => (
                    Outcome::Recovered {
                        keychain_key_stored,
                    },
                    message,
                    Some(open),
                    None,
                ),
            }
        }
        Err(refusal) => (Outcome::Refused, Some(refusal.message()), None, None),
    }
}

fn clock() -> FixedClock {
    FixedClock::new(parse_rfc3339("2026-11-30T09:00:00Z").unwrap())
}

/// Every file in `dir` but the lock, with its bytes, in a fixed order.
fn files_but_the_lock(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(dir)
        .expect("store folder")
        .map(|entry| entry.expect("folder entry").path())
        .filter(|path| path.is_file() && path.file_name() != Some(LOCK_FILE.as_ref()))
        .map(|path| {
            let bytes = std::fs::read(&path).expect("read a store file");
            (path, bytes)
        })
        .collect();
    files.sort();
    files
}

fn message_id(text: &str) -> MessageId {
    *MessageId::ALL
        .iter()
        .find(|id| id.as_str() == text)
        .unwrap_or_else(|| panic!("no message ID {text}"))
}

// Given

#[given("a computer where Meep has never run")]
fn never_run(_computer: &mut Computer) {}

#[given("a store Meep has made")]
fn a_made_store(computer: &mut Computer) {
    computer.start(Recovery::NotGiven);
    assert!(matches!(computer.outcome, Some(Outcome::Created)));
    computer.running = None;
    computer.snapshot();
}

#[given("the key on this computer is lost")]
fn keychain_key_lost(computer: &mut Computer) {
    let store_id = computer.store_id();
    computer.keys.delete(&store_id).unwrap();
    computer.snapshot();
}

#[given("Meep is running with the store open")]
fn meep_is_running(computer: &mut Computer) {
    computer.start(Recovery::NotGiven);
    assert!(matches!(computer.outcome, Some(Outcome::Opened)));
    computer.snapshot();
}

#[given("the lock state cannot be read")]
fn lock_state_unreadable(computer: &mut Computer) {
    // A folder where the lock file belongs cannot be opened as the lock (as in tests/lock.rs).
    let lock = computer.dir().join(LOCK_FILE);
    std::fs::remove_file(&lock).unwrap();
    std::fs::create_dir(&lock).unwrap();
    computer.snapshot();
}

// When

#[when("Meep starts")]
fn meep_starts(computer: &mut Computer) {
    computer.start(Recovery::NotGiven);
}

#[when("Meep starts again")]
fn meep_starts_again(computer: &mut Computer) {
    computer.start(Recovery::NotGiven);
}

#[when("Meep starts without the recovery key")]
fn starts_without_recovery_key(computer: &mut Computer) {
    computer.start(Recovery::NotGiven);
}

#[when("a second Meep starts")]
fn a_second_meep_starts(computer: &mut Computer) {
    assert!(computer.running.is_some(), "the first Meep holds the store");
    computer.start_beside_the_running_one(Recovery::NotGiven);
}

#[when("Meep starts with the store's recovery key")]
fn starts_with_recovery_key(computer: &mut Computer) {
    let key = computer
        .recovery_key
        .take()
        .expect("the first run's recovery key");
    computer.start(Recovery::Key(&key));
    computer.recovery_key = Some(key);
}

#[when("Meep starts with the recovery key of another store")]
fn starts_with_other_key(computer: &mut Computer) {
    let other = RecoveryKey::generate();
    computer.start(Recovery::Key(&other));
}

#[when("Meep starts and the owner says the recovery key is lost too")]
fn starts_with_both_lost(computer: &mut Computer) {
    computer.start(Recovery::Lost);
}

#[when("its folder is copied to another computer")]
fn copied_to_another_computer(computer: &mut Computer) {
    let other = tempfile::tempdir().expect("temporary folder");
    let copy = other.path().join("store");
    std::fs::create_dir(&copy).unwrap();
    for (path, bytes) in files_but_the_lock(&computer.dir()) {
        std::fs::write(copy.join(path.file_name().unwrap()), bytes).unwrap();
    }
    computer.other = Some((other, InMemoryKeyStore::new()));
}

// Then

#[then("a new store is created and its recovery key is given once")]
fn created_with_recovery_key(computer: &mut Computer) {
    assert!(matches!(computer.outcome, Some(Outcome::Created)));
    assert!(computer.recovery_key.is_some());
    assert!(computer.dir().join("store.db").is_file());
}

#[then(expr = "the start shows the message {string}")]
fn shows_message(computer: &mut Computer, id: String) {
    let message = computer.message.as_ref().expect("a message");
    assert_eq!(message.id, message_id(&id));
}

#[then("the store opens with no typing and no message")]
fn opens_silently(computer: &mut Computer) {
    assert!(matches!(computer.outcome, Some(Outcome::Opened)));
    assert!(computer.message.is_none());
}

#[then(expr = "the store opens and the start shows the message {string}")]
fn opens_with_message(computer: &mut Computer, id: String) {
    assert!(matches!(
        computer.outcome,
        Some(Outcome::Recovered {
            keychain_key_stored: true
        })
    ));
    shows_message(computer, id);
}

#[then(expr = "the start is refused with {string} and nothing from the store")]
fn refused_with(computer: &mut Computer, id: String) {
    assert!(matches!(computer.outcome, Some(Outcome::Refused)));
    let message = computer.message.as_ref().expect("a refusal message");
    assert_eq!(message.id, message_id(&id));
    // A refusal carries nothing from the store (FR-003).
    assert!(message.args.is_empty());
}

#[then(expr = "the refusal reads {string}")]
fn refusal_reads(computer: &mut Computer, text: String) {
    let message = computer.message.as_ref().expect("a refusal message");
    assert_eq!(
        meep_web::i18n::render(message).as_deref(),
        Some(text.as_str())
    );
}

#[then("the store's files are unchanged")]
fn files_unchanged(computer: &mut Computer) {
    assert_eq!(files_but_the_lock(&computer.dir()), computer.files_before);
}

#[then("the copied store file does not start with the plain SQLite header")]
fn copy_is_encrypted(computer: &mut Computer) {
    let (other, _) = computer.other.as_ref().expect("the copy");
    let bytes = std::fs::read(other.path().join("store").join("store.db")).unwrap();
    assert!(bytes.len() >= PLAIN_SQLITE_HEADER.len());
    assert_ne!(&bytes[..PLAIN_SQLITE_HEADER.len()], PLAIN_SQLITE_HEADER);
}

#[then(expr = "Meep on the other computer refuses with {string} and nothing from the store")]
fn other_computer_refuses(computer: &mut Computer, id: String) {
    let (other, keys) = computer.other.take().expect("the copy");
    let result = startup::start(
        &other.path().join("store"),
        &keys,
        Recovery::NotGiven,
        &clock(),
    );
    let (outcome, message, _, _) = take_apart(result);
    computer.outcome = Some(outcome);
    computer.message = message;
    computer.other = Some((other, keys));
    refused_with(computer, id);
}

// Deletion (Story 3, T070)

#[given("a record saved with sentinel content")]
fn a_saved_record(computer: &mut Computer) {
    computer.start_with_records();
    let records = computer.records();
    let envelope = records
        .save(
            NOTES,
            SENTINEL.as_bytes().to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap();
    let created = records
        .read_log(0..u64::MAX)
        .pop()
        .expect("the record's entry");
    assert_eq!(created.kind.as_str(), "record_created");
    let alias = created.record_alias.expect("the record's alias");
    computer.saved = Some((envelope.id, alias));
}

#[when("the owner deletes the record")]
fn owner_deletes(computer: &mut Computer) {
    let (id, _) = computer.saved();
    computer.records().delete(id, vec![]).unwrap();
}

#[when("Meep starts again with its record store")]
fn starts_again_with_records(computer: &mut Computer) {
    computer.start_with_records();
}

#[when("Meep stops")]
fn meep_stops(computer: &mut Computer) {
    computer.records = None;
    computer.running = None;
}

#[when(expr = "a feature asks for the record's purpose value for {string}")]
fn asks_for_purpose_value(computer: &mut Computer, purpose: String) {
    let (id, _) = computer.saved();
    let value = computer
        .records()
        .purpose_value(id, &purpose, PURPOSE_INPUT)
        .unwrap();
    computer.purpose_value = Some((purpose, value));
}

#[then("nothing can read, list, delete or key the record again")]
fn record_is_gone(computer: &mut Computer) {
    let (id, _) = computer.saved();
    let records = computer.records();
    assert!(matches!(records.read(id), Err(Error::NotFound)));
    assert!(records.list(None).iter().all(|envelope| envelope.id != id));
    assert_eq!(records.delete(id, vec![]), Err(Error::NotFound));
    assert_eq!(
        records.purpose_value(id, "edit_fingerprint", PURPOSE_INPUT),
        Err(Error::NotFound)
    );
    assert_eq!(records.left_out(), 0);
}

#[then("the store folder holds only the store, its key slots and its lock")]
fn only_the_store_files(computer: &mut Computer) {
    let mut names: Vec<String> = std::fs::read_dir(computer.dir())
        .expect("store folder")
        .map(|entry| {
            entry
                .expect("folder entry")
                .file_name()
                .into_string()
                .unwrap()
        })
        .collect();
    names.sort();
    assert_eq!(names, ["store.db", "store.keys", LOCK_FILE]);
}

#[then("no file in the store folder holds the sentinel content")]
fn no_file_holds_the_sentinel(computer: &mut Computer) {
    let sentinel = SENTINEL.as_bytes();
    for (path, bytes) in files_but_the_lock(&computer.dir()) {
        assert!(
            bytes.windows(sentinel.len()).all(|w| w != sentinel),
            "{} holds the sentinel",
            path.display()
        );
    }
}

#[then(
    expr = "the last log entry is {string} by the owner for the record's alias, with no details and the date only"
)]
fn last_entry_is(computer: &mut Computer, kind: String) {
    let (_, alias) = computer.saved();
    let log = computer.records().read_log(0..u64::MAX);
    let last = log.last().expect("a log entry");
    assert_eq!(last.kind.as_str(), kind);
    assert_eq!(last.actor, Actor::Owner);
    assert_eq!(last.outcome, EntryOutcome::Ok);
    assert_eq!(last.record_alias.as_deref(), Some(alias.as_str()));
    assert!(last.details.is_empty());
    assert_eq!(last.ts, parse_rfc3339(DELETION_DATE).unwrap());
}

#[then("the earlier entries for the record keep its alias, its address and their kinds")]
fn earlier_entries_kept(computer: &mut Computer) {
    let (_, alias) = computer.saved();
    let log = computer.records().read_log(0..u64::MAX);
    let entries: Vec<_> = log
        .iter()
        .filter(|entry| entry.record_alias.as_deref() == Some(alias.as_str()))
        .collect();
    let kinds: Vec<&str> = entries.iter().map(|entry| entry.kind.as_str()).collect();
    assert_eq!(kinds, ["record_created", "record_deleted"]);
    assert_eq!(
        entries[0].details,
        [DetailValue::Address(Address::parse(NOTES).unwrap())]
    );
}

#[then("no log entry holds the sentinel content")]
fn no_entry_holds_the_sentinel(computer: &mut Computer) {
    let log = computer.records().read_log(0..u64::MAX);
    assert!(!format!("{log:?}").contains(SENTINEL));
}

#[then("every log entry was read")]
fn every_entry_read(computer: &mut Computer) {
    let records = computer.records();
    let seqs: Vec<u64> = records
        .read_log(0..u64::MAX)
        .iter()
        .map(|entry| entry.seq)
        .collect();
    assert_eq!(seqs, (0..seqs.len() as u64).collect::<Vec<_>>());
    assert_eq!(records.left_out(), 0);
}

#[then("asking again gives the same value")]
fn same_value_again(computer: &mut Computer) {
    let (id, _) = computer.saved();
    let (purpose, value) = computer.purpose_value.clone().expect("a purpose value");
    assert_eq!(
        computer
            .records()
            .purpose_value(id, &purpose, PURPOSE_INPUT)
            .unwrap(),
        value
    );
}

#[then("another purpose gives a different value")]
fn other_purpose_differs(computer: &mut Computer) {
    let (id, _) = computer.saved();
    let (_, value) = computer.purpose_value.clone().expect("a purpose value");
    let other = computer
        .records()
        .purpose_value(id, "another_purpose", PURPOSE_INPUT)
        .unwrap();
    assert_ne!(other, value);
}

#[then(expr = "the purpose value for {string} is refused as not found")]
fn purpose_value_refused(computer: &mut Computer, purpose: String) {
    let (id, _) = computer.saved();
    assert_eq!(
        computer
            .records()
            .purpose_value(id, &purpose, PURPOSE_INPUT),
        Err(Error::NotFound)
    );
}

#[then(expr = "the message {string} reads {string}")]
fn message_reads(_computer: &mut Computer, id: String, text: String) {
    let message = OwnerMessage {
        id: message_id(&id),
        args: Vec::new(),
    };
    assert_eq!(
        meep_web::i18n::render(&message).as_deref(),
        Some(text.as_str())
    );
}

#[then(
    "the deletion page in docs says that earlier backups and copies outside Meep cannot be recalled"
)]
fn deletion_page_states_the_limits(_computer: &mut Computer) {
    let page = std::fs::read_to_string(DELETION_PAGE).expect("docs/deletion.md");
    for statement in [
        "**Backups and exports made before the deletion still contain the record and its key**",
        "**Copies outside Meep cannot be recalled.**",
        "Backups you made before this deletion still contain this item until you delete those backups.",
    ] {
        assert!(
            page.contains(statement),
            "docs/deletion.md lacks: {statement}"
        );
    }
}

/// Runs a future to completion on this thread. Every step is synchronous, so no async runtime is
/// needed and none is added (no new crate).
fn block_on<F: Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut context = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::park();
    }
}

fn main() {
    let features = concat!(env!("CARGO_MANIFEST_DIR"), "/features");
    block_on(
        Computer::cucumber()
            .fail_on_skipped()
            .filter_run_and_exit(features, |_, _, scenario| {
                !scenario.tags.iter().any(|tag| tag == NEEDS_FIRST_RUN_PAGE)
            }),
    );
}
