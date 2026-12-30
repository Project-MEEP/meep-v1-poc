//! T104, T142. Only the folder judgement is replaced in these synthetic sessions.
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
use meep_core::{
    errors::Error,
    messages::MessageId,
    ports::{Change, Provenance},
};
use meep_storage::{
    damaged::{Session, Unlock, View, view_fixture},
    startup::{self, FolderOutcome},
};
use std::fs;

fn view(f: &Fixture) -> View {
    let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
        panic!("lock")
    };
    view_fixture(folder, Unlock::Keychain(&f.kit.keys), |_| vec![]).unwrap()
}

fn session(f: &Fixture) -> Box<Session> {
    let View::Damaged(open) = view(f) else {
        panic!("expected a damaged session")
    };
    open
}

#[test]
fn a_log_break_alone_never_gives_a_writable_session() {
    let f = Fixture::new(Case::History);
    let before = damage_kit::store_bytes(&f.kit.dir);
    f.kit.keys.take_calls();
    for _ in 0..3 {
        let open = session(&f);
        assert!(matches!(
            startup::try_lock(&f.kit.dir),
            Ok(FolderOutcome::Held)
        ));
        let messages = open.messages();
        assert_eq!(messages[0].id, MessageId::HistoryDoesNotVerify);
        assert_eq!(messages[0].args, [("seq", "2".to_owned())]);
        assert_eq!(messages[1].id, MessageId::StoreReadOnly);
        let id = f.ids[1];
        let r = open.read(id).unwrap();
        assert!(r.content == b"synthetic middle");
        assert_eq!(
            open.save(kit::NOTES, vec![], Provenance::Entered, vec![])
                .err(),
            Some(Error::StoreReadOnly)
        );
        assert_eq!(
            open.update(id, r.envelope.updated_at, vec![], vec![]).err(),
            Some(Error::StoreReadOnly)
        );
        assert_eq!(open.delete(id, vec![]), Err(Error::StoreReadOnly));
        assert_eq!(
            open.apply(vec![Change::Delete { id, events: vec![] }])
                .unwrap_err()
                .error,
            Error::StoreReadOnly
        );
        assert!(open.read(id).unwrap().content == b"synthetic middle");
        open.close().unwrap();
        assert!(!f.kit.dir.join(".meep-damaged").exists());
        assert!(damage_kit::store_bytes(&f.kit.dir) == before);
    }
    assert!(f.kit.keys.take_calls().iter().all(|s| s.starts_with("get")));
}

#[test]
fn both_warnings_and_only_verified_rows() {
    let f = Fixture::new(Case::Both);
    let open = session(&f);
    assert_eq!(
        open.messages().iter().map(|m| m.id).collect::<Vec<_>>(),
        [
            MessageId::StoreDamagedReadonlyInterim,
            MessageId::HistoryDoesNotVerify
        ]
    );
    assert!(open.list(Some(kit::TASKS)).unwrap().is_empty());
    let mut visible: Vec<_> = open
        .list(Some(kit::NOTES))
        .unwrap()
        .iter()
        .map(|e| e.id)
        .collect();
    visible.sort();
    let mut expected = [f.ids[0], f.ids[2]];
    expected.sort();
    assert_eq!(visible, expected);
    assert_eq!(open.unreadable(), [f.ids[1]]);
    assert_eq!(
        open.read(f.ids[1]).err(),
        Some(Error::Unreadable { id: f.ids[1] })
    );
    drop(open);
    assert!(!f.kit.dir.join(".meep-damaged").exists());
}

#[test]
fn damaged_indexes_still_allow_every_saved_row() {
    for case in [Case::RecordIndex, Case::KeyIndex] {
        let f = Fixture::new(case);
        let open = session(&f);
        for (id, expected) in
            f.ids
                .iter()
                .zip(["synthetic first", "synthetic middle", "synthetic last"])
        {
            let row = open.read(*id).unwrap();
            assert_eq!(row.envelope.id, *id);
            assert!(row.content == expected.as_bytes());
        }
        assert_eq!(open.list(None).unwrap().len(), 3);
    }
}

#[test]
fn a_late_failure_is_reported_once_and_never_reads_the_original() {
    let f = Fixture::new(Case::History);
    let open = session(&f);
    let id = f.ids[0];
    assert!(open.read(id).is_ok());
    let copy = f.kit.dir.join(".meep-damaged/store.db");
    let bytes = fs::read(&copy).unwrap();
    fs::write(&copy, b"truncated synthetic copy").unwrap();
    assert_eq!(open.read(id).err(), Some(Error::Unreadable { id }));
    fs::write(copy, bytes).unwrap();
    assert_eq!(open.read(id).err(), Some(Error::Unreadable { id }));
    assert_eq!(open.unreadable(), [id]);
    assert_eq!(
        open.messages()[0].id,
        MessageId::StoreDamagedReadonlyInterim
    );
    assert_eq!(open.list(None).unwrap().len(), 2);
}

#[test]
fn a_healthy_or_completely_unreadable_store_has_no_session() {
    for case in [Case::Healthy, Case::AllAndHistory] {
        let f = Fixture::new(case);
        match view(&f) {
            View::Healthy => assert_eq!(case, Case::Healthy),
            View::Unreadable(report) => {
                assert_eq!(case, Case::AllAndHistory);
                assert_eq!(report.messages()[0].id, MessageId::StoreUnreadable);
                assert_eq!(report.messages()[1].id, MessageId::HistoryDoesNotVerify);
            }
            View::Damaged(_) => panic!("unexpected session"),
        }
        assert!(!f.kit.dir.join(".meep-damaged").exists());
        assert!(matches!(
            startup::try_lock(&f.kit.dir),
            Ok(FolderOutcome::Locked(_))
        ));
    }
}

#[test]
fn an_index_lost_after_inspection_uses_the_verified_rowids() {
    let key = rand::random();
    let kit = kit::Kit::with_data_key(key);
    let records = kit.records();
    kit::save(&records, kit::NOTES, "first", Provenance::Entered);
    let id = kit::save(&records, kit::NOTES, "second", Provenance::Entered);
    drop(records);
    damage_kit::break_history(&kit.dir, &key);
    let before = damage_kit::store_bytes(&kit.dir);
    let FolderOutcome::Locked(folder) = startup::try_lock(&kit.dir).unwrap() else {
        panic!("lock")
    };
    let View::Damaged(open) = view_fixture(folder, Unlock::Keychain(&kit.keys), |row| {
        if row.envelope.id == id {
            vec!["SAMPLE-WARNING"]
        } else {
            vec![]
        }
    })
    .unwrap() else {
        panic!("history")
    };
    assert_eq!(open.warnings(), [(id, "SAMPLE-WARNING")]);
    assert!(open.read(id).unwrap().content == b"second");
    let work = kit.dir.join(".meep-damaged");
    damage_kit::damage_root(&work, &key, "sqlite_autoindex_records_1");
    assert!(open.read(id).unwrap().content == b"second");
    assert!(open.unreadable().is_empty());
    assert_eq!(open.warnings(), [(id, "SAMPLE-WARNING")]);
    open.close().unwrap();
    assert!(damage_kit::store_bytes(&kit.dir) == before);
}

#[test]
fn failed_cleanup_is_reported_and_the_unknown_file_survives() {
    let f = Fixture::new(Case::History);
    let open = session(&f);
    let file = f.kit.dir.join(".meep-damaged/unknown");
    fs::write(&file, b"keep").unwrap();
    assert!(matches!(
        open.close(),
        Err(startup::Refusal::Failed(Error::WorkCopyRemoveFailed { .. }))
    ));
    assert_eq!(fs::read(file).unwrap(), b"keep");
    assert!(matches!(
        startup::try_lock(&f.kit.dir),
        Ok(FolderOutcome::Locked(_))
    ));
}

#[test]
fn an_external_change_is_reported_on_close_without_repair() {
    let f = Fixture::new(Case::History);
    let open = session(&f);
    let file = f.kit.dir.join("store.db");
    fs::write(&file, b"changed original").unwrap();
    assert!(open.read(f.ids[1]).unwrap().content == b"synthetic middle");
    assert!(matches!(
        open.close(),
        Err(startup::Refusal::Failed(Error::StoreOriginalChanged { .. }))
    ));
    assert_eq!(fs::read(file).unwrap(), b"changed original");
    assert!(!f.kit.dir.join(".meep-damaged").exists());
}

#[test]
fn a_wrong_recovery_key_releases_the_copy_and_lock() {
    let f = Fixture::new(Case::BadKey);
    let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
        panic!("lock")
    };
    let result = view_fixture(
        folder,
        Unlock::Recovery(f.wrong_key.as_ref().unwrap()),
        |_| vec![],
    );
    assert!(matches!(result, Err(startup::Refusal::WrongKey)));
    assert!(!f.kit.dir.join(".meep-damaged").exists());
    assert!(matches!(
        startup::try_lock(&f.kit.dir),
        Ok(FolderOutcome::Locked(_))
    ));
}

#[test]
fn interrupted_work_precedes_an_inspection() {
    for (name, expected) in [
        ("store.creating", Error::StoreFirstRunUnproven),
        ("store.restore.2", Error::RestoreRecordUnreadable),
    ] {
        let f = Fixture::new(Case::History);
        let file = f.kit.dir.join(name);
        fs::write(&file, b"torn").unwrap();
        let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
            panic!("lock")
        };
        f.kit.keys.take_calls();
        let answer = view_fixture(folder, Unlock::Keychain(&f.kit.keys), |_| {
            panic!("must not inspect")
        });
        assert_eq!(answer.err(), Some(startup::Refusal::Failed(expected)));
        assert!(f.kit.keys.take_calls().is_empty());
        assert!(fs::read(file).unwrap() == b"torn");
        assert!(!f.kit.dir.join(".meep-damaged").exists());
    }
}

#[test]
fn validation_panic_still_cleans_up() {
    let f = Fixture::new(Case::History);
    let before = damage_kit::store_bytes(&f.kit.dir);
    let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
        panic!("lock")
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = view_fixture(folder, Unlock::Keychain(&f.kit.keys), |_| {
            panic!("validation")
        });
    }));
    assert!(result.is_err());
    assert!(!f.kit.dir.join(".meep-damaged").exists());
    assert!(damage_kit::store_bytes(&f.kit.dir) == before);
    assert!(matches!(
        startup::try_lock(&f.kit.dir),
        Ok(FolderOutcome::Locked(_))
    ));
}

#[test]
fn unavailable_copy_does_not_condemn_records() {
    let f = Fixture::new(Case::History);
    let open = session(&f);
    let file = f.kit.dir.join(".meep-damaged/store.db");
    let aside = file.with_extension("aside");
    fs::rename(&file, &aside).unwrap();
    fs::create_dir(&file).unwrap();
    let result = open.read(f.ids[1]);
    let listed = open.list(None);
    fs::remove_dir(&file).unwrap();
    fs::rename(aside, file).unwrap();
    assert!(matches!(result, Err(Error::WorkCopyFailed { .. })));
    assert!(matches!(listed, Err(Error::WorkCopyFailed { .. })));
    assert!(open.unreadable().is_empty());
    assert!(open.read(f.ids[1]).unwrap().content == b"synthetic middle");
    assert_eq!(open.list(None).unwrap().len(), 3);
}

#[path = "support/restore_kit.rs"]
mod restore_kit;

#[test]
fn completed_restore_allows_viewing_without_running_housekeeping() {
    use meep_storage::restore::record::{self, Phase};
    let f = Fixture::new(Case::History);
    let path = f.kit.dir.join(record::file_name(5));
    let done = record::encode(&restore_kit::record(5, Phase::Done, restore_kit::THIS)).unwrap();
    fs::write(&path, &done).unwrap();
    session(&f).close().unwrap();
    assert_eq!(fs::read(path).unwrap(), done);
}

#[test]
fn listed_restore_record_that_cannot_be_read_names_restore_recovery() {
    let f = Fixture::new(Case::Healthy);
    let path = f.kit.dir.join(meep_storage::restore::record::file_name(1));
    fs::create_dir(&path).unwrap();
    let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
        panic!("lock")
    };
    let result = view_fixture(folder, Unlock::Keychain(&f.kit.keys), |_| {
        panic!("must not inspect")
    });
    assert!(matches!(
        result,
        Err(startup::Refusal::Failed(
            Error::RestoreRecoveryFailed { .. }
        ))
    ));
    assert!(path.is_dir());
    assert!(!f.kit.dir.join(".meep-damaged").exists());
}

/// #164, D199: a failure while looking at the store beside a restore's record is the restore's too,
/// as at a start, never `save-failed`.
#[test]
fn restore_record_beside_an_unreadable_data_file_names_restore_recovery() {
    use meep_storage::restore::record::{self, Phase};
    let f = Fixture::new(Case::Healthy);
    let path = f.kit.dir.join(record::file_name(5));
    let staged = record::encode(&restore_kit::record(5, Phase::Staged, restore_kit::THIS)).unwrap();
    fs::write(&path, &staged).unwrap();
    let data = f.kit.dir.join("store.db");
    let aside = f.kit.dir.join("store.aside");
    fs::rename(&data, &aside).unwrap();
    fs::create_dir(&data).unwrap();
    let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
        panic!("lock")
    };
    let result = view_fixture(folder, Unlock::Keychain(&f.kit.keys), |_| {
        panic!("must not inspect")
    });
    assert!(matches!(
        result,
        Err(startup::Refusal::Failed(
            Error::RestoreRecoveryFailed { .. }
        ))
    ));
}
