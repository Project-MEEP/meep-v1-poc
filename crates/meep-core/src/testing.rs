//! In-memory fakes of the three ports (T021, BUILD-01, FOUND-01), behind the `testing` feature so
//! specs 001 and 010 can be built and tested before the real store lands. They follow the same
//! rules as the real store: an envelope on every record, addresses checked, stale updates
//! refused, delete destroys the key and keeps nothing about the record (D55-A), an append-only log with registered kinds and no content,
//! read-only mode, and all-or-nothing writes and batches. Kinds and addresses are checked by the
//! same `Registry` the real store uses, and aliases come from the same `Alias` (D41, D42, D47-A).
//! They are test aids only: nothing is encrypted and the log has no hash chain (that is the real
//! store's, `change_log.rs`). Never in a release build (FOUND-07).

use crate::address::Address;
use crate::alias::Alias;
use crate::change_log::{ChainHash, ChainedEntry, Registry, STORE_FORMAT_VERSION};
use crate::clock::{Clock, parse_rfc3339, to_rfc3339};
use crate::detail::{DetailKey, DetailValue, NoticeMark};
use crate::errors::Error;
use crate::fragment::{
    BackupFragment, FormatVersion, LogHead, Problem, RestoreSink, RestoredRecord, Snapshot,
};
use crate::ids::{AccountId, RecordId};
use crate::log::Entry;
use crate::ports::{
    Actor, ApplyError, BackupLedger, Change, ChangeLog, Envelope, Event, EventKind, FoundationLog,
    KeyCustody, LogEntryView, Outcome, Provenance, Record, RecordStore,
};
use crate::rescue::{KeptArchive, OldArchive, OldEntry, OldImport};
use crate::restore::OldHistorySink;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use time::{Duration, OffsetDateTime, Time, UtcOffset};
use uuid::Uuid;

#[derive(Clone)]
struct Stored {
    envelope: Envelope,
    content: Vec<u8>,
    alias: String,
}

#[derive(Clone)]
struct State {
    account_id: AccountId,
    records: BTreeMap<RecordId, Stored>,
    keys: BTreeMap<RecordId, [u8; 32]>,
    registry: Registry,
    log: Vec<LogEntryView>,
    read_only: bool,
    last_backup: Option<OffsetDateTime>,
}

/// One in-memory store implementing `RecordStore`, `ChangeLog`, `FoundationLog` and
/// `KeyCustody` over shared state.
pub struct FakeStore {
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
}

/// The genesis entry the real store writes when it is created (meep-storage `log_store::genesis`):
/// `store_created` at seq 0, by the system, with no record and only the format version (WDP-7c N2).
fn genesis(ts: OffsetDateTime) -> LogEntryView {
    LogEntryView {
        seq: 0,
        ts,
        record_alias: None,
        actor: Actor::System,
        outcome: Outcome::Ok,
        kind: EventKind::new("store_created"),
        details: vec![DetailValue::FormatVersion(STORE_FORMAT_VERSION)],
    }
}

impl FakeStore {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        FakeStore::with_account(clock, AccountId::new())
    }

    /// A new store whose account is `account_id`, as a restore's staged store adopts the backup's
    /// (R9, FR-032; the fake of 7c2b's staged store, R7 Q1).
    pub fn with_account(clock: Arc<dyn Clock>, account_id: AccountId) -> Self {
        let created = clock.now().to_offset(UtcOffset::UTC);
        Self {
            clock,
            state: Mutex::new(State {
                account_id,
                records: BTreeMap::new(),
                keys: BTreeMap::new(),
                registry: Registry::new(),
                log: vec![genesis(created)],
                read_only: false,
                last_backup: None,
            }),
        }
    }

    // A poisoned lock only means another test thread panicked; the fake holds plain data.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The account ID every record carries (R9, FR-007).
    pub fn account_id(&self) -> AccountId {
        self.lock().account_id
    }

    /// Put the store in or out of read-only mode (FR-028).
    pub fn set_read_only(&self, read_only: bool) {
        self.lock().read_only = read_only;
    }

    /// Whether any live record still holds `needle` (a stand-in for the raw-byte scan).
    pub fn holds_bytes(&self, needle: &[u8]) -> bool {
        !needle.is_empty()
            && self
                .lock()
                .records
                .values()
                .any(|r| r.content.windows(needle.len()).any(|w| w == needle))
    }

    /// The whole log as text, to compare before and after and to search for content.
    pub fn log_text(&self) -> String {
        format!("{:?}", self.lock().log)
    }

    /// A point-in-time view for backup fragments (FR-041).
    pub fn snapshot(&self) -> FakeSnapshot {
        // Sample the clock while holding the lock so the cutoff and the state are one instant (FOUND-06).
        let guard = self.lock();
        FakeSnapshot {
            as_of: self.clock.now(),
            state: guard.clone(),
            // A record whose key alone was destroyed (`destroy_record_key`) keeps its row and loses
            // its key (D55-A). It cannot be read, so it is damage: left out and counted, as the real
            // store does (owner decision D152 B), never a skipped "destroyed" key.
            left_out: guard
                .records
                .keys()
                .filter(|id| !guard.keys.contains_key(id))
                .copied()
                .collect(),
            unreadable: BTreeSet::new(),
            old_archive: None,
            key_destroyed: Vec::new(),
            unlisted_left_out: 0,
            other_account: BTreeMap::new(),
            noted: Mutex::new(Vec::new()),
        }
    }

    fn run(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        let mut guard = self.lock();
        if guard.read_only {
            return Err(ApplyError {
                index: None,
                error: Error::StoreReadOnly,
            });
        }
        let now = self.clock.now().to_offset(UtcOffset::UTC);
        let mut staged = guard.clone();
        let mut done = Vec::with_capacity(changes.len());
        for (index, change) in changes.into_iter().enumerate() {
            match staged.apply_change(change, now) {
                Ok(envelope) => done.push(envelope),
                Err(error) => {
                    return Err(ApplyError {
                        index: Some(index),
                        error,
                    });
                }
            }
        }
        *guard = staged;
        Ok(done)
    }

    fn run_one(&self, change: Change) -> Result<Envelope, Error> {
        let mut done = self.run(vec![change]).map_err(|e| e.error)?;
        done.pop().ok_or(Error::StoreFailed {
            cause: crate::errors::Cause::None,
        })
    }
}

impl State {
    fn push(
        &mut self,
        ts: OffsetDateTime,
        alias: Option<&str>,
        kind: &str,
        details: Vec<DetailValue>,
    ) -> u64 {
        let seq = self.log.len() as u64;
        self.log.push(LogEntryView {
            seq,
            ts,
            record_alias: alias.map(str::to_string),
            actor: Actor::Owner,
            outcome: Outcome::Ok,
            kind: EventKind::new(kind),
            details,
        });
        seq
    }

    fn push_events(&mut self, now: OffsetDateTime, alias: &str, events: Vec<Event>) {
        for event in events {
            self.push(now, Some(alias), event.kind.as_str(), event.details);
        }
    }

    fn apply_change(&mut self, change: Change, now: OffsetDateTime) -> Result<Envelope, Error> {
        match change {
            Change::Save {
                address,
                content,
                provenance,
                events,
            } => {
                let address = Address::parse(&address)?;
                self.registry.check_address(&address)?;
                self.registry.check_events(&events)?;
                let id = RecordId::new();
                let alias = new_alias();
                let envelope = Envelope {
                    id,
                    account_id: self.account_id,
                    address,
                    provenance,
                    created_at: now,
                    updated_at: now,
                };
                self.keys.insert(id, new_key());
                self.push(
                    now,
                    Some(&alias),
                    "record_created",
                    vec![DetailValue::Address(envelope.address.clone())],
                );
                self.push_events(now, &alias, events);
                self.records.insert(
                    id,
                    Stored {
                        envelope: envelope.clone(),
                        content,
                        alias,
                    },
                );
                Ok(envelope)
            }
            Change::Update {
                id,
                expected_updated_at,
                content,
                events,
            } => {
                let stored = self.records.get(&id).ok_or(Error::NotFound)?;
                if stored.envelope.updated_at != expected_updated_at {
                    return Err(Error::Stale);
                }
                // Every update checks the stored address, as the record store does (FOUND-13).
                self.registry.check_address(&stored.envelope.address)?;
                self.registry.check_events(&events)?;
                let alias = stored.alias.clone();
                let address = stored.envelope.address.clone();
                // Strictly later than before, so two updates in one instant still conflict (D50-A).
                let updated_at = now.max(stored.envelope.updated_at + Duration::nanoseconds(1));
                // The foundation's entry carries the address only (D52-A).
                self.push(
                    now,
                    Some(&alias),
                    "record_updated",
                    vec![DetailValue::Address(address)],
                );
                self.push_events(now, &alias, events);
                let stored = self.records.get_mut(&id).ok_or(Error::NotFound)?;
                stored.content = content;
                stored.envelope.updated_at = updated_at;
                Ok(stored.envelope.clone())
            }
            Change::Delete { id, events } => {
                let stored = self.records.get(&id).ok_or(Error::NotFound)?;
                self.registry.check_events(&events)?;
                let alias = stored.alias.clone();
                let last = stored.envelope.clone();
                // Only the date is kept for a deletion (R8, FR-048).
                let date_only = now.replace_time(Time::MIDNIGHT);
                self.push(date_only, Some(&alias), "record_deleted", Vec::new());
                self.push_events(date_only, &alias, events);
                // Nothing is kept about a deleted record: every later call for it is `NotFound`
                // (D55-A).
                self.records.remove(&id);
                self.keys.remove(&id);
                Ok(last)
            }
        }
    }
}

fn new_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    key[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    key[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    key
}

fn new_alias() -> String {
    Alias::new().as_str().to_string()
}

impl RecordStore for FakeStore {
    fn save(
        &self,
        address: &str,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.run_one(Change::Save {
            address: address.to_string(),
            content,
            provenance,
            events,
        })
    }

    fn update(
        &self,
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.run_one(Change::Update {
            id,
            expected_updated_at,
            content,
            events,
        })
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        let state = self.lock();
        let stored = state.records.get(&id).ok_or(Error::NotFound)?;
        if !state.keys.contains_key(&id) {
            return Err(Error::Unreadable { id });
        }
        Ok(Record {
            envelope: stored.envelope.clone(),
            content: stored.content.clone(),
        })
    }

    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        self.lock()
            .records
            .values()
            .filter(|r| address_prefix.is_none_or(|p| r.envelope.address.has_prefix(p)))
            .map(|r| r.envelope.clone())
            .collect()
    }

    fn delete(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error> {
        self.run_one(Change::Delete { id, events }).map(|_| ())
    }

    fn apply(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        self.run(changes)
    }
}

impl ChangeLog for FakeStore {
    fn register_address(&self, address: Address) -> Result<(), Error> {
        self.lock().registry.register_address(&address)
    }

    fn register_kind(&self, kind: EventKind, allowed_details: &[DetailKey]) -> Result<(), Error> {
        self.lock().registry.register_kind(&kind, allowed_details)
    }

    fn verify(&self) -> Result<u64, Error> {
        let state = self.lock();
        for (i, entry) in state.log.iter().enumerate() {
            if entry.seq != i as u64 {
                return Err(Error::ChainBroken {
                    first_seq: i as u64,
                });
            }
        }
        Ok(state.log.len() as u64)
    }

    fn try_read_log(&self, range: Range<u64>) -> Result<Vec<LogEntryView>, Error> {
        Ok(self.read_log(range))
    }

    fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView> {
        self.lock()
            .log
            .iter()
            .filter(|e| range.contains(&e.seq))
            .cloned()
            .collect()
    }
}

/// The same seq rules as the store (WDP-7b revision 1, N6): `backup_made` is a real log entry
/// with the next dense seq, and "changed after" leaves only the ledger's own entry out.
impl BackupLedger for FakeStore {
    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error> {
        let mut state = self.lock();
        if state.read_only {
            return Err(Error::StoreReadOnly);
        }
        let kind = EventKind::new("backup_made");
        let details = vec![
            DetailValue::AsOf(as_of),
            DetailValue::RecordCount(record_count),
            DetailValue::Notice(NoticeMark::Raised),
        ];
        state.registry.check_details(&kind, &details)?;
        let now = self.clock.now().to_offset(UtcOffset::UTC);
        let seq = state.push(now, None, kind.as_str(), details);
        state.last_backup = Some(as_of);
        Ok(seq)
    }

    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error> {
        Ok(self
            .lock()
            .log
            .iter()
            .any(|e| e.seq > snapshot_seq && Some(e.seq) != own))
    }

    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
        Ok(self.lock().last_backup)
    }
}

impl FoundationLog for FakeStore {
    fn append(
        &self,
        kind: EventKind,
        record: Option<RecordId>,
        details: Vec<DetailValue>,
    ) -> Result<(), Error> {
        let mut state = self.lock();
        if state.read_only {
            return Err(Error::StoreReadOnly);
        }
        state.registry.check_details(&kind, &details)?;
        let alias = record
            .map(|id| state.records.get(&id).ok_or(Error::NotFound))
            .transpose()?
            .map(|r| r.alias.clone());
        let now = self.clock.now().to_offset(UtcOffset::UTC);
        state.push(now, alias.as_deref(), kind.as_str(), details);
        Ok(())
    }
}

impl KeyCustody for FakeStore {
    fn purpose_value(
        &self,
        record: RecordId,
        purpose: &str,
        input: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let state = self.lock();
        let Some(key) = state.keys.get(&record) else {
            // The key alone was destroyed (restore) while the record is still there (D55-A).
            return Err(if state.records.contains_key(&record) {
                Error::RecordKeyDestroyed
            } else {
                Error::NotFound
            });
        };
        let mut hash = Sha256::new();
        hash.update(key);
        hash.update((purpose.len() as u64).to_be_bytes());
        hash.update(purpose.as_bytes());
        hash.update(input);
        Ok(hash.finalize().to_vec())
    }

    fn destroy_record_key(&self, record: RecordId) -> Result<(), Error> {
        let mut state = self.lock();
        if state.read_only {
            return Err(Error::StoreReadOnly);
        }
        state.keys.remove(&record);
        if state.records.contains_key(&record) {
            Ok(())
        } else {
            Err(Error::NotFound)
        }
    }
}

/// A frozen copy of the fake store for `BackupFragment::export` (FR-041).
pub struct FakeSnapshot {
    as_of: OffsetDateTime,
    state: State,
    /// Records this snapshot left out, as a real snapshot leaves out a row whose id or envelope
    /// does not read (D51-C). Not listed; `left_out` is their number.
    left_out: BTreeSet<RecordId>,
    /// Listed records whose read fails, as for a damaged key or content.
    unreadable: BTreeSet<RecordId>,
    key_destroyed: Vec<RecordId>,
    old_archive: Option<KeptArchive>,
    /// Damaged rows whose id does not even read, so they are in no listing: counted in `left_out`
    /// only (D51-C).
    unlisted_left_out: u64,
    /// Listed records whose envelope reports another account than the store's.
    other_account: BTreeMap<RecordId, AccountId>,
    /// What `note` was given, in order.
    noted: Mutex<Vec<Entry>>,
}

impl FakeSnapshot {
    /// The entries that were noted in this snapshot's log, in order.
    pub fn noted(&self) -> Vec<Entry> {
        self.noted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Leave record `id` out, as a real snapshot does for a damaged row (D51-C): it is no longer
    /// listed, it counts in `left_out`, and it is never a destroyed key. The partition holds by
    /// construction: every record is either listed or left out (WDP-7b 7b2c Revision 1).
    ///
    /// Panics on an id the snapshot does not hold: a test cannot claim a row that does not exist
    /// (review N1 on #138).
    pub fn leave_out(&mut self, id: RecordId) {
        assert!(
            self.state.records.contains_key(&id),
            "leave_out: no such record in this snapshot"
        );
        self.left_out.insert(id);
        self.key_destroyed.retain(|d| *d != id);
    }

    /// Make record `id` list but fail to read, as for a damaged key or content (D145-C).
    ///
    /// Panics unless `id` is a listed record whose key is intact: one left out or with a destroyed
    /// key is already classified (review N2 on #138).
    pub fn set_unreadable(&mut self, id: RecordId) {
        assert!(
            self.state.records.contains_key(&id)
                && !self.left_out.contains(&id)
                && !self.key_destroyed.contains(&id),
            "set_unreadable: not a listed record with an intact key"
        );
        self.unreadable.insert(id);
    }

    /// Count `n` more rows as left out that are in no listing at all, as a real snapshot counts a
    /// row whose id does not read (D51-C), so `left_out` is not zero while every listed record
    /// reads (R7's V10).
    pub fn set_left_out(&mut self, n: u64) {
        self.unlisted_left_out = n;
    }

    /// Make record `id`'s envelope report `account` instead of the store's (R7's V9).
    pub fn set_account_of(&mut self, id: RecordId, account: AccountId) {
        self.other_account.insert(id, account);
    }

    /// Keep `archive` from a rescue restore (FR-031).
    pub fn set_old_archive(&mut self, archive: KeptArchive) {
        self.old_archive = Some(archive);
    }

    fn envelope_of(&self, stored: &Stored) -> Envelope {
        let mut envelope = stored.envelope.clone();
        if let Some(account) = self.other_account.get(&envelope.id) {
            envelope.account_id = *account;
        }
        envelope
    }
}

impl Snapshot for FakeSnapshot {
    fn as_of(&self) -> OffsetDateTime {
        self.as_of
    }

    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        self.state
            .records
            .values()
            .filter(|r| address_prefix.is_none_or(|p| r.envelope.address.has_prefix(p)))
            .filter(|r| !self.left_out.contains(&r.envelope.id))
            .map(|r| self.envelope_of(r))
            .collect()
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        let stored = self.state.records.get(&id).ok_or(Error::NotFound)?;
        if self.left_out.contains(&id)
            || self.unreadable.contains(&id)
            || !self.state.keys.contains_key(&id)
        {
            return Err(Error::Unreadable { id });
        }
        Ok(Record {
            envelope: self.envelope_of(stored),
            content: stored.content.clone(),
        })
    }

    fn account_id(&self) -> AccountId {
        self.state.account_id
    }

    /// The fake log has no stored hashes, so its head is computed here: the log chained from the
    /// genesis hash with the real `ChainedEntry::seal` (FOUND-10). The fake's log always holds its
    /// genesis entry, as the real store's does, so a fake snapshot always has a head (WDP-7c N2).
    fn log_head(&self) -> Option<LogHead> {
        let mut prev = ChainHash::GENESIS;
        let mut head = None;
        for entry in &self.state.log {
            let seq = entry.seq;
            let sealed = ChainedEntry::seal(entry.clone(), prev).ok()?;
            prev = sealed.hash();
            head = Some(LogHead { seq, hash: prev });
        }
        head
    }

    /// The fake's chain at `seq`, computed as `log_head` computes the head (WDP-7c R5).
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        let mut prev = ChainHash::GENESIS;
        for entry in &self.state.log {
            prev = ChainedEntry::seal(entry.clone(), prev)?.hash();
            if entry.seq == seq {
                return Ok(Some(prev));
            }
        }
        Ok(None)
    }

    /// How many records a test left out with `leave_out`, plus the rows of `set_left_out`.
    fn left_out(&self) -> u64 {
        u64::try_from(self.left_out.len())
            .unwrap_or(u64::MAX)
            .saturating_add(self.unlisted_left_out)
    }

    fn opened_read_only_for_damage(&self) -> bool {
        false
    }

    /// The fake's whole log after its genesis entry, which it always holds (WDP-7c N2).
    fn log_entries_after_first(&self) -> Option<Vec<LogEntryView>> {
        let after_first = self.state.log.iter().filter(|entry| entry.seq > 0);
        Some(after_first.cloned().collect())
    }

    fn key_destroyed(&self) -> &[RecordId] {
        &self.key_destroyed
    }

    fn old_archive(&self, _: u64) -> Result<Option<KeptArchive>, Error> {
        Ok(self.old_archive.clone())
    }

    fn note(&self, entry: Entry) {
        self.noted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(entry);
    }
}

/// The fake of a restore's staged store (R7 Q1; ports.md, test doubles): each record is kept with
/// its given id, address, times and provenance, under this store's account, and no log entry is
/// appended (D154 a). An id the store already holds is refused (`BackupDamaged`), as the storage
/// sink refuses it. Unlike the storage sink, nothing here is one transaction.
impl RestoreSink for FakeStore {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error> {
        let mut state = self.lock();
        if state.read_only {
            return Err(Error::StoreReadOnly);
        }
        if state.records.contains_key(&record.id) {
            return Err(Error::BackupDamaged);
        }
        let envelope = Envelope {
            id: record.id,
            account_id: state.account_id,
            address: record.address,
            provenance: record.provenance,
            created_at: record.created_at,
            updated_at: record.updated_at,
        };
        state.keys.insert(record.id, new_key());
        state.records.insert(
            record.id,
            Stored {
                envelope,
                content: record.content,
                alias: new_alias(),
            },
        );
        Ok(())
    }
}

/// A restore sink that keeps what it is given, in order, for tests of a fragment's `apply` (D154 a).
/// It refuses a record id given twice (`BackupDamaged`), as the foundation's sink does. Unlike that
/// sink, which is one transaction (7c2b), it keeps records given before a failed `apply`.
#[derive(Default)]
pub struct FakeRestoreSink {
    records: RefCell<Vec<RestoredRecord>>,
}

impl FakeRestoreSink {
    pub fn new() -> FakeRestoreSink {
        FakeRestoreSink::default()
    }

    /// Every record restored so far, in the order given.
    pub fn records(&self) -> Vec<RestoredRecord> {
        self.records.borrow().clone()
    }
}

impl RestoreSink for FakeRestoreSink {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error> {
        let mut records = self.records.borrow_mut();
        if records.iter().any(|r| r.id == record.id) {
            return Err(Error::BackupDamaged);
        }
        records.push(record);
        Ok(())
    }
}

/// The place for old history that keeps what it is given, for tests of an import (T105).
pub struct FakeOldHistory {
    imported_at: OffsetDateTime,
    imports: RefCell<Vec<OldImport>>,
    entries: RefCell<Vec<(u64, OldEntry)>>,
}

impl FakeOldHistory {
    pub fn at(imported_at: OffsetDateTime) -> FakeOldHistory {
        FakeOldHistory {
            imported_at,
            imports: RefCell::default(),
            entries: RefCell::default(),
        }
    }

    /// Each import with its entries, which keep their order.
    pub fn kept(&self) -> OldArchive {
        let mut entries = self.entries.borrow().clone();
        entries.sort_by_key(|(import, _)| *import);
        OldArchive {
            imports: self.imports.borrow().clone(),
            entries: entries.into_iter().map(|(_, entry)| entry).collect(),
        }
    }
}

impl OldHistorySink for FakeOldHistory {
    fn imported_at(&self) -> OffsetDateTime {
        self.imported_at
    }

    fn import(&self, import: &OldImport) -> Result<(), Error> {
        self.imports.borrow_mut().push(import.clone());
        Ok(())
    }

    fn entry(&self, import: u64, entry: OldEntry) -> Result<(), Error> {
        self.entries.borrow_mut().push((import, entry));
        Ok(())
    }
}

/// A synthetic backup fragment (spec 002 T082, owner decision D87-A): plain-text records under one
/// address prefix, exported as `{"records": [...]}`. Two of them stand in for features until
/// spec 001's names fragment lands. Synthetic content only; never in a release build (FOUND-07).
pub struct SampleFragment {
    id: &'static str,
    prefix: &'static str,
    /// The one address it keeps records at (FOUND-13).
    address: &'static str,
    version: FormatVersion,
}

impl SampleFragment {
    /// `sample-notes`, over the addresses under `Alpha.Meep.Sample.Notes`.
    pub fn notes() -> SampleFragment {
        SampleFragment {
            id: "sample-notes",
            prefix: "Alpha.Meep.Sample.Notes",
            address: "Alpha.Meep.Sample.Notes.Item",
            version: FormatVersion::new(1, 0),
        }
    }

    /// `sample-tasks`, over the addresses under `Alpha.Meep.Sample.Tasks`.
    pub fn tasks() -> SampleFragment {
        SampleFragment {
            id: "sample-tasks",
            prefix: "Alpha.Meep.Sample.Tasks",
            address: "Alpha.Meep.Sample.Tasks.Item",
            version: FormatVersion::new(1, 0),
        }
    }

    /// The same fragment declaring another version of its data (CHK042).
    pub fn with_version(self, version: FormatVersion) -> SampleFragment {
        SampleFragment { version, ..self }
    }

    /// The address prefix this fragment exports.
    pub fn prefix(&self) -> &'static str {
        self.prefix
    }
}

fn sample_record(snapshot: &dyn Snapshot, envelope: &Envelope) -> Result<Value, Error> {
    let record = snapshot.read(envelope.id)?;
    let text =
        String::from_utf8(record.content).map_err(|_| Error::Unreadable { id: envelope.id })?;
    let time = |t| to_rfc3339(t).map_err(|_| Error::BackupBuildRefused);
    Ok(json!({
        "id": envelope.id.to_string(),
        "address": envelope.address.as_str(),
        "provenance": envelope.provenance.as_str(),
        "created_at": time(envelope.created_at)?,
        "updated_at": time(envelope.updated_at)?,
        "text": text,
    }))
}

impl BackupFragment for SampleFragment {
    fn fragment_id(&self) -> &str {
        self.id
    }

    fn fragment_version(&self) -> FormatVersion {
        self.version
    }

    /// An address that does not parse would be left out, and every restore of its records refused.
    fn addresses(&self) -> Vec<Address> {
        Address::parse(self.address).into_iter().collect()
    }

    fn record_count(&self, data: &Value) -> Option<u64> {
        let records = data.get("records")?.as_array()?;
        u64::try_from(records.len()).ok()
    }

    fn record_ids(&self, data: &Value) -> Option<Vec<RecordId>> {
        let records = data.get("records")?.as_array()?;
        records
            .iter()
            .map(|r| r.get("id")?.as_str()?.parse().ok())
            .collect()
    }

    /// The records under this fragment's prefix, sorted by address and then ID.
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        // D147: a record whose key alone was destroyed is skipped, not refused.
        let destroyed = snapshot.key_destroyed();
        let mut envelopes = snapshot.list(Some(self.prefix));
        envelopes.retain(|e| !destroyed.contains(&e.id));
        envelopes.sort_by(|a, b| (a.address.as_str(), a.id).cmp(&(b.address.as_str(), b.id)));
        let records = envelopes
            .iter()
            .map(|e| sample_record(snapshot, e))
            .collect::<Result<Vec<Value>, Error>>()?;
        // The list is moved in: `json!` would copy it, and hold the whole fragment twice (MEM-02).
        let mut data = serde_json::Map::new();
        data.insert("records".to_string(), Value::Array(records));
        Ok(Value::Object(data))
    }

    fn schema(&self) -> Value {
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "required": ["records"],
            "properties": {
                "records": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "address", "provenance", "created_at", "updated_at", "text"],
                        "properties": {
                            "id": { "type": "string" },
                            "address": { "type": "string" },
                            "provenance": { "enum": ["entered", "imported", "restored"] },
                            "created_at": { "type": "string" },
                            "updated_at": { "type": "string" },
                            "text": { "type": "string" }
                        }
                    }
                }
            }
        })
    }

    fn readme_section(&self) -> String {
        format!(
            "{}: synthetic test records, one plain-text item each.",
            self.id
        )
    }

    /// `SAMPLE-01`: a record is not an object with a text; `SAMPLE-02`: its address is not under
    /// this fragment's prefix; `SAMPLE-03`: its id is not a record id; `SAMPLE-04`: its provenance
    /// is not one Meep keeps; `SAMPLE-05`: a time is not RFC 3339, once per field; `SAMPLE-06`: its
    /// id is repeated in the fragment (7c2a Q7).
    fn validate(&self, data: &Value) -> Vec<Problem> {
        let Some(records) = data.get("records").and_then(Value::as_array) else {
            return vec![problem("SAMPLE-01", "records".to_string())];
        };
        let mut problems = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, record) in records.iter().enumerate() {
            if record.get("text").and_then(Value::as_str).is_none() {
                problems.push(problem("SAMPLE-01", format!("records[{i}].text")));
            }
            let address = record.get("address").and_then(Value::as_str);
            let inside = address
                .and_then(|a| Address::parse(a).ok())
                .is_some_and(|a| a.has_prefix(self.prefix));
            if !inside {
                problems.push(problem("SAMPLE-02", format!("records[{i}].address")));
            }
            if field(record, "id")
                .and_then(|t| t.parse::<RecordId>().ok())
                .is_none()
            {
                problems.push(problem("SAMPLE-03", format!("records[{i}].id")));
            }
            if field(record, "provenance")
                .and_then(Provenance::from_stored)
                .is_none()
            {
                problems.push(problem("SAMPLE-04", format!("records[{i}].provenance")));
            }
            for name in ["created_at", "updated_at"] {
                if field(record, name)
                    .and_then(|t| parse_rfc3339(t).ok())
                    .is_none()
                {
                    problems.push(problem("SAMPLE-05", format!("records[{i}].{name}")));
                }
            }
            if let Some(id) = field(record, "id")
                && !seen.insert(id)
            {
                problems.push(problem("SAMPLE-06", format!("records[{i}].id")));
            }
        }
        problems
    }

    /// `SAMPLE-07`: members this version does not read, at the top level (beside `records`) or in a
    /// record, as one warning whose location names them all, sorted: a top-level member by its name,
    /// a record's as `records[i].<name>`. Names only, never values (XDL11; EXE review of R7).
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        let mut names: Vec<String> = Vec::new();
        if let Some(top) = data.as_object() {
            names.extend(top.keys().filter(|name| *name != "records").cloned());
        }
        let records = data.get("records").and_then(Value::as_array);
        for (i, record) in records.into_iter().flatten().enumerate() {
            let members = record.as_object().into_iter().flat_map(|m| m.keys());
            names.extend(
                members
                    .filter(|name| !SAMPLE_MEMBERS.contains(&name.as_str()))
                    .map(|name| format!("records[{i}].{name}")),
            );
        }
        if names.is_empty() {
            return Vec::new();
        }
        names.sort();
        vec![problem("SAMPLE-07", names.join(", "))]
    }

    /// Hands each record to `sink` as the backup holds it (validated data only; D154 a). A record
    /// that does not read is `BackupDamaged`, never skipped (D152).
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        let records = data
            .get("records")
            .and_then(Value::as_array)
            .ok_or(Error::BackupDamaged)?;
        for record in records {
            sink.restore(restored_record(record).ok_or(Error::BackupDamaged)?)?;
        }
        Ok(())
    }
}

/// The members an exported sample record holds; any other is unknown to this version (SAMPLE-07).
const SAMPLE_MEMBERS: [&str; 6] = [
    "id",
    "address",
    "provenance",
    "created_at",
    "updated_at",
    "text",
];

/// One member of an exported sample record, when it is text.
fn field<'a>(record: &'a Value, name: &str) -> Option<&'a str> {
    record.get(name).and_then(Value::as_str)
}

/// One exported sample record as the backup holds it; `None` when any field does not read.
fn restored_record(record: &Value) -> Option<RestoredRecord> {
    let time = |name| field(record, name).and_then(|t| parse_rfc3339(t).ok());
    Some(RestoredRecord {
        id: field(record, "id")?.parse().ok()?,
        address: Address::parse(field(record, "address")?).ok()?,
        provenance: Provenance::from_stored(field(record, "provenance")?)?,
        created_at: time("created_at")?,
        updated_at: time("updated_at")?,
        content: field(record, "text")?.as_bytes().to_vec(),
    })
}

fn problem(rule_id: &str, location: String) -> Problem {
    Problem {
        rule_id: rule_id.to_string(),
        location,
    }
}
