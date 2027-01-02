//! Per-record keys, record content encryption and the record store (spec 002 T061 and T062;
//! FR-006, FR-009, FR-015, PLAN-15). data-model.md `records` and `record_keys`.
//!
//! Every record has its own random 256-bit key. The key is wrapped with XChaCha20-Poly1305 under
//! the record-wrapping subkey (`DataKey::record_wrap_subkey`), with associated data that binds it
//! to the record id, so a wrapped key cannot be moved to another record (D44). The record's
//! content is sealed with XChaCha20-Poly1305 under the record key, with associated data that binds
//! the record id and the address as written, so ciphertext cannot be moved to another record or
//! another address (D44, D45). Each seal draws a fresh random 24-byte nonce. Anything that does
//! not open is `Unreadable { id }`.
//!
//! `Records` is the record store (T062): save, update, read, list and delete, each write one
//! transaction holding the record row, its `record_keys` row and its log entries (FR-015,
//! PLAN-18). An update keeps the record's key, so purpose values stay stable for the record
//! (FR-012, T066), and seals the new content with a fresh nonce. Delete destroys the key and the
//! record in `shred.rs` (T069) and logs only the date. `Records` is also the key custody (T068):
//! purpose values and destroying a record's key. After a full delete nothing is kept about the
//! record, so every call for its id is `NotFound`; `RecordKeyDestroyed` is only for a record whose
//! key alone was destroyed (D55-A). The batch (`apply`, wave 4d2) runs the same `save_in`,
//! `update_in` and `delete_in` as the single calls, in order, inside one transaction; the first
//! failure rolls everything back and is reported with its position (FOUND-09, FR-058, D61-A).
//! Nothing here logs; the change log carries the record's alias, never its id or content (FR-048).

use crate::damaged::WorkingCopy;
use crate::diagnostic::DiagnosticLog;
use crate::keys::{self, Subkey};
use crate::lock::StoreLock;
use crate::log_store::{self, NewEntry, Reading, store_failed};
use crate::old_log;
pub use crate::old_log::WrittenHistory;
use crate::shred;
use crate::snapshot::{Fixed, StoreSnapshot};
use crate::sql;
use crate::store::FORMAT_VERSION_WITH_OLD_LOG;
use crate::store::{DbKey, Store};
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use meep_core::address::Address;
use meep_core::alias::Alias;
use meep_core::change_log::{HistoryHead, Registry};
use meep_core::clock::{Clock, parse_rfc3339, to_rfc3339};
use meep_core::detail::{DetailKey, DetailValue, NoticeMark};
use meep_core::envelope::AUTHORITY;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{RestoreSink, RestoredRecord};
use meep_core::ids::{AccountId, RecordId};
use meep_core::log::{self, DiagnosticCode};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{
    Actor, ApplyError, BackupLedger, Change, ChangeLog, Envelope, Event, EventKind, FoundationLog,
    KeyCustody, LogEntryView, Outcome, Provenance, Record, RecordStore,
};
use meep_core::restore::{LiveStore, OldHistorySink, RestoredFrom};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use subtle::ConstantTimeEq;
use time::{Duration, OffsetDateTime, Time, UtcOffset};
use zeroize::{ZeroizeOnDrop, Zeroizing};

/// The start of a wrapped record key's associated data; the 16 raw bytes of the record id follow
/// (D44).
pub const RECORD_KEY_AAD_LABEL: &[u8] = b"meep/record-key/v1";
/// The start of the content's associated data; the 16 raw bytes of the record id and then the
/// address as written follow (D44, D45).
pub const CONTENT_AAD_LABEL: &[u8] = b"meep/record-content/v1";
/// Bytes of an XChaCha20-Poly1305 nonce.
pub const NONCE_LEN: usize = 24;
/// Bytes of an XChaCha20-Poly1305 tag.
pub const TAG_LEN: usize = 16;
/// Bytes of a wrapped record key: the 32-byte ciphertext, then the 16-byte tag.
pub const WRAPPED_KEY_LEN: usize = 48;

/// A record's own 256-bit key (FR-009). Wiped when dropped; it cannot be copied, cloned, printed
/// or serialized, and its `Debug` output never shows the bytes.
pub struct RecordKey(Zeroizing<[u8; 32]>);

impl RecordKey {
    /// A new random key from the operating system-seeded secure generator.
    pub fn generate() -> RecordKey {
        RecordKey(Zeroizing::new(rand::random()))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> RecordKey {
        RecordKey(Zeroizing::new(bytes))
    }

    /// Constant-time comparison, so tests can compare keys without exposing their bytes.
    pub fn ct_eq(&self, other: &RecordKey) -> bool {
        self.0.as_slice().ct_eq(other.0.as_slice()).into()
    }

    /// The raw bytes, for the crate's own derivation only (purpose values, T068).
    pub(crate) fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

impl ZeroizeOnDrop for RecordKey {}

impl fmt::Debug for RecordKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecordKey(<redacted>)")
    }
}

/// A record key as `record_keys` keeps it: `wrapped_key` and `wrap_nonce`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedRecordKey {
    pub wrapped_key: [u8; WRAPPED_KEY_LEN],
    pub wrap_nonce: [u8; NONCE_LEN],
}

/// Record content as `records` keeps it: `content_ct` (ciphertext, then the 16-byte tag) and
/// `content_nonce`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedContent {
    pub content_ct: Vec<u8>,
    pub content_nonce: [u8; NONCE_LEN],
}

/// Wrap `key` for record `id` under the record-wrapping subkey, with a fresh nonce.
pub fn wrap_key(
    wrap_subkey: &Subkey,
    id: &RecordId,
    key: &RecordKey,
) -> Result<WrappedRecordKey, Error> {
    let cipher =
        XChaCha20Poly1305::new_from_slice(wrap_subkey.expose()).map_err(|_| sealing_failed())?;
    let nonce: [u8; NONCE_LEN] = rand::random();
    let mut buffer = Zeroizing::new(*key.0);
    let tag = cipher
        .encrypt_inout_detached(
            &XNonce::from(nonce),
            &key_aad(id),
            buffer.as_mut_slice().into(),
        )
        .map_err(|_| sealing_failed())?;
    let mut wrapped = [0u8; WRAPPED_KEY_LEN];
    for (out, byte) in wrapped.iter_mut().zip(buffer.iter().chain(tag.iter())) {
        *out = *byte;
    }
    Ok(WrappedRecordKey {
        wrapped_key: wrapped,
        wrap_nonce: nonce,
    })
}

/// Unwrap record `id`'s key. A wrong subkey, another record's id or a changed byte is
/// `Unreadable { id }`.
pub fn unwrap_key(
    wrap_subkey: &Subkey,
    id: &RecordId,
    wrapped: &WrappedRecordKey,
) -> Result<RecordKey, Error> {
    let cipher =
        XChaCha20Poly1305::new_from_slice(wrap_subkey.expose()).map_err(|_| unreadable(id))?;
    let (ciphertext, tag_bytes) = wrapped.wrapped_key.split_at(32);
    let mut buffer = Zeroizing::new([0u8; 32]);
    for (out, byte) in buffer.iter_mut().zip(ciphertext) {
        *out = *byte;
    }
    let tag = Tag::try_from(tag_bytes).map_err(|_| unreadable(id))?;
    cipher
        .decrypt_inout_detached(
            &XNonce::from(wrapped.wrap_nonce),
            &key_aad(id),
            buffer.as_mut_slice().into(),
            &tag,
        )
        .map_err(|_| unreadable(id))?;
    Ok(RecordKey(buffer))
}

/// Seal `content` for record `id` at `address` under the record's key, with a fresh nonce.
pub fn seal_content(
    key: &RecordKey,
    id: &RecordId,
    address: &Address,
    content: &[u8],
) -> Result<SealedContent, Error> {
    let cipher =
        XChaCha20Poly1305::new_from_slice(key.0.as_slice()).map_err(|_| sealing_failed())?;
    let nonce: [u8; NONCE_LEN] = rand::random();
    let mut buffer = content.to_vec();
    let tag = cipher
        .encrypt_inout_detached(
            &XNonce::from(nonce),
            &content_aad(id, address),
            buffer.as_mut_slice().into(),
        )
        .map_err(|_| sealing_failed())?;
    buffer.extend_from_slice(&tag);
    Ok(SealedContent {
        content_ct: buffer,
        content_nonce: nonce,
    })
}

/// Open record `id`'s content at `address`. A wrong key, another id or address, or a changed
/// byte is `Unreadable { id }`.
pub fn open_content(
    key: &RecordKey,
    id: &RecordId,
    address: &Address,
    sealed: &SealedContent,
) -> Result<Vec<u8>, Error> {
    let cipher = XChaCha20Poly1305::new_from_slice(key.0.as_slice()).map_err(|_| unreadable(id))?;
    let body_len = sealed
        .content_ct
        .len()
        .checked_sub(TAG_LEN)
        .ok_or_else(|| unreadable(id))?;
    let (ciphertext, tag_bytes) = sealed.content_ct.split_at(body_len);
    let tag = Tag::try_from(tag_bytes).map_err(|_| unreadable(id))?;
    let mut buffer = ciphertext.to_vec();
    cipher
        .decrypt_inout_detached(
            &XNonce::from(sealed.content_nonce),
            &content_aad(id, address),
            buffer.as_mut_slice().into(),
            &tag,
        )
        .map_err(|_| unreadable(id))?;
    Ok(buffer)
}

/// `meep/record-key/v1`, then the 16 raw bytes of the record id (D44).
fn key_aad(id: &RecordId) -> Vec<u8> {
    let mut aad = Vec::with_capacity(RECORD_KEY_AAD_LABEL.len() + 16);
    aad.extend_from_slice(RECORD_KEY_AAD_LABEL);
    aad.extend_from_slice(id.as_uuid().as_bytes());
    aad
}

/// `meep/record-content/v1`, the 16 raw bytes of the record id, then the address as written
/// (D44, D45). The address is last, so the layout needs no length prefix.
fn content_aad(id: &RecordId, address: &Address) -> Vec<u8> {
    let text = address.as_str().as_bytes();
    let mut aad = Vec::with_capacity(CONTENT_AAD_LABEL.len() + 16 + text.len());
    aad.extend_from_slice(CONTENT_AAD_LABEL);
    aad.extend_from_slice(id.as_uuid().as_bytes());
    aad.extend_from_slice(text);
    aad
}

fn sealing_failed() -> Error {
    Error::StoreFailed { cause: Cause::None }
}

fn unreadable(id: &RecordId) -> Error {
    Error::Unreadable { id: *id }
}

/// The `records` and `record_keys` tables (data-model.md). Provenance and authority are checked
/// when a row is read, not by the table, so a damaged row is reported, not hidden (D51-C).
const CREATE_RECORDS: &str = "CREATE TABLE records (
    id TEXT PRIMARY KEY,
    alias TEXT NOT NULL UNIQUE,
    address TEXT NOT NULL,
    provenance TEXT NOT NULL,
    authority TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    content_ct BLOB NOT NULL,
    content_nonce BLOB NOT NULL
) STRICT;
CREATE TABLE record_keys (
    record_id TEXT PRIMARY KEY REFERENCES records (id),
    wrapped_key BLOB NOT NULL,
    wrap_nonce BLOB NOT NULL
) STRICT;";

const INSERT_RECORD: &str = "INSERT INTO records
    (id, alias, address, provenance, authority, created_at, updated_at, content_ct, content_nonce)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";

const INSERT_KEY: &str =
    "INSERT INTO record_keys (record_id, wrapped_key, wrap_nonce) VALUES (?1, ?2, ?3)";

/// An alias is taken while a live record has it or any log entry ever named it (D43-A).
const ALIAS_TAKEN: &str = "SELECT EXISTS (SELECT 1 FROM records WHERE alias = ?1)
    OR EXISTS (SELECT 1 FROM change_log WHERE record_alias = ?1)";

const SELECT_RECORD: &str = "SELECT r.alias, r.address, r.provenance, r.authority, r.created_at,
    r.updated_at, r.content_ct, r.content_nonce, k.wrapped_key, k.wrap_nonce
    FROM records r LEFT JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1";

/// Every row's envelope columns, and whether it has its `record_keys` row. A row without one (how
/// `shred::destroy_key` leaves a record whose key alone was destroyed) cannot be decrypted, so
/// `list_in` counts it as left out: damage, never a silent skip (owner decision D152 B).
const SELECT_ENVELOPES: &str = "SELECT id, address, provenance, authority, created_at, updated_at,
    EXISTS (SELECT 1 FROM record_keys k WHERE k.record_id = records.id) FROM records";

const UPDATE_CONTENT: &str =
    "UPDATE records SET content_ct = ?2, content_nonce = ?3, updated_at = ?4 WHERE id = ?1";

const SELECT_ALIAS: &str = "SELECT alias FROM records WHERE id = ?1";

const SELECT_DELETING: &str = "SELECT alias, address, provenance, authority, created_at, updated_at FROM records WHERE id = ?1";

const SELECT_KEY: &str = "SELECT k.wrapped_key, k.wrap_nonce
    FROM records r LEFT JOIN record_keys k ON k.record_id = r.id WHERE r.id = ?1";

/// Whether a record row with this id exists (a restore gives each id once, D154 a).
const RECORD_EXISTS: &str = "SELECT EXISTS (SELECT 1 FROM records WHERE id = ?1)";

/// Whether the store holds any record row (a restore writes only into a new store).
const ANY_RECORD: &str = "SELECT EXISTS (SELECT 1 FROM records)";

/// How many aliases are drawn before a save gives up (D43-A). With 25^8 aliases a second draw is
/// already rare; reaching the cap means something is wrong, and the save fails rather than reuse.
const ALIAS_DRAWS: usize = 16;

/// Create the `records` and `record_keys` tables inside `tx`, with the store (D53-A).
pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
    sql::execute_batch(tx, CREATE_RECORDS).map_err(|e| store_failed(&e))
}

/// Whether the store takes writes. A read-only store refuses every write with `StoreReadOnly`
/// (FR-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadWrite,
    ReadOnly,
}

/// The record store (T062): `RecordStore` over the open store, with the record-wrapping subkey,
/// the store's one account ID (FR-007) and the kind and address registry (D47-A). The connection
/// is behind a mutex because a transaction needs it mutably and the ports take `&self`.
pub struct Records {
    store: Mutex<Store>,
    wrap_subkey: Subkey,
    account_id: AccountId,
    clock: Arc<dyn Clock>,
    registry: Mutex<Registry>,
    access: Access,
    checkpoint_owed: AtomicBool,
    snapshot_source: Option<SnapshotSource>,
    /// The start-up check found this store damaged, so it is open read-only (`startup::Health`).
    failed_check: bool,
    /// Closed before the lock is released (fields drop in order).
    session: Session,
    _lock: Option<StoreLock>,
}

/// What this record store counts while it is open, and the log that is told as it closes (T133). One
/// entry for each count that is not zero: a list of a damaged store may be asked for many times.
struct Session {
    left_out: AtomicU64,
    /// Single reads that found something unreadable. Not in `left_out`, which is what lists left out.
    unread: AtomicU64,
    /// What history read so far says about a newer Meep (T155); reported once, as the store closes.
    newer: Newer,
    /// Reads that failed otherwise, each told as it first happened.
    failed_reads: FailedReads,
    checkpoints_failed: AtomicU64,
    /// The private copy a damaged store is read from (T104). It goes as the session ends: after the store's
    /// connection is closed and before the lock is released.
    work_copy: Option<Box<WorkingCopy>>,
    diagnostics: DiagnosticLog,
}

/// The most unregistered kind names remembered. More than that is taken as a newer Meep's.
const MOST_UNREGISTERED_KINDS: usize = 16;

/// Whether history read so far was written by a newer Meep (T155). A detail key or value code this
/// version does not know is newer at once. A kind that is not registered is not judged at the read:
/// a feature registers its kinds after the store opens, so the name is remembered, and it counts
/// only while it is still unregistered when the question is asked or the store closes. A kind a
/// later Meep retires must stay registered, or its old entries would read as newer.
#[derive(Default)]
struct Newer {
    unknown_code: AtomicBool,
    unregistered: Mutex<BTreeSet<String>>,
}

impl Newer {
    fn unknown_code(&self) {
        self.unknown_code.store(true, Ordering::Relaxed);
    }

    /// Remember a kind name that was read and is not registered yet. Past the most names, the history
    /// is taken as newer, since no feature has that many kinds to register late.
    fn unregistered(&self, name: &str) {
        let Ok(mut names) = self.unregistered.lock() else {
            return;
        };
        if names.contains(name) {
            return;
        }
        if names.len() < MOST_UNREGISTERED_KINDS {
            names.insert(name.to_owned());
        } else {
            self.unknown_code();
        }
    }

    /// Forget the names that `is_registered` says a feature has registered since.
    fn registered(&self, is_registered: impl Fn(&str) -> bool) {
        if let Ok(mut names) = self.unregistered.lock() {
            names.retain(|name| !is_registered(name));
        }
    }

    /// Whether any of it is newer: an unknown code, or a remembered name that `registered` does not know.
    /// Asked again here on purpose: a kind registered between `read_log`'s look and its `unregistered` is remembered
    /// after `registered` ran.
    fn seen(&self, registered: impl Fn(&str) -> bool) -> bool {
        self.unknown_code.load(Ordering::Relaxed)
            || self
                .unregistered
                .lock()
                .is_ok_and(|names| names.iter().any(|name| !registered(name)))
    }
}

/// Reads that failed for a reason other than what was asked for not reading, such as a History table that is
/// gone. A page asks again at every view, and a line each time would push the log's other entries out: the
/// first is a line at once, and the later ones with the same code and cause are counted until the store closes.
#[derive(Default)]
struct FailedReads(Mutex<Vec<(DiagnosticCode, Cause, u64)>>);

impl FailedReads {
    /// Whether `error` is the first of its kind. A later one is counted.
    fn is_first(&self, error: &Error) -> bool {
        // ERR-01: a poisoned lock is not entered; the failure then has its own line.
        let Ok(mut met) = self.0.lock() else {
            return true;
        };
        let (code, cause) = (DiagnosticCode::from(error), error.cause());
        for (known_code, known_cause, again) in met.iter_mut() {
            if (*known_code, *known_cause) == (code, cause) {
                *again = again.saturating_add(1);
                return false;
            }
        }
        met.push((code, cause, 0));
        true
    }

    /// Each code with how often it happened again, and its count starts anew.
    fn take_repeats(&self) -> Vec<(DiagnosticCode, u64)> {
        let Ok(mut met) = self.0.lock() else {
            return Vec::new();
        };
        met.drain(..)
            .map(|(code, _, again)| (code, again))
            .collect()
    }
}

impl Session {
    /// Remove the private copy, if the store was read from one. FR-029, FR-045: a copy that stays, or an original
    /// that changed meanwhile, is never silent, so the caller logs the error or passes it to one who does.
    fn close_copy(&mut self) -> Result<(), Error> {
        self.work_copy.take().map_or(Ok(()), |copy| copy.close())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Nobody is left to take the error.
        if let Err(error) = self.close_copy() {
            log::write_failure(|entry| self.diagnostics.append(entry), &error);
        }
        let counted = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let unread = counted(&self.left_out).saturating_add(counted(&self.unread));
        let counts = [
            (DiagnosticCode::ROWS_LEFT_OUT, unread),
            (
                DiagnosticCode::CHECKPOINTS_FAILED,
                counted(&self.checkpoints_failed),
            ),
        ];
        for (code, count) in counts.into_iter().chain(self.failed_reads.take_repeats()) {
            if count > 0 {
                log::write_count(|entry| self.diagnostics.append(entry), code, count);
            }
        }
        // The names still remembered are the ones no feature registered: registering forgets one.
        if self.newer.seen(|_| false) {
            log::write_code(
                |entry| self.diagnostics.append(entry),
                DiagnosticCode::HISTORY_NEWER,
            );
        }
    }
}

/// What `Records::snapshot` needs to open its own read-only connection: the store folder and the
/// database key (WDP-7b, 7b2a addendum). The key is already in the process for the session.
struct SnapshotSource {
    dir: PathBuf,
    key: DbKey,
}

impl Records {
    /// The record store over `store`, whose records are wrapped under `wrap_subkey`.
    pub fn new(
        store: Store,
        wrap_subkey: Subkey,
        clock: Arc<dyn Clock>,
        access: Access,
    ) -> Result<Records, Error> {
        Records::with_lock(store, wrap_subkey, clock, access, None)
    }

    /// As `new`, keeping the one-running-copy lock for as long as the record store lives (FR-024).
    pub(crate) fn with_lock(
        store: Store,
        wrap_subkey: Subkey,
        clock: Arc<dyn Clock>,
        access: Access,
        lock: Option<StoreLock>,
    ) -> Result<Records, Error> {
        let account_id = store.header()?.account_id;
        let diagnostics = DiagnosticLog::not_kept();
        let records = Records {
            store: Mutex::new(store),
            wrap_subkey,
            account_id,
            clock,
            registry: Mutex::new(Registry::new()),
            access,
            // A store opened again may hold a log whose delete was never folded in (a crash after
            // the commit, or a close while another connection held the log), so a writable store
            // owes a checkpoint (D56-A) and tries it as it opens, without waiting (D71-A, FR-041).
            checkpoint_owed: AtomicBool::new(access == Access::ReadWrite),
            snapshot_source: None,
            failed_check: false,
            session: Session {
                left_out: AtomicU64::new(0),
                unread: AtomicU64::new(0),
                newer: Newer::default(),
                failed_reads: FailedReads::default(),
                checkpoints_failed: AtomicU64::new(0),
                work_copy: None,
                diagnostics,
            },
            _lock: lock,
        };
        records.settle(records.store()?.conn_mut());
        Ok(records)
    }

    /// The same record store, able to take snapshots of the store in `dir` opened with `key`
    /// (T092). Start-up gives every record store this; one made without it refuses `snapshot`.
    pub fn with_snapshot_source(mut self, dir: &Path, key: DbKey) -> Records {
        self.snapshot_source = Some(SnapshotSource {
            dir: dir.to_path_buf(),
            key,
        });
        self
    }

    /// One consistent, read-only view of the store at one moment (T092; FR-041, FOUND-10; WDP-7b
    /// 7b2a, revision 1). Its own read-only connection is opened first, with no lock held, so
    /// the key setup and proof reads never hold up a save (item 1). Then, under the write mutex,
    /// the read transaction begins, the log head is its first read, which pins the transaction's
    /// view under WAL (item 2), and the clock gives `as_of`; no commit falls between them. Every
    /// later read uses that connection and that transaction until the snapshot is dropped. The
    /// account ID is the record store's own, fixed for the store (item 12). `left_out` is counted
    /// once, here, over every row (item 6). A record store made without a snapshot source refuses
    /// with `StoreFailed`.
    pub fn snapshot(&self) -> Result<StoreSnapshot<'_>, Error> {
        self.noted(self.take_snapshot())
    }

    fn take_snapshot(&self) -> Result<StoreSnapshot<'_>, Error> {
        let source = self
            .snapshot_source
            .as_ref()
            .ok_or(Error::StoreFailed { cause: Cause::None })?;
        // A damaged store that has a private copy is read from it only, never again from the original (FR-045).
        let copy = self.session.work_copy.as_ref();
        let folder = copy.map_or(source.dir.as_path(), |copy| copy.path());
        let store = Store::open_read_only(folder, &source.key)?;
        // If `BEGIN` or the head read fails, `store` is dropped here and its connection closes,
        // ending any read transaction; `snapshot_closed` does not run. That is harmless: a
        // checkpoint owed meanwhile is retried by the next write (D56-A). (Revision 1 review, N3.)
        let (head, as_of) = {
            let _writes = self.store()?;
            sql::execute_batch(store.conn(), "BEGIN").map_err(|e| store_failed(&e))?;
            (log_store::head(store.conn())?, self.now())
        };
        // One classification (D147; EXE root-cause review on #134): every row is either listed or
        // left out. A keyless row is left out as damage (D152 B), so no record is ever called
        // "key destroyed" and skipped: `key_destroyed` stays empty until the port goes (D152 C).
        let left_out = AtomicU64::new(0);
        let _listed = list_in(self.account_id, store.conn(), None, &left_out);
        let key_destroyed = Vec::new();
        Ok(StoreSnapshot::new(
            self,
            &self.wrap_subkey,
            self.account_id,
            store,
            Fixed {
                as_of,
                head,
                left_out: left_out.into_inner(),
                key_destroyed,
            },
        ))
    }

    /// `read` over this store as a restore reads it: one snapshot, or, when damage keeps one from being
    /// taken, the account its header named when it was opened (owner decisions D197, D167 C1 b). The
    /// preview's caller and prepare both read the live store through here, so they cannot disagree.
    pub fn read_live<T>(&self, read: impl FnOnce(LiveStore<'_>) -> T) -> T {
        // Not `snapshot`: that none can be taken is an answer here, not a failed action.
        match self.take_snapshot() {
            Ok(snapshot) => read(LiveStore::Read(&snapshot)),
            Err(_) => read(LiveStore::Unreadable {
                account: Some(self.account_id),
            }),
        }
    }

    /// A restore's one write (spec 002 T097; owner decision D154 a; directive 7c2b P5): in ONE
    /// transaction, `fill` hands every record to a `RestoreSink` that writes it as the backup holds
    /// it (its id, address, provenance and both times kept, its content sealed under a fresh record
    /// key, with no log entry of its own), then `restored_from_backup` is appended with the date and the
    /// number of records written. A
    /// record id given twice is `BackupDamaged`, and an address no feature registered is refused as
    /// a save refuses it (FOUND-13). Any error from `fill` or the writes rolls all of it back, so a
    /// failed import keeps nothing (DL34). Only a store that holds no record takes it: the staged
    /// store a restore has just made.
    pub fn restore_records<T>(
        &self,
        fill: impl FnOnce(&dyn RestoreSink) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.restore_with(RestoredFrom::OwnerBackup, |records, _| fill(records))
            .map(|(done, _)| done)
    }

    /// `restore_records` for any backup: its old, unverified history is kept in the same transaction (T105,
    /// FR-031), in a store that `Store::create_for_restore` made for the same `from`. The log entry has the kind
    /// of `from`, and with old history also the number of its imports (owner, 2026-12-31). What was written of the
    /// old history is for `compare_old_history`.
    pub fn restore_backup(
        &self,
        from: RestoredFrom,
        fill: impl FnOnce(&dyn RestoreSink, &dyn OldHistorySink) -> Result<(), Error>,
    ) -> Result<Option<WrittenHistory>, Error> {
        self.restore_with(from, fill).map(|((), written)| written)
    }

    /// Build criterion R7 for the old history: the store holds exactly what `written` says, row by row; anything
    /// else is `RestoreMismatch`, counted as one.
    pub fn compare_old_history(&self, written: &WrittenHistory) -> Result<(), Error> {
        if written.is_in(self.store()?.conn())? {
            Ok(())
        } else {
            Err(Error::RestoreMismatch { count: 1 })
        }
    }

    /// The one transaction of both: `fill`, then the log entry.
    fn restore_with<T>(
        &self,
        from: RestoredFrom,
        fill: impl FnOnce(&dyn RestoreSink, &dyn OldHistorySink) -> Result<T, Error>,
    ) -> Result<(T, Option<WrittenHistory>), Error> {
        self.writable()?;
        let keeps_old_history =
            self.store()?.header()?.format_version >= FORMAT_VERSION_WITH_OLD_LOG;
        if keeps_old_history != from.brings_old_history() {
            return Err(Error::StoreFailed { cause: Cause::None });
        }
        let kind = EventKind::new(match from {
            RestoredFrom::RescueBackup => "restored_from_rescue_backup",
            RestoredFrom::OwnerBackup | RestoredFrom::OwnerBackupWithOldHistory => {
                "restored_from_backup"
            }
        });
        let now = self.now();
        // The number of rows written, so the missing-records rule can tell a restored row later removed outside
        // Meep (restored records have no entry of their own); and the number of imports, so a lost one is told.
        let details = |records: u32, imports: Option<u32>| {
            let mut details = vec![
                DetailValue::Date(now.date()),
                DetailValue::RecordCount(records),
            ];
            details.extend(imports.map(DetailValue::ImportCount));
            details
        };
        self.registry()?
            .check_details(&kind, &details(0, keeps_old_history.then_some(0)))?;
        self.transact(false, |tx| {
            let any: bool =
                sql::query_row(tx, ANY_RECORD, [], |r| r.get(0)).map_err(|e| store_failed(&e))?;
            if any {
                return Err(Error::StoreExists);
            }
            let sink = RestoringSink {
                tx,
                records: self,
                restored: Cell::new(0),
            };
            let old_history = old_log::write::Writer::begin(tx, now, keeps_old_history)?;
            let done = fill(&sink, &old_history)?;
            let written = old_history.finish()?;
            let imports = written.as_ref().map(WrittenHistory::imports);
            log_store::append(
                tx,
                NewEntry {
                    ts: now,
                    record_alias: None,
                    actor: Actor::Owner,
                    outcome: Outcome::Ok,
                    kind,
                    details: details(sink.restored.get(), imports),
                },
            )?;
            Ok((done, written))
        })
    }

    /// The same record store, keeping its diagnostics in `diagnostics` (T133).
    pub(crate) fn with_diagnostics(mut self, diagnostics: DiagnosticLog) -> Records {
        self.session.diagnostics = diagnostics;
        self
    }

    /// The Diagnostic log of this store, the sink for `meep_core::log::write` (T133). It keeps
    /// nothing for a store that start-up did not give out.
    pub fn diagnostics(&self) -> &DiagnosticLog {
        &self.session.diagnostics
    }

    /// The same record store, holding the one-running-copy lock and, for a damaged store, the private copy it
    /// is read from (T104).
    pub(crate) fn holding(mut self, work_copy: Option<WorkingCopy>, lock: StoreLock) -> Records {
        self.session.work_copy = work_copy.map(Box::new);
        self._lock = Some(lock);
        self
    }

    /// `done`, after the one line of a failed action is written (LOG-01; contracts/logging.md, "Failed
    /// actions"). Called with the store's own lock released, so a slow log holds no save up.
    fn noted<T>(&self, done: Result<T, Error>) -> Result<T, Error> {
        done.inspect_err(|error| self.note_failure(error))
    }

    fn note_failure(&self, error: &Error) {
        log::write_failure(|entry| self.session.diagnostics.append(entry), error);
    }

    /// As `noted`, for something read. A page may ask for the same damaged thing again and again, so what
    /// does not read is counted and told as the store closes, and any other failure is a line the first time and
    /// counted after that. A record that is not there is an answer.
    fn noted_read<T>(&self, done: Result<T, Error>) -> Result<T, Error> {
        done.inspect_err(|error| match error {
            Error::NotFound => {}
            Error::Unreadable { .. } | Error::RecordKeyDestroyed | Error::ChainBroken { .. } => {
                self.session.unread.fetch_add(1, Ordering::Relaxed);
            }
            other => {
                if self.session.failed_reads.is_first(other) {
                    self.note_failure(other);
                }
            }
        })
    }

    /// The same record store, marked as one whose start-up check failed, when it did.
    pub(crate) fn with_failed_check(self, failed_check: bool) -> Records {
        Records {
            failed_check,
            ..self
        }
    }

    /// Whether the start-up check found this store damaged. A restore then keeps its pending log with
    /// its other files (owner decision D197).
    pub(crate) fn failed_check(&self) -> bool {
        self.failed_check
    }

    /// The store's id (its header).
    pub(crate) fn store_id(&self) -> Result<meep_core::ids::StoreId, Error> {
        Ok(self.store()?.header()?.store_id)
    }

    /// The addresses and kinds registered on this record store, so a restore's staged store
    /// refuses exactly what this one refuses (FOUND-13).
    pub(crate) fn registry_copy(&self) -> Result<Registry, Error> {
        Ok(self.registry()?.clone())
    }

    /// The same record store with `registry` in place of its own.
    pub(crate) fn with_registry(self, registry: Registry) -> Records {
        let known: BTreeSet<String> = registry.kinds().map(|(name, _)| name.to_owned()).collect();
        self.session.newer.registered(|name| known.contains(name));
        Records {
            registry: Mutex::new(registry),
            ..self
        }
    }

    /// The store folder, when the record store takes snapshots.
    pub(crate) fn dir(&self) -> Option<&Path> {
        self.snapshot_source
            .as_ref()
            .map(|source| source.dir.as_path())
    }

    /// The one-running-copy lock this record store holds, lent to a step that must happen under it, such
    /// as writing the launch file. `None` for a record store that start-up did not give out.
    pub fn store_lock(&self) -> Option<&StoreLock> {
        self._lock.as_ref()
    }

    /// Close the store and keep its lock, so that a last step can still happen under it (SEC-08, "The
    /// order at the end"). The caller releases the store by dropping the lock.
    pub fn close(mut self) -> Option<StoreLock> {
        let lock = self._lock.take();
        drop(self);
        lock.inspect(StoreLock::store_closed)
    }

    /// The one-running-copy lock, taken out for a restore, which keeps it past this record store.
    pub(crate) fn take_lock(&mut self) -> Option<StoreLock> {
        self._lock.take().inspect(StoreLock::store_closed)
    }

    /// The open store, for a restore's P2 (WDP-7c V6), to be checkpointed and closed. A damaged one is
    /// closed with `close_damaged`.
    pub(crate) fn into_store(self) -> Store {
        // ERR-01: a poisoned mutex still holds the store; the restore only closes it.
        self.store
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Close a damaged store: its connection, then the private copy it was read from (T104). An error when the
    /// copy could not be removed, or the originals are not what they were; the restore that closes the store logs
    /// it as its reason (contracts/logging.md, "Failed actions").
    pub(crate) fn close_damaged(self) -> Result<(), Error> {
        let Records {
            store, mut session, ..
        } = self;
        drop(store);
        session.close_copy()
    }

    /// A snapshot has closed: retry an owed checkpoint once, without waiting, as before each write
    /// (D56-A, D101-A), so a record deleted while the snapshot held the log open is folded in now.
    pub(crate) fn snapshot_closed(&self) {
        if let Ok(store) = self.store() {
            self.settle(store.conn());
        }
    }

    /// Declare an address a feature owns (FOUND-13).
    pub fn register_address(&self, address: Address) -> Result<(), Error> {
        self.registry()?.register_address(&address)
    }

    /// Declare an event kind and the only detail keys it may carry (FR-014).
    pub fn register_kind(&self, kind: EventKind, allowed: &[DetailKey]) -> Result<(), Error> {
        self.registry()?.register_kind(&kind, allowed)?;
        self.session.newer.registered(|name| name == kind.as_str());
        Ok(())
    }

    /// How many times `list` or `read_log` has left something out since this record store was
    /// made: one for each stored row it could not read as an envelope or a log entry, and one for
    /// each list or log read whose query failed (D51-C, D54-A). A count only, with nothing about
    /// the rows. The Diagnostic log is told as
    /// this record store closes (T133).
    pub fn left_out(&self) -> u64 {
        self.session.left_out.load(Ordering::Relaxed)
    }

    /// The change log's entries whose `seq` lies in `range`, in `seq` order (contracts/ports.md
    /// `read`; T077, D63-A). An entry that cannot be read is left out, and a log that cannot be
    /// queried reads as nothing; each is counted (`left_out`, D51-C, D54-A). An entry left out
    /// here is still checked by `verify`. An entry a newer Meep wrote (a kind this record store has
    /// not registered, or a detail key or value code it does not know, each well formed) is kept
    /// unchanged and is not counted: it is reported once for the record store (`W-HISTORY-NEWER`,
    /// `history_from_newer`, T155). A kind that is not a well-formed name is damage. A kind not registered
    /// yet is remembered, not judged (`Newer`).
    pub fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView> {
        self.read_own_log(range).unwrap_or_else(|_| {
            self.count_left_out();
            Vec::new()
        })
    }

    /// `read_log`, with a log that cannot be queried as the error it is and not counted.
    fn read_own_log(&self, range: Range<u64>) -> Result<Vec<LogEntryView>, Error> {
        let rows = log_store::read_rows(self.store()?.conn_mut(), range)?;
        let entries = rows
            .into_iter()
            .filter_map(|row| match row {
                Reading::Entry(entry) => {
                    if !self.kind_is_registered(entry.kind.as_str()) {
                        self.session.newer.unregistered(entry.kind.as_str());
                    }
                    Some(entry)
                }
                Reading::Newer => {
                    self.session.newer.unknown_code();
                    None
                }
                Reading::Damaged => {
                    self.count_left_out();
                    None
                }
            })
            .collect();
        Ok(entries)
    }

    /// The owner's message when entries written by a newer Meep were read since this record
    /// store was made, else `None`; it names no entry and no count (T155). A kind is judged now, against
    /// what features have registered by now, so a feature that registers late does not make its own
    /// entries newer. Ask after the features have registered their kinds.
    pub fn history_from_newer(&self) -> Option<OwnerMessage> {
        self.session
            .newer
            .seen(|name| self.kind_is_registered(name))
            .then(|| OwnerMessage {
                id: MessageId::HistoryFromNewerVersion,
                args: Vec::new(),
            })
    }

    /// Whether a feature, or the foundation, registered this kind name. A registry that cannot be read
    /// says yes, so a poisoned lock never reports history as newer.
    fn kind_is_registered(&self, name: &str) -> bool {
        match self.registry() {
            Ok(registry) => registry.kinds().any(|(known, _)| known == name),
            Err(_) => true,
        }
    }

    /// Recompute the change log's chain from its genesis entry (contracts/ports.md `verify`; T077,
    /// FR-013): the number of entries checked, or `ChainBroken { first_seq }` at the first
    /// position where it deviates (D66-A, D67-A). Integrity only (T080).
    pub fn verify(&self) -> Result<u64, Error> {
        self.noted_read(
            self.store()
                .and_then(|mut store| log_store::verify_store(store.conn_mut())),
        )
    }

    /// The change log's present head for the History view (FOUND-10, T158): the last entry's `seq` and
    /// the first 12 hex characters of its hash. It only reads, so a view-only store gives it too. The head
    /// is checked as every write checks it (D66-A): one that does not name the last entry is `ChainBroken`,
    /// never shown as the newest. An empty log has lost its whole history, so it is `ChainBroken` at 0, as
    /// `verify` says (D152). A break before the last entry is not seen here: the head then reads as any
    /// other, so the page must show the history warning beside it.
    pub fn history_head(&self) -> Result<HistoryHead, Error> {
        let head = self
            .store()
            .and_then(|store| log_store::head(store.conn()))
            .and_then(|head| head.ok_or(Error::ChainBroken { first_seq: 0 }));
        let head = self.noted_read(head)?;
        Ok(HistoryHead {
            seq: head.seq,
            hash: head.hash.short(),
        })
    }

    fn count_left_out(&self) {
        self.session.left_out.fetch_add(1, Ordering::Relaxed);
    }

    /// How many checkpoints after a delete or a destroyed key could not finish since this record
    /// store was made, retries included (D56-A). A count only. The Diagnostic
    /// log is told as this record store closes (T133).
    pub fn checkpoints_failed(&self) -> u64 {
        self.session.checkpoints_failed.load(Ordering::Relaxed)
    }

    /// Fold and truncate the write-ahead log after a delete. One that cannot finish is owed and
    /// counted, never a failure of the committed change (D56-A). The crash tests stop or fail
    /// here, after the commit (T067).
    fn checkpoint(&self, conn: &Connection) {
        let done = shred::failpoint("delete.checkpoint").is_ok() && shred::checkpoint(conn).is_ok();
        self.owe_checkpoint(!done);
    }

    /// Before each write, retry a checkpoint that is owed (D56-A). When the store closes, SQLite's
    /// own checkpoint folds the log in.
    fn settle(&self, conn: &Connection) {
        if self.checkpoint_owed.load(Ordering::Relaxed) {
            self.owe_checkpoint(shred::checkpoint(conn).is_err());
        }
    }

    fn owe_checkpoint(&self, owed: bool) {
        self.checkpoint_owed.store(owed, Ordering::Relaxed);
        if owed {
            self.session
                .checkpoints_failed
                .fetch_add(1, Ordering::Relaxed);
        }
    }

    /// One write transaction (FR-015): an owed checkpoint is retried first (D56-A), `body` runs
    /// inside the transaction, and it commits only when `body` succeeded; any error rolls all of
    /// it back. When `shreds`, the log is checkpointed after the commit (D56-A).
    fn transact<T>(
        &self,
        shreds: bool,
        body: impl FnOnce(&Transaction<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut store = self.store()?;
        self.settle(store.conn_mut());
        let tx = store
            .conn_mut()
            .transaction()
            .map_err(|e| store_failed(&e))?;
        let done = body(&tx)?;
        tx.commit().map_err(|e| store_failed(&e))?;
        if shreds {
            self.checkpoint(store.conn_mut());
        }
        Ok(done)
    }

    /// One change of a batch, by the same code as its single call (T062, D61-A). A deleted
    /// record is reported by its last envelope; one whose stored envelope does not read is
    /// `Unreadable { id }` in a batch (D62).
    fn change_in(
        &self,
        tx: &Transaction<'_>,
        now: OffsetDateTime,
        change: Change,
    ) -> Result<Envelope, Error> {
        match change {
            Change::Save {
                address,
                content,
                provenance,
                events,
            } => self.save_in(tx, now, &address, content, provenance, events),
            Change::Update {
                id,
                expected_updated_at,
                content,
                events,
            } => self.update_in(tx, now, id, expected_updated_at, content, events),
            Change::Delete { id, events } => self
                .delete_in(tx, date_only(now), id, events)?
                .ok_or(Error::Unreadable { id }),
        }
    }

    /// Save a new record inside `tx` at `now`: the address and every event are checked first,
    /// then the record row, its key row, `record_created` and the feature's events are written
    /// (FR-006, FR-008, FR-014, FOUND-08, FOUND-13). The `save.*` failpoints are for the crash
    /// tests (T058).
    fn save_in(
        &self,
        tx: &Transaction<'_>,
        now: OffsetDateTime,
        address: &str,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        let address = Address::parse(address)?;
        {
            let registry = self.registry()?;
            registry.check_address(&address)?;
            registry.check_events(&events)?;
        }
        let id = RecordId::new();
        let key = RecordKey::generate();
        let wrapped = wrap_key(&self.wrap_subkey, &id, &key)?;
        let sealed = seal_content(&key, &id, &address, &content)?;
        let stamp = stamp(now)?;
        let alias = fresh_alias(tx)?;
        sql::execute(
            tx,
            INSERT_RECORD,
            params![
                id.to_string(),
                alias.as_str(),
                address.as_str(),
                provenance.as_str(),
                AUTHORITY,
                stamp,
                stamp,
                sealed.content_ct,
                sealed.content_nonce.as_slice(),
            ],
        )
        .map_err(|e| store_failed(&e))?;
        shred::failpoint("save.after_record")?;
        sql::execute(
            tx,
            INSERT_KEY,
            params![
                id.to_string(),
                wrapped.wrapped_key.as_slice(),
                wrapped.wrap_nonce.as_slice(),
            ],
        )
        .map_err(|e| store_failed(&e))?;
        shred::failpoint("save.after_key")?;
        let created = vec![DetailValue::Address(address.clone())];
        append_entries(tx, now, &alias, "record_created", created, events)?;
        shred::failpoint("save.after_log")?;
        Ok(Envelope {
            id,
            account_id: self.account_id,
            address,
            provenance,
            created_at: now,
            updated_at: now,
        })
    }

    /// Update record `id` inside `tx` at `now`: `NotFound`, then `Stale`, then the stored address
    /// and every event are checked (NAMES-05, FOUND-13 items 4 and 6), then the content and
    /// `record_updated` and the feature's events are written. The `update.*` failpoints are for
    /// the crash tests (T057).
    fn update_in(
        &self,
        tx: &Transaction<'_>,
        now: OffsetDateTime,
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        let stored = self.stored(tx, id)?;
        if stored.envelope.updated_at != expected_updated_at {
            return Err(Error::Stale);
        }
        {
            // The stored address is checked on every update, not only at save, so a store opened
            // again before its feature registered the address writes nothing (FOUND-13 items 4, 6).
            let registry = self.registry()?;
            registry.check_address(&stored.envelope.address)?;
            registry.check_events(&events)?;
        }
        let key = unwrap_key(&self.wrap_subkey, &id, &stored.wrapped)?;
        // Strictly later than before, so a clock that went back never puts it before
        // `created_at`, and two updates in one instant still conflict (D50-A). After the last moment
        // there is none, and only a time from outside Meep is that one.
        let next = stored
            .envelope
            .updated_at
            .checked_add(Duration::nanoseconds(1))
            .ok_or(Error::StoreFailed { cause: Cause::None })?;
        let updated_at = now.max(next);
        let address = stored.envelope.address.clone();
        let sealed = seal_content(&key, &id, &address, &content)?;
        sql::execute(
            tx,
            UPDATE_CONTENT,
            params![
                id.to_string(),
                sealed.content_ct,
                sealed.content_nonce.as_slice(),
                stamp(updated_at)?,
            ],
        )
        .map_err(|e| store_failed(&e))?;
        shred::failpoint("update.after_row")?;
        // The foundation's entry carries the address only (D52-A).
        let updated = vec![DetailValue::Address(address)];
        append_entries(tx, now, &stored.alias, "record_updated", updated, events)?;
        shred::failpoint("update.after_log")?;
        Ok(Envelope {
            updated_at,
            ..stored.envelope
        })
    }

    /// Delete record `id` inside `tx`, logging `date` (T069): `NotFound`, then every event is
    /// checked, then the key and the record are shredded and `record_deleted` and the feature's
    /// events are appended. The stored address is not checked: FOUND-13 item 4 names save and
    /// update, and a record must stay deletable whatever is registered. Returns the record's last
    /// envelope, or `None` when its stored envelope does not read; a single delete still deletes
    /// it (D51-C).
    fn delete_in(
        &self,
        tx: &Transaction<'_>,
        date: OffsetDateTime,
        id: RecordId,
        events: Vec<Event>,
    ) -> Result<Option<Envelope>, Error> {
        let (alias, row) = sql::query_row(tx, SELECT_DELETING, [id.to_string()], |r| {
            Ok((r.get::<_, String>(0)?, EnvelopeRow::read(r)?))
        })
        .optional()
        .map_err(|e| store_failed(&e))?
        .ok_or(Error::NotFound)?;
        let alias = Alias::from_stored(&alias).ok_or(Error::Unreadable { id })?;
        self.registry()?.check_events(&events)?;
        shred::shred(tx, &id)?;
        append_entries(tx, date, &alias, "record_deleted", Vec::new(), events)?;
        shred::failpoint("delete.after_log")?;
        Ok(self.envelope(id, &row))
    }

    fn registry(&self) -> Result<MutexGuard<'_, Registry>, Error> {
        self.registry.lock().map_err(|_| poisoned())
    }

    pub(crate) fn store(&self) -> Result<MutexGuard<'_, Store>, Error> {
        self.store.lock().map_err(|_| poisoned())
    }

    /// Whether this store takes changes. A page asks it before it offers one, so that it offers nothing a store
    /// that can only be read would refuse (spec 010 FR-015, FR-032).
    pub fn takes_changes(&self) -> bool {
        self.access == Access::ReadWrite
    }

    fn writable(&self) -> Result<(), Error> {
        match self.access {
            Access::ReadWrite => Ok(()),
            Access::ReadOnly => Err(Error::StoreReadOnly),
        }
    }

    fn now(&self) -> OffsetDateTime {
        self.clock.now().to_offset(UtcOffset::UTC)
    }

    /// The envelope of a row, or `None` when any field is not what the store writes (D51-C).
    fn envelope(&self, id: RecordId, row: &EnvelopeRow) -> Option<Envelope> {
        envelope_of(self.account_id, id, row)
    }

    /// Record `id`'s alias: `NotFound` when there is no record, `Unreadable { id }` when the stored
    /// alias is not one.
    fn alias(&self, conn: &Connection, id: RecordId) -> Result<Alias, Error> {
        let stored: String = sql::query_row(conn, SELECT_ALIAS, [id.to_string()], |r| r.get(0))
            .optional()
            .map_err(|e| store_failed(&e))?
            .ok_or(Error::NotFound)?;
        Alias::from_stored(&stored).ok_or(Error::Unreadable { id })
    }

    /// Record `id`'s wrapped key: `NotFound` when there is no record, `RecordKeyDestroyed` when the
    /// record is there without its key (D55-A).
    fn wrapped_key(&self, conn: &Connection, id: RecordId) -> Result<WrappedRecordKey, Error> {
        let (key, nonce) = sql::query_row(conn, SELECT_KEY, [id.to_string()], |r| {
            Ok((
                r.get::<_, Option<Vec<u8>>>(0)?,
                r.get::<_, Option<Vec<u8>>>(1)?,
            ))
        })
        .optional()
        .map_err(|e| store_failed(&e))?
        .ok_or(Error::NotFound)?;
        if key.is_none() && nonce.is_none() {
            return Err(Error::RecordKeyDestroyed);
        }
        let unreadable = || Error::Unreadable { id };
        Ok(WrappedRecordKey {
            wrapped_key: fixed(key).ok_or_else(unreadable)?,
            wrap_nonce: fixed(nonce).ok_or_else(unreadable)?,
        })
    }

    /// Record `id`'s row as stored: `NotFound` when there is none, `Unreadable { id }` when it is
    /// not what the store writes.
    fn stored(&self, conn: &Connection, id: RecordId) -> Result<Stored, Error> {
        stored_in(self.account_id, conn, id)
    }
}

/// The staged store's restore sink (D154 a; directive 7c2b P5), inside `restore_records`'
/// transaction. Each record is written as the backup holds it: its id, address, provenance and both
/// times kept, its content sealed under a fresh record key with a fresh alias. No log entry is made per
/// record; the one `restored_from_backup` entry follows them.
struct RestoringSink<'t> {
    tx: &'t Transaction<'t>,
    records: &'t Records,
    /// Rows written so far; the `restored_from_backup` entry stores it.
    restored: Cell<u32>,
}

impl RestoreSink for RestoringSink<'_> {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error> {
        #[cfg(feature = "failpoints")]
        let record = tampered(record);
        // DL34 (i): the staged build failing for a full disk, injected by the crash tests.
        shred::failpoint("restore.staging.write")?;
        self.records.registry()?.check_address(&record.address)?;
        let id = record.id;
        let taken: bool = sql::query_row(self.tx, RECORD_EXISTS, [id.to_string()], |r| r.get(0))
            .map_err(|e| store_failed(&e))?;
        if taken {
            return Err(Error::BackupDamaged);
        }
        let key = RecordKey::generate();
        let wrapped = wrap_key(&self.records.wrap_subkey, &id, &key)?;
        let sealed = seal_content(&key, &id, &record.address, &record.content)?;
        let alias = fresh_alias(self.tx)?;
        sql::execute(
            self.tx,
            INSERT_RECORD,
            params![
                id.to_string(),
                alias.as_str(),
                record.address.as_str(),
                record.provenance.as_str(),
                AUTHORITY,
                stamp(record.created_at)?,
                stamp(record.updated_at)?,
                sealed.content_ct,
                sealed.content_nonce.as_slice(),
            ],
        )
        .map_err(|e| store_failed(&e))?;
        sql::execute(
            self.tx,
            INSERT_KEY,
            params![
                id.to_string(),
                wrapped.wrapped_key.as_slice(),
                wrapped.wrap_nonce.as_slice(),
            ],
        )
        .map_err(|e| store_failed(&e))?;
        let count = self
            .restored
            .get()
            .checked_add(1)
            .ok_or(Error::BackupDamaged)?;
        self.restored.set(count);
        Ok(())
    }
}

/// R7's test-only tamper seam (directive 7c2b-R7 Q2 a): with the failpoint `restore.sink.tamper`
/// armed to fail, the record's `updated_at` is moved by one second, as a sink bug would store it.
/// Compiled only with the test-only `failpoints` feature (FOUND-07).
#[cfg(feature = "failpoints")]
fn tampered(mut record: RestoredRecord) -> RestoredRecord {
    if meep_core::failpoint!("restore.sink.tamper").is_err() {
        record.updated_at += Duration::SECOND;
    }
    record
}

/// The ports' actions, before a failure is logged (`noted`).
impl Records {
    /// `FoundationLog::append`, before its failure is logged.
    fn append_own(
        &self,
        kind: EventKind,
        record: Option<RecordId>,
        details: Vec<DetailValue>,
    ) -> Result<(), Error> {
        self.writable()?;
        self.registry()?.check_details(&kind, &details)?;
        let now = self.now();
        self.transact(false, |tx| {
            let alias = record.map(|id| self.alias(tx, id)).transpose()?;
            let new = NewEntry {
                ts: now,
                record_alias: alias.map(|alias| alias.as_str().to_string()),
                actor: Actor::Owner,
                outcome: Outcome::Ok,
                kind,
                details,
            };
            log_store::append(tx, new).map(|_| ())
        })
    }

    fn save_one(
        &self,
        address: &str,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.writable()?;
        let now = self.now();
        self.transact(false, |tx| {
            self.save_in(tx, now, address, content, provenance, events)
        })
    }

    fn update_one(
        &self,
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.writable()?;
        let now = self.now();
        self.transact(false, |tx| {
            self.update_in(tx, now, id, expected_updated_at, content, events)
        })
    }

    fn delete_one(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error> {
        self.writable()?;
        let date = date_only(self.now());
        self.transact(true, |tx| self.delete_in(tx, date, id, events))
            .map(|_| ())
    }

    fn apply_all(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        self.writable()
            .map_err(|error| ApplyError { index: None, error })?;
        let now = self.now();
        let shreds = changes
            .iter()
            .any(|change| matches!(change, Change::Delete { .. }));
        let mut failed = None;
        self.transact(shreds, |tx| {
            let mut done = Vec::with_capacity(changes.len());
            for (index, change) in changes.into_iter().enumerate() {
                failed = Some(index);
                done.push(self.change_in(tx, now, change)?);
            }
            failed = None;
            shred::failpoint("apply.before_commit")?;
            Ok(done)
        })
        .map_err(|error| ApplyError {
            index: match error {
                Error::StoreFailed { .. } | Error::ChainBroken { .. } => None,
                _ => failed,
            },
            error,
        })
    }

    fn last_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
        let header = self.store()?.header()?;
        header
            .last_successful_backup_at
            .map(|text| parse_rfc3339(&text).map_err(|_| Error::StoreFailed { cause: Cause::None }))
            .transpose()
    }

    fn purpose_value_of(
        &self,
        record: RecordId,
        purpose: &str,
        input: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let mut store = self.store()?;
        let wrapped = self.wrapped_key(store.conn_mut(), record)?;
        let key = unwrap_key(&self.wrap_subkey, &record, &wrapped)?;
        keys::purpose_value(&key, purpose, input)
    }

    fn destroy_key(&self, record: RecordId) -> Result<(), Error> {
        self.writable()?;
        let mut store = self.store()?;
        self.settle(store.conn_mut());
        let tx = store
            .conn_mut()
            .transaction()
            .map_err(|e| store_failed(&e))?;
        self.alias(&tx, record)?;
        // It logs nothing, so it checks the log's end itself: a broken store refuses every write
        // (contracts/ports.md, D66-A).
        log_store::chain_end(&tx)?;
        shred::destroy_key(&tx, &record)?;
        tx.commit().map_err(|e| store_failed(&e))?;
        self.checkpoint(store.conn_mut());
        Ok(())
    }
}

/// The change-log port over the same store (contracts/ports.md `ChangeLog`; T077): each call is
/// the record store's own method of that name.
impl ChangeLog for Records {
    fn register_address(&self, address: Address) -> Result<(), Error> {
        Records::register_address(self, address)
    }

    fn register_kind(&self, kind: EventKind, allowed_details: &[DetailKey]) -> Result<(), Error> {
        Records::register_kind(self, kind, allowed_details)
    }

    fn verify(&self) -> Result<u64, Error> {
        Records::verify(self)
    }

    fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView> {
        Records::read_log(self, range)
    }

    fn try_read_log(&self, range: Range<u64>) -> Result<Vec<LogEntryView>, Error> {
        self.noted_read(self.read_own_log(range))
    }
}

/// The foundation's own entries over the same store (contracts/ports.md `append`; T136): one entry by the
/// owner in one transaction, checked against the registry first.
impl FoundationLog for Records {
    fn append(
        &self,
        kind: EventKind,
        record: Option<RecordId>,
        details: Vec<DetailValue>,
    ) -> Result<(), Error> {
        self.noted(self.append_own(kind, record, details))
    }
}

impl RecordStore for Records {
    fn save(
        &self,
        address: &str,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.noted(self.save_one(address, content, provenance, events))
    }

    fn update(
        &self,
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.noted(self.update_one(id, expected_updated_at, content, events))
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        self.noted_read(
            self.store()
                .and_then(|store| read_in(&self.wrap_subkey, self.account_id, store.conn(), id)),
        )
    }

    /// Envelopes ordered by `created_at`, then `id` (D49-A). A row that cannot be read as an
    /// envelope is left out, and a store that cannot be queried lists nothing; each is counted
    /// (`left_out`, D51-C, D54-A).
    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        let Ok(store) = self.store() else {
            self.count_left_out();
            return Vec::new();
        };
        list_in(
            self.account_id,
            store.conn(),
            address_prefix,
            &self.session.left_out,
        )
    }

    /// One transaction: the record's key is zeroed and deleted, the record is deleted, and
    /// `record_deleted` and the feature's events are appended with the date only (T069; FR-010,
    /// FR-011, R8). Then the log is checkpointed (D56-A).
    fn delete(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error> {
        self.noted(self.delete_one(id, events))
    }

    /// One transaction for the whole batch (T062; FOUND-09, FR-058). Each change runs the same
    /// code as its single call, in order, at one time for the batch; the first failure rolls
    /// everything back (D61-A). A change's own refusal carries its position; a read-only store,
    /// a store failure (`StoreFailed`, a failed commit included) and a log whose head does not
    /// name its last entry (`ChainBroken`, D66-A) concern the whole batch and carry none. A batch that deleted anything is checkpointed after its commit (D56-A).
    fn apply(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        self.apply_all(changes)
            .inspect_err(|failed| self.note_failure(&failed.error))
    }
}

const SET_LAST_BACKUP: &str = "UPDATE store_header SET last_successful_backup_at = ?1 WHERE id = 1";
/// An entry after the snapshot other than the ledger's own; with `?2` NULL every later entry
/// counts, because `seq IS NOT NULL` is true for every row (D98-A).
const CHANGED_AFTER: &str =
    "SELECT EXISTS (SELECT 1 FROM change_log WHERE seq > ?1 AND seq IS NOT ?2)";

impl BackupLedger for Records {
    /// A failure leaves no line here: the backup it belongs to still counts as made, and writes its own
    /// (`W-BACKUP-RECORD-FAILED`).
    ///
    /// The header time and `backup_made` in one transaction (D97-A). The failpoint sits after
    /// both writes and before the commit, so the crash and failure tests can prove that both
    /// roll back together (D98-A, T086).
    fn record_backup(&self, as_of: OffsetDateTime, record_count: u32) -> Result<u64, Error> {
        self.writable()?;
        let kind = EventKind::new("backup_made");
        let details = vec![
            DetailValue::AsOf(as_of),
            DetailValue::RecordCount(record_count),
            DetailValue::Notice(NoticeMark::Raised),
        ];
        self.registry()?.check_details(&kind, &details)?;
        let now = self.now();
        self.transact(false, |tx| {
            sql::execute(
                tx,
                SET_LAST_BACKUP,
                [stamp(as_of.to_offset(UtcOffset::UTC))?],
            )
            .map_err(|e| store_failed(&e))?;
            let entry = log_store::append(
                tx,
                NewEntry {
                    ts: now,
                    record_alias: None,
                    actor: Actor::Owner,
                    outcome: Outcome::Ok,
                    kind,
                    details,
                },
            )?;
            shred::failpoint("ledger.record_backup.before_commit")?;
            Ok(entry.entry().seq)
        })
    }

    fn changed_after(&self, snapshot_seq: u64, own: Option<u64>) -> Result<bool, Error> {
        let after = seq_param(snapshot_seq)?;
        let own = own.map(seq_param).transpose()?;
        let mut store = self.store()?;
        sql::query_row(store.conn_mut(), CHANGED_AFTER, params![after, own], |r| {
            r.get(0)
        })
        .map_err(|e| store_failed(&e))
    }

    /// The header's stored time. Text that does not read as RFC 3339 is `StoreFailed`, never a
    /// silent "no backup yet" (WDP-7b revision 2, S2).
    fn last_successful_backup(&self) -> Result<Option<OffsetDateTime>, Error> {
        self.noted_read(self.last_backup())
    }
}

/// A log `seq` as SQLite's signed integer, never by `as` (WDP-7b revision 1, N6).
fn seq_param(seq: u64) -> Result<i64, Error> {
    i64::try_from(seq).map_err(|_| Error::StoreFailed { cause: Cause::None })
}

impl KeyCustody for Records {
    /// HMAC-SHA-256 under the record key's purpose subkey (`keys::purpose_value`, T068).
    /// `RecordKeyDestroyed` once the key alone was destroyed; `NotFound` after a delete (D55-A).
    fn purpose_value(
        &self,
        record: RecordId,
        purpose: &str,
        input: &[u8],
    ) -> Result<Vec<u8>, Error> {
        self.noted_read(self.purpose_value_of(record, purpose, input))
    }

    /// Zero and delete the record's key, leaving its row, in one transaction (the restore path,
    /// FR-010). A key already destroyed is not an error. No log entry: the caller logs.
    fn destroy_record_key(&self, record: RecordId) -> Result<(), Error> {
        self.noted(self.destroy_key(record))
    }
}

/// A record's envelope columns as stored.
struct EnvelopeRow {
    address: String,
    provenance: String,
    authority: String,
    created_at: String,
    updated_at: String,
}

impl EnvelopeRow {
    /// Columns 1 to 5 of `r`. A column that is not valid text reads as empty, so the row is
    /// `Unreadable` and stays deletable instead of failing the store (D51-C); an error from the
    /// query itself still fails.
    fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let text = |i| -> rusqlite::Result<String> {
            Ok(r.get_ref(i)?
                .as_str()
                .map_or_else(|_| String::new(), str::to_owned))
        };
        Ok(Self {
            address: text(1)?,
            provenance: text(2)?,
            authority: text(3)?,
            created_at: text(4)?,
            updated_at: text(5)?,
        })
    }
}

/// A record's row and its key row as stored; the key columns are `None` when the key row is
/// missing.
struct StoredRow {
    alias: String,
    envelope: EnvelopeRow,
    content_ct: Vec<u8>,
    content_nonce: Vec<u8>,
    wrapped_key: Option<Vec<u8>>,
    wrap_nonce: Option<Vec<u8>>,
}

/// A record's row and key, read and checked.
struct Stored {
    alias: Alias,
    envelope: Envelope,
    wrapped: WrappedRecordKey,
    sealed: SealedContent,
}

/// The envelope of a row, or `None` when any field is not what the store writes (D51-C). Shared
/// by the record store and the snapshot (T092), so both read a row the same way.
fn envelope_of(account_id: AccountId, id: RecordId, row: &EnvelopeRow) -> Option<Envelope> {
    if row.authority != AUTHORITY {
        return None;
    }
    Some(Envelope {
        id,
        account_id,
        address: Address::parse(&row.address).ok()?,
        provenance: Provenance::from_stored(&row.provenance)?,
        created_at: parse_rfc3339(&row.created_at).ok()?,
        updated_at: parse_rfc3339(&row.updated_at).ok()?,
    })
}

/// Record `id`'s row as stored: `NotFound` when there is none, `Unreadable { id }` when it is
/// not what the store writes. Shared by the record store and the snapshot (T092).
fn stored_in(account_id: AccountId, conn: &Connection, id: RecordId) -> Result<Stored, Error> {
    let row = sql::query_row(conn, SELECT_RECORD, [id.to_string()], read_stored_row);
    validate_stored(account_id, id, row)
}

fn read_stored_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredRow> {
    Ok(StoredRow {
        alias: r.get(0)?,
        envelope: EnvelopeRow::read(r)?,
        content_ct: r.get(6)?,
        content_nonce: r.get(7)?,
        wrapped_key: r.get(8)?,
        wrap_nonce: r.get(9)?,
    })
}

fn validate_stored(
    account_id: AccountId,
    id: RecordId,
    row: rusqlite::Result<StoredRow>,
) -> Result<Stored, Error> {
    let row = row
        .optional()
        .map_err(|e| store_failed(&e))?
        .ok_or(Error::NotFound)?;
    let unreadable = || Error::Unreadable { id };
    let envelope = envelope_of(account_id, id, &row.envelope).ok_or_else(unreadable)?;
    let alias = Alias::from_stored(&row.alias).ok_or_else(unreadable)?;
    let wrapped = WrappedRecordKey {
        wrapped_key: fixed(row.wrapped_key).ok_or_else(unreadable)?,
        wrap_nonce: fixed(row.wrap_nonce).ok_or_else(unreadable)?,
    };
    let sealed = SealedContent {
        content_ct: row.content_ct,
        content_nonce: fixed(Some(row.content_nonce)).ok_or_else(unreadable)?,
    };
    Ok(Stored {
        alias,
        envelope,
        wrapped,
        sealed,
    })
}

/// Record `id` decrypted: its row read with `stored_in`, its key unwrapped under `wrap_subkey`,
/// its content opened. Shared by the record store and the snapshot (T092).
pub(crate) fn read_in(
    wrap_subkey: &Subkey,
    account_id: AccountId,
    conn: &Connection,
    id: RecordId,
) -> Result<Record, Error> {
    open_stored(wrap_subkey, id, stored_in(account_id, conn, id)?)
}

/// T103. Row locations are hints only. Recheck both IDs, then apply exactly
/// the same envelope, key and content checks as the indexed read.
pub(crate) fn read_by_rowid(
    wrap_subkey: &Subkey,
    account_id: AccountId,
    conn: &Connection,
    id: RecordId,
    record: i64,
    key: i64,
) -> Result<Record, Error> {
    const BY_ROW: &str = "SELECT r.alias, r.address, r.provenance, r.authority, r.created_at,
        r.updated_at, r.content_ct, r.content_nonce, k.wrapped_key, k.wrap_nonce
        FROM records AS r NOT INDEXED CROSS JOIN record_keys AS k NOT INDEXED
        WHERE r.rowid=?1 AND k.rowid=?2 AND r.id=?3 AND k.record_id=?3";
    let found = sql::query_row(
        conn,
        BY_ROW,
        rusqlite::params![record, key, id.to_string()],
        read_stored_row,
    );
    let stored = validate_stored(account_id, id, found)?;
    open_stored(wrap_subkey, id, stored)
}

fn open_stored(wrap_subkey: &Subkey, id: RecordId, stored: Stored) -> Result<Record, Error> {
    let key = unwrap_key(wrap_subkey, &id, &stored.wrapped)?;
    let content = open_content(&key, &id, &stored.envelope.address, &stored.sealed)?;
    Ok(Record {
        envelope: stored.envelope,
        content,
    })
}

/// Envelopes ordered by `created_at`, then `id` (D49-A). A row that cannot be read as an envelope
/// is left out, and a query that fails lists nothing; each adds one to `left_out` (D51-C,
/// D54-A). Shared by the record store and the snapshot (T092).
pub(crate) fn list_in(
    account_id: AccountId,
    conn: &Connection,
    address_prefix: Option<&str>,
    left_out: &AtomicU64,
) -> Vec<Envelope> {
    let count = || {
        left_out.fetch_add(1, Ordering::Relaxed);
    };
    let rows = sql::query_rows(conn, SELECT_ENVELOPES, [], |r| {
        Ok((
            r.get::<_, String>(0)?,
            EnvelopeRow::read(r)?,
            r.get::<_, bool>(6)?,
        ))
    });
    let Ok(rows) = rows else {
        count();
        return Vec::new();
    };
    let mut envelopes = Vec::with_capacity(rows.len());
    for (id, row, has_key) in &rows {
        // A row without its key cannot be read: damage, counted, never skipped silently (D152 B).
        if !has_key {
            count();
            continue;
        }
        match id
            .parse()
            .ok()
            .and_then(|id| envelope_of(account_id, id, row))
        {
            Some(envelope) => envelopes.push(envelope),
            None => count(),
        }
    }
    envelopes.retain(|e| address_prefix.is_none_or(|p| e.address.has_prefix(p)));
    envelopes.sort_by_key(|e| (e.created_at, e.id));
    envelopes
}

/// The foundation's entry for the change, then the feature's events in the order given, all with
/// the record's alias (FOUND-08, FR-048).
fn append_entries(
    tx: &Transaction<'_>,
    now: OffsetDateTime,
    alias: &Alias,
    kind: &'static str,
    details: Vec<DetailValue>,
    events: Vec<Event>,
) -> Result<(), Error> {
    let entry = |kind: EventKind, details: Vec<DetailValue>| NewEntry {
        ts: now,
        record_alias: Some(alias.as_str().to_string()),
        actor: Actor::Owner,
        outcome: Outcome::Ok,
        kind,
        details,
    };
    log_store::append(tx, entry(EventKind::new(kind), details))?;
    for event in events {
        log_store::append(tx, entry(event.kind, event.details))?;
    }
    Ok(())
}

/// Whether `alias` is taken: a live record has it, or a log entry ever named it (D43-A).
pub fn alias_taken(conn: &Connection, alias: &Alias) -> Result<bool, Error> {
    sql::query_row(conn, ALIAS_TAKEN, [alias.as_str()], |r| r.get(0)).map_err(|e| store_failed(&e))
}

/// A new alias that is not taken (D43-A).
fn fresh_alias(conn: &Connection) -> Result<Alias, Error> {
    for _ in 0..ALIAS_DRAWS {
        let alias = Alias::new();
        if !alias_taken(conn, &alias)? {
            return Ok(alias);
        }
    }
    Err(Error::StoreFailed { cause: Cause::None })
}

/// Only the date of `t`: a deletion keeps nothing finer (FR-011, R8).
fn date_only(t: OffsetDateTime) -> OffsetDateTime {
    t.replace_time(Time::MIDNIGHT)
}

/// The stored text of a time.
fn stamp(t: OffsetDateTime) -> Result<String, Error> {
    to_rfc3339(t).map_err(|_| Error::StoreFailed { cause: Cause::None })
}

/// Exactly `N` bytes, or `None`.
fn fixed<const N: usize>(bytes: Option<Vec<u8>>) -> Option<[u8; N]> {
    bytes?.try_into().ok()
}

fn poisoned() -> Error {
    Error::StoreFailed { cause: Cause::None }
}
