//! A fake damaged store for the rescue backup's tests: the fake store's snapshot with what could not be read,
//! warnings and an old history set by the test. Synthetic values only.
#![allow(dead_code, clippy::panic)]

use super::support;
use meep_core::change_log::ChainHash;
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::fragment::{LogHead, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::ports::{Envelope, Record};
use meep_core::rescue::{
    Missing, OldArchive, OldEntries, OldEntry, OldHistory, OldImport, RescueSource, Unread,
};
use meep_core::testing::{FakeSnapshot, FakeStore};
use serde_json::json;
use time::{Duration, OffsetDateTime};

pub struct Damaged {
    pub inner: FakeSnapshot,
    pub clock: FixedClock,
    pub as_of: OffsetDateTime,
    pub damaged: bool,
    pub unread: Unread,
    pub warnings: Vec<(RecordId, &'static str)>,
    pub history: OldHistory,
    /// Every read fails with this.
    pub read_fails: Option<Error>,
}

impl Damaged {
    /// `notes` readable notes and a history with a gap and a duplicate, as found.
    pub fn with_notes(notes: usize) -> Damaged {
        Damaged::of(support::store(notes).0)
    }

    pub fn of(store: FakeStore) -> Damaged {
        Damaged {
            inner: store.snapshot(),
            clock: FixedClock::new(support::taken_at()),
            as_of: support::taken_at(),
            damaged: true,
            unread: Unread {
                records: Vec::new(),
                missing: Missing::Counted(0),
                damaged_part: false,
            },
            warnings: Vec::new(),
            history: OldHistory::Read(OldEntries {
                read_to_end: true,
                entries: vec![entry(0), entry(2), entry(2)],
                earlier: OldArchive::default(),
            }),
            read_fails: None,
        }
    }

    pub fn ids(&self) -> Vec<RecordId> {
        self.inner.list(None).iter().map(|e| e.id).collect()
    }

    /// The old history as found, for a test to change.
    pub fn old(&mut self) -> &mut OldEntries {
        match &mut self.history {
            OldHistory::Read(entries) => entries,
            OldHistory::TooLarge { .. } => panic!("this history was not read"),
        }
    }

    /// Have the store keep `entries` that an earlier rescue restore had imported.
    pub fn keep(&mut self, entries: Vec<OldEntry>) {
        let count = entries.len() as u64;
        self.old().earlier = OldArchive {
            imports: vec![import(count, count)],
            entries,
        };
    }

    /// The same store, looked at `hours` after `support::taken_at()`.
    pub fn taken_later(&mut self, hours: i64) {
        self.as_of = support::taken_at() + Duration::hours(hours);
    }
}

/// A synthetic old entry whose details do not read as JSON.
pub fn entry(seq: i64) -> OldEntry {
    OldEntry {
        seq: json!(seq),
        ts: json!("2026-11-20T08:00:00Z"),
        record_id: json!(null),
        kind: json!("synthetic-old-kind"),
        details: json!("{unreadable"),
        stored_prev_hash: json!("0".repeat(64)),
        stored_hash: json!({"hex": "00ff"}),
        actor: Some(json!("system")),
        outcome: Some(json!("ok")),
        source_as_of: None,
        imported_at: None,
    }
}

/// An import of a whole history of `count` entries, `held` of them still there.
pub fn import(count: u64, held: u64) -> OldImport {
    OldImport {
        source_as_of: Some("2026-11-01T08:00:00Z".to_string()),
        imported_at: Some("2026-11-02T08:00:00Z".to_string()),
        read_to_end: Some(true),
        too_large: Some(false),
        entry_count: Some(count),
        held,
    }
}

impl Snapshot for Damaged {
    fn as_of(&self) -> OffsetDateTime {
        self.as_of
    }
    fn list(&self, prefix: Option<&str>) -> Vec<Envelope> {
        self.inner.list(prefix)
    }
    fn read(&self, id: RecordId) -> Result<Record, Error> {
        match &self.read_fails {
            Some(e) => Err(e.clone()),
            None => self.inner.read(id),
        }
    }
    fn account_id(&self) -> AccountId {
        self.inner.account_id()
    }
    /// A head, so a test sees that the backup claims none.
    fn log_head(&self) -> Option<LogHead> {
        self.inner.log_head()
    }
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        self.inner.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.unread.records.len() as u64
    }
    fn opened_read_only_for_damage(&self) -> bool {
        self.damaged
    }
    fn key_destroyed(&self) -> &[RecordId] {
        &[]
    }
    fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
        self.inner.old_archive(limit)
    }
    fn note(&self, entry: meep_core::log::Entry) {
        self.inner.note(entry);
    }
}

impl RescueSource for Damaged {
    fn unread(&self) -> &Unread {
        &self.unread
    }
    fn warnings(&self) -> &[(RecordId, &'static str)] {
        &self.warnings
    }
    fn old_history(&self) -> &OldHistory {
        &self.history
    }
}
