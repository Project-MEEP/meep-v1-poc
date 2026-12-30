//! #173 slices 3 and 4: records the history says should exist whose rows are gone. At a start the
//! store opens for viewing only and says how many; no ordinary backup is made from it, nor from any
//! store opened read-only because of damage (FR-028); the view of a damaged store says the same as
//! the start. Rows are removed outside Meep through a raw connection. Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture};
use meep_backup::write_backup;
use meep_core::clock::{Clock, FixedClock};
use meep_core::errors::Error;
use meep_core::fragment::{RestoreSink, RestoredRecord};
use meep_core::ids::RecordId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Event, EventKind, Provenance, RecordStore};
use meep_storage::damaged::{State, Unlock, classify_fixture};
use meep_storage::records::Records;
use meep_storage::startup::{self, OpenStore, Recovery, Started};

fn start(f: &Fixture) -> OpenStore {
    match startup::start(
        &f.kit.dir,
        &f.kit.keys,
        Recovery::NotGiven,
        f.kit.clock.as_ref(),
    ) {
        Ok(Started::Opened(open)) => open,
        other => panic!("expected an opened store: {:?}", other.err()),
    }
}

fn missing(count: u64) -> Vec<OwnerMessage> {
    vec![OwnerMessage {
        id: MessageId::RecordsMissingReadonly,
        args: vec![("count", count.to_string())],
    }]
}

fn try_save(records: &Records) -> Result<(), Error> {
    records
        .save(kit::NOTES, b"later".to_vec(), Provenance::Entered, vec![])
        .map(|_| ())
}

/// An ordinary backup of `records` into a fresh folder; the folder's file names come back too.
fn ordinary_backup(f: &Fixture, records: &Records) -> (Result<(), Error>, Vec<String>) {
    let target = tempfile::tempdir().unwrap();
    let (notes, tasks) = kit::fragments();
    let clock = FixedClock::new(f.kit.clock.as_ref().now());
    let snapshot = records.snapshot().unwrap();
    let result = write_backup(&snapshot, &[&notes, &tasks], records, &clock, target.path());
    let names = std::fs::read_dir(target.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    (result.map(|_| ()), names)
}

/// Owner decision 2026-12-29 ("view only"): the store opens for viewing, says how many are missing,
/// takes no write, and nothing on disk changes.
#[test]
fn a_row_removed_outside_meep_opens_view_only_and_says_how_many() {
    let f = Fixture::new(Case::MissingRow);
    let before = damage_kit::store_bytes(&f.kit.dir);
    let open = start(&f);
    assert_eq!(open.warnings(), missing(1));
    let records = f.kit.records_of(open);
    assert_eq!(try_save(&records), Err(Error::StoreReadOnly));
    assert_eq!(records.list(None).len(), 2);
    drop(records);
    assert!(damage_kit::store_bytes(&f.kit.dir) == before);
}

/// #262: a missing record takes precedence over retaining a suspect log.
/// Only the header and the first eight frame bytes survive, with a commit
/// mark but no page to apply. The missing row is in the checkpointed store.
#[test]
fn missing_record_with_a_torn_commit_stays_view_only_without_an_archive() {
    let log = Fixture::new(Case::PendingLog);
    let mut torn = std::fs::read(log.kit.dir.join("store.db-wal")).unwrap();
    torn.truncate(40);
    torn[36..40].copy_from_slice(&1_u32.to_be_bytes());
    // On platforms with private storage, the same tail alone triggers retention.
    #[cfg(any(windows, target_os = "linux"))]
    {
        let control = Fixture::new(Case::Healthy);
        std::fs::write(control.kit.dir.join("store.db-wal"), &torn).unwrap();
        assert_eq!(start(&control).warnings()[0].id, MessageId::WalCopyKept);
    }
    let f = Fixture::new(Case::MissingRow);
    let dir = &f.kit.dir;
    std::fs::write(dir.join("store.db-wal"), &torn).unwrap();
    let before = damage_kit::store_bytes(dir);
    let open = start(&f);
    assert_eq!(open.warnings(), missing(1));
    let records = f.kit.records_of(open);
    assert_eq!(try_save(&records), Err(Error::StoreReadOnly));
    assert_eq!(records.list(None).len(), 2);
    drop(records);
    assert!(damage_kit::store_bytes(dir) == before);
    assert!(!dir.join("wal-copies").try_exists().unwrap());
}

/// FR-028: no ordinary backup from a store opened read-only because of missing records, nor because
/// of a history that does not verify; nothing is written. A sound store still backs up.
#[test]
fn no_ordinary_backup_from_a_store_opened_read_only_because_of_damage() {
    for case in [Case::MissingRow, Case::History] {
        let f = Fixture::new(case);
        let records = f.kit.records_of(start(&f));
        let (result, names) = ordinary_backup(&f, &records);
        assert_eq!(result, Err(Error::StoreReadOnly), "{case:?}");
        assert!(names.is_empty(), "{case:?}: {names:?}");
    }
    // The third kind of damage: a page that does not read, whether or not a record is lost with it.
    let f = Fixture::new(Case::Healthy);
    let clock: std::sync::Arc<dyn Clock> = f.kit.clock.clone();
    damage_kit::damage_page(&f.kit.dir, &f.kit.keys, &clock, |records| {
        records.list(None).len() == 3
    });
    let records = f.kit.records_of(start(&f));
    let (result, names) = ordinary_backup(&f, &records);
    assert_eq!(result, Err(Error::StoreReadOnly), "a damaged page");
    assert!(names.is_empty(), "a damaged page: {names:?}");
    let f = Fixture::new(Case::Healthy);
    let records = f.kit.records_of(start(&f));
    let (result, names) = ordinary_backup(&f, &records);
    assert_eq!(result, Ok(()));
    assert_eq!(names.len(), 1);
}

/// A healthy store of every kind the rule's own tests know opens as before: an updated record, a
/// deleted one with a later feature event, and a store whose records came from a restore.
#[test]
fn healthy_stores_of_every_kind_open_as_before() {
    let f = Fixture::new(Case::Empty);
    let records = f.kit.records_of(start(&f));
    records
        .register_kind(EventKind::new("sample_feature_event"), &[])
        .unwrap();
    let kept = kit::save(&records, kit::NOTES, "kept", Provenance::Entered);
    let at = records.read(kept).unwrap().envelope.updated_at;
    records
        .update(kept, at, b"changed".to_vec(), vec![])
        .unwrap();
    let gone = kit::save(&records, kit::NOTES, "gone", Provenance::Entered);
    let event = Event {
        kind: EventKind::new("sample_feature_event"),
        details: vec![],
    };
    records.delete(gone, vec![event]).unwrap();
    drop(records);
    let open = start(&f);
    assert!(open.warnings().is_empty());
    assert_eq!(try_save(&f.kit.records_of(open)), Ok(()));

    // Restored records have new aliases and no entries of their own.
    let g = Fixture::new(Case::Empty);
    let records = g.kit.records_of(start(&g));
    let when = g.kit.clock.now();
    records
        .restore_records(|sink: &dyn RestoreSink| {
            for i in 0..3 {
                sink.restore(RestoredRecord {
                    id: RecordId::new(),
                    address: meep_core::address::Address::parse(kit::NOTES).unwrap(),
                    provenance: Provenance::Entered,
                    created_at: when,
                    updated_at: when,
                    content: format!("restored {i}").into_bytes(),
                })?;
            }
            Ok(())
        })
        .unwrap();
    drop(records);
    let open = start(&g);
    assert!(open.warnings().is_empty());
    assert_eq!(try_save(&g.kit.records_of(open)), Ok(()));
}

/// Broken history, or broken pages: the rule does not run and the old message stays.
#[test]
fn broken_history_or_pages_keep_their_old_message() {
    let f = Fixture::new(Case::MissingAndHistory);
    let open = start(&f);
    assert_eq!(
        open.warnings(),
        vec![
            OwnerMessage {
                id: MessageId::HistoryDoesNotVerify,
                args: vec![("seq", "2".to_string())],
            },
            OwnerMessage {
                id: MessageId::StoreReadOnly,
                args: Vec::new(),
            },
        ]
    );
}

/// Broken pages with a row missing: the old message stays and the rule never speaks.
#[test]
fn broken_pages_keep_their_old_message() {
    let f = Fixture::new(Case::MissingRow);
    let clock: std::sync::Arc<dyn Clock> = f.kit.clock.clone();
    damage_kit::damage_page(&f.kit.dir, &f.kit.keys, &clock, |_| true);
    let open = start(&f);
    assert_eq!(
        open.warnings(),
        vec![OwnerMessage {
            id: MessageId::StoreDamagedReadonlyInterim,
            args: Vec::new(),
        }]
    );
}

/// Start and view agree for every store the view can judge.
#[test]
fn the_start_and_the_view_say_the_same() {
    for case in [
        Case::Healthy,
        Case::MissingRow,
        Case::History,
        Case::MissingAndHistory,
    ] {
        let f = Fixture::new(case);
        let open = start(&f);
        let told = open.warnings();
        drop(open);
        let report =
            classify_fixture(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| vec![]).unwrap();
        assert_eq!(report.messages(), told, "{case:?}");
        if case == Case::MissingRow {
            assert_eq!(report.state(), State::ReadOnly);
        }
    }
}
