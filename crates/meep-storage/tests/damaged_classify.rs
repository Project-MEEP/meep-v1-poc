//! T100, T103. Check each classification against fixture save receipts, never another scan.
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
use meep_core::messages::MessageId::*;
use meep_storage::damaged::{Inspection, State, Unlock, classify_fixture};
use meep_storage::startup::Refusal;

fn inspect(case: Case) -> (Fixture, Inspection) {
    let fixture = Fixture::new(case);
    let kit = &fixture.kit;
    let before = damage_kit::store_bytes(&kit.dir);
    kit.keys.take_calls();
    let report = classify_fixture(&kit.dir, Unlock::Keychain(&kit.keys), |record| {
        let text = std::str::from_utf8(&record.content).unwrap();
        damaged::sample_warning(text).into_iter().collect()
    })
    .unwrap();
    assert!(kit.keys.take_calls().iter().all(|s| s.starts_with("get")));
    assert!(damage_kit::store_bytes(&kit.dir) == before);
    assert!(!kit.dir.join(".meep-damaged").exists());
    (fixture, report)
}

#[test]
fn empty_is_healthy() {
    let (_, report) = inspect(Case::Empty);
    assert_eq!(report.state(), State::Healthy);
    assert!(report.readable.is_empty());
    assert!(report.messages().is_empty());
}

#[test]
fn healthy_includes_the_last_wal_commit() {
    for case in [Case::Healthy, Case::PendingLog] {
        let (fixture, report) = inspect(case);
        assert_eq!(report.state(), State::Healthy);
        assert_eq!(report.readable, fixture.ids);
        assert!(report.messages().is_empty());
    }
}

#[test]
fn wrong_key_is_not_an_unreadable_store() {
    let f = Fixture::new(Case::BadKey);
    let dir = &f.kit.dir;
    let before = damage_kit::store_bytes(dir);
    let refusal = classify_fixture(
        dir,
        Unlock::Recovery(f.wrong_key.as_ref().unwrap()),
        |_| vec![],
    )
    .err()
    .unwrap();
    assert_eq!(refusal, Refusal::WrongKey);
    assert_eq!(refusal.message().id, StoreWrongKey);
    assert!(before == damage_kit::store_bytes(dir));
    assert!(!dir.join(".meep-damaged").exists());
}

#[test]
fn unreadable_file_points_to_latest_backup() {
    let (_, report) = inspect(Case::Unreadable);
    assert_eq!(report.state(), State::Unreadable);
    assert_eq!(report.messages()[0].id, StoreUnreadable);
    assert!(
        include_str!("../../meep-web/locales/en/foundation.ftl")
            .lines()
            .any(|line| line.starts_with("store-unreadable = ")
                && line.contains("latest owner backup"))
    );
}

#[test]
fn failed_scan_is_not_an_empty_store() {
    let (_, report) = inspect(Case::MissingTable);
    assert_eq!(report.state(), State::Unreadable);
    assert_eq!(report.messages()[0].id, StoreUnreadable);
}

#[test]
fn every_existing_record_unreadable_refuses_even_with_intact_history() {
    let (fixture, report) = inspect(Case::AllRecords);
    assert_eq!(report.state(), State::Unreadable);
    assert_eq!(report.unreadable, fixture.ids);
    assert_eq!(report.messages()[0].id, StoreUnreadable);
}

#[test]
fn keeps_reading_after_the_middle_failure() {
    let (fixture, report) = inspect(Case::Record);
    assert_eq!(report.state(), State::ReadOnly);
    assert_eq!(report.readable, [fixture.ids[0], fixture.ids[2]]);
    assert_eq!(report.unreadable, [fixture.ids[1]]);
    assert_eq!(report.messages().len(), 1);
    assert_eq!(report.messages()[0].id, StoreDamagedReadonlyInterim);
}

#[test]
fn history_alone_is_read_only_with_first_failure() {
    let (fixture, report) = inspect(Case::History);
    assert_eq!(report.state(), State::ReadOnly);
    assert_eq!(report.readable, fixture.ids);
    let messages = report.messages();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].id, HistoryDoesNotVerify);
    assert_eq!(messages[0].args, [("seq", "2".to_owned())]);
    assert_eq!(messages[1].id, StoreReadOnly);
}

#[test]
fn both_failures_are_reported_even_on_refusal() {
    for (case, state, data) in [
        (Case::Both, State::ReadOnly, StoreDamagedReadonlyInterim),
        (Case::AllAndHistory, State::Unreadable, StoreUnreadable),
    ] {
        let (_, report) = inspect(case);
        assert_eq!(report.state(), state);
        let messages = report.messages();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].id, data);
        assert_eq!(messages[1].id, HistoryDoesNotVerify);
        assert_eq!(messages[1].args, [("seq", "2".to_owned())]);
    }
}

#[test]
fn validation_warnings_keep_the_original_readable() {
    let (fixture, report) = inspect(Case::Warning);
    assert_eq!(report.state(), State::Healthy);
    assert_eq!(report.readable, fixture.ids);
    assert_eq!(report.warnings, [(fixture.ids[1], "SAMPLE-CONTROL")]);
}

#[test]
fn damaged_page_with_no_readable_records_is_not_empty() {
    // Indexed reads failing is not proof of missing data. Damage the actual
    // table root in this small fixture, leaving the ID index intact.
    let (_, report) = inspect(Case::RecordTable);
    assert_eq!(report.state(), State::Unreadable);
    assert_eq!(report.messages()[0].id, StoreUnreadable);
    assert!(report.readable.is_empty());
}

#[test]
fn busy_store_refuses_before_key_access() {
    let f = Fixture::new(Case::Healthy);
    let kit = &f.kit;
    let _held = kit.records();
    kit.keys.take_calls();
    let result = classify_fixture(&kit.dir, Unlock::Keychain(&kit.keys), |_| vec![]);
    assert!(matches!(result, Err(Refusal::AlreadyOpen)));
    assert!(kit.keys.take_calls().is_empty());
}

#[test]
fn history_names_first_last_and_missing_tail() {
    for (case, seq) in [
        (Case::FirstHistory, 0),
        (Case::LastHistory, 3),
        (Case::CutHistory, 2),
    ] {
        let (_, report) = inspect(case);
        assert_eq!(report.state(), State::ReadOnly);
        assert_eq!(report.first_broken, Some(seq));
    }
}

#[test]
fn a_broken_index_does_not_hide_intact_rows() {
    for case in [Case::RecordIndex, Case::KeyIndex] {
        let (fixture, report) = inspect(case);
        assert_eq!(report.readable, fixture.ids, "{case:?}");
        assert_eq!(report.state(), State::ReadOnly);
        assert!(report.unreadable.is_empty());
    }
}

#[test]
fn a_broken_table_keeps_ids_from_the_index() {
    for case in [Case::RecordTable, Case::KeyTable] {
        let (mut fixture, mut report) = inspect(case);
        fixture.ids.sort();
        report.unreadable.sort();
        assert_eq!(report.unreadable, fixture.ids, "{case:?}");
        assert_eq!(report.state(), State::Unreadable);
    }
}

#[test]
fn unreachable_keychain_is_told_apart_from_a_missing_key() {
    let f = Fixture::new(Case::Healthy);
    f.kit.keys.refuse_get.set(true);
    let result = classify_fixture(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| vec![]);
    assert!(matches!(result, Err(Refusal::KeychainUnreachable)));
}

/// Break: the keychain read a second time to open the slot. A read between the two that failed would end
/// an inspection the first answer was enough for.
#[test]
fn an_inspection_reads_the_keychain_once() {
    let f = Fixture::new(Case::Healthy);
    f.kit.keys.take_calls();
    let result = classify_fixture(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| vec![]);
    assert!(result.is_ok());
    let calls = f.kit.keys.take_calls();
    let reads = calls.iter().filter(|c| c.starts_with("get")).count();
    assert_eq!(reads, 1, "{calls:?}");
}

#[test]
fn copy_space_failure_does_not_blame_the_data_file() {
    let f = Fixture::new(Case::Healthy);
    meep_durable::probe::fail_creations_in(&f.kit.dir.join(".meep-damaged"));
    let refusal = classify_fixture(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| vec![])
        .err()
        .unwrap();
    assert_eq!(refusal.message().id.as_str(), "work-copy-no-space");
}

#[cfg(target_os = "macos")]
#[test]
fn unverified_folder_has_its_own_refusal() {
    let f = Fixture::new(Case::Healthy);
    let refusal =
        meep_storage::damaged::classify(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| vec![])
            .err()
            .unwrap();
    assert_eq!(refusal.message().id.as_str(), "work-copy-folder-refused");
}

#[test]
fn changed_original_has_no_unchanged_claim() {
    let f = Fixture::new(Case::Healthy);
    let refusal = classify_fixture(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| {
        std::fs::write(f.kit.dir.join("store.keys.new"), b"synthetic change").unwrap();
        vec![]
    })
    .err()
    .unwrap();
    assert_eq!(refusal.message().id.as_str(), "store-original-changed");
}

#[test]
fn current_cleanup_failure_is_not_a_database_failure() {
    let f = Fixture::new(Case::Healthy);
    let refusal = classify_fixture(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| {
        std::fs::write(f.kit.dir.join(".meep-damaged/unknown"), b"synthetic").unwrap();
        vec![]
    })
    .err()
    .unwrap();
    assert_eq!(refusal.message().id.as_str(), "work-copy-remove-failed");
}

#[test]
fn missing_originals_are_not_copy_failures() {
    use meep_core::errors::Error;
    for name in ["store.db", "store.keys"] {
        let f = Fixture::new(Case::Healthy);
        std::fs::remove_file(f.kit.dir.join(name)).unwrap();
        let result = classify_fixture(&f.kit.dir, Unlock::Keychain(&f.kit.keys), |_| vec![]);
        assert!(matches!(
            result,
            Err(Refusal::Failed(
                Error::StoreMissing | Error::StoreOpenFailed { .. }
            ))
        ));
        assert!(!f.kit.dir.join(".meep-damaged").exists());
    }
}

#[test]
fn schema_damage_is_not_a_machine_failure() {
    use meep_core::ports::Provenance;
    for (change, expected) in [
        ("", State::Healthy),
        ("DROP TABLE store_header", State::Unreadable),
        ("DELETE FROM store_header", State::Unreadable),
        (
            "CREATE TABLE twin AS SELECT * FROM store_header; INSERT INTO twin SELECT * FROM store_header; DROP TABLE store_header; ALTER TABLE twin RENAME TO store_header",
            State::Unreadable,
        ),
        (
            "CREATE TABLE twin AS SELECT * FROM store_header; UPDATE twin SET format_version='invalid'; DROP TABLE store_header; ALTER TABLE twin RENAME TO store_header",
            State::Unreadable,
        ),
        ("DROP TABLE change_log", State::ReadOnly),
        ("DROP TABLE change_log_head", State::ReadOnly),
        ("DELETE FROM change_log_head", State::ReadOnly),
        (
            "CREATE TABLE twin AS SELECT * FROM change_log_head; INSERT INTO twin SELECT * FROM change_log_head; DROP TABLE change_log_head; ALTER TABLE twin RENAME TO change_log_head",
            State::ReadOnly,
        ),
        ("DROP TABLE record_keys", State::Unreadable),
        (
            "PRAGMA foreign_keys=OFF; DROP TABLE records",
            State::Unreadable,
        ),
    ] {
        let data = rand::random();
        let kit = kit::Kit::with_data_key(data);
        let id = kit::save(&kit.records(), kit::NOTES, "synthetic", Provenance::Entered);
        support::keyed(&kit.dir, &data)
            .execute_batch(change)
            .unwrap();
        let report = classify_fixture(&kit.dir, Unlock::Keychain(&kit.keys), |_| vec![]).unwrap();
        assert_eq!(report.state(), expected, "{change}");
        if expected == State::ReadOnly {
            assert_eq!(report.readable, [id]);
            assert!(report.first_broken.is_some());
        }
    }
}

#[test]
fn newer_version_precedes_current_header_shape() {
    let data = rand::random();
    let kit = kit::Kit::with_data_key(data);
    support::keyed(&kit.dir, &data)
        .execute_batch(
            "DROP TABLE store_header; CREATE TABLE store_header(format_version INTEGER);
        INSERT INTO store_header VALUES(2147483647);",
        )
        .unwrap();
    let result = classify_fixture(&kit.dir, Unlock::Keychain(&kit.keys), |_| vec![]);
    assert!(matches!(
        result,
        Err(Refusal::Failed(meep_core::errors::Error::StoreTooNew))
    ));
}

#[test]
fn missing_automatic_indexes_preserve_readable_records_and_signal_damage() {
    use meep_core::ports::Provenance;
    for missing in [
        &["records"][..],
        &["record_keys"],
        &["records", "record_keys"],
    ] {
        let data = rand::random();
        let kit = kit::Kit::with_data_key(data);
        let records = kit.records();
        let ids = ["first", "second"]
            .map(|value| kit::save(&records, kit::NOTES, value, Provenance::Entered));
        drop(records);
        {
            let db = support::keyed(&kit.dir, &data);
            for name in missing {
                db.execute_batch(&format!("PRAGMA foreign_keys=OFF; CREATE TABLE rebuilt AS SELECT * FROM {name}; DROP TABLE {name}; ALTER TABLE rebuilt RENAME TO {name}")).unwrap();
            }
        }
        let report = classify_fixture(&kit.dir, Unlock::Keychain(&kit.keys), |_| vec![]).unwrap();
        assert_eq!(report.state(), State::ReadOnly);
        assert_eq!(report.readable, ids);
        assert!(report.unreadable.is_empty());
        assert!(report.first_broken.is_none());
    }
}

#[test]
fn automatic_index_on_another_column_is_damage() {
    let data = rand::random();
    let kit = kit::Kit::with_data_key(data);
    let records = kit.records();
    let id = kit::save(
        &records,
        kit::NOTES,
        "one",
        meep_core::ports::Provenance::Entered,
    );
    drop(records);
    support::keyed(&kit.dir, &data)
        .execute_batch(
            "PRAGMA foreign_keys=OFF;
         CREATE TABLE rebuilt (id TEXT, alias TEXT UNIQUE, address TEXT, provenance TEXT,
             authority TEXT,created_at TEXT,updated_at TEXT,content_ct BLOB,content_nonce BLOB);
         INSERT INTO rebuilt SELECT * FROM records;
         DROP TABLE records; ALTER TABLE rebuilt RENAME TO records;",
        )
        .unwrap();
    let report = classify_fixture(&kit.dir, Unlock::Keychain(&kit.keys), |_| vec![]).unwrap();
    assert_eq!(report.state(), State::ReadOnly);
    assert_eq!(report.readable, [id]);
}
