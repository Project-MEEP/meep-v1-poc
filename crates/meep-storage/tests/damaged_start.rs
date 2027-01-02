//! T104 (owner, 2026-12-31), FR-028, FR-029, FR-033, FR-045, SC-012: a start whose read-only check finds damage
//! goes on from a private copy of the store. The owner's files are never opened again and stay byte for byte,
//! every change is refused, and what a page may offer is known. Stores are made by using the product and
//! damaged outside Meep. Synthetic values only. The same, killed part-way: `tests/crash/damaged.rs`.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damage_kit::{DB, LOG, store_bytes};
use damaged::{Case, Fixture};
use meep_core::errors::Error;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Change, Provenance, RecordStore};
use meep_core::rescue::RescueSource;
use meep_storage::holder::Stage;
use meep_storage::lock::{self, LockOutcome};
use meep_storage::startup::{Offered, OpenStore, Recovery, Refusal, Started};
use std::fs;
use std::path::PathBuf;

fn start(f: &Fixture) -> Result<OpenStore, Refusal> {
    match support::start(&f.kit.dir, &f.kit.keys, f.kit.clock.as_ref())? {
        Started::Opened(open) => Ok(open),
        _ => panic!("the store opens with its own key"),
    }
}

/// The owner message of a start that is refused.
fn refused(f: &Fixture) -> &'static str {
    let refusal = start(f).err().expect("the start is refused");
    refusal.message().id.as_str()
}

fn work(f: &Fixture) -> PathBuf {
    f.kit.dir.join(".meep-damaged")
}

fn ids(messages: &[OwnerMessage]) -> Vec<MessageId> {
    messages.iter().map(|m| m.id).collect()
}

/// Leave a log beside the closed store that holds no whole entry, as a hard stop can.
fn leave_torn_log(f: &Fixture) {
    let log = Fixture::new(Case::PendingLog);
    let mut torn = fs::read(log.kit.dir.join(LOG)).unwrap();
    torn.truncate(40);
    fs::write(f.kit.dir.join(LOG), torn).unwrap();
}

/// FR-029, FR-045, SC-012: the view reads the copy, a snapshot of it included, so nothing that becomes of the
/// original reaches it. The copy is gone once the view closes, and the owner's files are as they were.
#[test]
fn a_damaged_store_is_viewed_from_a_copy_and_its_files_stay_as_they_were() {
    for case in [Case::History, Case::MissingRow, Case::Both] {
        let f = Fixture::new(case);
        leave_torn_log(&f);
        let before = store_bytes(&f.kit.dir);
        let records = f.kit.records_of(start(&f).unwrap());
        assert!(store_bytes(&f.kit.dir) == before, "{case:?}, while open");
        assert!(fs::read(work(&f).join(DB)).unwrap() == before[DB]);

        fs::write(f.kit.dir.join(DB), b"another program's file").unwrap();
        let listed = 3 - usize::from(case == Case::MissingRow);
        assert_eq!(records.list(None).len(), listed, "{case:?}");
        assert!(records.read(f.ids[0]).is_ok(), "{case:?}");
        assert!(records.snapshot().is_ok(), "{case:?}");
        fs::write(f.kit.dir.join(DB), &before[DB]).unwrap();

        drop(records);
        assert!(!work(&f).exists(), "{case:?}");
        assert!(store_bytes(&f.kit.dir) == before, "{case:?}, once closed");
    }
}

/// The owner's decision of 2026-12-31: a start that finds no damage copies nothing and takes changes.
#[test]
fn a_sound_start_copies_nothing() {
    let f = Fixture::new(Case::Healthy);
    let records = f.kit.records_of(start(&f).unwrap());
    assert!(!work(&f).exists());
    kit::save(&records, kit::NOTES, "synthetic later", Provenance::Entered);
}

/// FR-028: every kind of change is refused, each with the same reason.
#[test]
fn every_change_of_a_damaged_store_is_refused() {
    for case in [Case::History, Case::MissingRow] {
        let f = Fixture::new(case);
        let records = f.kit.records_of(start(&f).unwrap());
        let at = records.read(f.ids[0]).unwrap().envelope.updated_at;
        let text = || b"synthetic change".to_vec();
        let save = records.save(kit::NOTES, text(), Provenance::Entered, vec![]);
        assert_eq!(save.err(), Some(Error::StoreReadOnly), "{case:?}");
        let update = records.update(f.ids[0], at, text(), vec![]);
        assert_eq!(update.err(), Some(Error::StoreReadOnly), "{case:?}");
        let delete = records.delete(f.ids[0], vec![]);
        assert_eq!(delete.err(), Some(Error::StoreReadOnly), "{case:?}");
        let batch = vec![Change::Delete {
            id: f.ids[0],
            events: vec![],
        }];
        let apply = records.apply(batch).err().map(|e| e.error);
        assert_eq!(apply, Some(Error::StoreReadOnly), "{case:?}");
    }
}

/// FR-033, D8: once damage is found every record is read, so a record that does not read is told beside a
/// history that does not verify, and not only when the owner opens it.
#[test]
fn a_damaged_record_is_told_beside_a_broken_history() {
    let f = Fixture::new(Case::Both);
    let told = ids(&start(&f).unwrap().warnings());
    let both = [
        MessageId::StoreDamagedReadonlyInterim,
        MessageId::HistoryDoesNotVerify,
    ];
    assert_eq!(told, both);
}

/// FR-028: a store of which nothing can be read is refused, unchanged, and no copy of it stays.
#[test]
fn a_damaged_store_with_nothing_readable_is_refused() {
    let f = Fixture::new(Case::AllAndHistory);
    let before = store_bytes(&f.kit.dir);
    assert_eq!(refused(&f), "store-unreadable");
    assert!(!work(&f).exists());
    assert!(store_bytes(&f.kit.dir) == before);
}

/// FR-028: in a damaged store the rescue backup is the only action, whatever the damage. (A store that waits
/// for a restore's last step is in `restore_commit.rs`.)
#[test]
fn only_a_damaged_store_offers_the_rescue_backup() {
    for (case, offered) in [
        (Case::Healthy, Offered::Everything),
        (Case::History, Offered::RescueBackup),
        (Case::MissingRow, Offered::RescueBackup),
        (Case::KeyIndex, Offered::RescueBackup),
    ] {
        let f = Fixture::new(case);
        assert_eq!(start(&f).unwrap().offered(), offered, "{case:?}");
    }
}

/// FR-028, T161 (breaks: the holder makes plain records of a damaged store, which loses the rescue backup; its
/// warnings are lost; a second tab's retry starts it again; its end leaves the copy or the lock behind).
#[test]
fn the_holder_keeps_a_damaged_store_for_its_rescue() {
    let f = Fixture::new(Case::Both);
    let before = store_bytes(&f.kit.dir);
    let warned = ids(&start(&f).unwrap().warnings());
    let holder = damaged::holder(&f);
    assert_eq!(holder.stage(), Stage::Damaged);
    assert_eq!(ids(&holder.notices()), warned);
    assert_eq!(holder.retry(Recovery::NotGiven), Stage::Damaged);
    assert!(work(&f).exists());

    let lock = holder.close().expect("the lock");
    assert!(!work(&f).exists());
    assert!(matches!(lock::acquire(&f.kit.dir), LockOutcome::Held));
    drop(lock);
    assert!(store_bytes(&f.kit.dir) == before);
    assert_eq!(start(&f).unwrap().offered(), Offered::RescueBackup);
}

/// FR-030, FR-045, FR-053: the rescue backup is made from the copy the start made, under the same lock, with
/// the record that does not read and the features' current warnings. Closing removes the copy.
#[test]
fn the_rescue_is_made_from_the_copy_the_start_made() {
    let f = Fixture::new(Case::Both);
    let before = store_bytes(&f.kit.dir);
    let warn = |_: &meep_core::ports::Record| vec!["SAMPLE-CONTROL"];
    let open = start(&f).unwrap();
    let clock = f.kit.clock.as_ref();
    let session = open.into_damaged_session(warn, clock).unwrap();
    let session = session.expect("damaged");
    assert!(matches!(lock::acquire(&f.kit.dir), LockOutcome::Held));
    {
        let source = session.rescue_source(f.kit.clock.as_ref()).unwrap();
        let unread: Vec<_> = source
            .unread()
            .records
            .iter()
            .map(|r| r.record_id)
            .collect();
        assert_eq!(unread, [f.ids[1]]);
        let mut warned: Vec<_> = source.warnings().iter().map(|(id, _)| *id).collect();
        warned.sort();
        let mut readable = vec![f.ids[0], f.ids[2]];
        readable.sort();
        assert_eq!(warned, readable);
    }
    (*session).close().unwrap();
    assert!(!work(&f).exists());
    assert!(store_bytes(&f.kit.dir) == before);

    let sound = Fixture::new(Case::Healthy);
    let sound = start(&sound).unwrap();
    assert!(sound.into_damaged_session(warn, clock).unwrap().is_none());
}

/// FR-029, FR-045: a disk that fills up as the copy is begun, or between its two files, refuses the start in
/// its own words. The owner's files stay, no part of a copy does, and the next start opens the store.
#[test]
fn a_disk_full_while_copying_changes_nothing() {
    let f = Fixture::new(Case::History);
    leave_torn_log(&f);
    let before = store_bytes(&f.kit.dir);
    for full in [work(&f).join(DB), work(&f).join(LOG)] {
        meep_durable::probe::fail_creations_in(&full);
        assert_eq!(refused(&f), "work-copy-no-space");
        assert!(!work(&f).exists());
        assert!(store_bytes(&f.kit.dir) == before);
    }
    meep_durable::probe::fail_creations_in(&f.kit.dir.join("nowhere"));
    assert_eq!(start(&f).unwrap().offered(), Offered::RescueBackup);
}

/// #273: a copy that holds more than the live data is never replaced, so a damaged store is refused beside it.
#[test]
fn a_damaged_start_does_not_replace_a_copy_that_holds_more() {
    let f = Fixture::new(Case::History);
    let before = store_bytes(&f.kit.dir);
    let longer = [before[DB].as_slice(), b"more"].concat();
    fs::create_dir(work(&f)).unwrap();
    fs::write(work(&f).join(DB), &longer).unwrap();
    assert_eq!(refused(&f), "work-copy-kept");
    assert!(fs::read(work(&f).join(DB)).unwrap() == longer);
    assert!(store_bytes(&f.kit.dir) == before);
}

/// FR-029: the originals are checked again as the view closes, and a change by another program is in the
/// Diagnostic log.
#[test]
fn an_original_that_changed_while_the_copy_was_open_is_logged() {
    let f = Fixture::new(Case::History);
    let before = store_bytes(&f.kit.dir);
    let records = f.kit.records_of(start(&f).unwrap());
    fs::write(f.kit.dir.join(DB), b"another program's file").unwrap();
    drop(records);
    fs::write(f.kit.dir.join(DB), &before[DB]).unwrap();
    let records = f.kit.records_of(start(&f).unwrap());
    let entries = records.diagnostics().read().unwrap().entries;
    let codes: Vec<_> = entries.iter().map(|l| l.entry.event().code()).collect();
    assert!(codes.contains(&"E-STORE-ORIGINAL-CHANGED"), "{codes:?}");
}
