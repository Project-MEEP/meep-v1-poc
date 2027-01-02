//! Runtime fixtures for spec 002 T098 (FOUND-03). Include with damage_kit, prepare_kit
//! as kit and support in a failpoints test target. Only synthetic sample notes are saved.
#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use super::{damage_kit, kit, support};
use meep_core::clock::Clock;
use meep_core::ids::RecordId;
use meep_core::ports::Provenance;
use meep_storage::damaged::{Session, Unlock, View, view_fixture};
use meep_storage::holder::StoreHolder;
use meep_storage::keychain::FileKeyStore;
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{self, FolderOutcome};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Empty,
    Healthy,
    BadKey,
    Record,
    History,
    Both,
    Unreadable,
    AllRecords,
    AllAndHistory,
    MissingTable,
    FirstHistory,
    LastHistory,
    CutHistory,
    RecordIndex,
    KeyIndex,
    RecordTable,
    KeyTable,
    Warning,
    /// One record's rows removed outside Meep (#173): the history stays as it was, pages and history verify.
    MissingRow,
    /// `MissingRow` with the history also broken: the rule must not run (#173).
    MissingAndHistory,
    /// Single use. Closing kit.records() checkpoints the WAL. Copy the files before opening to reuse.
    PendingLog,
}

pub struct Fixture {
    pub kit: kit::Kit,
    /// Save receipts in insertion order, never inferred from a scan. Only the middle
    /// record fails in Record and Both. Only the last needs the WAL in PendingLog.
    pub ids: Vec<RecordId>,
    /// Present for BadKey. Use on a computer with no keychain entry for this store.
    pub wrong_key: Option<RecoveryKey>,
    /// To damage or read the closed store further, outside Meep.
    pub data_key: [u8; 32],
}

impl Fixture {
    pub fn new(case: Case) -> Self {
        let data_key = rand::random();
        let kit = kit::Kit::with_data_key(data_key);
        let ids = seed(&kit, case);
        match case {
            Case::FirstHistory | Case::LastHistory | Case::CutHistory => {
                let db = support::keyed(&kit.dir, &data_key);
                if case == Case::CutHistory {
                    db.execute_batch(
                        "DROP TRIGGER change_log_no_delete; DELETE FROM change_log WHERE seq >= 2",
                    )
                    .unwrap();
                } else {
                    db.execute_batch("DROP TRIGGER change_log_no_update")
                        .unwrap();
                    let seq = if case == Case::FirstHistory { 0 } else { 3 };
                    assert_eq!(
                        db.execute(
                            "UPDATE change_log SET kind='synthetic_edit' WHERE seq=?1",
                            [seq]
                        )
                        .unwrap(),
                        1
                    );
                }
            }
            Case::RecordIndex => {
                damage_kit::damage_root(&kit.dir, &data_key, "sqlite_autoindex_records_1")
            }
            Case::KeyIndex => {
                damage_kit::damage_root(&kit.dir, &data_key, "sqlite_autoindex_record_keys_1")
            }
            Case::RecordTable => damage_kit::damage_root(&kit.dir, &data_key, "records"),
            Case::KeyTable => damage_kit::damage_root(&kit.dir, &data_key, "record_keys"),
            _ => {}
        }
        if matches!(case, Case::Record | Case::Both) {
            corrupt_record(&kit, &data_key, ids[1]);
        }
        if matches!(case, Case::AllRecords | Case::AllAndHistory) {
            for &id in &ids {
                corrupt_record(&kit, &data_key, id);
            }
        }
        if matches!(case, Case::MissingRow | Case::MissingAndHistory) {
            remove_rows(&kit, &data_key, ids[1]);
        }
        if case == Case::MissingTable {
            support::keyed(&kit.dir, &data_key)
                .execute_batch("DROP TABLE record_keys; DROP TABLE records;")
                .expect("remove record tables");
        }
        if matches!(
            case,
            Case::History | Case::Both | Case::AllAndHistory | Case::MissingAndHistory
        ) {
            damage_kit::break_history(&kit.dir, &data_key);
        }
        if case == Case::Unreadable {
            std::fs::write(kit.dir.join(damage_kit::DB), b"truncated synthetic store")
                .expect("replace the database, keeping its key slots");
        }
        Self {
            kit,
            ids,
            wrong_key: (case == Case::BadKey).then(RecoveryKey::generate),
            data_key,
        }
    }
}

/// The damaged store `f`, opened to look at.
pub fn session(f: &Fixture) -> Box<Session> {
    let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
        panic!("lock")
    };
    let view = view_fixture(folder, Unlock::Keychain(&f.kit.keys), |record| {
        let text = String::from_utf8_lossy(&record.content);
        sample_warning(&text).into_iter().collect()
    });
    let View::Damaged(open) = view.unwrap() else {
        panic!("expected a damaged session")
    };
    open
}

/// The store `f` in the hands of its one owner, with the keychain file that the kit made beside the folder.
pub fn holder(f: &Fixture) -> StoreHolder {
    let FolderOutcome::Locked(folder) = startup::try_lock(&f.kit.dir).unwrap() else {
        panic!("lock")
    };
    let keys = FileKeyStore::at(&f.kit.dir.with_file_name("keychain.json"));
    let clock: Arc<dyn Clock> = f.kit.clock.clone();
    StoreHolder::start(folder, Arc::new(keys), clock)
}

fn seed(kit: &kit::Kit, case: Case) -> Vec<RecordId> {
    if case == Case::Empty {
        return Vec::new();
    }
    let records = kit.records();
    let middle = if case == Case::Warning {
        "synthetic\0middle"
    } else {
        "synthetic middle"
    };
    let mut ids = vec![save(&records, "synthetic first"), save(&records, middle)];
    if case == Case::PendingLog {
        // Close first so the two controls are already in the main file.
        drop(records);
        let clock: Arc<dyn Clock> = kit.clock.clone();
        damage_kit::leave_log(&kit.dir, &kit.keys, &clock, |open| {
            kit::register(open);
            ids.push(save(open, "synthetic last"));
        });
    } else {
        ids.push(save(&records, "synthetic last"));
    }
    ids
}

fn save(records: &Records, text: &str) -> RecordId {
    kit::save(records, kit::NOTES, text, Provenance::Entered)
}

/// Damage only the selected record. SQLite pages, envelopes and history stay intact.
fn corrupt_record(kit: &kit::Kit, data_key: &[u8; 32], id: RecordId) {
    let raw = support::keyed(&kit.dir, data_key);
    let changed = raw
        .execute(
            "UPDATE records SET content_ct = zeroblob(length(content_ct)) WHERE id = ?1",
            [id.to_string()],
        )
        .expect("damage the middle note");
    assert_eq!(changed, 1);
}

/// FR-053 test double for a stricter version of the sample notes feature.
/// A control character in a stored value is a warning, not an integrity failure.
pub fn sample_warning(text: &str) -> Option<&'static str> {
    text.chars()
        .any(char::is_control)
        .then_some("SAMPLE-CONTROL")
}

/// Remove a record's rows the way an outside tool would.
pub fn remove_rows(kit: &kit::Kit, data_key: &[u8; 32], id: RecordId) {
    let db = support::keyed(&kit.dir, data_key);
    let id = id.to_string();
    db.execute("DELETE FROM record_keys WHERE record_id = ?1", [&id])
        .unwrap();
    db.execute("DELETE FROM records WHERE id = ?1", [&id])
        .unwrap();
}
