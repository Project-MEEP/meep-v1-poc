//! The restore's import port (directive 7c2b Q1; WDP-7c R6 as restated, N11, DL32; T097). Prepare
//! lives in `meep-storage` and the archive in `meep-backup`; both depend only on this crate (clean
//! code A1), and the shell composes them. `meep-backup` implements `RestoreImport` over its
//! streaming check (`StreamingImport`), so the whole-file SHA-256 prepare checks comes from the same
//! pass that hands the records to the staged store (streaming condition a).

use crate::detail::DetailValue;
use crate::errors::Error;
use crate::fragment::{FormatVersion, Problem, RestoreSink, Snapshot};
use crate::ids::AccountId;
use crate::messages::OwnerMessage;
use crate::ports::{Actor, LogEntryView, Outcome};
use crate::rescue::{OldEntry, OldImport, UnreadRecord};
use crate::ui::{notices, settings};
use std::collections::BTreeMap;
use time::OffsetDateTime;

/// The words the owner types to replace a store that holds data (FR-017, T143, NAMES-07, DL18).
pub const REPLACE_EVERYTHING: &str = "Replace everything";

/// `data/store.json`, read and checked (WDP-7c N1, DL21): the account a restore adopts and the
/// backup format it was written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreData {
    pub account_id: AccountId,
    pub format_version: FormatVersion,
}

/// What a restore starts from. It decides the new store's format version, which is written before the backup is
/// read again, and the first entry of its history (FR-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoredFrom {
    OwnerBackup,
    /// Its store kept old history from an earlier rescue, and so does the new one.
    OwnerBackupWithOldHistory,
    /// It always brings old history.
    RescueBackup,
}

impl RestoredFrom {
    pub fn brings_old_history(self) -> bool {
        self != RestoredFrom::OwnerBackup
    }
}

/// What a restore of a rescue backup repeats to the owner (FR-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RescueNotice {
    /// `restore-rescue-warning`.
    pub warning: OwnerMessage,
    /// The records that could not be read, as many as the backup names.
    pub unread: Vec<UnreadRecord>,
}

/// Where a restore puts a backup's old, unverified history, one row at a time (FR-031), in the transaction that
/// keeps the records. A store made without a place for it answers `RestoreBackupChanged`.
pub trait OldHistorySink {
    /// The moment of this restore, which its log entry has too.
    fn imported_at(&self) -> OffsetDateTime;

    /// The next import, numbered from 1.
    fn import(&self, import: &OldImport) -> Result<(), Error>;

    /// The next entry of import number `import`, which may be given later than its entries.
    fn entry(&self, import: u64, entry: OldEntry) -> Result<(), Error>;
}

/// What one import pass found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// The SHA-256 of the whole archive file, taken in the same read that applied it.
    pub archive_sha256: [u8; 32],
    /// The archive's store data.
    pub store: StoreData,
    /// The named warnings of the archive (`STOREVAL-06`, and each fragment's unknown members,
    /// XDL11), which the preview showed before the owner confirmed.
    pub warnings: Vec<Problem>,
    /// `None` for an owner backup.
    pub rescue: Option<RescueNotice>,
}

/// One pass over an archive into a restore's staged store (directive 7c2b Q1).
pub trait RestoreImport {
    /// One pass over the archive: check it, hand each known fragment's checked value to
    /// `apply(value, sink)`, and return the whole-file SHA-256 computed in that same pass. A read
    /// error at any point is `BackupUnreadable`, damage `BackupDamaged`, and a fragment whose data
    /// breaks its own rules `BackupDamaged`: the caller's transaction then keeps nothing. Old history goes to
    /// `old_history` as it is read, before its own SHA-256 is known (contracts/backup-archive-format.md).
    fn import(
        &mut self,
        sink: &dyn RestoreSink,
        old_history: &dyn OldHistorySink,
    ) -> Result<Imported, Error>;

    /// Build criterion R7 (XDL11; FR-018, SC-004, DL20): compare the staged store, read through
    /// `staged` after the import's transaction and verify, with what the last `import` handed the
    /// sink, record by record and by count, and with the staged store re-exported by every known
    /// fragment. Any difference is `RestoreMismatch` with the number of record ids that differ.
    fn compare(&self, staged: &dyn Snapshot) -> Result<(), Error>;
}

/// The live store's change-log head, as a restore's preview and its prepare each read it (N11). A store
/// whose data cannot be read is its own state (owner decision D197): never "empty", never "no head".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveHead {
    /// The head's seq; `None` for a store with no head.
    At(Option<u64>),
    /// The store's snapshot cannot be taken, or its history cannot be read where the preview
    /// compares it.
    Unreadable,
}

/// The live store's head through `snapshot`: one rule for the preview (`meep-backup`) and prepare
/// (`meep-storage`), so both read the same rows and meet the same damage. `compared_at` is the backup's
/// head seq, the entry the preview compares the two histories at. An empty store, or one with no head,
/// is never compared, so nothing is read there.
pub fn live_head(snapshot: &dyn Snapshot, compared_at: Option<u64>) -> LiveHead {
    let head = snapshot.log_head().map(|head| head.seq);
    let compared = compared_at.filter(|_| head.is_some() && !store_is_empty(snapshot));
    match compared.map(|seq| snapshot.log_hash_at(seq)) {
        Some(Err(_)) => LiveHead::Unreadable,
        Some(Ok(_)) | None => LiveHead::At(head),
    }
}

/// Whose data a restore would replace, as its preview and its prepare each read it (N11; owner decision
/// D167 C1 b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveAccount {
    /// The store is empty: no data would be replaced, so there is no other account's to protect.
    NoData,
    /// The account of a store that holds data.
    Of(AccountId),
    /// Neither a snapshot nor the store's header can be read, so whose data it holds is not known (D197).
    Unreadable,
}

impl LiveAccount {
    /// Whether the store may hold data. One that cannot be read counts as holding it (D197).
    pub fn holds_data(self) -> bool {
        self != LiveAccount::NoData
    }

    /// Whether the store is known to hold the data of another account than `backup`.
    pub fn is_other_than(self, backup: AccountId) -> bool {
        matches!(self, LiveAccount::Of(live) if live != backup)
    }
}

/// Whose data the live store holds, through `snapshot`.
pub fn live_account(snapshot: &dyn Snapshot) -> LiveAccount {
    if store_is_empty(snapshot) {
        LiveAccount::NoData
    } else {
        LiveAccount::Of(snapshot.account_id())
    }
}

/// The live store as it can be read for a restore, now (owner decision D197). One rule for the preview
/// (`meep-backup`) and prepare (`meep-storage`), so both give the same account and head for the same store,
/// damaged or not. A snapshot that opened converts by reference.
#[derive(Clone, Copy)]
pub enum LiveStore<'a> {
    Read(&'a dyn Snapshot),
    /// No snapshot can be taken. The caller says so, and never passes an empty one in its place.
    Unreadable {
        /// The account the store's header names; `None` only when the header itself cannot be read.
        account: Option<AccountId>,
    },
}

impl<'a, S: Snapshot> From<&'a S> for LiveStore<'a> {
    fn from(snapshot: &'a S) -> LiveStore<'a> {
        LiveStore::Read(snapshot)
    }
}

impl LiveStore<'_> {
    /// Whose data the store holds. Damage that keeps a snapshot from being taken does not hide the
    /// account its header names (D167 C1 b), and such a store counts as holding data (D197).
    pub fn account(&self) -> LiveAccount {
        match self {
            LiveStore::Read(snapshot) => live_account(*snapshot),
            LiveStore::Unreadable { account } => {
                account.map_or(LiveAccount::Unreadable, LiveAccount::Of)
            }
        }
    }

    /// The store's change-log head, read as `live_head` reads it.
    pub fn head(&self, compared_at: Option<u64>) -> LiveHead {
        match self {
            LiveStore::Read(snapshot) => live_head(*snapshot, compared_at),
            LiveStore::Unreadable { .. } => LiveHead::Unreadable,
        }
    }
}

/// What the preview a restore was confirmed on pins (N11; the streaming design, section 5), so
/// prepare restores exactly the archive and the store the owner saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewPin {
    /// The whole-file SHA-256 the preview's one read took.
    pub archive_sha256: [u8; 32],
    /// The live store's change-log head at the preview, or that it could not be read (D197).
    pub head_seq: LiveHead,
    /// The backup's change-log head seq, where the preview compared the two histories, so prepare reads
    /// the live store's head by the same rule (`live_head`); `None` for a backup that records no head.
    pub compared_at: Option<u64>,
    /// Whose data the live store held at the preview, so a store exchanged since is found though its
    /// head is at the same seq (D167 C1 b).
    pub live_account: LiveAccount,
    /// The account the backup's store data names, which the staged store is made with (P4).
    pub account_id: AccountId,
    /// The size of the known fragments' data and of the old history the manifest lists: the staged store's
    /// estimate for the free-space pre-flight (D168, EXE review Q8).
    pub known_data_bytes: u64,
    pub restored_from: RestoredFrom,
}

/// The owner's answer to "Replace everything" (FR-017, T143, NAMES-07, DL18).
#[derive(Debug, PartialEq, Eq)]
pub enum ReplaceConfirmation {
    /// No confirmation was asked: the shell saw an empty store.
    NotNeeded,
    /// What the owner typed.
    Typed(String),
    /// The words, typed a second time after the preview named another account (D167 C1 b).
    TypedTwice(TypedTwice),
}

/// Proof that `REPLACE_EVERYTHING` was typed exactly, twice, on one preview. Only
/// `ReplaceConfirmation::typed_twice` makes one, so a restore of another account's backup cannot be
/// confirmed with one answer. It holds that preview's pin, so it confirms no other backup, and no other
/// live account or head, than the owner was shown. It cannot be copied, so one answer is used once:
///
/// ```
/// fn copied<T: Clone>() {}
/// copied::<meep_core::restore::PreviewPin>();
/// ```
///
/// ```compile_fail
/// fn copied<T: Clone>() {}
/// copied::<meep_core::restore::TypedTwice>();
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct TypedTwice {
    pin: PreviewPin,
}

impl ReplaceConfirmation {
    /// Both answers of a restore of another account's backup, typed on the preview that `pin` pins (D167
    /// C1 b), or `None` unless each is exactly the words `REPLACE_EVERYTHING`.
    pub fn typed_twice(first: &str, second: &str, pin: &PreviewPin) -> Option<ReplaceConfirmation> {
        (first == REPLACE_EVERYTHING && second == REPLACE_EVERYTHING)
            .then_some(ReplaceConfirmation::TypedTwice(TypedTwice { pin: *pin }))
    }

    /// Whether this answer lets the restore `pin` pins replace a store that holds data: exactly the words
    /// `REPLACE_EVERYTHING`, as typed. Typed twice on another preview, it is no answer to this one.
    pub fn replaces_everything(&self, pin: &PreviewPin) -> bool {
        match self {
            ReplaceConfirmation::NotNeeded => false,
            ReplaceConfirmation::Typed(text) => text == REPLACE_EVERYTHING,
            ReplaceConfirmation::TypedTwice(typed) => typed.pin == *pin,
        }
    }

    /// Whether this answer lets the restore `pin` pins replace the data here with another account's.
    pub fn replaces_another_account(&self, pin: &PreviewPin) -> bool {
        matches!(self, ReplaceConfirmation::TypedTwice(typed) if typed.pin == *pin)
    }
}

/// The most entries after the first that `store_is_empty` reads to tell a history of settings and notices
/// from any other. A longer history is not theirs: the words are asked (FR-042).
pub const MOST_OWN_ENTRIES: u64 = 10_000;

/// Whether a store is "empty" for a restore (spec 002 FR-017, T143; amended by spec 010 FR-042, D208).
/// Only settings and notices, and the log entries they make themselves, do not count. Every clause must
/// hold, and every doubt ends in "not empty":
///
/// - the store was not opened read-only for damage, and no record was left out;
/// - every record is at exactly the settings address or exactly the notices address (case and length
///   count: `Alpha.Meep.Personal.Interface.Settings.More` is another record), is listed, has its key and
///   reads;
/// - the log has a head, and after its first entry only what `entries_are_own` proves (no store-level
///   entry such as `backup_made` or a restore's, no unknown kind, nothing that does not read).
///
/// A snapshot with no log head is a broken store, never an empty one, so it needs "Replace everything" (D152;
/// WDP-7c N2). One rule for the preview (`meep-backup`) and prepare (`meep-storage`). It decides three
/// things: whether the words are typed, whether another account's backup needs them twice (`live_account`),
/// and whether the histories are compared (`live_head`).
pub fn store_is_empty(snapshot: &dyn Snapshot) -> bool {
    !snapshot.opened_read_only_for_damage()
        && snapshot.left_out() == 0
        && snapshot
            .log_head()
            .is_some_and(|head| history_is_own(snapshot, head.seq))
        && holds_only_own_records(snapshot)
}

fn is_own_address(address: &str) -> bool {
    address == settings::ADDRESS || address == notices::ADDRESS
}

fn holds_only_own_records(snapshot: &dyn Snapshot) -> bool {
    let destroyed = snapshot.key_destroyed();
    snapshot.list(None).iter().all(|envelope| {
        is_own_address(envelope.address.as_str())
            && !destroyed.contains(&envelope.id)
            && snapshot.read(envelope.id).is_ok()
    })
}

fn history_is_own(snapshot: &dyn Snapshot, last_seq: u64) -> bool {
    if last_seq == 0 {
        return true;
    }
    last_seq <= MOST_OWN_ENTRIES
        && snapshot
            .log_entries_after_first()
            .is_some_and(|entries| entries_are_own(&entries, last_seq))
}

/// What a record that an entry named was made at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Made {
    Settings,
    Notice { deleted: bool, dismissed: bool },
}

/// Whether `entries`, the log from seq 1 to `last_seq`, hold nothing but what settings and notices make
/// themselves (FR-042). The log carries an alias, never an address, except that `record_created` and
/// `record_updated` carry the address, so the log is read as a join: an alias is ours only when its
/// `record_created` names exactly our address, and a `record_updated`, `record_deleted` or
/// `notice_dismissed` of it is ours only after that entry, in this same log (aliases are never reused, D43-A).
///
/// - `record_created`: one detail, the settings or notices address, exactly; the alias is new.
/// - `record_updated`: the alias is made and not deleted; one detail, the address it was made at.
/// - `record_deleted`: the alias is a notice, not yet deleted, and there are no details. Only dismissing
///   deletes a notice; a settings record is never deleted, so that is not ours.
/// - `notice_dismissed`: straight after that `record_deleted`, with the same alias, and no detail or one
///   notice code. Its kind alone proves nothing, since any deletion may carry it.
/// - Every entry is by the owner and ended `ok`. Any other kind, an entry with no alias, and a notice
///   that was deleted without a dismissal are not ours.
///
/// Where this asks for the words although only settings and notices ever existed: after a backup
/// (`backup_made`), after a restore (its own entry), for a `notice_dismissed` with no alias, for a deleted
/// settings record, for an address that differs in capitals, and for a log of more than
/// [`MOST_OWN_ENTRIES`] entries.
pub fn entries_are_own(entries: &[LogEntryView], last_seq: u64) -> bool {
    if u64::try_from(entries.len()) != Ok(last_seq) {
        return false;
    }
    let mut made: BTreeMap<&str, Made> = BTreeMap::new();
    let mut previous_deleted: Option<&str> = None;
    for (index, entry) in entries.iter().enumerate() {
        let in_order = u64::try_from(index).is_ok_and(|i| entry.seq == i + 1);
        let by_owner = entry.actor == Actor::Owner && entry.outcome == Outcome::Ok;
        let Some(alias) = entry.record_alias.as_deref() else {
            return false;
        };
        if !in_order || !by_owner {
            return false;
        }
        let just_deleted = previous_deleted.take();
        let own = match (entry.kind.as_str(), made.get(alias).copied()) {
            ("record_created", None) => match entry.details.as_slice() {
                [DetailValue::Address(a)] if a.as_str() == settings::ADDRESS => {
                    made.insert(alias, Made::Settings);
                    true
                }
                [DetailValue::Address(a)] if a.as_str() == notices::ADDRESS => {
                    made.insert(
                        alias,
                        Made::Notice {
                            deleted: false,
                            dismissed: false,
                        },
                    );
                    true
                }
                _ => false,
            },
            ("record_updated", Some(Made::Settings)) => {
                matches!(entry.details.as_slice(), [DetailValue::Address(a)] if a.as_str() == settings::ADDRESS)
            }
            ("record_updated", Some(Made::Notice { deleted: false, .. })) => {
                matches!(entry.details.as_slice(), [DetailValue::Address(a)] if a.as_str() == notices::ADDRESS)
            }
            ("record_deleted", Some(Made::Notice { deleted: false, .. }))
                if entry.details.is_empty() =>
            {
                made.insert(
                    alias,
                    Made::Notice {
                        deleted: true,
                        dismissed: false,
                    },
                );
                previous_deleted = Some(alias);
                true
            }
            (
                "notice_dismissed",
                Some(Made::Notice {
                    deleted: true,
                    dismissed: false,
                }),
            ) if just_deleted == Some(alias) => {
                let shown = matches!(entry.details.as_slice(), [] | [DetailValue::NoticeId(_)]);
                if shown {
                    made.insert(
                        alias,
                        Made::Notice {
                            deleted: true,
                            dismissed: true,
                        },
                    );
                }
                shown
            }
            _ => false,
        };
        if !own {
            return false;
        }
    }
    made.values().all(|m| {
        !matches!(
            m,
            Made::Notice {
                deleted: true,
                dismissed: false
            }
        )
    })
}
