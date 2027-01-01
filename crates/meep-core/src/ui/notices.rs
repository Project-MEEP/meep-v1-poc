//! Notices without a page: the rules behind the notification tray (spec 010 T038; data-model.md "Notice",
//! FR-012 to FR-016, FR-020, FR-026, FR-027, FR-041). Nothing here knows about pages.
//!
//! - **A closed list.** `NoticeId` (`detail.rs`) is the list. Each notice has a catalog message
//!   (`message_of`, with no default case, so a notice without one does not compile, FR-027) and through it
//!   a severity. Its message takes only the values `params_of` names, each of a kind the catalog allows
//!   (a time), so typed text has no way in (FR-026).
//! - **No text is stored.** A notice is one record at `ADDRESS`: the code of the notice, its values, the
//!   time it was raised and a number that keeps the order of notices raised at the same time.
//! - **Together with the change.** `raise_with` puts the notice into the same `RecordStore::apply` as the
//!   change it reports, so both land or neither does (FR-012).
//! - **Dismissing** deletes the record, destroys its key and appends one `notice_dismissed` entry, in the one
//!   transaction of `RecordStore::delete` (FR-014). When that fails the notice stays and the error comes back
//!   (FR-015). A notice whose code is not in the list leaves the same entry without details.
//! - **A notice that cannot be stored** is held in memory by the `Tray` until Meep closes, and is shown with
//!   the message `notice-not-saved` (FR-041). Nothing is written anywhere else.
//! - **A notice this version cannot read** (a newer Meep's, or damage) shows as one neutral sentence,
//!   `notice-unknown`, with its time, and can be dismissed. It never hides another notice.

use crate::clock::{Clock, parse_rfc3339, to_rfc3339};
use crate::detail::{DetailValue, NoticeId};
use crate::errors::{Cause, Error};
use crate::ids::RecordId;
use crate::messages::MessageId;
use crate::ports::{ApplyError, Change, Envelope, Event, EventKind, Provenance, RecordStore};
use crate::ui::severity::{Severity, severity_of};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use time::OffsetDateTime;

/// The address of every notice record, one record for each tray entry.
pub const ADDRESS: &str = "Alpha.Meep.Personal.Interface.Notices";

const NOTICE: &str = "notice";
const ARGS: &str = "args";
const RAISED_AT: &str = "raised_at";
const ORDER: &str = "order";

/// The catalog message of a notice. It has the code of the notice (tested), so the catalog needs no second list.
#[deny(clippy::wildcard_enum_match_arm)]
pub const fn message_of(notice: NoticeId) -> MessageId {
    match notice {
        NoticeId::BackupMade => MessageId::BackupMade,
        NoticeId::BackupFailed => MessageId::BackupFailed,
        NoticeId::SaveFailed => MessageId::SaveFailed,
    }
}

/// What a value of a notice is, by the kinds the catalog allows. There is no kind for text (FR-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    /// A time, shown in the owner's zone by the page.
    Time,
}

/// The values the text of a notice uses, by the names of its placeholders in the catalog (tested).
#[deny(clippy::wildcard_enum_match_arm)]
pub const fn params_of(notice: NoticeId) -> &'static [(&'static str, ArgKind)] {
    match notice {
        NoticeId::BackupMade => &[("time", ArgKind::Time)],
        NoticeId::BackupFailed | NoticeId::SaveFailed => &[],
    }
}

/// One value of a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgValue {
    Time(OffsetDateTime),
}

impl ArgValue {
    fn kind(&self) -> ArgKind {
        match self {
            ArgValue::Time(_) => ArgKind::Time,
        }
    }
}

/// The values given do not fit what the catalog allows for the notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the values of a notice must be the ones its message names, each of its kind")]
pub struct ArgsRefused;

/// A notice of the closed list, with the values its message needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    id: NoticeId,
    args: BTreeMap<&'static str, ArgValue>,
}

impl Notice {
    /// The notice `id` with `args`: exactly the values `params_of` names, each of its kind.
    pub fn new(id: NoticeId, args: Vec<(&'static str, ArgValue)>) -> Result<Notice, ArgsRefused> {
        let mut given = BTreeMap::new();
        for (name, value) in args {
            if given.insert(name, value).is_some() {
                return Err(ArgsRefused);
            }
        }
        let params = params_of(id);
        let fits = given.len() == params.len()
            && params
                .iter()
                .all(|(name, kind)| given.get(*name).is_some_and(|v| v.kind() == *kind));
        if fits {
            Ok(Notice { id, args: given })
        } else {
            Err(ArgsRefused)
        }
    }

    pub fn id(&self) -> NoticeId {
        self.id
    }

    pub fn args(&self) -> &BTreeMap<&'static str, ArgValue> {
        &self.args
    }

    pub fn message(&self) -> MessageId {
        message_of(self.id)
    }

    pub fn severity(&self) -> Severity {
        severity_of(message_of(self.id))
    }
}

/// What the tray shows for one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// A notice of this version, with its values.
    Known(Notice),
    /// One this version cannot read: shown as `notice-unknown`.
    Unknown,
}

/// Which entry: a stored record, or a notice held in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKey {
    Stored(RecordId),
    Held(u64),
}

/// One tray entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: EntryKey,
    pub shown: Shown,
    pub raised_at: OffsetDateTime,
}

impl Entry {
    /// Whether it could not be stored and lives only until Meep closes (FR-041). The page says so
    /// with `notice-not-saved` beside it.
    pub fn is_held(&self) -> bool {
        matches!(self.key, EntryKey::Held(_))
    }

    /// The message to show for it.
    pub fn message(&self) -> MessageId {
        match &self.shown {
            Shown::Known(notice) => notice.message(),
            Shown::Unknown => MessageId::NoticeUnknown,
        }
    }

    pub fn severity(&self) -> Severity {
        severity_of(self.message())
    }
}

/// Where `Tray::raise` put a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    Stored,
    /// It could not be stored: it is held in memory, and the page says so.
    Held,
}

/// What a stored notice says, as far as this version can read it.
struct Parsed {
    /// The notice's code, when it is one this version knows, even if its values do not fit.
    id: Option<NoticeId>,
    shown: Shown,
    raised_at: Option<OffsetDateTime>,
    order: Option<u64>,
}

impl Parsed {
    fn damaged() -> Parsed {
        Parsed {
            id: None,
            shown: Shown::Unknown,
            raised_at: None,
            order: None,
        }
    }

    fn of(content: &[u8]) -> Parsed {
        let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(content) else {
            return Parsed::damaged();
        };
        let id = map
            .get(NOTICE)
            .and_then(Value::as_str)
            .and_then(|code| NoticeId::from_code(code).ok());
        let shown = id
            .and_then(|id| known(id, &map))
            .map_or(Shown::Unknown, Shown::Known);
        Parsed {
            id,
            shown,
            raised_at: map
                .get(RAISED_AT)
                .and_then(Value::as_str)
                .and_then(|text| parse_rfc3339(text).ok()),
            order: map.get(ORDER).and_then(Value::as_u64),
        }
    }
}

/// The notice `id` with the values in `map`, when they are exactly the ones its message names, each of its kind.
fn known(id: NoticeId, map: &Map<String, Value>) -> Option<Notice> {
    let given = map.get(ARGS)?.as_object()?;
    let params = params_of(id);
    if given.len() != params.len() {
        return None;
    }
    let mut args = BTreeMap::new();
    for (name, kind) in params {
        let value = given.get(*name)?;
        let parsed = match kind {
            ArgKind::Time => ArgValue::Time(parse_rfc3339(value.as_str()?).ok()?),
        };
        args.insert(*name, parsed);
    }
    Some(Notice { id, args })
}

/// The stored form: a JSON object with the code, the values, the time and the order. No text.
fn to_content(notice: &Notice, raised_at: OffsetDateTime, order: u64) -> Result<Vec<u8>, Error> {
    let time = |t| to_rfc3339(t).map_err(|_| Error::StoreFailed { cause: Cause::None });
    let mut args = Map::new();
    for (name, value) in &notice.args {
        let stored = match value {
            ArgValue::Time(t) => Value::from(time(*t)?),
        };
        args.insert((*name).to_string(), stored);
    }
    let mut map = Map::new();
    map.insert(NOTICE.to_string(), Value::from(notice.id.as_str()));
    map.insert(ARGS.to_string(), Value::Object(args));
    map.insert(RAISED_AT.to_string(), Value::from(time(raised_at)?));
    map.insert(ORDER.to_string(), Value::from(order));
    Ok(Value::Object(map).to_string().into_bytes())
}

/// The order number for the next notice: one more than the highest that is stored. Records that do not
/// read or carry none count as nothing.
fn next_order(store: &impl RecordStore) -> u64 {
    store
        .list(Some(ADDRESS))
        .into_iter()
        .filter_map(|envelope| store.read(envelope.id).ok())
        .filter_map(|record| Parsed::of(&record.content).order)
        .max()
        .map_or(0, |highest| highest.saturating_add(1))
}

/// Raise `notice` in the same transaction as `changes`, the change it reports (FR-012): `changes` first,
/// then the notice, all by `RecordStore::apply`. Both land or neither does, also when Meep stops halfway.
/// When it fails nothing was stored, so the change did not happen and there is nothing to report.
pub fn raise_with(
    store: &impl RecordStore,
    clock: &dyn Clock,
    mut changes: Vec<Change>,
    notice: &Notice,
) -> Result<Vec<Envelope>, ApplyError> {
    let content = to_content(notice, clock.now(), next_order(store))
        .map_err(|error| ApplyError { index: None, error })?;
    changes.push(Change::Save {
        address: ADDRESS.to_string(),
        content,
        provenance: Provenance::Entered,
        events: Vec::new(),
    });
    store.apply(changes)
}

fn dismissed(notice: Option<NoticeId>) -> Event {
    Event {
        kind: EventKind::new("notice_dismissed"),
        details: notice.map(DetailValue::NoticeId).into_iter().collect(),
    }
}

/// Dismiss the stored notice `id`: the record is deleted, its key destroyed and one `notice_dismissed` entry
/// with the notice's code appended, in one transaction (FR-014). When that fails the notice stays and the error
/// comes back, for the owner to be told (FR-015). A record that is no notice, or is gone, is `NotFound`. A
/// notice whose code this version does not know leaves the same entry, without details: the log can only hold
/// a code this version knows, and every dismissal leaves exactly one entry.
pub fn dismiss(store: &impl RecordStore, id: RecordId) -> Result<(), Error> {
    if !store
        .list(Some(ADDRESS))
        .iter()
        .any(|envelope| envelope.id == id)
    {
        return Err(Error::NotFound);
    }
    let notice = match store.read(id) {
        Ok(record) => Parsed::of(&record.content).id,
        Err(Error::Unreadable { .. } | Error::RecordKeyDestroyed) => None,
        Err(error) => return Err(error),
    };
    store.delete(id, vec![dismissed(notice)])
}

/// A notice held in memory: its code, its values (times, never text) and the time it was raised. It is not
/// wiped, because it holds nothing secret. It lives until Meep closes or the owner dismisses it.
#[derive(Debug)]
struct Held {
    key: u64,
    notice: Notice,
    raised_at: OffsetDateTime,
}

/// The tray of one running Meep: the notices of the store, and the ones that could not be stored.
///
/// The held list holds only codes, times and values of the kinds the catalog allows, never text. It is not
/// wiped. It has no bound and grows by one for each notice that could not be stored: FR-041 says a notice is
/// shown until Meep closes, so none may leave sooner, not even the oldest.
#[derive(Debug, Default)]
pub struct Tray {
    held: Mutex<Vec<Held>>,
    next: AtomicU64,
}

impl Tray {
    pub fn new() -> Tray {
        Tray::default()
    }

    // A poisoned lock only means another thread panicked; the list is plain data.
    fn held(&self) -> MutexGuard<'_, Vec<Held>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Raise `notice` alone, with no change it reports: stored, or else held in memory until Meep closes
    /// (FR-041). Nothing is written anywhere but the store.
    pub fn raise(&self, store: &impl RecordStore, clock: &dyn Clock, notice: Notice) -> Raised {
        match raise_with(store, clock, Vec::new(), &notice) {
            Ok(_) => Raised::Stored,
            Err(_) => {
                self.hold(clock, notice);
                Raised::Held
            }
        }
    }

    /// Hold `notice` in memory, for a caller whose change and notice could not be stored together and who
    /// still has to tell the owner why (a failed save, Q-D).
    pub fn hold(&self, clock: &dyn Clock, notice: Notice) {
        let key = self.next.fetch_add(1, Ordering::Relaxed);
        self.held().push(Held {
            key,
            notice,
            raised_at: clock.now(),
        });
    }

    /// Every entry, newest first and then in the order raised (FR-013). A held notice comes after a stored one
    /// raised at the same time. A record that does not read is an unknown entry, with the time it was made,
    /// and hides no other.
    pub fn entries(&self, store: &impl RecordStore) -> Vec<Entry> {
        let mut rows: Vec<(Entry, u64)> = Vec::new();
        for envelope in store.list(Some(ADDRESS)) {
            let parsed = match store.read(envelope.id) {
                Ok(record) => Parsed::of(&record.content),
                Err(Error::NotFound) => continue,
                Err(_) => Parsed::damaged(),
            };
            rows.push((
                Entry {
                    key: EntryKey::Stored(envelope.id),
                    shown: parsed.shown,
                    raised_at: parsed.raised_at.unwrap_or(envelope.created_at),
                },
                parsed.order.unwrap_or(u64::MAX),
            ));
        }
        for held in self.held().iter() {
            rows.push((
                Entry {
                    key: EntryKey::Held(held.key),
                    shown: Shown::Known(held.notice.clone()),
                    raised_at: held.raised_at,
                },
                held.key,
            ));
        }
        rows.sort_by(|(a, a_order), (b, b_order)| {
            b.raised_at
                .cmp(&a.raised_at)
                .then(a.is_held().cmp(&b.is_held()))
                .then(a_order.cmp(b_order))
                .then(a.key.cmp(&b.key))
        });
        rows.into_iter().map(|(entry, _)| entry).collect()
    }

    /// Dismiss one entry. A held notice only leaves memory: it was never stored, and the store that could not
    /// take it may be the one that cannot log.
    pub fn dismiss(&self, store: &impl RecordStore, key: EntryKey) -> Result<(), Error> {
        match key {
            EntryKey::Stored(id) => dismiss(store, id),
            EntryKey::Held(number) => {
                let mut held = self.held();
                let before = held.len();
                held.retain(|h| h.key != number);
                if held.len() == before {
                    Err(Error::NotFound)
                } else {
                    Ok(())
                }
            }
        }
    }
}
