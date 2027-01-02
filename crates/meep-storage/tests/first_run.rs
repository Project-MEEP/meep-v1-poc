//! First run (spec 002 T041; FR-002, FR-003, R5, R7, FOUND-02, owner decision D26). The first start
//! creates the store and returns the recovery key once; the key is then in no file Meep keeps and
//! not in the keychain; the next start opens with no typing. A first run that fails or stops
//! before confirmation must not open silently.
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

    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the first start creates the store");
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    let recovery_key = RecoveryKey::parse(&printed).unwrap();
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
    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the first start creates the store");
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    let recovery_key = RecoveryKey::parse(&printed).unwrap();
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
/// makes the store from the beginning. Only the boot log's line about the refusal stays (T133;
/// `refused_start_log.rs` has its bytes).
#[test]
fn a_failed_first_run_leaves_nothing_behind_but_the_boot_logs_line() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    keys.refuse_set.set(true);

    let refusal = start(dir.path(), &keys, Recovery::NotGiven).err().unwrap();
    assert!(matches!(refusal, Refusal::Failed(_)), "{refusal:?}");
    assert_eq!(names(dir.path()), vec!["boot.log", "store.lock"]);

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

    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the unfinished store is made again");
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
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
    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the first start creates the store");
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    let recovery_key = RecoveryKey::parse(&printed).unwrap();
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
/// is made durable when the recovery key is confirmed.
#[test]
fn the_first_run_flushes_the_marker_before_the_store_and_its_removal_after() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    meep_durable::probe::take();
    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("the first start creates the store");
    };
    let printed = setup.show_once().unwrap().printed();
    let _open = setup.confirm_first_run(&printed).unwrap();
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

/// A completed store from before the confirmation flag. Its zero alone
/// must never authorize deletion of records or history (XDL8).
fn legacy_store_with_marker(
    dir: &std::path::Path,
    keys: &Keys,
    records: usize,
    deleted: usize,
) -> meep_core::ids::StoreId {
    made_store(dir, keys);
    let Started::Opened(open) = start(dir, keys, Recovery::NotGiven).unwrap() else {
        panic!("legacy store")
    };
    save_then_mark(dir, open, records, deleted)
}

fn save_then_mark(
    dir: &std::path::Path,
    open: meep_storage::startup::OpenStore,
    records: usize,
    deleted: usize,
) -> meep_core::ids::StoreId {
    use meep_core::ports::{Provenance, RecordStore};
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
    let store_id = legacy_store_with_marker(dir.path(), &keys, 1, 0);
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
    legacy_store_with_marker(dir.path(), &keys, 1, 1);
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

/// A first run that stopped before this computer got its key, so that a start refuses it.
fn setup_without_key(dir: &std::path::Path, keys: &Keys) -> meep_core::ids::StoreId {
    drop(start(dir, keys, Recovery::NotGiven).unwrap());
    let id = slots::read(dir).unwrap().store_id;
    keys.delete(&id).unwrap();
    id
}

/// The discard refuses with `expected`, and every file and the keychain entry stay.
fn never_discarded(dir: &std::path::Path, keys: &Keys, expected: Error, case: &str) {
    never_discarded_from(dir, keys, &made_id(dir), expected, case);
}

/// As `never_discarded`, for a folder whose slot file does not name the store.
fn never_discarded_from(
    dir: &std::path::Path,
    keys: &Keys,
    id: &meep_core::ids::StoreId,
    expected: Error,
    case: &str,
) {
    let (before, listed) = (files(dir), names(dir));
    let had_key = keys.get(id).unwrap().is_some();
    assert_eq!(
        meep_storage::startup::discard_unfinished_first_run(dir, keys),
        Err(expected),
        "{case}"
    );
    assert!(files(dir) == before, "{case}");
    assert_eq!(names(dir), listed, "{case}");
    assert_eq!(keys.get(id).unwrap().is_some(), had_key, "{case}");
}

/// The Diagnostic log stops the discard by itself, so a test of another sign takes it away.
fn remove_diagnostic_log(dir: &std::path::Path) {
    for name in names(dir) {
        if name.starts_with("diagnostic.db") {
            std::fs::remove_file(dir.join(name)).unwrap();
        }
    }
}

fn made_id(dir: &std::path::Path) -> meep_core::ids::StoreId {
    slots::read(dir).unwrap().store_id
}

/// `made_store`, changed by `change`, with the marker beside it.
fn marked_store(dir: &std::path::Path, keys: &Keys, change: &str) -> meep_core::ids::StoreId {
    let id = made_store(dir, keys);
    support::keyed(dir, &DATA_KEY)
        .execute_batch(change)
        .unwrap();
    std::fs::write(dir.join(CREATING_FILE), b"").unwrap();
    id
}

/// XDL8, FIRST-01: the owner's explicit "start over" removes an unproven first run, and the next start makes
/// a new store.
#[test]
fn the_owner_can_discard_an_unproven_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let old_id = setup_without_key(dir.path(), &keys);
    meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys).unwrap();
    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("a new store is made");
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    assert_ne!(open.store().header().unwrap().store_id, old_id);
}

/// FIRST-01, XDL8 (break: the discard does not look into the store): records that Meep can read, or the history
/// of deleted ones, stop the discard. Every file and the keychain entry stay.
#[test]
fn a_store_with_readable_records_or_history_is_never_discarded() {
    for deleted in [0, 1] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        legacy_store_with_marker(dir.path(), &keys, 1, deleted);
        remove_diagnostic_log(dir.path());
        let case = format!("{deleted} deleted");
        never_discarded(dir.path(), &keys, Error::StoreFirstRunHoldsData, &case);
    }
}

/// FIRST-01 (break: one of the signs not asked for): each sign of use stops the discard by itself.
#[test]
fn each_sign_of_use_alone_stops_the_discard() {
    for (sign, change) in [
        (
            "a record",
            "ALTER TABLE records RENAME TO original_records;
            CREATE TABLE records(id INTEGER); INSERT INTO records VALUES(1)",
        ),
        (
            "a second entry",
            "INSERT INTO change_log
            SELECT 1, ts, record_alias, actor, outcome, 'record_created', details, prev_hash, hash
            FROM change_log",
        ),
        (
            "another first entry",
            "DROP TRIGGER change_log_no_update;
            UPDATE change_log SET kind = 'restored_from_rescue_backup'",
        ),
        (
            "a later end of the history",
            "UPDATE change_log_head SET seq = 1",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        marked_store(dir.path(), &keys, change);
        never_discarded(dir.path(), &keys, Error::StoreFirstRunHoldsData, sign);
    }
}

/// The control of the refusals around it: with the creation and nothing else in the store, no confirmation, and its
/// key here, every question is answered with "no". The keychain entry goes too.
#[test]
fn a_store_that_shows_no_use_is_discarded_with_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = marked_store(dir.path(), &keys, "");
    meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys).unwrap();
    assert_eq!(names(dir.path()), vec!["store.lock"]);
    assert!(keys.get(&id).unwrap().is_none());
}

/// FIRST-01 (break: the slot file goes with the rest, or is not flushed): its removal is on the disk while the
/// database is still there, so a power cut never leaves slots without their database.
#[test]
fn the_discard_flushes_the_removal_of_the_slots_before_the_database_goes() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    marked_store(dir.path(), &keys, "");
    meep_durable::probe::take();
    meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys).unwrap();
    let flushes = meep_durable::probe::take_for(dir.path());
    let lists = |flush: &[String], name: &str| flush.iter().any(|n| n == name);
    assert!(
        flushes
            .iter()
            .any(|f| lists(f, STORE_FILE) && !lists(f, SLOTS_FILE)),
        "{flushes:?}"
    );
}

/// FIRST-01 (break: a failed first run removes its database first, or does not flush the slot file's removal): it
/// keeps the discard's order.
#[test]
fn a_failed_first_run_flushes_the_removal_of_the_slots_before_the_database_goes() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    keys.refuse_set.set(true);
    meep_durable::probe::take();
    assert!(start(dir.path(), &keys, Recovery::NotGiven).is_err());
    let flushes = meep_durable::probe::take_for(dir.path());
    let lists = |flush: &[String], name: &str| flush.iter().any(|n| n == name);
    assert!(
        flushes
            .iter()
            .any(|f| lists(f, STORE_FILE) && !lists(f, SLOTS_FILE)),
        "{flushes:?}"
    );
}

/// FIRST-01, FR-002 (break: the discard asks only for records and history): the store itself says that its setup was
/// confirmed, or holds a value that this Meep does not know. Empty or not, it is no unfinished setup.
#[test]
fn a_store_whose_setup_was_confirmed_is_never_discarded() {
    for version in [1, 2, -1] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let change = format!("PRAGMA user_version = {version}");
        marked_store(dir.path(), &keys, &change);
        never_discarded(dir.path(), &keys, Error::StoreFirstRunUnproven, &change);
    }
}

/// FIRST-01 (breaks: a question that fails counts as "no"; a history without its first entry counts as unused):
/// a damaged table stops the discard, in an unconfirmed store and in a confirmed one.
#[test]
fn a_question_without_an_answer_stops_the_discard() {
    for damage in [
        "DROP TABLE records",
        "DROP TABLE change_log",
        "DROP TABLE change_log_head",
        "DROP TRIGGER change_log_no_delete; DELETE FROM change_log",
    ] {
        for version in [0, 1] {
            let dir = tempfile::tempdir().unwrap();
            let keys = Keys::new();
            let change = format!("{damage}; PRAGMA user_version = {version}");
            marked_store(dir.path(), &keys, &change);
            never_discarded(dir.path(), &keys, Error::StoreFirstRunUnproven, &change);
        }
    }
}

/// FIRST-01 (break: a store that does not open counts as empty): a newer store, a database that does not read, a
/// log that is not folded in, no database beside the slots and a key that does not fit.
#[test]
fn a_store_that_does_not_open_stops_the_discard() {
    use meep_storage::keychain::KeychainKey;
    type Change = fn(&std::path::Path, &Keys);
    let cases: [(&str, Change, Error); 5] = [
        (
            "newer",
            |dir, _| {
                support::keyed(dir, &DATA_KEY)
                    .execute_batch("UPDATE store_header SET format_version = 99")
                    .unwrap();
            },
            Error::StoreTooNew,
        ),
        (
            "unreadable",
            |dir, _| std::fs::write(dir.join(STORE_FILE), [7_u8; 8192]).unwrap(),
            Error::StoreFirstRunUnproven,
        ),
        (
            "no database",
            |dir, _| std::fs::remove_file(dir.join(STORE_FILE)).unwrap(),
            Error::StoreFirstRunUnproven,
        ),
        (
            "pending log",
            |dir, _| std::fs::write(dir.join(support::WAL_FILE), [0_u8; 4096]).unwrap(),
            Error::StoreFirstRunUnproven,
        ),
        (
            "another key",
            |dir, keys| {
                keys.set(&made_id(dir), &KeychainKey::from_bytes([0x3C; 32]))
                    .unwrap();
            },
            Error::StoreFirstRunUnproven,
        ),
    ];
    for (case, change, expected) in cases {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        marked_store(dir.path(), &keys, "");
        change(dir.path(), &keys);
        never_discarded(dir.path(), &keys, expected, case);
    }
}

/// FIRST-01 (break: a slot file that does not read counts as none): its store may be one that the recovery key
/// still opens.
#[test]
fn a_slot_file_that_does_not_read_stops_the_discard() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = marked_store(dir.path(), &keys, "");
    std::fs::write(dir.path().join(SLOTS_FILE), b"broken").unwrap();
    let expected = Error::StoreFirstRunUnproven;
    never_discarded_from(dir.path(), &keys, &id, expected, "broken slots");
}

/// What makes Meep unable to look into a store: its slot file is away, or this computer has no key for it.
fn lose(what: &str, dir: &std::path::Path, keys: &Keys, id: &meep_core::ids::StoreId) {
    match what {
        "slots" => std::fs::remove_file(dir.join(SLOTS_FILE)).unwrap(),
        _ => keys.delete(id).unwrap(),
    }
}

/// FIRST-01 (break: a store without its slot file or its key always counts as unfinished): a sync can bring the
/// slots back later, and the recovery key needs no key here. So a store with more in it than a setup writes stays:
/// one record of a page, or a few short ones.
#[test]
fn a_store_larger_than_a_setup_makes_is_kept_without_its_slots_or_key() {
    for lost in ["slots", "key"] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let long_record = "INSERT INTO records VALUES
            ('synthetic', 'synthetic', '', '', '', '', '', zeroblob(4096), zeroblob(24))";
        let id = marked_store(dir.path(), &keys, long_record);
        lose(lost, dir.path(), &keys, &id);
        let expected = Error::StoreFirstRunHoldsData;
        let case = format!("a long record, no {lost}");
        never_discarded_from(dir.path(), &keys, &id, expected.clone(), &case);

        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let id = legacy_store_with_marker(dir.path(), &keys, 30, 0);
        remove_diagnostic_log(dir.path());
        lose(lost, dir.path(), &keys, &id);
        let case = format!("short records, no {lost}");
        never_discarded_from(dir.path(), &keys, &id, expected, &case);
    }
}

/// FIRST-01 (breaks: a log beside a store without slots is not counted; a limit below what a setup writes): the
/// database and its log may each be as large as a setup leaves them, as a stop in the fold-in does, and no larger.
/// `store.rs` proves the two sizes.
#[test]
fn without_slots_a_store_may_be_as_large_as_a_setup_makes_it_and_no_larger() {
    const LOG: usize = 32 + 9 * (24 + 4096);
    for (more_database, log, kept) in [
        (0, 0, false),
        (0, LOG, false),
        (0, LOG + 1, true),
        (1, 0, true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        let id = marked_store(dir.path(), &keys, "");
        lose("slots", dir.path(), &keys, &id);
        let database = dir.path().join(STORE_FILE);
        let mut bytes = std::fs::read(&database).unwrap();
        bytes.resize(bytes.len() + more_database, 0);
        std::fs::write(&database, bytes).unwrap();
        std::fs::write(dir.path().join(support::WAL_FILE), vec![0_u8; log]).unwrap();
        let case = format!("database + {more_database}, log {log}");
        if kept {
            let expected = Error::StoreFirstRunHoldsData;
            never_discarded_from(dir.path(), &keys, &id, expected, &case);
        } else {
            meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys).unwrap();
            assert_eq!(names(dir.path()), vec!["store.lock"], "{case}");
        }
    }
}

/// FIRST-01, WDP-7c (break: the discard looks only at the store): beside a restore or a copy, or with something
/// else than a plain file in the place of one, nothing goes, and the key of the earlier store least of all.
#[test]
fn other_work_in_the_folder_stops_the_discard() {
    use meep_core::errors::RestoreFolder::{Old, Staging};
    for (evidence, expected) in [
        (
            "restore.old/store.db",
            Error::RestoreLeftoverFolder { folder: Old },
        ),
        (
            "restore.staging/store.db",
            Error::RestoreLeftoverFolder { folder: Staging },
        ),
        ("store.restore.1", Error::RestoreInconsistent),
        ("store.restore.1.tmp", Error::RestoreInconsistent),
        ("safety/earlier/store.db", Error::StoreFirstRunUnproven),
        (".meep-damaged/store.db", Error::StoreFirstRunUnproven),
        ("store.db-shm/item", Error::StoreFirstRunUnproven),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        marked_store(dir.path(), &keys, "");
        let item = dir.path().join(evidence);
        std::fs::create_dir_all(item.parent().unwrap()).unwrap();
        std::fs::write(&item, b"synthetic").unwrap();
        never_discarded(dir.path(), &keys, expected, evidence);
        assert_eq!(std::fs::read(item).unwrap(), b"synthetic", "{evidence}");
    }
}

/// FIRST-01 (break: a missing key ends the questions too early): what can be seen without any key still stops the
/// discard. Without these signs it goes on (`the_owner_can_discard_an_unproven_first_run`).
#[test]
fn a_sign_of_use_that_needs_no_key_stops_the_discard() {
    for (name, expected) in [
        ("diagnostic.db", Error::StoreFirstRunHoldsData),
        ("store.keys.new", Error::StoreFirstRunUnproven),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        setup_without_key(dir.path(), &keys);
        std::fs::write(dir.path().join(name), b"synthetic").unwrap();
        never_discarded(dir.path(), &keys, expected, name);
    }
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    setup_without_key(dir.path(), &keys);
    let path = dir.path().join(SLOTS_FILE);
    let text = std::fs::read_to_string(&path).unwrap();
    let renewed = text.replacen(support::CREATED_AT, "2026-12-30T00:00:00Z", 1);
    assert_ne!(renewed, text);
    std::fs::write(&path, renewed).unwrap();
    let case = "slots of different times";
    never_discarded(dir.path(), &keys, Error::StoreFirstRunHoldsData, case);
}

/// FIRST-01 (break: the marker's kind is seen only when it is removed, after everything else): setup makes an empty
/// file, so a folder or a file with content is no marker.
#[test]
fn something_else_in_the_markers_place_stops_the_discard() {
    for folder in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        made_store(dir.path(), &keys);
        let marker = dir.path().join(CREATING_FILE);
        if folder {
            std::fs::create_dir(&marker).unwrap();
        } else {
            std::fs::write(&marker, b"unexpected").unwrap();
        }
        let case = format!("folder: {folder}");
        never_discarded(dir.path(), &keys, Error::StoreFirstRunUnproven, &case);
    }
}

/// D167 C2 b (break: an unreachable keychain taken as a missing key): Meep cannot look into the store now, but
/// could later, so nothing is deleted.
#[test]
fn an_unreachable_keychain_stops_the_discard() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = marked_store(dir.path(), &keys, "");
    let before = files(dir.path());
    keys.refuse_get.set(true);
    assert_eq!(
        meep_storage::startup::discard_unfinished_first_run(dir.path(), &keys),
        Err(Error::StoreFirstRunUnproven)
    );
    keys.refuse_get.set(false);
    assert!(files(dir.path()) == before);
    assert!(keys.get(&id).unwrap().is_some());
}

/// FIRST-01, FR-024 (break: the discard takes the lock itself, or lets it go): after a refused start the discard
/// works under the lock that start still holds, and the next start goes on under the same one.
#[test]
fn a_refused_setup_is_discarded_and_started_again_under_one_lock() {
    use meep_storage::startup::{self, FolderOutcome};
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    setup_without_key(dir.path(), &keys);
    let FolderOutcome::Locked(folder) = startup::try_lock(dir.path()).unwrap() else {
        panic!("the lock is free")
    };
    let refused = startup::start_holding(folder, &keys, Recovery::NotGiven, &clock())
        .err()
        .expect("an unproven setup");
    assert_eq!(
        refused.refusal,
        Refusal::Failed(Error::StoreFirstRunUnproven)
    );
    startup::discard_unfinished_first_run_holding(&refused.folder, &keys).unwrap();
    assert_eq!(names(dir.path()), vec!["store.lock"]);
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::AlreadyOpen)
    );
    assert!(matches!(
        startup::start_holding(refused.folder, &keys, Recovery::NotGiven, &clock()),
        Ok(Started::Created { .. })
    ));
}

/// XDL8 (break: discard without its marker): the explicit discard refuses when there is no
/// first-run marker, so it can never delete an ordinary store.
#[test]
fn discarding_without_a_marker_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    legacy_store_with_marker(dir.path(), &keys, 1, 0);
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
    let store_id = legacy_store_with_marker(dir.path(), &keys, 1, 0);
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

// #175: dropping the start before a browser opens must not complete setup.
#[test]
fn an_unconfirmed_first_run_still_needs_setup() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    drop(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    assert!(dir.path().join(CREATING_FILE).is_file());
    assert!(matches!(
        start(dir.path(), &keys, Recovery::NotGiven),
        Ok(Started::Created { .. })
    ));
}

#[test]
fn shown_but_unconfirmed_key_is_replaced_and_only_the_new_key_finishes_setup() {
    use meep_storage::startup::ConfirmationError;
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let begin = || {
        let Started::Created { setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
        else {
            panic!("setup must still be required")
        };
        setup
    };
    let mut first = begin();
    assert_eq!(first.warning(), None);
    assert_eq!(first.prompt(), MessageId::FirstRunConfirm);
    assert!(matches!(
        first.confirm_first_run(""),
        Err(ConfirmationError::NotPending)
    ));
    let old = first.show_once().unwrap().printed();
    assert!(first.show_once().is_none());
    drop(first);
    let mut next = begin();
    assert_eq!(next.warning(), Some(MessageId::FirstRunRestarted));
    let current = next.show_once().unwrap().printed();
    assert!(slots::unwrap_with_recovery(dir.path(), &RecoveryKey::parse(&old).unwrap()).is_err());
    assert!(matches!(
        next.confirm_first_run(&old),
        Err(ConfirmationError::Mismatch(_))
    ));
    // The lock itself is exclusively held on Windows.
    let snapshot = || {
        [STORE_FILE, SLOTS_FILE, CREATING_FILE]
            .map(|name| std::fs::read(dir.path().join(name)).unwrap())
    };
    let before = snapshot();
    let Err(ConfirmationError::Mismatch(miss)) = next.confirm_first_run(&current[..7]) else {
        panic!("truncated input must fail")
    };
    assert_eq!(miss.group, 2);
    assert_eq!(miss.message().id, MessageId::RecoveryKeyMismatchGroup);
    assert!(snapshot() == before);
    assert!(dir.path().join(CREATING_FILE).is_file());
    assert!(next.show_once().is_none());
    let pasted = zeroize::Zeroizing::new(current.replace(' ', "-\n"));
    let open = next.confirm_first_run(&pasted).unwrap();
    assert!(!dir.path().join(CREATING_FILE).exists());
    assert!(matches!(
        next.confirm_first_run(&current),
        Err(ConfirmationError::NotPending)
    ));
    drop(open);
    assert!(matches!(
        start(dir.path(), &keys, Recovery::NotGiven),
        Ok(Started::Opened(_))
    ));
}

#[test]
fn failed_recreation_keeps_the_warning_for_the_next_attempt() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    drop(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    keys.refuse_set.set(true);
    assert!(start(dir.path(), &keys, Recovery::NotGiven).is_err());
    keys.refuse_set.set(false);
    let Started::Created { setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("a fresh attempt")
    };
    assert_eq!(setup.warning(), Some(MessageId::FirstRunRestarted));
}

#[test]
fn an_unreadable_unconfirmed_store_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    drop(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let id = slots::read(dir.path()).unwrap().store_id;
    std::fs::write(dir.path().join(STORE_FILE), b"broken").unwrap();
    let before = files(dir.path());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert!(files(dir.path()) == before);
    assert!(keys.get(&id).unwrap().is_some());
}

#[test]
fn a_damaged_marker_is_not_proof_of_an_unfinished_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = made_store(dir.path(), &keys);
    std::fs::write(dir.path().join(CREATING_FILE), b"unexpected").unwrap();
    let before = files(dir.path());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert!(files(dir.path()) == before);
    assert!(keys.get(&id).unwrap().is_some());
}

#[test]
fn a_restore_folder_blocks_replacement_before_cleanup() {
    use meep_core::errors::RestoreFolder;
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    drop(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let id = slots::read(dir.path()).unwrap().store_id;
    std::fs::create_dir(dir.path().join("restore.old")).unwrap();
    let before = files(dir.path());
    assert!(matches!(
        start(dir.path(), &keys, Recovery::NotGiven),
        Err(Refusal::Failed(Error::RestoreLeftoverFolder {
            folder: RestoreFolder::Old
        }))
    ));
    assert!(files(dir.path()) == before);
    assert!(keys.get(&id).unwrap().is_some());
}

// #175. A checkpoint must have completed before the browser can see a key.
#[test]
fn setup_has_no_pending_log_even_while_open() {
    let dir = tempfile::tempdir().unwrap();
    let _pending = start(dir.path(), &Keys::new(), Recovery::NotGiven).unwrap();
    assert!(
        std::fs::metadata(dir.path().join(support::WAL_FILE)).map_or_else(
            |e| e.kind() == std::io::ErrorKind::NotFound,
            |m| m.len() == 0
        )
    );
}

fn kept_on_restart(dir: &std::path::Path, keys: &Keys) {
    let id = slots::read(dir).unwrap().store_id;
    let before = files(dir);
    assert_eq!(
        start(dir, keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert!(files(dir) == before);
    assert!(keys.get(&id).unwrap().is_some());
}

#[test]
fn an_ignored_log_is_never_proof_of_an_empty_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    std::fs::write(dir.path().join(support::WAL_FILE), [0; 4096]).unwrap();
    kept_on_restart(dir.path(), &keys);
}

#[test]
fn a_safety_copy_blocks_first_creation_and_replacement() {
    for marked in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        if marked {
            std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
        }
        let folder = dir.path().join("safety").join("earlier");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(SLOTS_FILE), b"synthetic").unwrap();
        let result = start(dir.path(), &keys, Recovery::NotGiven);
        let expected = if marked {
            Error::StoreFirstRunUnproven
        } else {
            Error::StoreMissingWithCopy {
                folder: meep_core::errors::CopyFolder::Safety,
            }
        };
        assert_eq!(result.err(), Some(Refusal::Failed(expected)));
        assert!(!dir.path().join(STORE_FILE).exists());
        assert!(folder.join(SLOTS_FILE).is_file());
        assert_eq!(keys.sets.get(), 0);
    }
}

#[test]
fn a_marked_store_and_a_work_copy_are_both_kept() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    let copy = dir.path().join(meep_core::errors::WORK_COPY_FOLDER);
    std::fs::create_dir(&copy).unwrap();
    std::fs::write(copy.join(STORE_FILE), b"synthetic").unwrap();
    kept_on_restart(dir.path(), &keys);
    assert!(copy.join(STORE_FILE).is_file());
}

#[test]
fn a_failed_confirmation_flush_never_releases_the_store() {
    use meep_storage::startup::ConfirmationError;
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("new store")
    };
    let typed = setup.show_once().unwrap().printed();
    meep_durable::probe::fail_next_sync(dir.path());
    assert!(matches!(
        setup.confirm_first_run(&typed),
        Err(ConfirmationError::Failed(_))
    ));
    assert!(matches!(
        setup.confirm_first_run(&typed),
        Err(ConfirmationError::NotPending)
    ));
}

fn doubtful_store(change: impl FnOnce(&mut rusqlite::Connection)) {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let mut db = support::keyed(dir.path(), &DATA_KEY);
    change(&mut db);
    assert_eq!(meep_storage::log_store::verify_store(&db).unwrap(), 1);
    drop(db);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    kept_on_restart(dir.path(), &keys);
}

#[test]
fn records_alone_prevent_replacement_even_with_only_genesis() {
    doubtful_store(|db| {
        db.execute_batch(
            "ALTER TABLE records RENAME TO original_records;
        CREATE TABLE records(id INTEGER); INSERT INTO records VALUES(1)",
        )
        .unwrap()
    });
}

#[test]
fn a_failed_page_check_alone_prevents_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    let db = support::keyed(dir.path(), &DATA_KEY);
    db.execute_batch("CREATE TABLE spare(value INTEGER)")
        .unwrap();
    let page: u32 = db
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name='spare'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let size: u32 = db
        .query_row("PRAGMA cipher_page_size", [], |r| r.get::<_, String>(0))
        .unwrap()
        .parse()
        .unwrap();
    drop(db);
    let path = dir.path().join(STORE_FILE);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[usize::try_from((page - 1) * size + 200).unwrap()] ^= 0xff;
    std::fs::write(path, bytes).unwrap();
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    kept_on_restart(dir.path(), &keys);
}

#[test]
fn a_valid_single_non_creation_entry_prevents_replacement() {
    use meep_core::{clock::Clock, ports::EventKind};
    use meep_storage::log_store;
    doubtful_store(|db| {
        db.execute_batch("DROP TRIGGER change_log_no_delete; DELETE FROM change_log; DELETE FROM change_log_head").unwrap();
        let tx = db.transaction().unwrap();
        let mut entry = log_store::genesis(clock().now(), 1);
        entry.kind = EventKind::new("restored_from_rescue_backup");
        log_store::append(&tx, entry).unwrap();
        tx.commit().unwrap();
    });
}

// #175: a crash after the confirmation checkpoint can leave the empty marker behind.
#[test]
fn a_marker_restored_after_confirmation_preserves_the_same_empty_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let id = open.store().header().unwrap().store_id;
    assert!(
        std::fs::metadata(dir.path().join(support::WAL_FILE)).map_or_else(
            |e| e.kind() == std::io::ErrorKind::NotFound,
            |m| m.len() == 0
        )
    );
    drop(open);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    let Started::Opened(same) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("confirmation was lost")
    };
    assert_eq!(same.store().header().unwrap().store_id, id);
    assert_eq!(keys.sets.get(), 1);
    assert!(!dir.path().join(CREATING_FILE).exists());
}

#[test]
fn an_unknown_setup_flag_never_allows_replacement() {
    doubtful_store(|db| db.execute_batch("PRAGMA user_version = 2").unwrap());
}

#[test]
fn a_restore_record_beside_the_marker_blocks_cleanup_before_routing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    made_store(dir.path(), &keys);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    std::fs::write(dir.path().join("store.restore.1.tmp"), b"interrupted").unwrap();
    let before = files(dir.path());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::RestoreInconsistent))
    );
    assert!(files(dir.path()) == before);
}

#[cfg(any(unix, windows))]
#[test]
fn a_dangling_safety_link_is_not_an_absent_folder() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let link = dir.path().join("safety");
    #[cfg(unix)]
    std::os::unix::fs::symlink("missing", &link).unwrap();
    #[cfg(windows)]
    {
        let missing = dir.path().join("missing");
        std::fs::create_dir(&missing).unwrap();
        assert!(
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&link)
                .arg(&missing)
                .output()
                .unwrap()
                .status
                .success()
        );
        std::fs::remove_dir(missing).unwrap();
    }
    assert!(!link.exists());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreMissing))
    );
    assert!(link.symlink_metadata().is_ok());
    assert_eq!(keys.sets.get(), 0);
}

#[test]
fn a_confirmed_store_with_saved_records_keeps_them_when_the_marker_returns() {
    use meep_core::ports::RecordStore;
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let id = save_then_mark(dir.path(), open, 1, 0);
    let Started::Opened(open) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("confirmation was lost")
    };
    assert_eq!(open.store().header().unwrap().store_id, id);
    let records = open.into_records(std::sync::Arc::new(clock())).unwrap();
    records
        .register_address(
            meep_core::address::Address::parse("Alpha.Meep.Sample.Notes.Item").unwrap(),
        )
        .unwrap();
    assert_eq!(records.list(None).len(), 1);
}

#[test]
fn a_failed_stale_marker_flush_cannot_release_the_confirmed_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let id = open.store().header().unwrap().store_id;
    drop(open);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    meep_durable::probe::fail_next_sync(dir.path());
    assert!(matches!(
        start(dir.path(), &keys, Recovery::NotGiven),
        Err(Refusal::Failed(_))
    ));
    assert_eq!(keys.sets.get(), 1);
    let Started::Opened(open) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("the confirmed store was not kept")
    };
    assert_eq!(open.store().header().unwrap().store_id, id);
}

#[test]
fn a_mismatch_then_a_stop_never_records_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let Started::Created { mut setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap()
    else {
        panic!("new store")
    };
    let _ = setup.show_once().unwrap();
    assert!(matches!(
        setup.confirm_first_run(""),
        Err(meep_storage::startup::ConfirmationError::Mismatch(_))
    ));
    drop(setup);
    let Started::Created { setup } = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("a mismatch did not complete setup")
    };
    assert_eq!(setup.warning(), Some(MessageId::FirstRunRestarted));
}

#[test]
fn version_one_alone_is_the_confirmation_value() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = made_store(dir.path(), &keys);
    support::keyed(dir.path(), &DATA_KEY)
        .execute_batch("PRAGMA user_version = 1")
        .unwrap();
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    let Started::Opened(same) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("the committed value must be recognized")
    };
    assert_eq!(same.store().header().unwrap().store_id, id);
}

#[test]
fn missing_database_preserves_the_work_copy_with_or_without_live_slots() {
    use meep_core::errors::CopyFolder;
    for slots_remain in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let keys = Keys::new();
        made_store(dir.path(), &keys);
        let work = dir.path().join(CopyFolder::Work.name());
        std::fs::create_dir(&work).unwrap();
        let db = work.join(STORE_FILE);
        std::fs::rename(dir.path().join(STORE_FILE), &db).unwrap();
        let slots = dir.path().join(SLOTS_FILE);
        if !slots_remain {
            std::fs::rename(&slots, work.join(SLOTS_FILE)).unwrap();
        }
        let before = std::fs::read(&db).unwrap();
        let refusal = start(dir.path(), &keys, Recovery::NotGiven).err();
        assert!(db.is_file(), "only database swept");
        assert!(std::fs::read(db).unwrap() == before);
        assert_eq!(slots.exists(), slots_remain);
        assert_eq!(
            refusal,
            Some(Refusal::Failed(Error::StoreMissingWithCopy {
                folder: CopyFolder::Work
            }))
        );
    }
}

#[test]
fn empty_copy_folders_allow_creation_and_an_interrupted_restart() {
    for name in ["safety", ".meep-damaged"] {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join(name);
        std::fs::create_dir(&folder).unwrap();
        let keys = Keys::new();
        for _ in 0..2 {
            assert!(
                matches!(
                    start(dir.path(), &keys, Recovery::NotGiven),
                    Ok(Started::Created { .. })
                ),
                "{name}"
            );
        }
    }
}

#[test]
fn a_staged_slot_file_alone_never_starts_setup() {
    for name in ["store.keys.new", "store.keys.making"] {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join(name);
        std::fs::write(&staged, b"synthetic").unwrap();
        let keys = Keys::new();
        assert_eq!(
            start(dir.path(), &keys, Recovery::NotGiven).err(),
            Some(Refusal::Failed(Error::StoreMissing)),
            "{name}"
        );
        assert!(!dir.path().join(CREATING_FILE).exists(), "{name}");
        assert_eq!(std::fs::read(staged).unwrap(), b"synthetic", "{name}");
        assert!(!dir.path().join(STORE_FILE).exists(), "{name}");
        assert_eq!(keys.sets.get(), 0, "{name}");
    }
}

#[test]
fn a_temporary_restore_record_alone_refuses_before_creating_a_marker() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("store.restore.1.tmp");
    std::fs::write(&temp, b"interrupted").unwrap();
    assert_eq!(
        start(dir.path(), &Keys::new(), Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::RestoreInconsistent))
    );
    assert!(!dir.path().join(CREATING_FILE).exists());
    assert!(!dir.path().join(STORE_FILE).exists());
    assert_eq!(std::fs::read(temp).unwrap(), b"interrupted");
}

#[cfg(any(unix, windows))]
#[test]
fn a_working_database_link_beside_safety_is_not_missing() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let id = made_store(dir.path(), &keys);
    let db = dir.path().join(STORE_FILE);
    let real = dir.path().join("real.db");
    std::fs::rename(&db, &real).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, &db).unwrap();
    #[cfg(windows)]
    if let Err(e) = std::os::windows::fs::symlink_file(&real, &db) {
        if e.raw_os_error() == Some(1314) {
            eprintln!("File symlinks unavailable on this host. Unix runs this case.");
            return;
        }
        panic!("{e}");
    }
    std::fs::create_dir_all(dir.path().join("safety/earlier")).unwrap();
    let Started::Opened(open) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("expected existing store");
    };
    assert_eq!(open.store().header().unwrap().store_id, id);
}

/// FIRST-01: a setup stopped before its slot file, with a pending log as a stop leaves it, is discarded, and the
/// marker goes last.
#[test]
fn discard_removes_the_database_and_flushes_before_unmarking() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    for name in [STORE_FILE, support::WAL_FILE] {
        std::fs::write(dir.path().join(name), b"synthetic").unwrap();
    }
    meep_durable::probe::take();
    meep_storage::startup::discard_unfinished_first_run(dir.path(), &Keys::new()).unwrap();
    assert_eq!(names(dir.path()), vec!["store.lock"]);
    let flushes = meep_durable::probe::take_for(dir.path());
    assert!(flushes.iter().any(|f| f.iter().any(|n| n == CREATING_FILE)
        && !f.iter().any(|n| n == STORE_FILE || n == support::WAL_FILE)));
}

#[test]
fn unmarked_restore_evidence_precedes_both_copies_without_a_database() {
    use meep_core::errors::RestoreFolder;
    for (evidence, expected) in [
        (
            "restore.old/store.db",
            Error::RestoreOldStranded {
                folder: RestoreFolder::Old,
            },
        ),
        (
            "restore.staging/store.db",
            Error::RestoreOldStranded {
                folder: RestoreFolder::Staging,
            },
        ),
        (
            "restore.staging/other",
            Error::RestoreLeftoverFolder {
                folder: RestoreFolder::Staging,
            },
        ),
        ("store.restore.1", Error::RestoreRecordUnreadable),
    ] {
        let dir = tempfile::tempdir().unwrap();
        for item in [
            evidence,
            ".meep-damaged/store.db",
            "safety/earlier/store.db",
        ] {
            let file = dir.path().join(item);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"synthetic").unwrap();
        }
        let result = start(dir.path(), &Keys::new(), Recovery::NotGiven);
        assert_eq!(result.err(), Some(Refusal::Failed(expected)), "{evidence}");
        for item in [
            evidence,
            ".meep-damaged/store.db",
            "safety/earlier/store.db",
        ] {
            assert_eq!(std::fs::read(dir.path().join(item)).unwrap(), b"synthetic");
        }
    }
}

#[cfg(windows)]
#[test]
fn an_existing_reparse_point_is_not_an_absent_database() {
    // A directory junction needs no file-symlink privilege. It cannot open as
    // a database, but must reach the existing-store refusal, never "missing".
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("real");
    std::fs::create_dir(&target).unwrap();
    std::fs::create_dir_all(dir.path().join("safety/earlier")).unwrap();
    assert!(
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(dir.path().join(STORE_FILE))
            .arg(&target)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(matches!(
        start(dir.path(), &Keys::new(), Recovery::NotGiven),
        Err(Refusal::Failed(Error::StoreOpenFailed { .. }))
    ));
}

#[test]
fn staged_slots_block_replacing_an_unconfirmed_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    drop(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    std::fs::write(dir.path().join("store.keys.new"), b"synthetic").unwrap();
    let before = files(dir.path());
    assert_eq!(
        start(dir.path(), &keys, Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert!(files(dir.path()) == before);
    assert_eq!(keys.sets.get(), 1);
}

#[test]
fn staged_slots_and_a_restored_marker_never_lock_a_confirmed_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let open = open_store(start(dir.path(), &keys, Recovery::NotGiven).unwrap());
    let id = open.store().header().unwrap().store_id;
    drop(open);
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    std::fs::write(dir.path().join("store.keys.new"), b"synthetic").unwrap();
    let Started::Opened(same) = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
        panic!("a confirmed store was not opened")
    };
    assert_eq!(same.store().header().unwrap().store_id, id);
    assert_eq!(keys.sets.get(), 1);
    assert!(!dir.path().join(CREATING_FILE).exists());
}

#[test]
fn a_marker_with_staged_slots_is_not_an_empty_setup() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(CREATING_FILE), b"").unwrap();
    std::fs::write(dir.path().join("store.keys.new"), b"synthetic").unwrap();
    assert_eq!(
        start(dir.path(), &Keys::new(), Recovery::NotGiven).err(),
        Some(Refusal::Failed(Error::StoreFirstRunUnproven))
    );
    assert!(dir.path().join(CREATING_FILE).exists());
    assert!(!dir.path().join(STORE_FILE).exists());
    assert_eq!(
        std::fs::read(dir.path().join("store.keys.new")).unwrap(),
        b"synthetic"
    );
}
