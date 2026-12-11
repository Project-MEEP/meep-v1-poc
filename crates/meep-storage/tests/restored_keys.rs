//! `restored-keys/`, the list of store ids whose keychain entry a restore here made or replaced, on the
//! product's own stack (owner decision D198, known issue SWEEP-01; addendum 2 section B). Prepare writes it
//! before the new entry exists; the sweep of a later start removes only what it names; and the folder it
//! leaves behind blocks nothing. The rules of the sweep itself are in `restore_sweep.rs`, and every crash
//! point is in `restore_model.rs`.
//!
//! Needs the test-only `failpoints` feature. Every test takes one lock, so the failpoints a test arms
//! are never hit by another. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A refusal hands back the opened store (W4), so its `Err` is large by design.
#![allow(clippy::result_large_err)]

#[path = "support/prepare_kit.rs"]
mod kit;

use kit::{Kit, Plenty};
use meep_backup::restore_import::StreamingImport;
use meep_core::clock::Clock;
use meep_core::errors::{Error, RestoreFolder};
use meep_core::failpoint::{Action, armed};
use meep_core::fragment::BackupFragment;
use meep_core::ids::StoreId;
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::records::Records;
use meep_storage::restore::leftover::remove_empty_leftover;
use meep_storage::restore::{Prepared, RestoreRefusal, restore_commit, restore_prepare};
use meep_storage::startup::{self, Recovery, Started};
use std::io::{self, Cursor};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// One test at a time in this binary, so an armed failpoint is never hit by another test.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A store made by using the product, holding the seeded records, and a backup of it.
fn kit_with_backup() -> (Kit, Records, Vec<u8>) {
    let kit = Kit::new();
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let bytes = kit::backup(&records);
    (kit, records, bytes)
}

fn prepare<'k>(
    kit: &'k Kit,
    records: Records,
    bytes: &[u8],
) -> Result<Prepared<'k>, RestoreRefusal> {
    let pin = kit::pin(&records, bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes.to_vec());
    let mut import = StreamingImport::new(&mut source, &fragments);
    restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &Plenty,
    )
}

/// Restore `bytes` over the live store: the safety copy's folder.
fn restore(kit: &Kit, bytes: &[u8]) -> String {
    let prepared = prepare(kit, kit.records(), bytes).expect("prepared");
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared.confirm_recovery_key(&shown).expect("as shown");
    let restored = restore_commit(prepared, confirmed).expect("restored");
    drop(restored.open.expect("opens"));
    restored.safety_folder
}

fn sorted(mut ids: Vec<StoreId>) -> Vec<StoreId> {
    ids.sort();
    ids
}

/// D198 (break RK1: the new entry set before its id is listed): when prepare stops just after the list is
/// written, both store ids are in it and no keychain entry has been made. The rollback leaves the list and
/// nothing else.
#[test]
fn both_ids_are_listed_before_the_new_entry_exists() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let old = kit.store_id();
    kit.keys.take_calls();
    let _stop = armed(
        "restore.restored_keys.listed",
        Action::Error(io::ErrorKind::StorageFull),
    );
    let refused = prepare(&kit, records, &bytes);
    let calls = kit.keys.take_calls();
    assert!(refused.is_err());
    assert!(!calls.iter().any(|c| c.starts_with("set")), "{calls:?}");
    let listed = kit.restored_keys();
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed.contains(&old));
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
    assert_eq!(kit.keys.store_ids(), vec![old]);
}

/// D198 (break RK2: a failure to write the list ignored): a list that cannot be written, here because a file
/// stands where its folder goes, refuses the restore and rolls back in the call. No entry is ever made that
/// the list does not name.
#[test]
fn a_list_that_cannot_be_written_rolls_back_in_the_call() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let live = kit::all(&records);
    let old = kit.store_id();
    std::fs::write(kit.dir.join("restored-keys"), b"synthetic file in the way").unwrap();
    kit.keys.take_calls();
    let refusal = match prepare(&kit, records, &bytes) {
        Err(refusal) => refusal,
        Ok(_) => panic!("refused"),
    };
    let calls = kit.keys.take_calls();
    assert!(matches!(refusal.reason, Error::StoreFailed { .. }));
    assert!(!calls.iter().any(|c| c.starts_with("set")), "{calls:?}");
    let records = kit.records_of(refusal.reopened.expect("rolled back").expect("opens"));
    assert_eq!(kit::all(&records), live);
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
    assert_eq!(kit.keys.store_ids(), vec![old]);
}

/// D190, D198 (breaks RK3, RK4: only the old, or only the new, id listed): every entry a restore can leave
/// behind is still removed by a later start. After a cancelled restore, the new store's entry comes back as
/// a power loss that undoes the finished delete brings it back (D189). After a finished one, the owner
/// removes the safety copy's folder by hand, which leaves the old store's entry. Another folder's entry,
/// there throughout, stays.
#[test]
fn every_leftover_a_restore_can_make_is_still_swept() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    let elsewhere = StoreId::new();
    let key = || KeychainKey::from_bytes([0x5a; 32]);
    kit.keys.set(&elsewhere, &key()).unwrap();
    let old = kit.store_id();

    let prepared = prepare(&kit, records, &bytes).expect("prepared");
    let cancelled = prepared.record().new_store_id;
    drop(prepared.cancel().reopened.expect("undone").expect("opens"));
    kit.keys.set(&cancelled, &key()).unwrap();
    drop(kit.records());
    assert_eq!(kit.keys.store_ids(), sorted(vec![old, elsewhere]));

    let folder = restore(&kit, &bytes);
    let new = kit.store_id();
    drop(kit.records());
    assert_eq!(kit.keys.store_ids(), sorted(vec![old, new, elsewhere]));
    std::fs::remove_dir_all(kit.dir.join(folder)).unwrap();
    drop(kit.records());
    assert_eq!(kit.keys.store_ids(), sorted(vec![new, elsewhere]));
}

/// D198 item 2 (break RK5: the list emptied by the sweep): the list is never pruned. Every id of every
/// restore stays in it, after the entry is swept too, because a finished delete can still be lost (D189):
/// when the entry comes back, the next start removes it again.
#[test]
fn the_list_is_never_pruned() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    drop(records);
    let first = kit.store_id();
    let folder = restore(&kit, &bytes);
    let second = kit.store_id();
    kit.clock.set(kit.clock.now() + time::Duration::seconds(2));
    restore(&kit, &bytes);
    let third = kit.store_id();
    std::fs::remove_dir_all(kit.dir.join(folder)).unwrap();
    for _ in 0..2 {
        drop(kit.records());
        assert!(!kit.keys.store_ids().contains(&first), "swept");
        assert_eq!(kit.restored_keys(), sorted(vec![first, second, third]));
        // The finished delete is undone by a power loss.
        kit.keys
            .set(&first, &KeychainKey::from_bytes([0x5a; 32]))
            .unwrap();
    }
}

/// D198 item 4 (break RK6: the folder counted as a store's leftover): the list blocks nothing. With no store
/// beside it a first run makes one; a restore goes ahead beside it; and the owner action that removes an
/// empty leftover restore folder still does, leaving the list as it was.
#[test]
fn the_list_left_behind_blocks_nothing() {
    let _serial = serial();
    let (kit, records, bytes) = kit_with_backup();
    drop(prepare(&kit, records, &bytes).expect("prepared"));
    let listed = kit.restored_keys();
    assert_eq!(listed.len(), 2, "a rolled-back restore leaves the list");

    std::fs::create_dir(kit.dir.join("restore.old")).unwrap();
    assert_eq!(remove_empty_leftover(&kit.dir, RestoreFolder::Old), Ok(()));
    assert!(!kit.dir.join("restore.old").exists());
    assert_eq!(kit.restored_keys(), listed);

    restore(&kit, &bytes);
    assert_eq!(kit.restored_keys().len(), 3, "the old id was there already");

    // The store and its safety copy gone, as an owner starting over leaves the folder.
    for name in ["store.db", "store.keys"] {
        std::fs::remove_file(kit.dir.join(name)).unwrap();
    }
    std::fs::remove_dir_all(kit.dir.join("safety")).unwrap();
    let clock = kit.clock.as_ref();
    let started = startup::start(&kit.dir, &kit.keys, Recovery::NotGiven, clock);
    assert!(matches!(started, Ok(Started::Created { .. })));
    assert_eq!(kit.restored_keys().len(), 3);
}
