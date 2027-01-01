//! T104, FR-028, FR-029: the drive returns an error for part of a damaged store's files, so no whole copy of them
//! can be made. The records that still read stay within reach: the store opens read-only on the original, which is
//! not changed. One test, because it arms failpoints, which every test of a binary shares. Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damage_kit::store_bytes;
use damaged::{Case, Fixture};
use meep_core::errors::Error;
use meep_core::failpoint::{self, Action};
use meep_core::messages::MessageId;
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::startup::{Offered, OpenStore, Started};
use std::io::ErrorKind;

fn start(f: &Fixture) -> OpenStore {
    match support::start(&f.kit.dir, &f.kit.keys, f.kit.clock.as_ref()) {
        Ok(Started::Opened(open)) => open,
        Ok(_) => panic!("the store opens with its own key"),
        Err(refusal) => panic!("start refused: {refusal:?}"),
    }
}

/// (Breaks: the start refused; a rescue backup offered with no copy to make it from; the second read error,
/// met as the part of a copy is removed, told in place of the first.)
#[test]
fn a_damaged_store_the_drive_cannot_read_whole_opens_on_the_original() {
    let failed = Action::Error(ErrorKind::Other);
    for (case, warned) in [
        (Case::History, MessageId::HistoryDoesNotVerify),
        (Case::KeyIndex, MessageId::StoreDamagedReadonlyInterim),
    ] {
        for armed in [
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
            for (name, action) in &armed {
                failpoint::set(name, *action);
            }
            let open = start(&f);
            for (name, _) in &armed {
                failpoint::remove(name);
            }
            let told = format!("{case:?}, {armed:?}");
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
