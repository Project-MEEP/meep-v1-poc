//! First run (spec 002 T041; FR-002, FR-003, R5, R7, FOUND-02, owner decision D26). The first start
//! creates the store and returns the recovery key once; the key is then in no file Meep keeps and
//! not in the keychain; the next start opens with no typing. A first run that fails or stops
//! before the owner sees the recovery key leaves nothing behind.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_storage::keychain::KeyStore;
use meep_storage::keys::DataKey;
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots::{self, SLOTS_FILE};
use meep_storage::startup::{CREATING_FILE, Recovery, Refusal, Started};
use meep_storage::store::Store;
use support::startup_kit::*;
use support::{STORE_FILE, clock, contains};

/// FR-002, FR-003: the first start makes the store and returns the recovery key; the next start
/// opens it with no typing and returns no key.
#[test]
fn the_first_run_creates_the_store_and_returns_the_recovery_key_once() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();

    let Started::Created { open, recovery_key } =
        start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the first start creates the store");
    };
    let header = open.store().header().unwrap();
    assert_eq!(header.format_version, 1);
    assert_eq!(recovery_key.printed().len(), 91 + 12);
    drop(recovery_key);
    drop(open);
    assert_eq!(
        names(dir.path()),
        vec![STORE_FILE, SLOTS_FILE, "store.lock"],
        "the marker is gone"
    );

    let Started::Opened(open) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("the next start opens with no typing");
    };
    assert_eq!(open.store().header().unwrap().store_id, header.store_id);
}

/// FR-002, R7: after the key is shown it is in no file Meep keeps, in its printed form or as one
/// run of digits, and the keychain was written once, with the keychain slot's own key.
#[test]
fn the_recovery_key_is_in_no_file_and_not_in_the_keychain() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let Started::Created { open, recovery_key } =
        start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the first start creates the store");
    };
    let store_id = open.store().header().unwrap().store_id;
    let printed = recovery_key.printed().to_string();
    let digits: String = printed.chars().filter(char::is_ascii_digit).collect();
    let first_group = printed.split(' ').next().unwrap().to_string();
    drop(open);

    for (path, bytes) in files(dir.path()) {
        for needle in [&printed, &digits, &first_group] {
            assert!(
                !contains(&bytes, needle.as_bytes()),
                "{} holds the recovery key",
                path.display()
            );
        }
    }
    assert_eq!(keys.sets.get(), 1, "one keychain write");
    // The keychain holds the keychain slot's key: deleting it leaves only the recovery key, which
    // opens the store; nothing else in the keychain is needed or used.
    assert!(keys.get(&store_id).unwrap().is_some());
    keys.delete(&store_id).unwrap();
    let started = start(dir.path(), &keys, Recovery::Key(&recovery_key)).unwrap();
    assert!(matches!(started, Started::Recovered { .. }));
}

/// D26: a first run whose keychain write fails removes everything it made, and the next start
/// makes the store from the beginning.
#[test]
fn a_failed_first_run_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    keys.refuse_set.set(true);

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert!(matches!(refusal, Refusal::Failed(_)), "{refusal:?}");
    assert_eq!(names(dir.path()), vec!["store.lock"]);

    keys.refuse_set.set(false);
    let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
    assert!(matches!(started, Started::Created { .. }));
}

/// D26: a first run that stopped before the owner saw the recovery key (its marker is still
/// there) is removed, keychain entry included, and the store is made again with a new id.
#[test]
fn an_interrupted_first_run_is_removed_and_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let old_id = made_store(dir.path(), &keys);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();

    let Started::Created { open, .. } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the unfinished store is made again");
    };
    let new_id = open.store().header().unwrap().store_id;
    assert_ne!(new_id, old_id);
    assert!(
        keys.get(&old_id).unwrap().is_none(),
        "the old entry is gone"
    );
    assert!(keys.get(&new_id).unwrap().is_some());
    assert!(!dir.path().join(CREATING_FILE).exists());
}

/// D26: a store file without its slot file and without the marker is not a first run. It cannot
/// be opened, and it is kept exactly as it is.
#[test]
fn a_store_without_its_slot_file_is_refused_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let data_key = DataKey::from_bytes(DATA_KEY);
    drop(Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap());
    let before = std::fs::read(dir.path().join(STORE_FILE)).unwrap();

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert!(matches!(
        refusal,
        Refusal::Failed(Error::StoreOpenFailed { .. })
    ));
    assert_eq!(refusal.message().id, MessageId::StoreUnreadable);
    assert_eq!(std::fs::read(dir.path().join(STORE_FILE)).unwrap(), before);
    assert!(!dir.path().join(SLOTS_FILE).exists());
}

/// FR-024, FR-035: while one start holds the store, a second is refused with
/// `store-already-open`, and nothing is created or opened.
#[test]
fn a_second_start_while_the_first_holds_the_store_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let first = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert_eq!(refusal, Refusal::AlreadyOpen);
    assert_eq!(refusal.message().id, MessageId::StoreAlreadyOpen);
    drop(first);
}

/// FOUND-02: the store's slots are the two of v1.0, and the recovery slot is the one the printed
/// key opens; a key of the same form that is not this store's does not.
#[test]
fn the_returned_key_opens_this_store_and_no_other_key_does() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let Started::Created { open, recovery_key } =
        start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the first start creates the store");
    };
    drop(open);
    let read_back = RecoveryKey::parse(&recovery_key.printed()).unwrap();
    assert!(slots::unwrap_with_recovery(dir.path(), &read_back).is_ok());
    assert!(matches!(
        slots::unwrap_with_recovery(dir.path(), &RecoveryKey::from_bytes([0x18; 32])),
        Err(Error::StoreKeyRejected)
    ));
    assert_eq!(slots::read(dir.path()).unwrap().slots.len(), 2);
}

/// D26, WDP-7c Revision 3 N1 (breaks: the marker's creation not flushed; its removal not flushed,
/// as on Windows before): the marker is made durable before the store is made, and its removal
/// is made durable before the recovery key is returned.
#[test]
fn the_first_run_flushes_the_marker_before_the_store_and_its_removal_after() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    meep_durable::probe::take();
    let Started::Created { .. } = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("the first start creates the store");
    };
    let flushes = meep_durable::probe::take_for(dir.path());
    let first = flushes.first().expect("a flush after the marker");
    assert!(first.iter().any(|n| n == CREATING_FILE), "{flushes:?}");
    assert!(
        !first.iter().any(|n| n == STORE_FILE || n == SLOTS_FILE),
        "{flushes:?}"
    );
    let last = flushes.last().expect("a flush after the removal");
    assert!(!last.iter().any(|n| n == CREATING_FILE), "{flushes:?}");
    assert!(last.iter().any(|n| n == STORE_FILE), "{flushes:?}");
    assert!(last.iter().any(|n| n == SLOTS_FILE), "{flushes:?}");
}

/// A store made by a real first run, with `records` saved and then `deleted` of them deleted, and
/// its first-run marker put back afterwards, as a copy or a sync could. Its id.
fn live_store_with_marker(
    dir: &std::path::Path,
    keys: &Keys,
    records: usize,
    deleted: usize,
) -> meep_core::ids::StoreId {
    use meep_core::ports::{Provenance, RecordStore};
    let Started::Created { open, .. } = start(dir, keys, Recovery::NotGiven).unwrap() else {
        panic!("the first start creates the store");
    };
    let store_id = open.store().header().unwrap().store_id;
    let records_api = open.into_records(std::sync::Arc::new(clock())).unwrap();
    records_api
        .register_address(
            meep_core::address::Address::parse("Alpha.Meep.Sample.Notes.Item").unwrap(),
        )
        .unwrap();
    let mut saved = Vec::new();
    for i in 0..records {
        saved.push(
            records_api
                .save(
                    "Alpha.Meep.Sample.Notes.Item",
                    format!("synthetic {i}").into_bytes(),
                    Provenance::Entered,
                    vec![],
                )
                .unwrap()
                .id,
        );
    }
    for id in saved.iter().take(deleted) {
        records_api.delete(*id, vec![]).unwrap();
    }
    drop(records_api);
    std::fs::write(dir.join(CREATING_FILE), b"").unwrap();
    store_id
}

/// XDL8 (break: no proof asked for before deleting; or records not counted): a first-run marker
/// beside a store holding records deletes nothing. The start is refused, and every file and the
/// keychain entry stay.
#[test]
fn a_marker_beside_a_store_with_records_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = live_store_with_marker(dir.path(), &keys, 1, 0);
    let before = names(dir.path());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert_eq!(names(dir.path()), before);
    assert!(keys.get(&store_id).unwrap().is_some());
}

/// XDL8 (break: history past the first entry not checked): a store whose only record was deleted
/// still has history, so it is not a first run either.
#[test]
fn a_marker_beside_a_store_with_history_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    live_store_with_marker(dir.path(), &keys, 1, 1);
    let before = names(dir.path());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert_eq!(names(dir.path()), before);
}

/// XDL8 (break: a missing key taken as proof): with no key for the store on this computer (a store
/// synced in from another one), nothing can be proven, so nothing is deleted.
#[test]
fn a_marker_with_no_key_on_this_computer_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    let before = names(dir.path());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert_eq!(names(dir.path()), before);
}

/// XDL8: the owner's explicit "start over" removes an unproven first run, and the next start makes
/// a new store.
#[test]
fn the_owner_can_discard_an_unproven_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let old_id = live_store_with_marker(dir.path(), &keys, 1, 0);
    meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys).unwrap();
    assert!(keys.get(&old_id).unwrap().is_none());
    let Started::Created { open, .. } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("a new store is made");
    };
    assert_ne!(open.store().header().unwrap().store_id, old_id);
}

/// XDL8 (break: discard without its marker): the explicit discard refuses when there is no
/// first-run marker, so it can never delete an ordinary store.
#[test]
fn discarding_without_a_marker_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    live_store_with_marker(dir.path(), &keys, 1, 0);
    std::fs::remove_file(dir.path().join(CREATING_FILE)).unwrap();
    let before = names(dir.path());
    assert_eq!(
        meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys),
        Err(Error::NotFound)
    );
    assert_eq!(names(dir.path()), before);
}

/// FOUND-07 item 3, D13a (Codex P1 on #141; break: the guard not run): a release build with a
/// test-only feature compiled in refuses the explicit discard before touching anything.
#[test]
fn the_discard_refuses_a_build_with_a_test_feature() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = live_store_with_marker(dir.path(), &keys, 1, 0);
    let before = names(dir.path());
    let profile = meep_storage::test_features::BuildProfile {
        release: true,
        test_features: vec!["meep-storage/in-memory-key-store"],
        allow_var: true,
    };
    assert_eq!(
        meep_storage::startup::discard_unfinished_first_run_under(dir.path(), &keys, &profile),
        Err(Error::TestBuildRefused)
    );
    assert_eq!(names(dir.path()), before);
    assert!(keys.get(&store_id).unwrap().is_some());
}
