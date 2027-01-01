//! Notices without a page (spec 010 T036, T038; data-model.md "Notice", FR-012 to FR-016, FR-026, FR-027,
//! FR-041). Needs the `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::detail::{DetailValue, NoticeId};
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_core::ports::{Change, ChangeLog, KeyCustody, Provenance, RecordStore};
use meep_core::testing::FakeStore;
use meep_core::ui::notices::{
    ADDRESS, ArgKind, ArgValue, EntryKey, Notice, Raised, Shown, Tray, dismiss, message_of,
    params_of, raise_with,
};
use meep_core::ui::severity::{Severity, severity_of};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;
use time::Duration;
use time::OffsetDateTime;
use time::macros::datetime;

const T0: OffsetDateTime = datetime!(2027-01-01 08:00 UTC);
const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../meep-web/locales/en/foundation.ftl"
);

struct Rig {
    clock: Arc<FixedClock>,
    store: FakeStore,
}

fn rig() -> Rig {
    let clock = Arc::new(FixedClock::new(T0));
    let store = FakeStore::new(clock.clone());
    for address in [ADDRESS, NOTES] {
        store
            .register_address(Address::parse(address).unwrap())
            .unwrap();
    }
    Rig { clock, store }
}

/// A notice with every value its message names.
fn sample(id: NoticeId) -> Notice {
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

fn kinds(store: &FakeStore, kind: &str) -> usize {
    store
        .read_log(0..u64::MAX)
        .iter()
        .filter(|e| e.kind.as_str() == kind)
        .count()
}

fn save_raw(store: &FakeStore, content: &str) -> meep_core::ids::RecordId {
    store
        .save(ADDRESS, content.into(), Provenance::Entered, vec![])
        .unwrap()
        .id
}

fn ids(tray: &Tray, store: &FakeStore) -> Vec<Option<NoticeId>> {
    tray.entries(store)
        .iter()
        .map(|entry| match &entry.shown {
            Shown::Known(notice) => Some(notice.id()),
            Shown::Unknown => None,
        })
        .collect()
}

/// FR-027: every notice has a message with its own code, a severity, and exactly the values its text names.
#[test]
fn every_notice_has_its_message_its_severity_and_the_values_its_text_names() {
    let catalog = std::fs::read_to_string(CATALOG).unwrap();
    for id in NoticeId::ALL {
        assert_eq!(message_of(*id).as_str(), id.as_str());
        assert!(MessageId::ALL.contains(&message_of(*id)));
        assert_eq!(sample(*id).severity(), severity_of(message_of(*id)), "{id}");
        let prefix = format!("{} = ", id.as_str());
        let text = catalog
            .lines()
            .find_map(|line| line.strip_prefix(prefix.as_str()))
            .unwrap_or_else(|| panic!("{id} has no catalog text"));
        let named: BTreeSet<&str> = text
            .split("{ $")
            .skip(1)
            .filter_map(|rest| rest.split(" }").next())
            .collect();
        let allowed: BTreeSet<&str> = params_of(*id).iter().map(|(name, _)| *name).collect();
        assert_eq!(named, allowed, "{id}");
    }
    assert_eq!(severity_of(MessageId::NoticeNotSaved), Severity::Warning);
    assert_eq!(severity_of(MessageId::NoticeUnknown), Severity::Info);
}

/// FR-026: values are of the kinds the catalog allows, exactly the ones named; nothing else.
#[test]
fn values_outside_what_the_catalog_allows_are_refused() {
    let time = ArgValue::Time(T0);
    assert!(Notice::new(NoticeId::BackupMade, vec![("time", time)]).is_ok());
    let refused = [
        (NoticeId::BackupMade, vec![]),
        (NoticeId::BackupMade, vec![("other", time)]),
        (NoticeId::BackupMade, vec![("time", time), ("time", time)]),
        (NoticeId::BackupMade, vec![("time", time), ("other", time)]),
        (NoticeId::SaveFailed, vec![("time", time)]),
        (NoticeId::BackupFailed, vec![("time", time)]),
    ];
    for (id, args) in refused {
        assert!(Notice::new(id, args).is_err(), "{id}");
    }
    assert!(Notice::new(NoticeId::SaveFailed, vec![]).is_ok());
}

/// FR-012, FR-014: no text of the notice is in the record; only its code, its values, the time and the order.
#[test]
fn a_stored_notice_holds_no_text() {
    let rig = rig();
    let tray = Tray::new();
    let raised = tray.raise(&rig.store, rig.clock.as_ref(), sample(NoticeId::BackupMade));
    assert_eq!(raised, Raised::Stored);
    let envelope = rig.store.list(Some(ADDRESS)).remove(0);
    let content = String::from_utf8(rig.store.read(envelope.id).unwrap().content).unwrap();
    let value: Value = serde_json::from_str(&content).unwrap();
    let members: BTreeSet<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        members,
        BTreeSet::from(["notice", "args", "raised_at", "order"])
    );
    assert_eq!(value["notice"], "backup-made");
    let args: BTreeSet<&str> = value["args"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(args, BTreeSet::from(["time"]));
    assert_eq!(value["args"]["time"], "2027-01-01T08:00:00Z");
    assert!(!content.contains("Backup saved"));
}

/// FR-012: the change and its notice land together.
#[test]
fn a_change_and_its_notice_are_stored_in_one_step() {
    let rig = rig();
    let note = rig
        .store
        .save(NOTES, b"before".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let before = rig.store.read_log(0..u64::MAX).len();
    let update = Change::Update {
        id: note.id,
        expected_updated_at: note.updated_at,
        content: b"after".to_vec(),
        events: vec![],
    };
    let done = raise_with(
        &rig.store,
        rig.clock.as_ref(),
        vec![update],
        &sample(NoticeId::SaveFailed),
    )
    .unwrap();
    assert_eq!(done.len(), 2);
    assert_eq!(rig.store.read(note.id).unwrap().content, b"after");
    assert_eq!(rig.store.list(Some(ADDRESS)).len(), 1);
    // One entry when raised (record_created), and one for the change (record_updated).
    assert_eq!(rig.store.read_log(0..u64::MAX).len(), before + 2);
}

/// FR-012, FR-015: a change that is refused takes its notice with it, and the other way round.
#[test]
fn a_refused_change_leaves_no_notice_and_no_change() {
    let rig = rig();
    let note = rig
        .store
        .save(NOTES, b"before".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let log = rig.store.log_text();
    let stale = Change::Update {
        id: note.id,
        expected_updated_at: note.updated_at - Duration::seconds(5),
        content: b"after".to_vec(),
        events: vec![],
    };
    let error = raise_with(
        &rig.store,
        rig.clock.as_ref(),
        vec![stale],
        &sample(NoticeId::SaveFailed),
    )
    .unwrap_err();
    assert_eq!(error.error, Error::Stale);
    assert_eq!(rig.store.read(note.id).unwrap().content, b"before");
    assert!(rig.store.list(Some(ADDRESS)).is_empty());
    assert_eq!(rig.store.log_text(), log);

    // A notice that cannot be stored takes the change with it: the address is not registered.
    let bare = FakeStore::new(rig.clock.clone());
    bare.register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    let save = Change::Save {
        address: NOTES.to_string(),
        content: b"x".to_vec(),
        provenance: Provenance::Entered,
        events: vec![],
    };
    assert!(
        raise_with(
            &bare,
            rig.clock.as_ref(),
            vec![save],
            &sample(NoticeId::SaveFailed)
        )
        .is_err()
    );
    assert!(bare.list(None).is_empty());
}

/// FR-013: newest first by the time raised, and then in the order raised.
#[test]
fn entries_are_newest_first_and_then_in_the_order_raised() {
    let rig = rig();
    let tray = Tray::new();
    let raise = |id| {
        tray.raise(&rig.store, rig.clock.as_ref(), sample(id));
    };
    raise(NoticeId::BackupFailed);
    raise(NoticeId::SaveFailed);
    rig.clock.set(T0 + Duration::hours(1));
    raise(NoticeId::BackupMade);
    rig.clock.set(T0 - Duration::hours(1));
    raise(NoticeId::BackupFailed);
    assert_eq!(
        ids(&tray, &rig.store),
        vec![
            Some(NoticeId::BackupMade),
            Some(NoticeId::BackupFailed),
            Some(NoticeId::SaveFailed),
            Some(NoticeId::BackupFailed)
        ]
    );
    let times: Vec<OffsetDateTime> = tray
        .entries(&rig.store)
        .iter()
        .map(|e| e.raised_at)
        .collect();
    assert_eq!(
        times,
        vec![T0 + Duration::hours(1), T0, T0, T0 - Duration::hours(1)]
    );
}

/// data-model.md: an ID of a newer Meep, or damage, shows as one neutral entry with its time, can be
/// dismissed, and hides no other notice (FR-013).
#[test]
fn a_notice_this_version_cannot_read_is_one_neutral_entry_and_hides_no_other() {
    let contents = [
        r#"{"notice":"from-the-future","args":{},"raised_at":"2027-01-01T09:00:00Z","order":0}"#,
        r#"{"notice":"backup-made","args":{"time":"not a time"},"raised_at":"2027-01-01T09:00:00Z","order":0}"#,
        r#"{"notice":"backup-made","args":{}}"#,
        r#"{"notice":"save-failed","args":{"extra":1}}"#,
        r#"{"notice":5}"#,
        "not json",
        "[1]",
        "",
    ];
    for content in contents {
        let rig = rig();
        let tray = Tray::new();
        let unknown = save_raw(&rig.store, content);
        tray.raise(&rig.store, rig.clock.as_ref(), sample(NoticeId::SaveFailed));
        let entries = tray.entries(&rig.store);
        assert_eq!(entries.len(), 2, "{content}");
        let strange = entries
            .iter()
            .find(|e| e.key == EntryKey::Stored(unknown))
            .unwrap();
        assert_eq!(strange.shown, Shown::Unknown, "{content}");
        assert_eq!(strange.message(), MessageId::NoticeUnknown);
        assert_eq!(strange.severity(), Severity::Info);
        assert!(!strange.is_held());
        assert!(
            entries
                .iter()
                .any(|e| e.shown == Shown::Known(sample(NoticeId::SaveFailed)))
        );
        tray.dismiss(&rig.store, strange.key).unwrap();
        assert_eq!(tray.entries(&rig.store).len(), 1, "{content}");
        // Every dismissal leaves exactly one entry, with no detail when the code is not one this version knows.
        assert_eq!(kinds(&rig.store, "notice_dismissed"), 1, "{content}");
    }
}

/// An entry that shows no time of its own shows the time its record was made.
#[test]
fn an_unknown_entry_shows_the_time_in_it_or_else_the_time_it_was_made() {
    let rig = rig();
    let tray = Tray::new();
    save_raw(
        &rig.store,
        r#"{"notice":"from-the-future","raised_at":"2027-01-01T09:00:00Z"}"#,
    );
    save_raw(&rig.store, "not json");
    let times: BTreeSet<OffsetDateTime> = tray
        .entries(&rig.store)
        .iter()
        .map(|e| e.raised_at)
        .collect();
    assert_eq!(times, BTreeSet::from([T0, datetime!(2027-01-01 09:00 UTC)]));
}

/// FR-014, SC-004: a dismissal deletes the record, destroys its key and leaves exactly one entry, with the
/// notice's ID and nothing else.
#[test]
fn a_dismissal_deletes_the_record_and_leaves_exactly_one_entry() {
    let rig = rig();
    let tray = Tray::new();
    tray.raise(&rig.store, rig.clock.as_ref(), sample(NoticeId::BackupMade));
    let key = tray.entries(&rig.store).remove(0).key;
    let EntryKey::Stored(id) = key else {
        panic!("a stored notice")
    };
    let before = rig.store.read_log(0..u64::MAX).len();
    tray.dismiss(&rig.store, key).unwrap();
    assert!(tray.entries(&rig.store).is_empty());
    assert!(matches!(rig.store.read(id), Err(Error::NotFound)));
    assert_eq!(kinds(&rig.store, "notice_dismissed"), 1);
    assert_eq!(kinds(&rig.store, "record_deleted"), 1);
    // Two entries when dismissed: the deletion and the dismissal.
    assert_eq!(rig.store.read_log(0..u64::MAX).len(), before + 2);
    let entry = rig
        .store
        .read_log(0..u64::MAX)
        .into_iter()
        .find(|e| e.kind.as_str() == "notice_dismissed")
        .unwrap();
    assert_eq!(
        entry.details,
        vec![DetailValue::NoticeId(NoticeId::BackupMade)]
    );
    // The same entry again: there is nothing left to dismiss, and no second entry.
    assert_eq!(tray.dismiss(&rig.store, key), Err(Error::NotFound));
    assert_eq!(kinds(&rig.store, "notice_dismissed"), 1);
}

/// FR-015: a dismissal that cannot be recorded leaves the notice where it is, and says why.
#[test]
fn a_dismissal_that_cannot_be_recorded_keeps_the_notice() {
    let rig = rig();
    let tray = Tray::new();
    tray.raise(&rig.store, rig.clock.as_ref(), sample(NoticeId::SaveFailed));
    let key = tray.entries(&rig.store).remove(0).key;
    let log = rig.store.log_text();
    rig.store.set_read_only(true);
    assert_eq!(tray.dismiss(&rig.store, key), Err(Error::StoreReadOnly));
    rig.store.set_read_only(false);
    assert_eq!(tray.entries(&rig.store).len(), 1);
    assert_eq!(rig.store.log_text(), log);
}

/// A dismissal reaches notices only, whatever id it is given.
#[test]
fn dismissing_deletes_nothing_that_is_no_notice() {
    let rig = rig();
    let note = rig
        .store
        .save(NOTES, b"keep".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    assert_eq!(dismiss(&rig.store, note.id), Err(Error::NotFound));
    assert_eq!(rig.store.read(note.id).unwrap().content, b"keep");
    assert_eq!(kinds(&rig.store, "notice_dismissed"), 0);
}

/// FR-041: a notice that cannot be stored is held in memory, says so, stores nothing, and can be dismissed.
#[test]
fn a_notice_that_cannot_be_stored_is_held_until_meep_closes() {
    let rig = rig();
    let tray = Tray::new();
    let log = rig.store.log_text();
    rig.store.set_read_only(true);
    let raised = tray.raise(&rig.store, rig.clock.as_ref(), sample(NoticeId::SaveFailed));
    assert_eq!(raised, Raised::Held);
    let entries = tray.entries(&rig.store);
    assert_eq!(entries.len(), 1);
    assert!(entries[0].is_held());
    assert_eq!(entries[0].message(), MessageId::SaveFailed);
    assert_eq!(entries[0].raised_at, T0);
    rig.store.set_read_only(false);
    assert!(rig.store.list(None).is_empty());
    assert_eq!(rig.store.log_text(), log);
    // It is shown beside a stored one, and leaves with a dismissal, which writes nothing.
    tray.raise(
        &rig.store,
        rig.clock.as_ref(),
        sample(NoticeId::BackupFailed),
    );
    assert_eq!(tray.entries(&rig.store).len(), 2);
    tray.dismiss(&rig.store, entries[0].key).unwrap();
    assert_eq!(ids(&tray, &rig.store), vec![Some(NoticeId::BackupFailed)]);
    assert_eq!(
        tray.dismiss(&rig.store, entries[0].key),
        Err(Error::NotFound)
    );
    assert_eq!(kinds(&rig.store, "notice_dismissed"), 0);
    // A new Meep has no memory of it.
    assert!(Tray::new().entries(&rig.store).iter().all(|e| !e.is_held()));
}

/// FR-013: notices raised at one instant keep the order raised, however many there are.
#[test]
fn many_notices_raised_at_one_instant_keep_the_order_raised() {
    let rig = rig();
    let tray = Tray::new();
    for n in 0..30 {
        let time = ArgValue::Time(T0 + Duration::seconds(n));
        let notice = Notice::new(NoticeId::BackupMade, vec![("time", time)]).unwrap();
        tray.raise(&rig.store, rig.clock.as_ref(), notice);
    }
    let seen: Vec<OffsetDateTime> = tray
        .entries(&rig.store)
        .iter()
        .map(|entry| match &entry.shown {
            Shown::Known(notice) => match notice.args().get("time") {
                Some(ArgValue::Time(t)) => *t,
                None => T0,
            },
            Shown::Unknown => T0,
        })
        .collect();
    let expected: Vec<OffsetDateTime> = (0..30).map(|n| T0 + Duration::seconds(n)).collect();
    assert_eq!(seen, expected);
}

/// Held notices come after stored ones raised at the same time, and keep the order raised among themselves.
#[test]
fn held_notices_follow_stored_ones_of_the_same_time_in_the_order_raised() {
    let rig = rig();
    let tray = Tray::new();
    rig.store.set_read_only(true);
    tray.raise(&rig.store, rig.clock.as_ref(), sample(NoticeId::SaveFailed));
    tray.raise(
        &rig.store,
        rig.clock.as_ref(),
        sample(NoticeId::BackupFailed),
    );
    rig.store.set_read_only(false);
    tray.raise(&rig.store, rig.clock.as_ref(), sample(NoticeId::BackupMade));
    assert_eq!(
        ids(&tray, &rig.store),
        vec![
            Some(NoticeId::BackupMade),
            Some(NoticeId::SaveFailed),
            Some(NoticeId::BackupFailed)
        ]
    );
}

/// A notice whose key is destroyed cannot be read: it is one unknown entry, and the others are shown.
#[test]
fn a_notice_that_cannot_be_decrypted_hides_no_other() {
    let rig = rig();
    let tray = Tray::new();
    for id in [
        NoticeId::SaveFailed,
        NoticeId::BackupFailed,
        NoticeId::BackupMade,
    ] {
        tray.raise(&rig.store, rig.clock.as_ref(), sample(id));
    }
    let middle = rig.store.list(Some(ADDRESS)).remove(1).id;
    rig.store.destroy_record_key(middle).unwrap();
    let entries = tray.entries(&rig.store);
    assert_eq!(entries.len(), 3);
    assert_eq!(
        entries.iter().filter(|e| e.shown == Shown::Unknown).count(),
        1
    );
    let unreadable = entries
        .iter()
        .find(|e| e.key == EntryKey::Stored(middle))
        .unwrap();
    assert_eq!(unreadable.shown, Shown::Unknown);
    // Dismissing it still works, and leaves one entry.
    tray.dismiss(&rig.store, unreadable.key).unwrap();
    assert_eq!(tray.entries(&rig.store).len(), 2);
    assert_eq!(kinds(&rig.store, "notice_dismissed"), 1);
}

/// The door for `notice_dismissed` is a deletion's only: `save` and `update` refuse it, as every foundation kind.
#[test]
fn notice_dismissed_passes_through_delete_only() {
    let rig = rig();
    let event = || meep_core::ports::Event {
        kind: meep_core::ports::EventKind::new("notice_dismissed"),
        details: vec![],
    };
    let saved = rig
        .store
        .save(NOTES, b"x".to_vec(), Provenance::Entered, vec![event()]);
    assert!(matches!(saved, Err(Error::KindExists)));
    let note = rig
        .store
        .save(NOTES, b"x".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let updated = rig
        .store
        .update(note.id, note.updated_at, b"y".to_vec(), vec![event()]);
    assert!(matches!(updated, Err(Error::KindExists)));
    assert!(rig.store.delete(note.id, vec![event()]).is_ok());
    assert_eq!(kinds(&rig.store, "notice_dismissed"), 1);
}
