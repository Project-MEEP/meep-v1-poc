//! Given/When/Then acceptance tests (spec 002 T053, T063, T070 and later; ENG-02). Each feature file in
//! `features/` runs against synthetic stores in temporary folders, with an in-memory key store
//! standing in for the keychain. Scenarios tagged `@needs-first-run-page` wait on the shell's
//! first-run page (T161) and are not run yet. Story 4's edits outside Meep go through the test-only
//! hook `meep_storage::outside_edit` (owner decisions D74-B, D80-A).
#![forbid(unsafe_code)]
// ERR-01: this is test code. With `harness = false` it is not built with `cfg(test)`, so the
// test-code allowances of clippy.toml do not reach it on their own.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use cucumber::{World, given, then, when};
use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
use meep_core::detail::{DetailKey, DetailValue, PartRole};
use meep_core::envelope::{AUTHORITY, Envelope};
use meep_core::errors::Error;
use meep_core::ids::{AccountId, RecordId, StoreId};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{
    Actor, Event, EventKind, KeyCustody, Outcome as EntryOutcome, Provenance, RecordStore,
};
use meep_storage::keychain::{InMemoryKeyStore, KeyStore};
use meep_storage::lock::LOCK_FILE;
use meep_storage::outside_edit::OutsideEdit;
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{self, CREATING_FILE, OpenStore, Recovery, Refusal, Started};
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};
use tempfile::TempDir;

/// The steps of the backup, restore and damaged-store features (Story 5, T108).
#[path = "acceptance/backup_steps.rs"]
mod backup_steps;
#[path = "acceptance/damaged_steps.rs"]
mod damaged_steps;
/// The steps of the local-access feature (Story 6, T116).
#[path = "acceptance/local_access_steps.rs"]
mod local_access_steps;

/// The tag of scenarios that need the shell's first-run page (T161).
const NEEDS_FIRST_RUN_PAGE: &str = "needs-first-run-page";
/// The tag of scenarios that need Meep's server to listen; Meep opens no listener on a Mac (D203, Q7).
const NEEDS_A_LISTENER: &str = "needs-a-listener";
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
/// The shared synthetic address fixtures (T063, R16), read by the unit tests too.
const ADDRESS_FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/addresses.json"
);
/// The foundation's message catalogue, to compare a rendered warning with its approved text (D29).
const FOUNDATION_CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/meep-web/locales/en/foundation.ftl"
);
/// The clock a day before `clock()`, for the scenario with the clock set back (quickstart 28).
const A_DAY_EARLIER: &str = "2026-11-29T09:00:00Z";
/// The marks Fluent puts around a value it places in a message.
const FSI: &str = "\u{2068}";
const PDI: &str = "\u{2069}";
/// Synthetic content for the records a step saves after the first.
const OTHER_CONTENT: &[u8] = b"synthetic second record content";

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
    /// The account ID in the store's header, as the last start with a record store read it.
    account_id: Option<AccountId>,
    /// Every envelope a save gave, in the order of the saves.
    envelopes: Vec<Envelope>,
    /// The shared address fixtures (tests/fixtures/addresses.json).
    fixtures: Option<serde_json::Value>,
    /// The warnings the last start gave with its open store (T080).
    warnings: Vec<OwnerMessage>,
    /// The number of log entries before a step's attempt, and the attempt's refusal.
    log_before: usize,
    refusal: Option<Error>,
    /// What the backup, restore and damaged-store steps keep from step to step.
    // Boxed: the world is moved by value through the runner, and Windows gives the main thread 1 MB.
    backup: Box<backup_steps::BackupWorld>,
    /// What the local-access steps keep: a running server, the owner's cookie, the last requests' answers.
    access: Box<local_access_steps::LocalAccessWorld>,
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
            account_id: None,
            envelopes: Vec::new(),
            fixtures: None,
            warnings: Vec::new(),
            log_before: 0,
            refusal: None,
            backup: Box::default(),
            access: Box::default(),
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
        self.warnings = open.as_ref().map(OpenStore::warnings).unwrap_or_default();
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
        self.start_with_records_at(clock());
    }

    /// As `start_with_records`, with the record store's clock at `now`.
    fn start_with_records_at(&mut self, now: FixedClock) {
        self.start(Recovery::NotGiven);
        assert!(matches!(self.outcome, Some(Outcome::Opened)));
        let open = self.running.take().expect("an open store");
        self.account_id = Some(open.store().header().unwrap().account_id);
        let records = open.into_records(Arc::new(now)).unwrap();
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
                Started::Created { mut setup } => {
                    // Simulate the owner's type-back for fixtures. Browser coverage belongs to T161.
                    let typed = setup.show_once().expect("first display").printed();
                    let recovery_key = RecoveryKey::parse(&typed).expect("printed form");
                    let open = setup.confirm_first_run(&typed).expect("matching key");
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

#[then(expr = "the store's files are unchanged but for one boot log line {string}")]
fn files_unchanged_but_one_boot_line(computer: &mut Computer, code: String) {
    // A refused start leaves one line, a time and a code, in a new boot log (T133; contracts/logging.md).
    let time = meep_core::clock::to_rfc3339(clock().now()).unwrap();
    let mut expected = computer.files_before.clone();
    expected.push((
        computer.dir().join(meep_storage::boot_log::BOOT_FILE),
        format!("{time} {code}\n").into_bytes(),
    ));
    expected.sort();
    assert_eq!(files_but_the_lock(&computer.dir()), expected);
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
    computer.envelopes.push(envelope.clone());
    let records = computer.records();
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
        "Backups you made and copies Meep kept before this deletion still contain this item until you delete them.",
    ] {
        assert!(
            page.contains(statement),
            "docs/deletion.md lacks: {statement}"
        );
    }
}

// Envelope (Story 2, T063)

impl Computer {
    fn fixtures(&self) -> &serde_json::Value {
        self.fixtures.as_ref().expect("the address fixtures")
    }

    /// The fixture's list `key`, each entry as a string (or, for objects, the given field).
    fn fixture_list(&self, key: &str) -> Vec<serde_json::Value> {
        self.fixtures()[key]
            .as_array()
            .unwrap_or_else(|| panic!("fixture list {key}"))
            .clone()
    }

    fn account_id(&self) -> AccountId {
        self.account_id.expect("the store's account ID")
    }

    /// The saved envelopes in the order a list gives them: by `created_at`, then by id (D49-A).
    fn envelopes_in_list_order(&self) -> Vec<Envelope> {
        let mut envelopes = self.envelopes.clone();
        envelopes.sort_by_key(|e| (e.created_at, e.id));
        envelopes
    }

    /// Everything a refused save must leave as it was: the listed records and the log.
    fn store_state(&self) -> (Vec<Envelope>, usize) {
        let records = self.records();
        (records.list(None), records.read_log(0..u64::MAX).len())
    }
}

/// The owner message key of a refusal.
fn message_key(error: &Error) -> &'static str {
    error.message().expect("a message").id.as_str()
}

#[given("the shared address fixtures")]
fn the_address_fixtures(computer: &mut Computer) {
    let text = std::fs::read_to_string(ADDRESS_FIXTURES).expect("tests/fixtures/addresses.json");
    computer.fixtures = Some(serde_json::from_str(&text).expect("the fixtures are JSON"));
}

#[when(expr = "a record is saved at {string}")]
fn a_record_is_saved_at(computer: &mut Computer, address: String) {
    let envelope = computer
        .records()
        .save(
            &address,
            OTHER_CONTENT.to_vec(),
            Provenance::Imported,
            vec![],
        )
        .unwrap();
    computer.envelopes.push(envelope);
}

#[then(
    expr = "the record has an id, the store's account ID, its address as written, the provenance {string} and no authority claimed"
)]
fn the_whole_envelope(computer: &mut Computer, provenance: String) {
    let (id, _) = computer.saved();
    let envelope = &computer.envelopes[0];
    assert_eq!(envelope.id, id);
    assert_eq!(envelope.account_id, computer.account_id());
    assert_eq!(envelope.address.as_str(), NOTES);
    assert_eq!(envelope.provenance.as_str(), provenance);
    assert_eq!(envelope.authority(), AUTHORITY);
    assert_eq!(AUTHORITY, "none");
}

#[then("the record was created and last changed at the time of the save")]
fn created_and_changed_at_the_save(computer: &mut Computer) {
    let envelope = &computer.envelopes[0];
    let saved_at = parse_rfc3339("2026-11-30T09:00:00Z").unwrap();
    assert_eq!(envelope.created_at, saved_at);
    assert_eq!(envelope.updated_at, saved_at);
}

#[then("reading the record gives the envelope that was saved and the sentinel content")]
fn reads_back_as_written(computer: &mut Computer) {
    let (id, _) = computer.saved();
    let record = computer.records().read(id).unwrap();
    assert_eq!(record.envelope, computer.envelopes[0]);
    assert_eq!(record.content, SENTINEL.as_bytes());
}

#[then(expr = "the address {string} is accepted")]
fn address_accepted(_computer: &mut Computer, address: String) {
    assert_eq!(Address::parse(&address).unwrap().as_str(), address);
}

#[then("every valid address in the fixtures is accepted")]
fn every_valid_accepted(computer: &mut Computer) {
    let valid = computer.fixture_list("valid");
    assert!(!valid.is_empty());
    for address in valid {
        let address = address.as_str().expect("a valid address");
        assert_eq!(Address::parse(address).unwrap().as_str(), address);
    }
}

#[then("every invalid address in the fixtures is refused with its reason")]
fn every_invalid_refused(computer: &mut Computer) {
    let invalid = computer.fixture_list("invalid");
    assert!(!invalid.is_empty());
    for case in invalid {
        let address = case["address"].as_str().expect("an invalid address");
        let reason = case["reason"].as_str().expect("a reason");
        let error = Address::parse(address).unwrap_err();
        assert_eq!(message_key(&error), reason, "{address}");
    }
}

#[then("saving a record at each invalid address is refused with its reason and writes nothing")]
fn every_invalid_save_refused(computer: &mut Computer) {
    let before = computer.store_state();
    for case in computer.fixture_list("invalid") {
        let address = case["address"].as_str().expect("an invalid address");
        let reason = case["reason"].as_str().expect("a reason");
        let error = computer
            .records()
            .save(address, OTHER_CONTENT.to_vec(), Provenance::Entered, vec![])
            .unwrap_err();
        assert_eq!(message_key(&error), reason, "{address}");
    }
    assert_eq!(computer.store_state(), before);
}

#[then("the fixture's addresses that differ only in case are the same address")]
fn case_pairs_equal(computer: &mut Computer) {
    let pairs = computer.fixture_list("case_insensitive_pairs");
    assert!(!pairs.is_empty());
    for pair in pairs {
        let one = Address::parse(pair[0].as_str().expect("an address")).unwrap();
        let two = Address::parse(pair[1].as_str().expect("an address")).unwrap();
        assert_ne!(one.as_str(), two.as_str());
        assert_eq!(one, two);
    }
}

#[then("each record keeps its address as it was written")]
fn addresses_kept_as_written(computer: &mut Computer) {
    assert_eq!(computer.envelopes.len(), 2);
    for envelope in &computer.envelopes {
        let record = computer.records().read(envelope.id).unwrap();
        assert_eq!(record.envelope.address.as_str(), envelope.address.as_str());
    }
    assert_eq!(computer.envelopes[0].address.as_str(), NOTES);
    assert_eq!(
        computer.envelopes[1].address.as_str(),
        "ALPHA.MEEP.PERSONAL.NOTES.SAMPLE"
    );
}

#[then(expr = "listing under {string} or {string} gives both records")]
fn listing_ignores_case(computer: &mut Computer, one: String, two: String) {
    for prefix in [one, two] {
        assert_eq!(
            computer.records().list(Some(&prefix)),
            computer.envelopes_in_list_order()
        );
    }
}

#[then("every record carries the store's account ID")]
fn every_record_same_account(computer: &mut Computer) {
    let account_id = computer.account_id();
    assert_eq!(computer.envelopes.len(), 3);
    let listed = computer.records().list(None);
    assert_eq!(listed, computer.envelopes_in_list_order());
    assert!(listed.iter().all(|e| e.account_id == account_id));
}

#[then(expr = "the account ID is a random identifier, not the label {string}")]
fn account_id_is_random(computer: &mut Computer, _label: String) {
    // R9: v4 (random) and different per store; a UUID's text cannot contain the label.
    assert_eq!(computer.account_id().as_uuid().get_version_num(), 4);
}

#[then("a store made on another computer has a different account ID")]
fn another_store_differs(computer: &mut Computer) {
    let folder = tempfile::tempdir().expect("temporary folder");
    let keys = InMemoryKeyStore::new();
    let dir = folder.path().join("store");
    let (outcome, _, open, _) =
        take_apart(startup::start(&dir, &keys, Recovery::NotGiven, &clock()));
    assert!(matches!(outcome, Outcome::Created));
    let other = open
        .expect("an open store")
        .store()
        .header()
        .unwrap()
        .account_id;
    assert_ne!(other, computer.account_id());
}

// The change log (Story 4, T081)

/// Synthetic content for a change-log scenario's records. It fills most of a page, so the store's
/// last page holds record data that a damaged-page step can reach.
fn change_log_content() -> Vec<u8> {
    [b"synthetic change-log record ".as_slice(), &[b'x'; 900]].concat()
}

fn save_a_record(computer: &mut Computer) -> Result<Envelope, Error> {
    computer
        .records()
        .save(NOTES, change_log_content(), Provenance::Entered, vec![])
}

fn log(computer: &Computer) -> Vec<meep_core::ports::LogEntryView> {
    computer.records().read_log(0..u64::MAX)
}

/// The rendered text of the approved message `id`, with `args` placed as Fluent places them.
fn approved_text(id: &str, args: &[(&str, &str)]) -> String {
    let catalog = std::fs::read_to_string(FOUNDATION_CATALOG).expect("foundation.ftl");
    let prefix = [id, " = "].concat();
    let mut text = catalog
        .lines()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("no catalogue line for {id}"))
        .to_string();
    for (name, value) in args {
        text = text.replace(&["{ $", name, " }"].concat(), &[FSI, value, PDI].concat());
    }
    text
}

fn history_message(seq: u64) -> OwnerMessage {
    OwnerMessage {
        id: MessageId::HistoryDoesNotVerify,
        args: vec![("seq", seq.to_string())],
    }
}

/// An edit made outside Meep: only after Meep has stopped, so no running program holds the store
/// (FR-024). The folder is recorded as the edit left it.
fn outside_meep(computer: &mut Computer, edit: impl FnOnce(OutsideEdit)) {
    assert!(
        computer.records.is_none() && computer.running.is_none(),
        "Meep has stopped"
    );
    edit(OutsideEdit::open(&computer.dir(), &computer.keys).unwrap());
    computer.snapshot();
}

#[given(expr = "{int} record(s) saved")]
fn records_saved(computer: &mut Computer, count: usize) {
    computer.start_with_records();
    for _ in 0..count {
        let envelope = save_a_record(computer).unwrap();
        computer.envelopes.push(envelope);
    }
}

#[when(expr = "entry {int} is {word} outside Meep")]
fn entry_changed_outside_meep(computer: &mut Computer, seq: u64, edit: String) {
    outside_meep(computer, |mut outside| {
        match edit.as_str() {
            "edited" => outside.edit_entry(seq),
            "removed" => outside.remove_entry(seq),
            "moved" => outside.move_entry(seq),
            other => panic!("no edit {other}"),
        }
        .unwrap();
    });
}

#[when("the last page of the store is damaged outside Meep")]
fn last_page_damaged(computer: &mut Computer) {
    outside_meep(computer, |outside| outside.damage_last_page().unwrap());
}

#[when("the power fails while Meep runs")]
fn power_fails(computer: &mut Computer) {
    // The disk as a power cut leaves it: every file as it stands while Meep runs, with the changes
    // still in the write-ahead file (D81-A). The lock file stays; its operating-system lock goes
    // with the process (FR-024).
    let dir = computer.dir();
    let on_disk = files_but_the_lock(&dir);
    assert!(
        on_disk
            .iter()
            .any(|(path, bytes)| path.ends_with("store.db-wal") && !bytes.is_empty()),
        "Meep runs with a pending write-ahead file"
    );
    computer.records = None;
    computer.running = None;
    for (path, _) in files_but_the_lock(&dir) {
        std::fs::remove_file(path).unwrap();
    }
    for (path, bytes) in on_disk {
        std::fs::write(path, bytes).unwrap();
    }
    computer.snapshot();
}

#[when("a feature saves a record with its own kind and a detail it did not register for it")]
fn feature_logs_unregistered_detail(computer: &mut Computer) {
    let kind = EventKind::new("name_edited");
    let records = computer.records();
    records
        .register_kind(kind.clone(), &[DetailKey::ChangedParts])
        .unwrap();
    let event = Event {
        kind,
        details: vec![DetailValue::Address(Address::parse(NOTES).unwrap())],
    };
    let before = records.read_log(0..u64::MAX).len();
    let result = records.save(
        NOTES,
        OTHER_CONTENT.to_vec(),
        Provenance::Entered,
        vec![event],
    );
    computer.log_before = before;
    computer.refusal = result.err();
}

#[when(
    expr = "a feature saves a record with its own kind {string} and the changed part {string} at {int}"
)]
fn feature_logs_own_kind(computer: &mut Computer, kind: String, role: String, position: u16) {
    let kind = EventKind::new(kind);
    let records = computer.records();
    records
        .register_kind(kind.clone(), &[DetailKey::ChangedParts])
        .unwrap();
    let part = PartRole::from_code(&role).unwrap();
    let event = Event {
        kind,
        details: vec![DetailValue::ChangedParts(vec![(part, position)])],
    };
    let envelope = records
        .save(
            NOTES,
            OTHER_CONTENT.to_vec(),
            Provenance::Entered,
            vec![event],
        )
        .unwrap();
    computer.envelopes.push(envelope);
}

#[when("Meep starts again with its record store and the clock set back a day")]
fn starts_with_clock_back(computer: &mut Computer) {
    computer.start_with_records_at(FixedClock::new(parse_rfc3339(A_DAY_EARLIER).unwrap()));
}

#[when("another record is saved")]
fn another_record_saved(computer: &mut Computer) {
    let envelope = save_a_record(computer).unwrap();
    computer.envelopes.push(envelope);
}

#[then(
    expr = "the last entry is {string} at the time of the save, names the record by its alias and holds only the address"
)]
fn last_entry_is_the_save(computer: &mut Computer, kind: String) {
    let entry = log(computer).pop().expect("an entry");
    let envelope = computer.envelopes.last().expect("a saved record");
    assert_eq!(entry.kind.as_str(), kind);
    assert_eq!(entry.ts, clock().now());
    assert_eq!(entry.actor, Actor::Owner);
    assert_eq!(entry.outcome, EntryOutcome::Ok);
    // R8, FR-048: the entry names the record by its alias, never by its ID.
    let alias = entry.record_alias.expect("the record's alias");
    assert_ne!(alias, envelope.id.to_string());
    assert_eq!(
        entry.details,
        vec![DetailValue::Address(Address::parse(NOTES).unwrap())]
    );
}

#[then("the start shows no warning")]
fn no_warning(computer: &mut Computer) {
    assert!(computer.warnings.is_empty(), "{:?}", computer.warnings);
}

#[then(expr = "the start warns {string} naming entry {int}, then {string}")]
fn warns_history_then(computer: &mut Computer, first: String, seq: u64, then: String) {
    assert_eq!(message_id(&first), MessageId::HistoryDoesNotVerify);
    let expected = vec![
        history_message(seq),
        OwnerMessage {
            id: message_id(&then),
            args: Vec::new(),
        },
    ];
    assert_eq!(computer.warnings, expected);
}

#[then(expr = "the start warns only {string}")]
fn warns_only(computer: &mut Computer, id: String) {
    let expected = vec![OwnerMessage {
        id: message_id(&id),
        args: Vec::new(),
    }];
    assert_eq!(computer.warnings, expected);
}

#[then("saving a record is refused because the store is read-only")]
fn save_refused_read_only(computer: &mut Computer) {
    assert_eq!(
        save_a_record(computer).map(|_| ()),
        Err(Error::StoreReadOnly)
    );
}

#[then("a record can be saved")]
fn a_record_can_be_saved(computer: &mut Computer) {
    assert!(save_a_record(computer).is_ok());
}

#[then(expr = "the history check fails at entry {int}")]
fn check_fails_at(computer: &mut Computer, seq: u64) {
    assert_eq!(
        computer.records().verify(),
        Err(Error::ChainBroken { first_seq: seq })
    );
}

#[then(expr = "the history verifies with {int} entries")]
fn history_verifies(computer: &mut Computer, count: u64) {
    assert_eq!(computer.records().verify(), Ok(count));
}

#[then(expr = "an attempt to {word} entry {int} is refused")]
fn attempt_refused(computer: &mut Computer, action: String, seq: u64) {
    outside_meep(computer, |mut outside| {
        let attempt = match action.as_str() {
            "change" => outside.try_change_entry(seq),
            "remove" => outside.try_remove_entry(seq),
            other => panic!("no attempt {other}"),
        };
        assert!(attempt.is_err(), "the store's rules refuse it");
    });
}

#[then("the save is refused for that detail and nothing is written")]
fn detail_refused(computer: &mut Computer) {
    assert_eq!(
        computer.refusal,
        Some(Error::DetailRefused {
            key: DetailKey::Address
        })
    );
    assert_eq!(log(computer).len(), computer.log_before);
    assert_eq!(
        computer.records().list(None).len(),
        computer.envelopes.len()
    );
}

#[then("no detail can hold key-shaped text or the record's content")]
fn no_detail_holds_secrets(_computer: &mut Computer) {
    let content = String::from_utf8(change_log_content()).unwrap();
    let key_shaped = [
        "a".repeat(64),
        "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo0MTIz".to_string(),
    ];
    for key in DetailKey::ALL {
        for text in key_shaped.iter().chain([&content]) {
            assert!(!key.accepts(text), "{key} accepted {text:?}");
        }
    }
}

#[then(
    expr = "the last two entries are {string} then {string}, for the same record at the same time"
)]
fn last_two_entries(computer: &mut Computer, first: String, second: String) {
    let entries = log(computer);
    let [.., before, last] = entries.as_slice() else {
        panic!("two entries");
    };
    assert_eq!(before.kind.as_str(), first);
    assert_eq!(last.kind.as_str(), second);
    assert_eq!(last.seq, before.seq + 1);
    assert_eq!(last.ts, before.ts);
    assert_eq!(last.record_alias, before.record_alias);
    assert_eq!((last.actor, last.outcome), (before.actor, before.outcome));
    assert_eq!(
        last.details
            .iter()
            .map(DetailValue::key)
            .collect::<Vec<_>>(),
        vec![DetailKey::ChangedParts]
    );
}

#[then(expr = "the history message reads the approved text naming entry {int}")]
fn history_message_reads(computer: &mut Computer, seq: u64) {
    let message = computer.warnings.first().expect("a warning");
    assert_eq!(*message, history_message(seq));
    let seq = seq.to_string();
    assert_eq!(
        meep_web::i18n::render(message),
        Some(approved_text("history-does-not-verify", &[("seq", &seq)]))
    );
}

#[then("it names a software fault or editing outside Meep, and no intruder")]
fn names_causes_not_intruder(computer: &mut Computer) {
    let text = meep_web::i18n::render(computer.warnings.first().expect("a warning")).unwrap();
    assert!(text.contains("a software fault"), "{text}");
    assert!(text.contains("edited outside Meep"), "{text}");
    let lower = text.to_lowercase();
    for word in [
        "intrud",
        "attack",
        "breach",
        "hack",
        "compromis",
        "malicious",
    ] {
        assert!(!lower.contains(word), "{text}");
    }
}

#[then("that message is not the history message")]
fn not_the_history_message(computer: &mut Computer) {
    let shown = meep_web::i18n::render(computer.warnings.first().expect("a warning")).unwrap();
    assert_eq!(shown, approved_text("store-damaged-readonly-interim", &[]));
    let history = meep_web::i18n::render(&history_message(1)).unwrap();
    assert_ne!(shown, history);
    assert!(!shown.to_lowercase().contains("history"), "{shown}");
}

#[then("no first-run marker is left in the store folder")]
fn no_marker(computer: &mut Computer) {
    assert!(!computer.dir().join(CREATING_FILE).exists());
}

#[then("the newest entry is dated a day before the one before it, and follows it in order")]
fn clock_set_back(computer: &mut Computer) {
    let entries = log(computer);
    let [.., before, last] = entries.as_slice() else {
        panic!("two entries");
    };
    assert_eq!(last.seq, before.seq + 1);
    assert_eq!(before.ts, clock().now());
    assert_eq!(last.ts, parse_rfc3339(A_DAY_EARLIER).unwrap());
}

// The start-up check as the owner meets it (Story 1 scenarios 7, 9 and 10, T053)

#[then("the start warns that changes cannot be made")]
fn warns_no_changes(computer: &mut Computer) {
    let texts: Vec<String> = computer
        .warnings
        .iter()
        .map(|m| meep_web::i18n::render(m).unwrap())
        .collect();
    assert!(texts.iter().any(|t| t.contains("cannot")), "{texts:?}");
}

#[then("the store's files are unchanged apart from SQLite's index and the Diagnostic log")]
fn files_unchanged_but_index_and_log(computer: &mut Computer) {
    // D77-A: SQLite's index of the write-ahead file holds no data and may be rewritten in place;
    // it keeps its length. The Diagnostic log is a file beside the store and takes the lines that say why it
    // can only be read (contracts/logging.md, "Failed actions"). Every other file stays byte for byte as it was.
    let split = |files: Vec<(PathBuf, Vec<u8>)>| {
        let (index, data): (Vec<_>, Vec<_>) = files
            .into_iter()
            .filter(|(path, _)| !path.ends_with(meep_storage::diagnostic::DIAGNOSTIC_FILE))
            .partition(|(path, _)| path.ends_with("store.db-shm"));
        let index_len: Vec<usize> = index.iter().map(|(_, bytes)| bytes.len()).collect();
        (data, index_len)
    };
    let before = split(computer.files_before.clone());
    let after = split(files_but_the_lock(&computer.dir()));
    assert_eq!(after, before);
}

/// Runs a future to completion on this thread. Every step is synchronous, so the
/// runner needs no async runtime.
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

/// The acceptance program overflowed the 1 MB that Windows gives the main thread before its first scenario;
/// the cause is not measured (cucumber boxes each step's future). It runs on a thread with a stack of its own.
/// So that this hides no large value of the product, a whole restore runs on a 1 MB thread in
/// crates/meep-storage/tests/restore_commit.rs. CI runs that test on Linux only;
/// frames differ on Windows, so there it is not shown.
const RUNNER_STACK: usize = 64 * 1024 * 1024;

fn main() {
    let runner = std::thread::Builder::new()
        .name("acceptance".to_string())
        .stack_size(RUNNER_STACK)
        .spawn(|| {
            let features = concat!(env!("CARGO_MANIFEST_DIR"), "/features");
            block_on(Computer::cucumber().fail_on_skipped().filter_run_and_exit(
                features,
                |_, _, scenario| {
                    !scenario.tags.iter().any(|tag| {
                        tag == NEEDS_FIRST_RUN_PAGE
                            || (cfg!(target_os = "macos") && tag == NEEDS_A_LISTENER)
                    })
                },
            ));
        })
        .expect("the runner thread");
    // `filter_run_and_exit` ends the process itself; a panic in the thread is the failure.
    assert!(runner.join().is_ok(), "the acceptance runner panicked");
}
