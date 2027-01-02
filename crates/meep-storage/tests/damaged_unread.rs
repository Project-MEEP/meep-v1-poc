//! T104, FR-028, FR-029: the drive returns an error for part of a damaged store's files, so no whole copy of them
//! can be made. The records that still read stay within reach: the store opens read-only on the original, which is
//! not changed. The tests arm failpoints, which every test of a binary shares, so they run one at a time. Synthetic
//! values only.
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
use meep_core::clock::Clock;
use meep_core::errors::Error;
use meep_core::failpoint::{self, Action, armed};
use meep_core::messages::MessageId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::diagnostic::DIAGNOSTIC_FILE;
use meep_storage::holder::Stage;
use meep_storage::startup::{Offered, OpenStore, Started};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

fn start(f: &Fixture) -> OpenStore {
    match support::start(&f.kit.dir, &f.kit.keys, f.kit.clock.as_ref()) {
        Ok(Started::Opened(open)) => open,
        Ok(_) => panic!("the store opens with its own key"),
        Err(refusal) => panic!("start refused: {refusal:?}"),
    }
}

/// One test at a time in this binary, so an armed failpoint is never hit by another test.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Leave `bytes` as the data file of a copy whose check was cut off, in the folder as the check makes it.
fn leave_copy(f: &Fixture, bytes: &[u8]) -> PathBuf {
    let work = f.kit.dir.join(".meep-damaged");
    if cfg!(target_os = "macos") {
        fs::create_dir(&work).unwrap();
    } else {
        let _judged = meep_durable::private_folder(&work).unwrap();
    }
    fs::write(work.join(DB), bytes).unwrap();
    work
}

/// (Breaks: the start refused; a rescue backup offered with no copy to make it from; the second read error,
/// met as the part of a copy is removed, told in place of the first.)
#[test]
fn a_damaged_store_the_drive_cannot_read_whole_opens_on_the_original() {
    let _serial = serial();
    let failed = Action::Error(ErrorKind::Other);
    for (case, warned) in [
        (Case::History, MessageId::HistoryDoesNotVerify),
        (Case::KeyIndex, MessageId::StoreDamagedReadonlyInterim),
    ] {
        for points in [
            // While the files are hashed before the copy.
            vec![("damaged.hash", failed)],
            // While they are copied.
            vec![("damaged.read", failed)],
            // While they are copied, and again as they are hashed after that.
            vec![
                ("damaged.read", failed),
                ("damaged.hash", Action::ErrorAt(ErrorKind::Other, 2)),
            ],
        ] {
            let f = Fixture::new(case);
            let work = f.kit.dir.join(".meep-damaged");
            let before = store_bytes(&f.kit.dir);
            for (name, action) in &points {
                failpoint::set(name, *action);
            }
            let open = start(&f);
            for (name, _) in &points {
                failpoint::remove(name);
            }
            let told = format!("{case:?}, {points:?}");
            assert!(!work.exists(), "{told}");
            assert_eq!(open.warnings()[0].id, warned, "{told}");
            assert_eq!(open.offered(), Offered::ViewOnly, "{told}");
            let records = f.kit.records_of(open);
            // A lookup needs the damaged index in the other case.
            if case == Case::History {
                assert!(records.read(f.ids[0]).is_ok(), "{told}");
                assert!(records.snapshot().is_ok(), "{told}");
            }
            let text = b"synthetic change".to_vec();
            let save = records.save(kit::NOTES, text, Provenance::Entered, vec![]);
            assert_eq!(save.err(), Some(Error::StoreReadOnly), "{told}");
            drop(records);
            assert!(store_bytes(&f.kit.dir) == before, "{told}");

            // Once the drive reads again, the start copies the store and the rescue backup is offered.
            assert_eq!(start(&f).offered(), Offered::RescueBackup, "{told}");
        }
    }
}

/// FR-028, T161 (break: the holder calls a store that takes no change simply open).
#[test]
fn the_holder_says_that_a_store_can_only_be_viewed() {
    let _serial = serial();
    let f = Fixture::new(Case::History);
    let holder = {
        let _unread = armed("damaged.hash", Action::Error(ErrorKind::Other));
        damaged::holder(&f)
    };
    assert_eq!(holder.stage(), Stage::ViewOnly);
    assert_eq!(holder.notices()[0].id, MessageId::HistoryDoesNotVerify);
}

/// DMG-02 (owner, 2027-01-01: "MEEP writes nothing to it"): a drive that fails is only read. No log is made
/// beside the store, and a boot log stays as it is, while the store is viewed and once it has closed. When the
/// drive reads again, the log is kept there as for any damaged store. (Breaks: the Diagnostic log opened in the
/// store's folder; the boot log moved into it.)
#[test]
fn nothing_is_written_beside_an_original_the_drive_cannot_read_whole() {
    let _serial = serial();
    let f = Fixture::new(Case::History);
    let (boot, log) = (f.kit.dir.join(BOOT_FILE), f.kit.dir.join(DIAGNOSTIC_FILE));
    fs::write(&boot, b"2026-12-09T10:11:12Z E-STORE-OPEN-FAILED\n").unwrap();
    assert!(!log.exists());
    let before = f.kit.listing();
    let open = {
        let _armed = armed("damaged.hash", Action::Error(ErrorKind::Other));
        start(&f)
    };
    assert_eq!(open.offered(), Offered::ViewOnly);
    let records = f.kit.records_of(open);
    let refused = records.delete(f.ids[0], Vec::new());
    assert_eq!(refused, Err(Error::StoreReadOnly));
    assert!(!log.exists(), "while open");
    assert!(f.kit.listing() == before, "while open");
    drop(records);
    assert!(!log.exists(), "once closed");
    assert!(f.kit.listing() == before, "once closed");

    drop(f.kit.records());
    assert!(log.exists());
    assert!(!boot.exists(), "its line has moved into the log");
}

/// DMG-02, #273: the drive cannot read the originals, and a copy an earlier check left is still there: a part of
/// them, or one that differs. Neither is touched, and neither keeps the owner from the view of the original; the
/// one that differs is told. A later start that can read removes the part and copies anew. (Breaks: the start
/// refused beside either copy; the copy removed unread.)
#[test]
fn a_leftover_copy_does_not_block_the_view_of_an_original_that_does_not_read() {
    let _serial = serial();
    for differs in [false, true] {
        let f = Fixture::new(Case::History);
        let before = store_bytes(&f.kit.dir);
        let whole = before[DB].as_slice();
        let left = if differs {
            [whole, b"more"].concat()
        } else {
            whole[..whole.len() / 2].to_vec()
        };
        let work = leave_copy(&f, &left);
        let open = {
            let _armed = armed("damaged.hash", Action::Error(ErrorKind::Other));
            start(&f)
        };
        let told: Vec<_> = open.warnings().iter().map(|m| m.id).collect();
        assert!(told.contains(&MessageId::HistoryDoesNotVerify), "{told:?}");
        assert_eq!(told.contains(&MessageId::WorkCopyKept), differs, "{told:?}");
        assert_eq!(open.offered(), Offered::ViewOnly, "differs: {differs}");
        let records = f.kit.records_of(open);
        assert!(records.read(f.ids[0]).is_ok(), "differs: {differs}");
        drop(records);
        assert!(fs::read(work.join(DB)).unwrap() == left);
        assert!(store_bytes(&f.kit.dir) == before);

        if !differs {
            let open = start(&f);
            assert_eq!(open.offered(), Offered::RescueBackup);
            drop(open);
            assert!(!work.exists());
        }
    }
}

/// DMG-02: a start that could not read the originals leaves the part of a copy where it is, and the store then
/// turns out sound. The sweep is tried once more before the store opens, so the part is gone and is never told
/// later as a copy that may hold newer records. (Breaks: the part left beside a store that takes changes.)
#[test]
fn a_part_of_a_copy_is_removed_when_the_second_read_of_a_sound_store_works() {
    let _serial = serial();
    let f = Fixture::new(Case::Healthy);
    let before = store_bytes(&f.kit.dir);
    let whole = before[DB].as_slice();
    let work = leave_copy(&f, &whole[..whole.len() / 2]);
    let open = {
        let _armed = armed("damaged.hash", Action::ErrorAt(ErrorKind::Other, 1));
        start(&f)
    };
    let told: Vec<_> = open.warnings().iter().map(|m| m.id).collect();
    assert!(!told.contains(&MessageId::WorkCopyKept), "{told:?}");
    drop(open);
    assert!(!work.exists());
}

/// FR-029, FR-045, SC-012 (owner, 2027-01-01: "MEEP writes nothing to it"): the original still has saves waiting in
/// its log as the drive fails to read it whole. Viewed on the original, a waiting save is there, and the data file,
/// the log and the key file stay byte for byte, while the view is open and once it has closed. (Breaks: the original
/// opened for writing, so that closing folds the log in.)
#[test]
fn an_original_with_saves_waiting_in_its_log_stays_byte_for_byte() {
    let _serial = serial();
    let f = Fixture::new(Case::Healthy);
    let clock: Arc<dyn Clock> = f.kit.clock.clone();
    damage_kit::leave_log(&f.kit.dir, &f.kit.keys, &clock, |open| {
        kit::register(open);
        kit::save(open, kit::NOTES, "synthetic waiting", Provenance::Entered);
    });
    damage_kit::damage_page(&f.kit.dir, &f.kit.keys, &clock, |open| {
        open.list(None).len() == 4 && open.read(f.ids[0]).is_ok()
    });
    let before = store_bytes(&f.kit.dir);
    assert!(before.contains_key(LOG), "the save still waits in the log");
    let open = {
        let _armed = armed("damaged.hash", Action::Error(ErrorKind::Other));
        start(&f)
    };
    assert_eq!(open.offered(), Offered::ViewOnly);
    let records = f.kit.records_of(open);
    assert_eq!(records.list(None).len(), 4);
    assert!(records.read(f.ids[0]).is_ok());
    assert!(store_bytes(&f.kit.dir) == before, "while open");
    drop(records);
    assert!(store_bytes(&f.kit.dir) == before, "once closed");
}
