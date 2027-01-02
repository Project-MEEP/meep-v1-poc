//! The notification tray, a view of the History (spec 010 T036, T038; data-model.md "Notice", FR-012 to
//! FR-016, FR-027, FR-043, FR-044, SC-004). Needs the `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::detail::{DetailKey, DetailValue, NoticeMark};
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_core::ports::{
    Actor, BackupLedger, ChangeLog, EventKind, FoundationLog, LogEntryView, Outcome, Provenance,
    RecordStore,
};
use meep_core::testing::FakeStore;
use meep_core::ui::tray::{self, TrayEntry, dismiss, entries};
use std::ops::Range;
use std::sync::Arc;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

const T0: OffsetDateTime = datetime!(2027-01-01 08:00 UTC);
const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

fn store() -> (Arc<FixedClock>, FakeStore) {
    let clock = Arc::new(FixedClock::new(T0));
    let store = FakeStore::new(clock.clone());
    store
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    (clock, store)
}

/// Record a backup that shows the data as of `T0` plus `n` seconds; gives the number of its entry.
fn backup(store: &FakeStore, n: i64) -> u64 {
    store.record_backup(T0 + Duration::seconds(n), 1).unwrap()
}

fn numbers(log: &impl ChangeLog) -> Vec<u64> {
    entries(log).unwrap().iter().map(|e| e.seq).collect()
}

fn history(store: &FakeStore) -> Vec<LogEntryView> {
    store.read_log(0..u64::MAX)
}

/// A History made by hand, for entries no store of this version writes.
struct Written(Vec<LogEntryView>);

impl ChangeLog for Written {
    fn register_address(&self, _: Address) -> Result<(), Error> {
        Ok(())
    }
    fn register_kind(&self, _: EventKind, _: &[DetailKey]) -> Result<(), Error> {
        Ok(())
    }
    fn verify(&self) -> Result<u64, Error> {
        Ok(self.0.len() as u64)
    }
    fn read_log(&self, range: Range<u64>) -> Vec<LogEntryView> {
        self.0
            .iter()
            .filter(|e| range.contains(&e.seq))
            .cloned()
            .collect()
    }
    fn try_read_log(&self, range: Range<u64>) -> Result<Vec<LogEntryView>, Error> {
        Ok(self.read_log(range))
    }
}

fn written(seq: u64, kind: &str, outcome: Outcome, details: Vec<DetailValue>) -> LogEntryView {
    LogEntryView {
        seq,
        ts: T0,
        record_alias: None,
        actor: Actor::Owner,
        outcome,
        kind: EventKind::new(kind),
        details,
    }
}

/// The details of a backup's entry that is a notice.
fn raised() -> Vec<DetailValue> {
    vec![
        DetailValue::AsOf(T0),
        DetailValue::Notice(NoticeMark::Raised),
    ]
}

/// FR-012, FR-013, SC-004: the change's own entry is the tray entry, with its time and the values its text needs.
/// (Breaks: the time of reading instead of the entry's; the value left out; a second entry written.)
#[test]
fn a_backup_that_was_made_is_one_tray_entry_and_nothing_is_stored_beside_it() {
    let (clock, s) = store();
    let as_of = T0;
    clock.set(T0 + Duration::minutes(5));
    let before = history(&s).len();
    let seq = s.record_backup(as_of, 3).unwrap();
    clock.set(T0 + Duration::hours(9));
    assert_eq!(
        entries(&s).unwrap(),
        [TrayEntry {
            seq,
            at: T0 + Duration::minutes(5),
            message: MessageId::BackupMade,
            values: vec![("time", DetailValue::AsOf(as_of))],
        }]
    );
    assert_eq!(history(&s).len(), before + 1);
    assert!(s.list(None).is_empty());
}

/// FR-043: only the kinds of the list are notices. (Break: every entry is listed.)
#[test]
fn other_history_is_not_in_the_tray() {
    let (_, s) = store();
    s.save(NOTES, b"{}".to_vec(), Provenance::Entered, vec![])
        .unwrap();
    assert!(!history(&s).is_empty());
    assert!(entries(&s).unwrap().is_empty());
}

/// FR-013, data-model.md "Only new events": an entry an earlier Meep wrote, before its kind was a notice, is not
/// listed and cannot be dismissed; the first one after the update is, and only that one. (Break: the detail is not
/// looked at, so the kind alone decides.)
#[test]
fn an_event_from_before_its_kind_was_a_notice_is_never_listed() {
    let (_, s) = store();
    s.append(
        EventKind::new("backup_made"),
        None,
        vec![DetailValue::AsOf(T0), DetailValue::RecordCount(1)],
    )
    .unwrap();
    let old = history(&s).last().unwrap().seq;
    assert!(entries(&s).unwrap().is_empty());
    assert_eq!(dismiss(&s, old), Err(Error::NotFound));
    let first = backup(&s, 1);
    assert_eq!(numbers(&s), [first]);
}

/// FR-013: newest first, by the number: a clock can be set back. (Break: sorted by time.)
#[test]
fn the_newest_entry_is_on_top_also_when_the_clock_was_set_back() {
    let (clock, s) = store();
    let first = backup(&s, 0);
    clock.set(T0 - Duration::days(1));
    let second = backup(&s, 1);
    assert_eq!(numbers(&s), [second, first]);
}

/// UI-03, FR-014, SC-004: a dismissal is one entry with the number, and only that entry leaves the tray.
/// (Breaks: every entry of the kind leaves; two entries; the number of another entry.)
#[test]
fn a_dismissed_entry_leaves_the_tray_and_only_that_one() {
    let (_, s) = store();
    let (first, second) = (backup(&s, 0), backup(&s, 1));
    let before = history(&s);
    dismiss(&s, first).unwrap();
    assert_eq!(numbers(&s), [second]);
    let after = history(&s);
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(after[..before.len()], before);
    let last = after.last().unwrap();
    assert_eq!(last.kind, EventKind::new("notice_dismissed"));
    assert_eq!(last.record_alias, None);
    assert_eq!(last.details, [DetailValue::EntrySeq(first)]);
}

/// FR-014: a number that is no listed entry is refused and writes nothing. (Breaks: any number is taken; the same
/// entry is dismissed twice.)
#[test]
fn only_a_listed_entry_can_be_dismissed() {
    let (_, s) = store();
    let seq = backup(&s, 0);
    dismiss(&s, seq).unwrap();
    let dismissal = history(&s).last().unwrap().seq;
    let before = history(&s);
    for number in [0, seq, dismissal, dismissal + 1, u64::MAX] {
        assert_eq!(dismiss(&s, number), Err(Error::NotFound), "{number}");
    }
    assert_eq!(history(&s), before);
}

/// FR-015: a dismissal that cannot be recorded is told, and the entry stays. (Break: the error is dropped.)
#[test]
fn a_store_that_can_only_be_read_refuses_and_the_entry_stays() {
    let (_, s) = store();
    let seq = backup(&s, 0);
    s.set_read_only(true);
    assert_eq!(dismiss(&s, seq), Err(Error::StoreReadOnly));
    assert_eq!(numbers(&s), [seq]);
}

/// FR-043, FR-044: an entry this version cannot show is not listed and hides no other: a kind it does not know,
/// one without the value its text needs, and one that did not work. (Breaks: an entry without its value is listed;
/// the list stops at the first such entry; the outcome is not looked at.)
#[test]
fn an_entry_this_version_cannot_show_hides_no_other() {
    let made = |seq, outcome| written(seq, "backup_made", outcome, raised());
    let log = Written(vec![
        made(0, Outcome::Ok),
        written(1, "a_future_kind", Outcome::Ok, raised()),
        written(
            2,
            "backup_made",
            Outcome::Ok,
            vec![DetailValue::Notice(NoticeMark::Raised)],
        ),
        made(3, Outcome::Failed),
        made(4, Outcome::Refused),
        made(5, Outcome::Ok),
    ]);
    assert_eq!(numbers(&log), [5, 0]);
}

/// data-model.md: a dismissal without a readable number does not count, and a number in another kind of entry is
/// no dismissal. (Break: the kind is not looked at.)
#[test]
fn only_a_dismissal_with_a_number_hides_an_entry() {
    let log = Written(vec![
        written(0, "backup_made", Outcome::Ok, raised()),
        written(1, "notice_dismissed", Outcome::Ok, vec![]),
        written(
            2,
            "a_future_kind",
            Outcome::Ok,
            vec![DetailValue::EntrySeq(0)],
        ),
    ]);
    assert_eq!(numbers(&log), [0]);
}

/// FR-027: each listed kind is one the foundation registers with the details its text needs, and the catalog's text
/// uses exactly those values. Each may carry the detail that lists it. Test-only file access; product
/// code does no I/O (PLAN-13). (Breaks: a value of another name than the text's; a listed kind without the detail.)
#[test]
fn every_listed_kind_has_a_text_with_the_values_it_gives() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../meep-web/locales/en");
    let catalog: String = std::fs::read_dir(dir)
        .unwrap()
        .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    let registry = meep_core::change_log::Registry::new();
    for notice in tray::NOTICES {
        let id = notice.message.as_str();
        let text = catalog
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{id} = ")))
            .unwrap_or_else(|| panic!("no text for {id}"));
        let used: Vec<&str> = text
            .split("{ $")
            .skip(1)
            .map(|rest| rest.split(' ').next().unwrap())
            .collect();
        let given: Vec<&str> = notice.values.iter().map(|(name, _)| *name).collect();
        assert_eq!(used, given, "{id}");
        let allowed = registry
            .kinds()
            .find(|(kind, _)| *kind == notice.kind)
            .map(|(_, keys)| keys.clone())
            .unwrap();
        for (_, key) in notice.values {
            assert!(allowed.contains(key), "{id}: {key}");
        }
        assert!(allowed.contains(&DetailKey::Notice), "{id}: never listed");
    }
}
