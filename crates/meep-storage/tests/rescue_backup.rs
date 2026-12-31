//! T101, T142: a rescue backup of a really damaged store, through a damaged session (FR-028 to FR-031, FR-045,
//! FR-053, CHK024; FOUND-03). The file's own rules are in meep-backup's `tests/rescue.rs`. Only the folder
//! judgement is replaced in these sessions. Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture, sample_warning};
use meep_backup::{HistoryKept, RescueOutcome, read_archive_manifest, write_backup, write_rescue};
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use meep_core::ports::Provenance;
use meep_core::rescue::Missing;
use meep_core::testing::FakeStore;
use meep_storage::damaged::{Session, Unlock, View, view_fixture};
use meep_storage::startup::{self, FolderOutcome};
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;

const HISTORY: &str = "unverified-history/change-log.json";

fn session(f: &Fixture) -> Box<Session> {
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

fn rescue(f: &Fixture, open: &Session, dir: &Path) -> RescueOutcome {
    let (notes, tasks) = kit::fragments();
    let clock = f.kit.clock.as_ref();
    let source = open.rescue_source(clock).unwrap();
    write_rescue(&source, &[&notes, &tasks], clock, dir).unwrap()
}

/// The one rescue backup in `dir`.
struct Backup {
    entries: Vec<(String, Vec<u8>)>,
}

impl Backup {
    fn json(&self, name: &str) -> Value {
        let (_, bytes) = self.entries.iter().find(|(n, _)| n == name).expect(name);
        serde_json::from_slice(bytes).unwrap()
    }

    fn rescue(&self) -> Value {
        self.json("manifest.json")["rescue"].clone()
    }

    fn ids(&self) -> Vec<String> {
        let data = self.json("data/sample-notes.json");
        let records = data["records"].as_array().unwrap();
        records
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_string())
            .collect()
    }
}

/// Damage a store as `case`, rescue it, and prove that the original kept every byte.
fn rescued(case: Case) -> (Fixture, Backup) {
    let f = Fixture::new(case);
    let backup = rescued_from(&f);
    (f, backup)
}

fn rescued_from(f: &Fixture) -> Backup {
    let before = damage_kit::store_bytes(&f.kit.dir);
    let out = tempfile::tempdir().unwrap();
    let open = session(f);
    let RescueOutcome::Made(outcome) = rescue(f, &open, out.path()) else {
        panic!("made")
    };
    open.close().unwrap();
    assert!(damage_kit::store_bytes(&f.kit.dir) == before, "original");
    let file = std::fs::File::open(out.path().join(outcome.file_name)).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let entries = (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (entry.name().unwrap().to_string(), bytes)
        })
        .collect();
    Backup { entries }
}

fn sorted(ids: &[meep_core::ids::RecordId]) -> Vec<String> {
    let mut ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
    ids.sort();
    ids
}

/// FR-030, SC-010: one damaged record is named with its address; every other is saved, and nothing else is
/// said to be in doubt. (Breaks: the address taken only from readable records; a damaged record taken for a
/// damaged part of the file.)
#[test]
fn a_damaged_record_is_named_and_the_others_are_saved() {
    let (f, backup) = rescued(Case::Record);
    let mut saved = backup.ids();
    saved.sort();
    assert_eq!(saved, sorted(&[f.ids[0], f.ids[2]]));
    let rescue = backup.rescue();
    assert_eq!(
        rescue["left_out"],
        json!([{"reason": "unreadable", "count": 1,
                "records": [{"record_id": f.ids[1].to_string(), "address": kit::NOTES}]}])
    );
    assert_eq!(rescue["record_count"], json!(2));
}

/// Damage in the history alone: every record saved, no record listed, only that missing ones could not be
/// checked for; and the history kept as found, the edited entry included, with every stored member.
#[test]
fn a_broken_history_alone_lists_no_record_and_is_kept_as_found() {
    let (f, backup) = rescued(Case::History);
    assert_eq!(backup.ids().len(), 3);
    assert_eq!(backup.rescue()["left_out"], not_checked());
    let history = backup.json(HISTORY);
    assert_eq!(history["verified"], json!(false));
    assert_eq!(history["read_to_end"], json!(true));
    let db = support::keyed(&f.kit.dir, &f.data_key);
    let stored: Vec<Value> = db
        .prepare("SELECT seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash FROM change_log ORDER BY seq")
        .unwrap()
        .query_map([], |r| {
            Ok(json!({
                "seq": r.get::<_, i64>(0)?,
                "ts": r.get::<_, String>(1)?,
                "record_id": r.get::<_, Option<String>>(2)?,
                "actor": r.get::<_, String>(3)?,
                "outcome": r.get::<_, String>(4)?,
                "kind": r.get::<_, String>(5)?,
                "details": r.get::<_, Option<String>>(6)?,
                "stored_prev_hash": r.get::<_, String>(7)?,
                "stored_hash": r.get::<_, String>(8)?,
            }))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(history["entries"], json!(stored));
    assert_eq!(history["entries"][2]["kind"], json!("record_updated"));
}

fn not_checked() -> Value {
    json!([{"reason": "missing-not-checked"}])
}

/// Records gone while the history verifies are counted, though nothing can name them (#173). (Break: any
/// number told as one.)
#[test]
fn missing_records_are_counted() {
    let (f, backup) = rescued(Case::MissingRow);
    assert_eq!(backup.ids().len(), 2);
    let missing = |count: u64| json!([{"reason": "missing", "count": count}]);
    assert_eq!(backup.rescue()["left_out"], missing(1));

    damaged::remove_rows(&f.kit, &f.data_key, f.ids[2]);
    let backup = rescued_from(&f);
    assert_eq!(backup.ids().len(), 1);
    assert_eq!(backup.rescue()["left_out"], missing(2));
}

/// H1: a record gone while the history is broken as well. Nothing can count it, so the backup, its read-me and
/// the answer all say that missing records could not be checked for. (Break: told as "nothing left out".)
#[test]
fn a_record_missing_beside_a_broken_history_is_not_passed_over() {
    let f = Fixture::new(Case::MissingAndHistory);
    let out = tempfile::tempdir().unwrap();
    let open = session(&f);
    let RescueOutcome::Made(outcome) = rescue(&f, &open, out.path()) else {
        panic!("made")
    };
    open.close().unwrap();
    assert_eq!(
        (outcome.record_count, outcome.missing),
        (2, Missing::NotChecked)
    );
    let backup = rescued_from(&f);
    assert_eq!(backup.rescue()["left_out"], not_checked());
    let (_, readme) = &backup.entries[0];
    let readme = String::from_utf8_lossy(readme);
    assert!(readme.contains("Meep could not check whether any are missing."));
}

/// A record whose key is gone cannot be read, but its row still says where it belongs. (Break: the address
/// taken only from rows that have their key.)
#[test]
fn a_record_without_its_key_keeps_its_address() {
    let f = Fixture::new(Case::Healthy);
    support::keyed(&f.kit.dir, &f.data_key)
        .execute(
            "DELETE FROM record_keys WHERE record_id = ?1",
            [f.ids[1].to_string()],
        )
        .unwrap();
    let left_out = rescued_from(&f).rescue()["left_out"].clone();
    assert_eq!(
        left_out[0],
        json!({"reason": "unreadable", "count": 1,
               "records": [{"record_id": f.ids[1].to_string(), "address": kit::NOTES}]})
    );
}

/// A damaged page: what reads is saved, and the backup says that parts were damaged, also when no record is
/// known to be lost. (Break: an empty list, which would say everything was read.)
#[test]
fn a_damaged_page_is_said_even_when_every_record_reads() {
    for case in [Case::RecordIndex, Case::KeyIndex] {
        let (_, backup) = rescued(case);
        let saved = backup.ids().len();
        let listed = backup.rescue()["left_out"].as_array().unwrap().clone();
        for reason in ["damaged-part", "missing-not-checked"] {
            assert!(
                listed.contains(&json!({"reason": reason})),
                "{case:?}: {reason}"
            );
        }
        let named = listed
            .iter()
            .filter(|item| item["reason"] == "unreadable")
            .map(|item| item["records"].as_array().unwrap().len())
            .sum::<usize>();
        assert_eq!(saved + named, 3, "{case:?}: every record saved or named");
    }
}

/// A damaged page of the history itself never stops the rescue of the records, and the history says that it
/// is not whole. (Break: the history's failure returned as the rescue's.)
#[test]
fn a_damaged_history_page_does_not_stop_the_rescue() {
    let f = Fixture::new(Case::Healthy);
    damage_kit::damage_root(&f.kit.dir, &f.data_key, "change_log");
    let backup = rescued_from(&f);
    assert_eq!(backup.ids().len(), 3);
    assert_eq!(backup.json(HISTORY)["read_to_end"], json!(false));
    let (_, readme) = &backup.entries[0];
    assert!(String::from_utf8_lossy(readme).contains("- Part of your old history:"));
}

/// A store that has lost its history table has not a whole, empty history. (Break: no table taken for one
/// read to its end.)
#[test]
fn a_lost_history_table_is_not_an_empty_history() {
    let f = Fixture::new(Case::Healthy);
    support::keyed(&f.kit.dir, &f.data_key)
        .execute_batch("DROP TABLE change_log")
        .unwrap();
    let backup = rescued_from(&f);
    assert_eq!(backup.ids().len(), 3);
    let history = backup.json(HISTORY);
    assert_eq!(history["entries"], json!([]));
    assert_eq!(history["read_to_end"], json!(false));
}

/// M3: a history over the limit is not read to its end, and the records are saved all the same.
#[test]
fn a_history_over_the_limit_leaves_the_records() {
    let f = Fixture::new(Case::History);
    let out = tempfile::tempdir().unwrap();
    let open = session(&f);
    let clock = f.kit.clock.as_ref();
    let (notes, tasks) = kit::fragments();
    let source = open.rescue_source_within(clock, 300).unwrap();
    let made = write_rescue(&source, &[&notes, &tasks], clock, out.path()).unwrap();
    let RescueOutcome::Made(outcome) = made else {
        panic!("made")
    };
    assert_eq!(outcome.record_count, 3);
    assert_eq!(outcome.history, HistoryKept::TooLarge);
    drop(source);
    open.close().unwrap();
}

/// The numbers of the history entries that read from one end, until damage stops it.
fn seqs(f: &Fixture, newest_first: bool) -> Vec<i64> {
    let statement = if newest_first {
        "SELECT seq FROM change_log NOT INDEXED ORDER BY seq DESC"
    } else {
        "SELECT seq FROM change_log NOT INDEXED ORDER BY seq"
    };
    let db = support::keyed(&f.kit.dir, &f.data_key);
    let Ok(mut statement) = db.prepare(statement) else {
        return Vec::new();
    };
    let rows = statement.query_map([], |r| r.get(0));
    rows.map(|rows| rows.map_while(Result::ok).collect())
        .unwrap_or_default()
}

/// Damage one page in the middle of a longer history, so entries read from both ends and not between.
/// Gives the numbers that still read.
fn damage_history_middle(f: &Fixture) -> Vec<i64> {
    const PAGE: usize = 4096;
    let path = f.kit.dir.join(damage_kit::DB);
    let sound = std::fs::read(&path).unwrap();
    let last = seqs(f, true)[0];
    for page in 1..sound.len() / PAGE {
        let mut bytes = sound.clone();
        bytes[page * PAGE + 200] ^= 0xff;
        std::fs::write(&path, bytes).unwrap();
        let (mut read, after) = (seqs(f, false), seqs(f, true));
        if read.first() == Some(&0) && after.first() == Some(&last) && !read.contains(&last) {
            read.extend(after);
            read.sort_unstable();
            return read;
        }
    }
    panic!("no page in the middle of the history")
}

/// The entries on both sides of a damaged page are kept, and the gap is said. (Break: the walk from the
/// newest entry left out, which loses everything after the damage.)
#[test]
fn history_on_both_sides_of_a_damaged_page_is_kept() {
    let f = Fixture::new(Case::Healthy);
    let records = f.kit.records();
    for n in 0..60 {
        kit::save(
            &records,
            kit::NOTES,
            &format!("synthetic {n}"),
            Provenance::Entered,
        );
    }
    drop(records);
    let readable = damage_history_middle(&f);
    let backup = rescued_from(&f);
    let history = backup.json(HISTORY);
    let kept: Vec<i64> = history["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["seq"].as_i64().unwrap())
        .collect();
    assert_eq!(kept, readable);
    assert_eq!(history["read_to_end"], json!(false));
    assert_eq!(backup.ids().len(), 63);
}

/// A record that stops reading once the session is open is listed with its address, and the rest is saved:
/// before the source is taken, and after. (Breaks: what is unread asked before the records are read once
/// more; the session's answer for a late one ends the rescue.)
#[test]
fn a_record_damaged_while_the_session_is_open_is_listed() {
    for after_the_source in [false, true] {
        let f = Fixture::new(Case::History);
        let out = tempfile::tempdir().unwrap();
        let open = session(&f);
        let clock = f.kit.clock.as_ref();
        let lost = f.ids[1].to_string();
        let damage = || {
            let copy = support::keyed(&f.kit.dir.join(".meep-damaged"), &f.data_key);
            copy.execute(
                "UPDATE records SET content_ct = zeroblob(length(content_ct)) WHERE id = ?1",
                [&lost],
            )
            .unwrap();
        };
        if !after_the_source {
            damage();
        }
        let source = open.rescue_source(clock).unwrap();
        if after_the_source {
            damage();
        }
        let (notes, tasks) = kit::fragments();
        let made = write_rescue(&source, &[&notes, &tasks], clock, out.path()).unwrap();
        let RescueOutcome::Made(outcome) = made else {
            panic!("made")
        };
        assert_eq!((outcome.record_count, outcome.unreadable), (2, 1));
        let bytes = std::fs::read(out.path().join(outcome.file_name)).unwrap();
        let rescue = read_archive_manifest(&bytes).unwrap().rescue.unwrap();
        let [named] = rescue.left_out[0].records.as_slice() else {
            panic!("{after_the_source}: {:?}", rescue.left_out)
        };
        assert_eq!(named.record_id, lost);
        assert_eq!(named.address.as_deref(), Some(kit::NOTES));
        drop(source);
        // The copy itself was changed here, which closing may report; the original was not.
        let _ = open.close();
    }
}

/// FR-053: a record with only a warning is saved as it is, and its rule id is listed.
#[test]
fn a_record_with_a_warning_is_saved_as_it_is() {
    let f = Fixture::new(Case::Warning);
    damage_kit::break_history(&f.kit.dir, &f.data_key);
    let backup = rescued_from(&f);
    let rescue = backup.rescue();
    assert_eq!(rescue["left_out"], not_checked());
    assert_eq!(
        rescue["record_warnings"],
        json!({"count": 1,
               "records": [{"record_id": f.ids[1].to_string(), "rule_id": "SAMPLE-CONTROL"}]})
    );
    let data = backup.json("data/sample-notes.json").to_string();
    assert!(data.contains(r"synthetic\u0000middle"));
}

/// FR-031, FR-046: an archive an earlier rescue restore left is carried along, with its own moments, apart
/// from the store's own history. Gaps, duplicates and details that do not read stay as they are.
#[test]
fn an_earlier_archive_is_carried_along_as_found() {
    let f = Fixture::new(Case::History);
    support::keyed(&f.kit.dir, &f.data_key)
        .execute_batch(
            "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details, stored_prev_hash,
                stored_hash, source_as_of, imported_at);
             INSERT INTO unverified_log_archive VALUES
                (7, 'then', NULL, 'old', '{cut', 'aa', 'bb', 'source moment', 'import moment'),
                (7, 'then', 'r1', 'old', x'00ff', 'aa', 'bb', 'source moment', 'import moment'),
                (9, 'then', 'r1', 'old', NULL, 'aa', 'bb', 'source moment', 'import moment');",
        )
        .unwrap();
    let history = rescued_from(&f).json(HISTORY);
    let row = |seq: i64, record: Value, details: Value| {
        json!({
            "seq": seq, "ts": "then", "record_id": record, "kind": "old", "details": details,
            "stored_prev_hash": "aa", "stored_hash": "bb",
            "source_as_of": "source moment", "imported_at": "import moment"
        })
    };
    assert_eq!(
        history["earlier_archive"],
        json!([
            row(7, json!(null), json!("{cut")),
            row(7, json!("r1"), json!({"hex": "00ff"})),
            row(9, json!("r1"), json!(null)),
        ])
    );
    assert_eq!(history["read_to_end"], json!(true));
    let own = history["entries"].as_array().unwrap();
    assert!(own.iter().all(|e| e.get("source_as_of").is_none()));
}

/// FR-031: an archive that keeps who and how it ended gives both again, as found. (Break: only the nine older
/// columns read, so a second rescue drops them.)
#[test]
fn an_earlier_archive_keeps_who_and_how_it_ended() {
    let f = Fixture::new(Case::History);
    support::keyed(&f.kit.dir, &f.data_key)
        .execute_batch(
            "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details, stored_prev_hash,
                stored_hash, source_as_of, imported_at, actor, outcome);
             INSERT INTO unverified_log_archive VALUES
                (7, 'then', 'r1', 'old', NULL, 'aa', 'bb', 'source', 'import', 'owner', 'refused'),
                (7, 'then', 'r1', 'old', NULL, 'aa', 'bb', 'source', 'import', NULL, x'00ff');",
        )
        .unwrap();
    let history = rescued_from(&f).json(HISTORY);
    let row = |actor: Value, outcome: Value| {
        json!({
            "seq": 7, "ts": "then", "record_id": "r1", "kind": "old", "details": null,
            "stored_prev_hash": "aa", "stored_hash": "bb", "source_as_of": "source",
            "imported_at": "import", "actor": actor, "outcome": outcome
        })
    };
    assert_eq!(
        history["earlier_archive"],
        json!([
            row(json!("owner"), json!("refused")),
            row(json!(null), json!({"hex": "00ff"})),
        ])
    );
}

/// FR-031: an archive with a column Meep does not know, or only one of who and how it ended, keeps its rows, and
/// the file says that not all of it was read. (Break: the column passed over in silence.)
#[test]
fn an_earlier_archive_with_another_column_is_not_told_as_whole() {
    let alone = "'synthetic'";
    for (columns, values) in [
        ("actor", alone),
        ("outcome", alone),
        ("note TEXT", alone),
        ("actor, outcome, note TEXT", "'owner', 'ok', 'x'"),
        ("actor, outcome, note TEXT AS (kind)", "'owner', 'ok'"),
    ] {
        let f = Fixture::new(Case::History);
        support::keyed(&f.kit.dir, &f.data_key)
            .execute_batch(&format!(
                "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details, stored_prev_hash,
                    stored_hash, source_as_of, imported_at, {columns});
                 INSERT INTO unverified_log_archive VALUES
                    (7, 'then', 'r1', 'old', NULL, 'aa', 'bb', 'source', 'import', {values});"
            ))
            .unwrap();
        let backup = rescued_from(&f);
        let history = backup.json(HISTORY);
        assert_eq!(history["earlier_archive"][0]["seq"], json!(7), "{columns}");
        assert_eq!(history["read_to_end"], json!(false), "{columns}");
        let left_out = backup.rescue()["left_out"].to_string();
        assert!(left_out.contains("history-part"), "{columns}: {left_out}");
    }
}

/// The same for the store's own change log. (Break: only the archive's columns looked at.)
#[test]
fn a_change_log_with_another_column_is_not_told_as_whole() {
    let f = Fixture::new(Case::History);
    support::keyed(&f.kit.dir, &f.data_key)
        .execute_batch("ALTER TABLE change_log ADD COLUMN note TEXT DEFAULT 'x';")
        .unwrap();
    let backup = rescued_from(&f);
    let history = backup.json(HISTORY);
    assert!(!history["entries"].as_array().unwrap().is_empty());
    assert_eq!(history["read_to_end"], json!(false));
    let left_out = backup.rescue()["left_out"].to_string();
    assert!(left_out.contains("history-part"), "{left_out}");
}

/// FR-031: past a damaged page the archive is read from its other end, and those rows keep who and how it ended
/// too. Each row fills a page of its own, and the third page is damaged. (Breaks: the rows after it lost; the two
/// left out of the walk back.)
#[test]
fn rows_past_a_damaged_page_keep_who_and_how_it_ended() {
    let f = Fixture::new(Case::Healthy);
    support::keyed(&f.kit.dir, &f.data_key)
        .execute_batch(
            "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details, stored_prev_hash,
                stored_hash, source_as_of, imported_at, actor, outcome);
             WITH RECURSIVE n(i) AS (VALUES (1) UNION ALL SELECT i + 1 FROM n WHERE i < 5)
             INSERT INTO unverified_log_archive
                SELECT i, 'then', NULL, 'old', hex(zeroblob(1500)), 'aa', 'bb', 'source', 'import',
                    'actor ' || i, 'outcome ' || i FROM n ORDER BY i;",
        )
        .unwrap();
    damage_kit::damage_leaf(&f.kit.dir, &f.data_key, "unverified_log_archive", 2);
    let history = rescued_from(&f).json(HISTORY);
    let rows = history["earlier_archive"].as_array().unwrap();
    let found: Vec<Value> = rows
        .iter()
        .map(|row| json!([row["seq"], row["actor"], row["outcome"]]))
        .collect();
    let expected = [1, 2, 4, 5].map(|i| json!([i, format!("actor {i}"), format!("outcome {i}")]));
    assert_eq!(found, expected);
    assert_eq!(history["read_to_end"], json!(false));
}

/// Damage in the earlier archive alone is told as well. (Break: only the store's own history asked.)
#[test]
fn a_damaged_earlier_archive_is_not_told_as_whole() {
    let f = Fixture::new(Case::Healthy);
    support::keyed(&f.kit.dir, &f.data_key)
        .execute_batch(
            "CREATE TABLE unverified_log_archive (seq, ts, record_id, kind, details, stored_prev_hash,
                stored_hash, source_as_of, imported_at);
             INSERT INTO unverified_log_archive VALUES
                (7, 'then', NULL, 'old', NULL, 'aa', 'bb', 'source moment', 'import moment');",
        )
        .unwrap();
    damage_kit::damage_root(&f.kit.dir, &f.data_key, "unverified_log_archive");
    let history = rescued_from(&f).json(HISTORY);
    assert!(!history["entries"].as_array().unwrap().is_empty());
    assert_eq!(history["earlier_archive"], json!([]));
    assert_eq!(history["read_to_end"], json!(false));
}

/// T142, CHK024: a second try, in the same session or after a new start, makes no second file; and the store
/// stays read-only after a rescue.
#[test]
fn a_second_rescue_of_the_same_damage_makes_no_second_file() {
    let f = Fixture::new(Case::Both);
    let out = tempfile::tempdir().unwrap();
    let open = session(&f);
    let RescueOutcome::Made(first) = rescue(&f, &open, out.path()) else {
        panic!("made")
    };
    let there = |outcome: RescueOutcome| matches!(outcome, RescueOutcome::AlreadyThere(there) if there.file_name == first.file_name);
    assert!(there(rescue(&f, &open, out.path())));
    open.close().unwrap();
    let again = session(&f);
    let told: Vec<_> = again.messages().iter().map(|m| m.id).collect();
    assert_eq!(
        told,
        [
            MessageId::StoreDamagedReadonlyInterim,
            MessageId::HistoryDoesNotVerify
        ]
    );
    assert!(there(rescue(&f, &again, out.path())));
    again.close().unwrap();
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
}

/// FR-028: the source of a rescue backup never gives an ordinary one, whatever the damage. (Break: the
/// source saying it is sound.)
#[test]
fn no_ordinary_backup_from_a_damaged_session() {
    for case in [
        Case::Record,
        Case::History,
        Case::MissingRow,
        Case::RecordIndex,
    ] {
        let f = Fixture::new(case);
        let out = tempfile::tempdir().unwrap();
        let open = session(&f);
        let source = open.rescue_source(f.kit.clock.as_ref()).unwrap();
        let (notes, tasks) = kit::fragments();
        let ledger = FakeStore::new(f.kit.clock.clone());
        let made = write_backup(
            &source,
            &[&notes, &tasks],
            &ledger,
            f.kit.clock.as_ref(),
            out.path(),
        );
        assert!(
            matches!(
                made,
                Err(Error::StoreReadOnly | Error::BackupRecordsLeftOut { .. })
            ),
            "{case:?}: {made:?}"
        );
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
        drop(source);
        open.close().unwrap();
    }
}
