//! T104, FR-029, FR-045, SC-012: a start that found damage, killed while it copies the store, once the store is
//! open from the copy, and while the copy is removed. The owner's files, the pending log included, are byte for
//! byte as before, and the next start opens the store for viewing and leaves no copy. Synthetic values only.
#![allow(clippy::panic)]

use super::damage_kit::store_bytes;
use super::restore::{child_op, damaged_row};
use super::support::{self, child_exit};
use meep_core::clock::SystemClock;
use meep_storage::keychain::FileKeyStore;
use meep_storage::startup::{Offered, Started};

/// (Break: a leftover as long as the live files taken for one that holds more, and kept in the way.)
#[test]
fn a_kill_around_the_copy_leaves_the_store_and_the_next_start_sound() {
    for spec in [
        "damaged.created=terminate@1",
        "damaged.copied=terminate@1",
        "damaged.created=terminate@2",
        "damaged.copied=terminate@2",
        "damaged.opened=terminate",
        "damaged.removed=terminate@1",
    ] {
        let (row, files) = damaged_row();
        let work = row.dir.join(".meep-damaged");
        let code = child_op(&row, "restore-start", spec);
        assert_eq!(code, child_exit::TERMINATED, "{spec}");
        assert!(work.exists(), "{spec}: killed beside a copy");
        assert!(store_bytes(&row.dir) == files, "{spec}: after the kill");

        let keys = FileKeyStore::at(&row.keychain);
        match support::start(&row.dir, &keys, &SystemClock) {
            Ok(Started::Opened(open)) => {
                assert_eq!(open.offered(), Offered::RescueBackup, "{spec}");
            }
            Ok(_) => panic!("{spec}: the store opens with its own key"),
            Err(refusal) => panic!("{spec}: start refused: {refusal:?}"),
        }
        assert!(!work.exists(), "{spec}: no copy stays");
        assert!(store_bytes(&row.dir) == files, "{spec}: after the start");
    }
}
