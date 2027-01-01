//! When a store is "empty" for a restore (spec 010 FR-042, T021; D208; spec 002 FR-017). A store that holds only
//! settings and notices, and the log entries they make themselves, is empty. Any record is not, nor is any other
//! history, nor a store Meep cannot read; where the history cannot tell them apart, the store is not empty.
//! Every store here is made by the product's own settings and notices code over the fake store. Needs the
//! `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::detail::{DetailValue, NoticeId};
use meep_core::errors::Error;
use meep_core::fragment::{LogHead, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::ports::{
    Actor, ChangeLog, Envelope, Event, EventKind, FoundationLog, KeyCustody, LogEntryView, Outcome,
    Provenance, Record, RecordStore,
};
use meep_core::restore::{entries_are_own, store_is_empty};
use meep_core::testing::{FakeSnapshot, FakeStore};
use meep_core::ui::notices::{self, ArgKind, ArgValue, Notice, params_of, raise_with};
use meep_core::ui::settings::{self, Choice, Theme};
use std::sync::Arc;
use time::OffsetDateTime;
use time::macros::datetime;

const T0: OffsetDateTime = datetime!(2027-01-01 08:00 UTC);
const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const SETTINGS_CAPITALS: &str = "ALPHA.MEEP.PERSONAL.INTERFACE.SETTINGS";
const SETTINGS_LONGER: &str = "Alpha.Meep.Personal.Interface.SettingsOld";
const NOTICES_LONGER: &str = "Alpha.Meep.Personal.Interface.Notices-Old";

struct Rig {
    clock: Arc<FixedClock>,
    store: FakeStore,
}

fn rig() -> Rig {
    let clock = Arc::new(FixedClock::new(T0));
    let store = FakeStore::new(clock.clone());
    for address in [
        settings::ADDRESS,
        notices::ADDRESS,
        NOTES,
        SETTINGS_LONGER,
        NOTICES_LONGER,
    ] {
        store
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    Rig { clock, store }
}

fn notice(id: NoticeId) -> Notice {
    let args = params_of(id)
        .iter()
        .map(|(name, kind)| {
            let value = match kind {
                ArgKind::Time => ArgValue::Time(T0),
            };
            (*name, value)
        })
        .collect();
    Notice::new(id, args).unwrap()
}

/// The settings record, made by choosing a theme.
fn settings_record(rig: &Rig) -> RecordId {
    settings::change(&rig.store, Choice::Theme(Theme::Dark)).unwrap();
    rig.store.list(Some(settings::ADDRESS))[0].id
}

/// One stored notice, raised as the product raises it.
fn notice_record(rig: &Rig, id: NoticeId) -> RecordId {
    let saved = raise_with(&rig.store, rig.clock.as_ref(), Vec::new(), &notice(id)).unwrap();
    saved.last().unwrap().id
}

fn ordinary_record(rig: &Rig) -> RecordId {
    rig.store
        .save(
            NOTES,
            b"synthetic note".to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap()
        .id
}

fn empty(rig: &Rig) -> bool {
    store_is_empty(&rig.store.snapshot())
}

fn dismissal(notice: NoticeId) -> Event {
    Event {
        kind: EventKind::new("notice_dismissed"),
        details: vec![DetailValue::NoticeId(notice)],
    }
}

/// A snapshot that is another's, with what a test changes: whether the store was opened read-only for damage, and
/// whether its history can be read at all.
struct Stand<'a> {
    inner: &'a FakeSnapshot,
    read_only_for_damage: bool,
    history_readable: bool,
}

impl Snapshot for Stand<'_> {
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
        self.inner.log_head()
    }
    fn log_hash_at(&self, seq: u64) -> Result<Option<meep_core::change_log::ChainHash>, Error> {
        self.inner.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.inner.left_out()
    }
    fn opened_read_only_for_damage(&self) -> bool {
        self.read_only_for_damage
    }
    fn key_destroyed(&self) -> &[RecordId] {
        self.inner.key_destroyed()
    }
    fn log_entries_after_first(&self) -> Option<Vec<LogEntryView>> {
        self.history_readable
            .then(|| self.inner.log_entries_after_first())
            .flatten()
    }
    fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
        self.inner.old_archive(limit)
    }
}

// ---- What is empty -------------------------------------------------------------------------------------------

/// FR-042 (break: the first rule kept, any entry after the first counts): a new store is empty.
#[test]
fn a_new_store_is_empty() {
    assert!(empty(&rig()));
}

/// FR-042 (break: a record at the settings address counts): only settings is empty, also after a second change
/// (`record_updated`).
#[test]
fn a_store_with_only_settings_is_empty() {
    let rig = rig();
    settings_record(&rig);
    assert!(empty(&rig));
    settings::change(&rig.store, Choice::Theme(Theme::Light)).unwrap();
    assert!(empty(&rig), "after a second choice");
}

/// FR-042 (break: a notice record counts): only notices is empty, every kind of notice.
#[test]
fn a_store_with_only_notices_is_empty() {
    let rig = rig();
    for id in NoticeId::ALL {
        notice_record(&rig, *id);
    }
    assert!(empty(&rig));
}

/// FR-042 (break: the log of a dismissal counts; break: a notice left undismissed is judged like one dismissed):
/// a dismissed notice leaves `record_created`, `record_deleted` and `notice_dismissed`, and the store is still empty.
#[test]
fn a_store_with_only_notices_is_empty_after_one_was_dismissed() {
    let rig = rig();
    let first = notice_record(&rig, NoticeId::BackupMade);
    let second = notice_record(&rig, NoticeId::SaveFailed);
    notices::dismiss(&rig.store, first).unwrap();
    assert!(empty(&rig), "one dismissed, one left");
    notices::dismiss(&rig.store, second).unwrap();
    assert!(rig.store.list(None).is_empty());
    assert!(empty(&rig), "all dismissed");
}

/// FR-042: settings and notices together, dismissed or not.
#[test]
fn a_store_with_settings_and_notices_is_empty() {
    let rig = rig();
    settings_record(&rig);
    let id = notice_record(&rig, NoticeId::BackupFailed);
    assert!(empty(&rig));
    notices::dismiss(&rig.store, id).unwrap();
    settings::change(&rig.store, Choice::Theme(Theme::Light)).unwrap();
    assert!(empty(&rig));
}

// ---- What is not ---------------------------------------------------------------------------------------------

/// The four things that each make a store not empty when added to `rig`, in the three shapes of a store that is
/// empty otherwise: settings, notices (one dismissed), both.
fn shapes() -> Vec<(&'static str, Rig)> {
    let only_settings = rig();
    settings_record(&only_settings);
    let only_notices = rig();
    let gone = notice_record(&only_notices, NoticeId::BackupMade);
    notice_record(&only_notices, NoticeId::SaveFailed);
    notices::dismiss(&only_notices.store, gone).unwrap();
    let both = rig();
    settings_record(&both);
    notice_record(&both, NoticeId::BackupFailed);
    vec![
        ("settings", only_settings),
        ("notices", only_notices),
        ("both", both),
    ]
}

/// FR-042 (break: records ignored once settings or notices exist): one ordinary record makes each shape not empty.
#[test]
fn one_ordinary_record_makes_it_not_empty() {
    for (shape, rig) in shapes() {
        assert!(empty(&rig), "{shape}: empty before");
        ordinary_record(&rig);
        assert!(!empty(&rig), "{shape}");
    }
}

/// FR-042 (break: history judged by the records that are left): a deleted ordinary record leaves only history, and
/// that history is not the entries of settings and notices.
#[test]
fn a_deleted_ordinary_record_makes_it_not_empty() {
    for (shape, rig) in shapes() {
        let id = ordinary_record(&rig);
        rig.store.delete(id, vec![]).unwrap();
        assert_eq!(rig.store.list(Some(NOTES)).len(), 0);
        assert!(!empty(&rig), "{shape}");
    }
}

/// FR-042 (break: a deletion that carries `notice_dismissed` is taken for a notice's): any deletion may carry the
/// event, so by its kind it proves nothing; the record it deleted was made at another address.
#[test]
fn a_deleted_ordinary_record_that_carries_notice_dismissed_is_not_a_notice() {
    for (shape, rig) in shapes() {
        let id = ordinary_record(&rig);
        rig.store
            .delete(id, vec![dismissal(NoticeId::BackupMade)])
            .unwrap();
        assert!(!empty(&rig), "{shape}");
    }
}

/// FR-042 (break: a deleted settings record is taken for a dismissed notice): settings are never deleted by
/// Meep, so a deletion of them, even with the event, is not theirs.
#[test]
fn a_deleted_settings_record_is_not_empty() {
    let rig = rig();
    let id = settings_record(&rig);
    rig.store
        .delete(id, vec![dismissal(NoticeId::BackupMade)])
        .unwrap();
    assert!(!empty(&rig));
    let rig = self::rig();
    let id = settings_record(&rig);
    rig.store.delete(id, vec![]).unwrap();
    assert!(!empty(&rig));
}

/// FR-042 (break: a notice deleted without its dismissal is accepted): only dismissing deletes a notice.
#[test]
fn a_notice_deleted_without_a_dismissal_is_not_empty() {
    let rig = rig();
    let id = notice_record(&rig, NoticeId::BackupMade);
    rig.store.delete(id, vec![]).unwrap();
    assert!(!empty(&rig));
}

/// FR-042 (break: `notice_dismissed` is taken for the entry of any alias): one standing alone, as
/// `record_notice_dismissed` writes it, is about no record, so it is not the deletion's.
#[test]
fn a_notice_dismissed_entry_with_no_record_is_not_empty() {
    for (shape, rig) in shapes() {
        meep_core::change_log::record_notice_dismissed(&rig.store, NoticeId::SaveFailed).unwrap();
        assert!(!empty(&rig), "{shape}");
    }
}

/// FR-042, D197 (break: a record that does not read counts as empty): a settings record that cannot be read, and a
/// notice whose key is gone, make each shape not empty.
#[test]
fn a_record_that_cannot_be_read_makes_it_not_empty() {
    for (shape, rig) in shapes() {
        let snapshot = rig.store.snapshot();
        let own = snapshot.list(None)[0].id;
        let mut broken = rig.store.snapshot();
        broken.set_unreadable(own);
        assert!(!store_is_empty(&broken), "{shape}: listed, does not read");
        let mut left = rig.store.snapshot();
        left.leave_out(own);
        assert!(!store_is_empty(&left), "{shape}: left out");
        rig.store.destroy_record_key(own).unwrap();
        assert!(!empty(&rig), "{shape}: key destroyed");
    }
}

/// FR-042 (break: the count of rows left out ignored): rows that could not even be listed count.
#[test]
fn a_row_that_is_left_out_makes_it_not_empty() {
    for (shape, rig) in shapes() {
        let mut snapshot = rig.store.snapshot();
        snapshot.set_left_out(1);
        assert!(!store_is_empty(&snapshot), "{shape}");
    }
}

/// FR-042, D197 (break: read-only for damage not asked): a store opened read-only because start-up found damage is
/// not empty, whatever it still shows.
#[test]
fn a_store_opened_read_only_for_damage_is_not_empty() {
    for (shape, rig) in shapes() {
        let inner = rig.store.snapshot();
        let sound = Stand {
            inner: &inner,
            read_only_for_damage: false,
            history_readable: true,
        };
        assert!(
            store_is_empty(&sound),
            "{shape}: the stand-in alone changes nothing"
        );
        let damaged = Stand {
            read_only_for_damage: true,
            ..sound
        };
        assert!(!store_is_empty(&damaged), "{shape}");
    }
}

/// FR-042 (break: a history that cannot be read is taken for an empty one): a snapshot that gives no entries for
/// a log that has some is not empty; without entries after the first there is nothing to read, so it is.
#[test]
fn a_history_that_cannot_be_read_is_not_empty() {
    for (shape, rig) in shapes() {
        let inner = rig.store.snapshot();
        let unread = Stand {
            inner: &inner,
            read_only_for_damage: false,
            history_readable: false,
        };
        assert!(!store_is_empty(&unread), "{shape}");
    }
    let new = rig();
    let inner = new.store.snapshot();
    let unread = Stand {
        inner: &inner,
        read_only_for_damage: false,
        history_readable: false,
    };
    assert!(store_is_empty(&unread), "a new store has nothing to read");
}

/// FR-042 (break: an unknown kind is skipped): an entry of a kind nothing here makes, with or without the alias of
/// a settings record or a notice, is history that is not theirs. So is `backup_made`, which the backup makes, not
/// the notice it raises.
#[test]
fn an_entry_of_another_kind_makes_it_not_empty() {
    for (shape, rig) in shapes() {
        let own = rig.store.list(None)[0].id;
        rig.store
            .register_kind(EventKind::new("future_kind"), &[])
            .unwrap();
        let before = rig.store.read_log(0..u64::MAX).len();
        rig.store
            .append(EventKind::new("future_kind"), Some(own), vec![])
            .unwrap();
        assert!(!empty(&rig), "{shape}: an unknown kind of an own record");
        let fresh = self::rig();
        fresh
            .store
            .register_kind(EventKind::new("future_kind"), &[])
            .unwrap();
        fresh
            .store
            .append(EventKind::new("future_kind"), None, vec![])
            .unwrap();
        assert!(!empty(&fresh), "{shape}: an unknown kind of no record");
        let fresh = self::rig();
        fresh
            .store
            .append(EventKind::new("backup_made"), None, vec![])
            .unwrap();
        assert!(!empty(&fresh), "{shape}: backup_made");
        assert_eq!(rig.store.read_log(0..u64::MAX).len(), before + 1);
    }
}

/// FR-042, #300 (break: a restore's entry, or a backup's with an own record's alias, is taken for theirs): a store
/// that a restore made, or one whose restore is unfinished and so opens read-only without being damaged, has the
/// restore's own entry after its first; and `backup_made` is the backup's. Neither is made by settings or notices,
/// whether it names no record or one of theirs.
#[test]
fn a_restores_entry_and_a_backups_entry_make_it_not_empty() {
    for kind in [
        "restored_from_backup",
        "restored_from_rescue_backup",
        "backup_made",
    ] {
        for (shape, rig) in shapes() {
            let own = rig.store.list(None)[0].id;
            rig.store
                .append(EventKind::new(kind), Some(own), vec![])
                .unwrap();
            assert!(!empty(&rig), "{shape}: {kind} of an own record");
        }
        for (shape, rig) in shapes() {
            rig.store
                .append(EventKind::new(kind), None, vec![])
                .unwrap();
            assert!(!empty(&rig), "{shape}: {kind} of no record");
        }
    }
}

/// FR-042 (break: the address compared without case, or by its start): a record whose address only differs in
/// capitals, and one that merely begins like ours, are ordinary records. (The store compares addresses without
/// case, so these are the same address to it; to the rule they are not ours.)
#[test]
fn an_address_that_only_looks_like_ours_is_an_ordinary_record() {
    for address in [SETTINGS_CAPITALS, SETTINGS_LONGER, NOTICES_LONGER] {
        let rig = rig();
        rig.store
            .save(address, b"{}".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        assert!(!empty(&rig), "{address}");
    }
}

/// FR-042 (break: actor or outcome not checked): an entry that the system wrote, or that did not end ok, is not
/// one settings or notices make. The fake cannot write them, so the walk is given them.
#[test]
fn an_entry_by_the_system_or_that_did_not_end_ok_is_not_theirs() {
    let rig = rig();
    settings_record(&rig);
    let entries = rig.store.snapshot().log_entries_after_first().unwrap();
    let last = u64::try_from(entries.len()).unwrap();
    assert!(entries_are_own(&entries, last));
    let mut system = entries.clone();
    system[0].actor = Actor::System;
    assert!(!entries_are_own(&system, last));
    let mut failed = entries.clone();
    failed[0].outcome = Outcome::Failed;
    assert!(!entries_are_own(&failed, last));
    let mut refused = entries;
    refused[0].outcome = Outcome::Refused;
    assert!(!entries_are_own(&refused, last));
}

/// FR-042 (break: the count or order of entries not checked): entries that are not exactly seq 1 to the head, in
/// order, are not the whole history.
#[test]
fn entries_with_a_gap_or_out_of_order_are_not_the_history() {
    let rig = rig();
    settings_record(&rig);
    settings::change(&rig.store, Choice::Theme(Theme::Light)).unwrap();
    settings::change(&rig.store, Choice::Theme(Theme::Device)).unwrap();
    let entries = rig.store.snapshot().log_entries_after_first().unwrap();
    let last = u64::try_from(entries.len()).unwrap();
    assert_eq!(last, 3, "created, then updated twice");
    assert!(entries_are_own(&entries, last));
    assert!(!entries_are_own(&entries, last + 1), "the head is further");
    assert!(
        !entries_are_own(&entries[1..], last),
        "the first is missing"
    );
    let mut gap = entries.clone();
    gap.remove(1);
    assert!(!entries_are_own(&gap, last));
    let mut swapped = entries;
    swapped.swap(1, 2);
    assert!(!entries_are_own(&swapped, last));
    assert!(!entries_are_own(&[], 1));
}

/// A snapshot of a store that holds the settings record, whose log is `entries` that settings make themselves, built
/// here so that a long history costs nothing: the created entry, then updates.
struct Long<'a> {
    inner: &'a FakeSnapshot,
    head: LogHead,
    entries: Vec<LogEntryView>,
}

impl Long<'_> {
    fn of(inner: &FakeSnapshot, count: u64) -> Long<'_> {
        let address = DetailValue::Address(Address::parse(settings::ADDRESS).unwrap());
        let entries = (1..=count)
            .map(|seq| LogEntryView {
                seq,
                ts: T0,
                record_alias: Some("synthetic".to_string()),
                actor: Actor::Owner,
                outcome: Outcome::Ok,
                kind: EventKind::new(if seq == 1 {
                    "record_created"
                } else {
                    "record_updated"
                }),
                details: vec![address.clone()],
            })
            .collect();
        let mut head = inner.log_head().unwrap();
        head.seq = count;
        Long {
            inner,
            head,
            entries,
        }
    }
}

impl Snapshot for Long<'_> {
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
        Some(self.head)
    }
    fn log_hash_at(&self, seq: u64) -> Result<Option<meep_core::change_log::ChainHash>, Error> {
        self.inner.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.inner.left_out()
    }
    fn opened_read_only_for_damage(&self) -> bool {
        false
    }
    fn key_destroyed(&self) -> &[RecordId] {
        self.inner.key_destroyed()
    }
    fn log_entries_after_first(&self) -> Option<Vec<LogEntryView>> {
        Some(self.entries.clone())
    }
    fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
        self.inner.old_archive(limit)
    }
}

/// FR-042 (break: the bound on the walk removed): a history of `MOST_OWN_ENTRIES` entries that are all settings' own
/// is empty, and one more is not. The count is right, so only the bound decides.
#[test]
fn a_history_longer_than_the_bound_is_not_empty() {
    let rig = rig();
    settings_record(&rig);
    let inner = rig.store.snapshot();
    let most = meep_core::restore::MOST_OWN_ENTRIES;
    assert!(store_is_empty(&Long::of(&inner, most)), "at the bound");
    assert!(
        !store_is_empty(&Long::of(&inner, most + 1)),
        "one past the bound"
    );
}

/// A snapshot that reports a new store's genesis head whatever its log holds, so that the history clause says
/// "empty" and only the records can decide (as `WithHead` in meep-backup's tests).
struct Genesis<'a> {
    inner: &'a FakeSnapshot,
    head: Option<LogHead>,
}

impl Snapshot for Genesis<'_> {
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
    fn log_hash_at(&self, seq: u64) -> Result<Option<meep_core::change_log::ChainHash>, Error> {
        self.inner.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.inner.left_out()
    }
    fn opened_read_only_for_damage(&self) -> bool {
        false
    }
    fn key_destroyed(&self) -> &[RecordId] {
        self.inner.key_destroyed()
    }
    fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
        self.inner.old_archive(limit)
    }
}

/// FR-042 (break: the record address compared without case, or by its start): with the history pinned to "empty",
/// a record in other capitals, or at an address that only starts with ours, is not ours, and so the records clause
/// alone makes the store not empty. The settings address itself passes the same stand-in, so it is the address that
/// decides.
#[test]
fn the_record_rule_alone_turns_an_address_that_only_looks_like_ours_down() {
    let genesis = rig().store.snapshot().log_head();
    let passes = |address: &str| {
        let rig = rig();
        rig.store
            .save(address, b"{}".to_vec(), Provenance::Entered, vec![])
            .unwrap();
        let inner = rig.store.snapshot();
        assert_eq!(inner.list(None).len(), 1);
        store_is_empty(&Genesis {
            inner: &inner,
            head: genesis,
        })
    };
    assert!(passes(settings::ADDRESS));
    assert!(passes(notices::ADDRESS));
    for address in [SETTINGS_CAPITALS, SETTINGS_LONGER, NOTICES_LONGER] {
        assert!(!passes(address), "{address}");
    }
}
