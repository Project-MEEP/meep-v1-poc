//! When a store is "empty" for a restore (spec 010 FR-042, T021; D208; spec 002 FR-017). A store that holds only
//! settings, and the log entries they make themselves, is empty. Any record is not, nor is any other history, nor
//! a store Meep cannot read; where the history cannot tell them apart, the store is not empty. Every store here is
//! made by the product's own settings code over the fake store. Needs the `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::change_log::ChainHash;
use meep_core::clock::FixedClock;
use meep_core::detail::{DetailValue, NoticeMark};
use meep_core::errors::Error;
use meep_core::fragment::{LogHead, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::log::Entry;
use meep_core::ports::{
    Actor, ChangeLog, Envelope, EventKind, FoundationLog, KeyCustody, LogEntryView, Outcome,
    Provenance, Record, RecordStore,
};
use meep_core::rescue::KeptArchive;
use meep_core::restore::{MOST_OWN_ENTRIES, entries_are_settings_own, store_is_empty};
use meep_core::testing::{FakeSnapshot, FakeStore};
use meep_core::ui::settings::{self, Choice, Theme};
use meep_core::ui::tray;
use std::sync::Arc;
use time::OffsetDateTime;
use time::macros::datetime;

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const SETTINGS_CAPITALS: &str = "ALPHA.MEEP.PERSONAL.INTERFACE.SETTINGS";
const SETTINGS_LONGER: &str = "Alpha.Meep.Personal.Interface.SettingsOld";

fn new_store() -> FakeStore {
    let clock = FixedClock::new(datetime!(2027-01-01 08:00 UTC));
    let store = FakeStore::new(Arc::new(clock));
    for address in [settings::ADDRESS, NOTES, SETTINGS_LONGER] {
        store
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    store
}

fn choose(store: &FakeStore, theme: Theme) {
    settings::change(store, Choice::Theme(theme)).unwrap();
}

/// A store with the settings record, chosen once and changed once.
fn with_settings() -> FakeStore {
    let store = new_store();
    choose(&store, Theme::Dark);
    choose(&store, Theme::Light);
    store
}

fn settings_id(store: &FakeStore) -> RecordId {
    store.list(Some(settings::ADDRESS))[0].id
}

fn save(store: &FakeStore, address: &str) -> RecordId {
    store
        .save(address, b"{}".to_vec(), Provenance::Entered, vec![])
        .unwrap()
        .id
}

fn empty(store: &FakeStore) -> bool {
    store_is_empty(&store.snapshot())
}

fn entries(store: &FakeStore) -> Vec<LogEntryView> {
    store.snapshot().log_entries_after_first().unwrap()
}

/// Another snapshot with what a test changes: states that the fake cannot reach.
struct Stand {
    inner: FakeSnapshot,
    damaged: bool,
    head: Option<LogHead>,
    entries: Option<Vec<LogEntryView>>,
}

impl Stand {
    fn of(store: &FakeStore) -> Stand {
        let inner = store.snapshot();
        Stand {
            damaged: false,
            head: inner.log_head(),
            entries: inner.log_entries_after_first(),
            inner,
        }
    }
}

impl Snapshot for Stand {
    fn as_of(&self) -> OffsetDateTime {
        self.inner.as_of()
    }
    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        self.inner.list(address_prefix)
    }
    fn read(&self, id: RecordId) -> Result<Record, Error> {
        self.inner.read(id)
    }
    fn account_id(&self) -> AccountId {
        self.inner.account_id()
    }
    fn log_head(&self) -> Option<LogHead> {
        self.head
    }
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        self.inner.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.inner.left_out()
    }
    fn opened_read_only_for_damage(&self) -> bool {
        self.damaged
    }
    fn key_destroyed(&self) -> &[RecordId] {
        self.inner.key_destroyed()
    }
    fn log_entries_after_first(&self) -> Option<Vec<LogEntryView>> {
        self.entries.clone()
    }
    fn old_archive(&self, limit: u64) -> Result<Option<KeptArchive>, Error> {
        self.inner.old_archive(limit)
    }
    fn note(&self, entry: Entry) {
        self.inner.note(entry);
    }
}

// ---- What is empty -------------------------------------------------------------------------------------------

#[test]
fn a_new_store_is_empty() {
    assert!(empty(&new_store()));
}

/// FR-042 (break: a record at the settings address, or its `record_updated`, counts).
#[test]
fn a_store_with_only_settings_is_empty() {
    let store = new_store();
    choose(&store, Theme::Dark);
    assert!(empty(&store));
    choose(&store, Theme::Light);
    assert!(empty(&store), "after a second choice");
}

// ---- What is not ---------------------------------------------------------------------------------------------

/// FR-042 (break: records ignored once settings exist; break: history judged by the records that are left).
#[test]
fn an_ordinary_record_makes_it_not_empty_also_once_deleted() {
    let store = with_settings();
    let id = save(&store, NOTES);
    assert!(!empty(&store));
    store.delete(id, vec![]).unwrap();
    assert!(store.list(Some(NOTES)).is_empty());
    assert!(!empty(&store), "its history is left");
}

/// FR-042 (break: a deletion of settings taken for theirs): Meep never deletes settings.
#[test]
fn a_deleted_settings_record_is_not_empty() {
    let store = with_settings();
    store.delete(settings_id(&store), vec![]).unwrap();
    assert!(!empty(&store));
}

/// FR-042, FR-014 (break: a dismissal taken for the settings' own): what was dismissed already counts, so
/// dismissing it changes nothing.
#[test]
fn a_backup_that_was_dismissed_in_the_tray_is_not_empty() {
    let store = with_settings();
    store
        .append(
            EventKind::new("backup_made"),
            None,
            vec![
                DetailValue::AsOf(datetime!(2027-01-01 08:00 UTC)),
                DetailValue::Notice(NoticeMark::Raised),
            ],
        )
        .unwrap();
    assert!(!empty(&store), "backup_made");
    let seq = entries(&store).last().unwrap().seq;
    tray::dismiss(&store, seq).unwrap();
    assert!(!empty(&store), "dismissed");
}

/// FR-042 (break: another kind is skipped, or taken for the settings' by its alias): a restore's entry, a
/// backup's and one of a kind nobody here makes, about the settings record or about none.
#[test]
fn an_entry_of_another_kind_makes_it_not_empty() {
    for kind in [
        "restored_from_backup",
        "restored_from_rescue_backup",
        "backup_made",
        "future_kind",
    ] {
        for about_settings in [true, false] {
            let store = with_settings();
            let _ = store.register_kind(EventKind::new(kind), &[]);
            let about = about_settings.then(|| settings_id(&store));
            store.append(EventKind::new(kind), about, vec![]).unwrap();
            assert!(!empty(&store), "{kind}, {about_settings}");
        }
    }
}

/// FR-042, D197 (break: a record that does not read counts as empty).
#[test]
fn settings_that_cannot_be_read_are_not_empty() {
    let store = with_settings();
    let id = settings_id(&store);
    let mut unread = store.snapshot();
    unread.set_unreadable(id);
    assert!(!store_is_empty(&unread), "listed, does not read");
    let mut left = store.snapshot();
    left.leave_out(id);
    assert!(!store_is_empty(&left), "left out");
    let mut unlisted = store.snapshot();
    unlisted.set_left_out(1);
    assert!(!store_is_empty(&unlisted), "a row that is in no list");
    store.destroy_record_key(id).unwrap();
    assert!(!empty(&store), "key destroyed");
}

/// FR-042, D197 (break: read-only for damage not asked).
#[test]
fn a_store_opened_read_only_for_damage_is_not_empty() {
    for store in [new_store(), with_settings()] {
        let mut stand = Stand::of(&store);
        assert!(store_is_empty(&stand), "the stand-in alone changes nothing");
        stand.damaged = true;
        assert!(!store_is_empty(&stand));
    }
}

/// FR-042 (break: a history that cannot be read is taken for an empty one).
#[test]
fn a_history_that_cannot_be_read_is_not_empty() {
    let mut stand = Stand::of(&with_settings());
    stand.entries = None;
    assert!(!store_is_empty(&stand));
    let mut new = Stand::of(&new_store());
    new.entries = None;
    assert!(store_is_empty(&new), "a new store has nothing to read");
}

/// D152, WDP-7c N2: a store with no log head is broken.
#[test]
fn a_store_with_no_log_head_is_not_empty() {
    let mut stand = Stand::of(&new_store());
    stand.head = None;
    assert!(!store_is_empty(&stand));
}

/// FR-042 (break: the address compared without case, or by its start): by the history, and, with the head pinned
/// to a new store's, by the records alone.
#[test]
fn an_address_that_only_looks_like_the_settings_is_an_ordinary_record() {
    let genesis = new_store().snapshot().log_head();
    for (address, own) in [
        (settings::ADDRESS, true),
        (SETTINGS_CAPITALS, false),
        (SETTINGS_LONGER, false),
    ] {
        let store = new_store();
        save(&store, address);
        assert_eq!(empty(&store), own, "{address}");
        let last = entries(&store).len() as u64;
        let by_history = entries_are_settings_own(&entries(&store), last);
        assert_eq!(by_history, own, "{address}: the history alone");
        let mut stand = Stand::of(&store);
        stand.head = genesis;
        assert_eq!(store_is_empty(&stand), own, "{address}: the records alone");
    }
}

/// FR-042 (break: actor, outcome or kind not checked). The fake cannot write such an entry.
#[test]
fn an_entry_that_differs_in_one_member_is_not_theirs() {
    let found = entries(&with_settings());
    let last = found.len() as u64;
    assert!(entries_are_settings_own(&found, last));
    let changed = |change: fn(&mut LogEntryView)| {
        let mut entries = found.clone();
        change(&mut entries[0]);
        entries_are_settings_own(&entries, last)
    };
    assert!(!changed(|entry| entry.actor = Actor::System));
    assert!(!changed(|entry| entry.outcome = Outcome::Failed));
    assert!(!changed(|entry| entry.outcome = Outcome::Refused));
    assert!(!changed(|entry| entry.record_alias = None));
    let mut last_of_another_kind = found.clone();
    last_of_another_kind[1].kind = EventKind::new("future_kind");
    assert!(!entries_are_settings_own(&last_of_another_kind, last));
}

/// FR-042 (break: an update accepted without its `record_created`; break: the count or order not checked).
#[test]
fn entries_that_are_not_the_whole_history_prove_nothing() {
    let store = with_settings();
    choose(&store, Theme::Device);
    let found = entries(&store);
    assert_eq!(found.len(), 3, "created, then updated twice");
    assert!(entries_are_settings_own(&found, 3));
    assert!(!entries_are_settings_own(&found, 4), "the head is further");
    assert!(!entries_are_settings_own(&found[1..], 2), "no first");
    let gap = [found[0].clone(), found[2].clone()];
    assert!(!entries_are_settings_own(&gap, 2));
    let swapped = [found[0].clone(), found[2].clone(), found[1].clone()];
    assert!(!entries_are_settings_own(&swapped, 3));
    assert!(!entries_are_settings_own(&[], 1));
    let mut orphan = found;
    orphan[1].record_alias = Some("synthetic".to_string());
    assert!(!entries_are_settings_own(&orphan, 3), "another alias");
}

/// FR-042 (break: the bound on the walk removed): the count is right, so only the bound decides.
#[test]
fn a_history_longer_than_the_bound_is_not_empty() {
    let store = with_settings();
    let long = |count: u64| {
        let mut stand = Stand::of(&store);
        let pair = entries(&store);
        let updates = (2..=count).map(|seq| LogEntryView {
            seq,
            ..pair[1].clone()
        });
        stand.entries = Some(std::iter::once(pair[0].clone()).chain(updates).collect());
        stand.head = stand.head.map(|head| LogHead { seq: count, ..head });
        store_is_empty(&stand)
    };
    assert!(long(MOST_OWN_ENTRIES), "at the bound");
    assert!(!long(MOST_OWN_ENTRIES + 1), "one past the bound");
}
