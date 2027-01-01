//! The old, unverified history in a restored store (spec 002 T105; FR-031, FOUND-03): made with the store, never
//! changed after, carried by every later backup and read again by a later rescue. No program restores a rescue
//! backup yet, so `restored` stands for that restore, with the product's own steps. Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture, session};
use meep_backup::verify::verify_bytes;
use meep_backup::{
    BackupOutcome, CarriedHistory, Import, old_archive_of, read_archive_manifest, write_backup,
    write_rescue,
};
use meep_core::address::Address;
use meep_core::clock::parse_rfc3339;
use meep_core::errors::Error;
use meep_core::fragment::{RestoreSink, RestoredRecord, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::messages::MessageId;
use meep_core::ports::{Provenance, RecordStore};
use meep_core::rescue::{KeptArchive, OldArchive, OldEntry, OldImport};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::{
    FORMAT_VERSION, FORMAT_VERSION_WITH_OLD_LOG, NEWEST_FORMAT_VERSION, Store,
};
use serde_json::{Value, json};
use std::io::{Cursor, Read};

const HISTORY: &str = "unverified-history/change-log.json";
const TABLES: [&str; 2] = ["unverified_log_import", "unverified_log_archive"];

/// The log of a damaged store with a value of every type, a repeated row, and numbers that are alike in all but
/// type. The real number is one that a fast parser reads as another.
const ODD_LOG: &str = "DROP TABLE change_log;
    CREATE TABLE change_log (seq, ts, record_alias, kind, details, prev_hash, hash, actor, outcome);
    INSERT INTO change_log VALUES
        (3, 'then', NULL, 'old', '{cut', 'aa', 'bb', 'owner', 'ok'),
        (3, 'then', NULL, 'old', '{cut', 'aa', 'bb', 'owner', 'ok'),
        (7, 7.0, '7', x'37', x'', 9e999, -9e999, 0.21548116922473226, 'p\u{e9}ch\u{e9}'),
        (-9223372036854775808, 9223372036854775807, '', 'a\"\\b', 1e300, NULL, NULL, NULL, x'00ff');";

fn moment(text: &str) -> time::OffsetDateTime {
    parse_rfc3339(text).unwrap()
}

/// The file `path` of the archive `bytes`, when it has one.
fn part(bytes: &[u8], path: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut entry = zip.by_name(path).ok()?;
    let mut content = Vec::new();
    entry.read_to_end(&mut content).unwrap();
    Some(content)
}

fn history(bytes: &[u8]) -> Value {
    serde_json::from_slice(&part(bytes, HISTORY).unwrap()).unwrap()
}

/// The rescue backup of the damaged store `f`, by the product's own writer, which verifies it.
fn rescue_within(f: &Fixture, limit: u64) -> Vec<u8> {
    let out = tempfile::tempdir().unwrap();
    let open = session(f);
    let clock = f.kit.clock.as_ref();
    let (notes, tasks) = kit::fragments();
    let source = open.rescue_source_within(clock, limit).unwrap();
    let _ = write_rescue(&source, &[&notes, &tasks], clock, out.path()).unwrap();
    drop(source);
    open.close().unwrap();
    let file = std::fs::read_dir(out.path()).unwrap().next().unwrap();
    std::fs::read(file.unwrap().path()).unwrap()
}

fn rescue(f: &Fixture) -> Vec<u8> {
    rescue_within(f, u64::MAX)
}

/// What a restore of the rescue backup `bytes` at `imported_at` keeps of its history.
fn kept_of_rescue(bytes: &[u8], imported_at: &str) -> OldArchive {
    let manifest = read_archive_manifest(bytes).unwrap();
    let import = Import {
        source_as_of: moment(&manifest.as_of),
        imported_at: moment(imported_at),
    };
    old_archive_of(&part(bytes, HISTORY).unwrap(), Some(import)).unwrap()
}

/// What a restore of the owner backup `bytes` keeps.
fn kept_of_owner(bytes: &[u8]) -> OldArchive {
    old_archive_of(&part(bytes, HISTORY).unwrap(), None).unwrap()
}

/// A new store file in `f`'s folder under its keys, as a restore stages one, not yet filled.
fn staged(f: &Fixture) -> Records {
    let id = f.kit.store_id();
    for name in ["store.db", "store.db-wal", "store.db-shm"] {
        let _ = std::fs::remove_file(f.kit.dir.join(name));
    }
    let key = DataKey::from_bytes(f.data_key);
    let clock = f.kit.clock.clone();
    let db_key = key.db_key().unwrap();
    let store =
        Store::create_with_old_log(&f.kit.dir, &db_key, clock.as_ref(), id, AccountId::new());
    let subkey = key.record_wrap_subkey().unwrap();
    let records = Records::new(store.unwrap(), subkey, clock, Access::ReadWrite).unwrap();
    kit::register(&records);
    records
}

fn one_note(sink: &dyn RestoreSink) -> Result<(), Error> {
    let at = moment("2026-11-20T08:00:00Z");
    sink.restore(RestoredRecord {
        id: RecordId::new(),
        address: Address::parse(kit::NOTES).unwrap(),
        provenance: Provenance::Entered,
        created_at: at,
        updated_at: at,
        content: b"synthetic restored note".to_vec(),
    })
}

/// A store restored with one note and `archive`, closed.
fn restored(archive: &OldArchive) -> Fixture {
    let f = Fixture::new(Case::Empty);
    let records = staged(&f);
    records
        .restore_records_with_old_log(archive, one_note)
        .unwrap();
    drop(records);
    f
}

/// An owner backup of `f`, after a normal start, that verifies.
fn owner_backup(f: &Fixture) -> Vec<u8> {
    let bytes = kit::backup(&f.kit.records());
    let (notes, tasks) = kit::fragments();
    verify_bytes(&bytes, &[&notes, &tasks]).unwrap();
    bytes
}

/// The entries of the rescue file `history` as a restore at `imported_at` archives them.
fn stamped(history: &Value, source_as_of: &str, imported_at: &str) -> Vec<Value> {
    let mut entries = history["entries"].as_array().unwrap().clone();
    for entry in &mut entries {
        entry["source_as_of"] = json!(source_as_of);
        entry["imported_at"] = json!(imported_at);
    }
    entries
}

/// Group 1: a rescued history lives through a restore, an owner backup, another restore and a second rescue:
/// order, values, types, moments, repeated rows, who and how it ended. The first rescue read all of it, a part or
/// nothing, and that stays told of it alone. (Breaks: a type turned into another, such as 7.0 into 7; a real
/// number rounded; the rows of two imports mixed; the second rescue's flags given to the first.)
#[test]
fn an_old_history_survives_restores_backups_and_a_second_rescue() {
    const FIRST: &str = "2026-12-11T08:00:00Z";
    const SECOND: &str = "2026-12-12T08:00:00Z";
    for (case, change, limit) in [
        ("whole", "", u64::MAX),
        (
            "a part",
            "ALTER TABLE change_log ADD COLUMN note TEXT;",
            u64::MAX,
        ),
        ("too large", "", 300),
    ] {
        let f = Fixture::new(Case::Healthy);
        let db = support::keyed(&f.kit.dir, &f.data_key);
        db.execute_batch(ODD_LOG).unwrap();
        db.execute_batch(change).unwrap();
        drop(db);
        let first = rescue_within(&f, limit);
        let source_as_of = read_archive_manifest(&first).unwrap().as_of;
        let expected = stamped(&history(&first), &source_as_of, FIRST);
        let import = json!({
            "source_as_of": source_as_of, "imported_at": FIRST, "read_to_end": case == "whole",
            "too_large": case == "too large", "entry_count": expected.len(), "held": expected.len()
        });
        assert_eq!(expected.len(), if limit == 300 { 0 } else { 4 }, "{case}");

        let archive = kept_of_rescue(&first, FIRST);
        let one = restored(&archive);
        let backup = owner_backup(&one);
        assert_eq!(
            history(&backup)["earlier_archive"],
            json!(expected),
            "{case}"
        );
        assert_eq!(history(&backup)["imports"], json!([import]), "{case}");
        assert_eq!(history(&backup)["entries"], json!([]), "{case}");

        assert!(kept_of_owner(&backup) == archive, "{case}");
        let two = restored(&kept_of_owner(&backup));
        assert_eq!(part(&owner_backup(&two), HISTORY), part(&backup, HISTORY));

        // Damage in the store's own log, after a change of its own.
        kit::save(
            &two.kit.records(),
            kit::NOTES,
            "synthetic",
            Provenance::Entered,
        );
        damage_kit::break_history(&two.kit.dir, &two.data_key);
        let second = rescue(&two);
        let found = history(&second);
        assert_eq!(
            found["read_to_end"],
            json!(true),
            "{case}: this reading was whole"
        );
        assert_eq!(found["earlier_archive"], json!(expected), "{case}");
        assert_eq!(found["imports"], json!([import]), "{case}");

        let three = restored(&kept_of_rescue(&second, SECOND));
        let last = history(&owner_backup(&three));
        let source_as_of = read_archive_manifest(&second).unwrap().as_of;
        let own = stamped(&found, &source_as_of, SECOND);
        assert!(own.len() > 2);
        assert_eq!(
            last["earlier_archive"],
            json!([expected, own.clone()].concat())
        );
        assert_eq!(last["imports"][0], import, "{case}");
        assert_eq!(last["imports"][1]["held"], json!(own.len()));
        assert_eq!(last["imports"][1]["read_to_end"], json!(true));
    }
}

/// An archive of `count` entries, each large enough for a page of its own, in imports of two.
fn wide(count: usize) -> OldArchive {
    let entry = |seq: usize| OldEntry {
        seq: json!(seq),
        ts: json!("then"),
        record_id: json!(null),
        kind: json!("old"),
        details: json!("x".repeat(3000)),
        stored_prev_hash: json!("aa"),
        stored_hash: json!("bb"),
        actor: Some(json!("owner")),
        outcome: Some(json!("ok")),
        source_as_of: Some(json!("source")),
        imported_at: Some(json!("import")),
    };
    OldArchive {
        imports: (0..count / 2).map(|_| whole_import(2)).collect(),
        entries: (0..count).map(entry).collect(),
    }
}

fn whole_import(count: u64) -> OldImport {
    OldImport {
        source_as_of: Some("2026-12-01T08:00:00Z".to_string()),
        imported_at: Some("2026-12-02T08:00:00Z".to_string()),
        read_to_end: Some(true),
        too_large: Some(false),
        entry_count: Some(count),
        held: count,
    }
}

/// Group 2: entries that never said who and how it ended import, and both are null; and an archive that did not
/// say what was imported when keeps saying nothing of it. A zero below nothing keeps its sign.
#[test]
fn entries_without_who_and_how_it_ended_import_as_null() {
    let entry = json!({
        "seq": 1, "ts": "then", "record_id": null, "kind": "old", "details": -0.0,
        "stored_prev_hash": "aa", "stored_hash": "bb", "source_as_of": "s", "imported_at": "i"
    });
    let file = json!({
        "verified": false, "too_large": false, "read_to_end": true, "entries": [],
        "earlier_archive": [entry, entry]
    });
    let archive = old_archive_of(&serde_json::to_vec(&file).unwrap(), None).unwrap();
    let f = restored(&archive);
    let bytes = owner_backup(&f);
    let found = history(&bytes);
    let zeros = found["earlier_archive"].as_array().unwrap().iter();
    let zeros: Vec<_> = zeros.map(|e| e["details"].to_string()).collect();
    assert_eq!(zeros, ["-0.0", "-0.0"]);
    let mut expected = entry;
    expected["actor"] = json!(null);
    expected["outcome"] = json!(null);
    assert_eq!(found["earlier_archive"], json!([expected, expected]));
    assert_eq!(found["imports"], json!([OldImport::unknown(2)]));
}

/// Group 3: no row of either table is changed, removed, replaced or added after the restore. (Break: any one of
/// the six triggers left out.)
#[test]
fn neither_table_takes_a_change() {
    let f = restored(&wide(4));
    let before = part(&owner_backup(&f), HISTORY);
    let db = support::keyed(&f.kit.dir, &f.data_key);
    for table in TABLES {
        let columns: Vec<String> = db
            .prepare("SELECT name FROM pragma_table_info(?1) WHERE name <> 'id'")
            .unwrap()
            .query_map([table], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let columns = columns.join(", ");
        for statement in [
            format!("UPDATE {table} SET source_as_of = 'x' WHERE id = 1"),
            format!("UPDATE OR REPLACE {table} SET id = 2 WHERE id = 1"),
            format!("DELETE FROM {table} WHERE id = 1"),
            format!("DELETE FROM {table}"),
            format!("INSERT INTO {table} ({columns}) SELECT {columns} FROM {table}"),
            format!("INSERT OR IGNORE INTO {table} ({columns}) SELECT {columns} FROM {table}"),
            format!("INSERT OR REPLACE INTO {table} SELECT * FROM {table} WHERE id = 1"),
            format!(
                "REPLACE INTO {table} (id, {columns}) SELECT 2, {columns} FROM {table} WHERE id = 1"
            ),
        ] {
            let refused = db.execute(&statement, []).expect_err(&statement);
            assert!(refused.to_string().contains("read-only"), "{statement}");
        }
    }
    drop(db);
    assert_eq!(part(&owner_backup(&f), HISTORY), before);
}

fn tables(f: &Fixture) -> Vec<String> {
    let db = support::keyed(&f.kit.dir, &f.data_key);
    let mut found = db
        .prepare("SELECT name FROM sqlite_schema WHERE name LIKE 'unverified%' ORDER BY name")
        .unwrap();
    let names = found.query_map([], |r| r.get(0)).unwrap();
    names.map(Result::unwrap).collect()
}

/// Group 3: a restore that fails midway keeps nothing of the old history, and no record either. (Breaks: the
/// tables made outside the restore's transaction; two empty tables, which no backup can carry; a value no store gave taken for another.)
#[test]
fn a_failure_midway_leaves_neither_table() {
    let mut bad_value = wide(4);
    bad_value.entries[3].details = json!(true);
    let mut bad_count = wide(4);
    bad_count.imports[1].held = 1;
    for archive in [bad_value, bad_count, OldArchive::default()] {
        let f = Fixture::new(Case::Empty);
        let records = staged(&f);
        let result = records.restore_records_with_old_log(&archive, one_note);
        assert_eq!(result, Err(Error::BackupDamaged));
        assert!(records.list(None).is_empty());
        drop(records);
        assert_eq!(tables(&f), [""; 0]);
    }
}

/// Groups 4 and 5: the store says version 2, in its header and in the first entry of its log, exactly when it
/// keeps an old history; an ordinary one says 1, has none of the tables and has the backup it always had.
#[test]
fn only_a_store_with_old_history_has_the_newer_version() {
    let versions = |f: &Fixture| {
        let records = f.kit.records();
        assert!(records.verify().is_ok());
        let first = records.read_log(0..1)[0].details.clone();
        drop(records);
        let db = support::keyed(&f.kit.dir, &f.data_key);
        let header: u32 = db
            .query_row("SELECT format_version FROM store_header", [], |r| r.get(0))
            .unwrap();
        (header, format!("{first:?}"))
    };
    let f = restored(&wide(2));
    let version = FORMAT_VERSION_WITH_OLD_LOG;
    assert_eq!((version, NEWEST_FORMAT_VERSION), (2, 2));
    assert_eq!(
        versions(&f),
        (version, format!("[FormatVersion({version})]"))
    );

    let plain = Fixture::new(Case::Healthy);
    assert_eq!(FORMAT_VERSION, 1);
    assert_eq!(versions(&plain), (1, "[FormatVersion(1)]".to_string()));
    assert_eq!(tables(&plain), [""; 0]);
    assert_eq!(part(&owner_backup(&plain), HISTORY), None);
}

/// A store of version 1 has no place for an old history, so it takes none.
#[test]
fn a_store_of_the_first_version_takes_no_old_history() {
    let f = Fixture::new(Case::Empty);
    let records = f.kit.records();
    let result = records.restore_records_with_old_log(&wide(2), one_note);
    assert!(matches!(result, Err(Error::StoreFailed { .. })));
    assert!(records.list(None).is_empty());
    drop(records);
    assert_eq!(tables(&f), [""; 0]);
}

/// Remove rows of the old history outside Meep.
fn edit(f: &Fixture, statements: &str) {
    let db = support::keyed(&f.kit.dir, &f.data_key);
    for table in TABLES {
        db.execute_batch(&format!(
            "DROP TRIGGER {table}_no_delete; DROP TRIGGER {table}_no_update;"
        ))
        .unwrap();
    }
    db.execute_batch(statements).unwrap();
}

/// A row that is gone is told by its import, in an owner backup and in a rescue: fewer are here than came. (Break:
/// the count made again from the rows.)
#[test]
fn entries_lost_since_the_import_are_told() {
    let f = restored(&wide(4));
    edit(&f, "DELETE FROM unverified_log_archive WHERE id = 3;");
    let told = |bytes: &[u8]| {
        let imports = history(bytes)["imports"].clone();
        let import = |n: usize| json!([imports[n]["entry_count"], imports[n]["held"]]);
        (import(0), import(1))
    };
    let expected = (json!([2, 2]), json!([2, 1]));
    assert_eq!(told(&owner_backup(&f)), expected);
    kit::save(
        &f.kit.records(),
        kit::NOTES,
        "synthetic",
        Provenance::Entered,
    );
    damage_kit::break_history(&f.kit.dir, &f.data_key);
    assert_eq!(told(&rescue(&f)), expected);
}

/// An ordinary backup of `f` as its owner makes one: what it says, and the file, which verifies.
fn made(f: &Fixture) -> (Result<BackupOutcome, Error>, Option<Vec<u8>>) {
    let records = f.kit.records();
    let snapshot = records.snapshot().unwrap();
    let out = tempfile::tempdir().unwrap();
    let (notes, tasks) = kit::fragments();
    let clock = f.kit.clock.as_ref();
    let made = write_backup(&snapshot, &[&notes, &tasks], &records, clock, out.path());
    let file = std::fs::read_dir(out.path()).unwrap().next();
    (
        made,
        file.map(|f| std::fs::read(f.unwrap().path()).unwrap()),
    )
}

/// An owner backup of a store that lost a table of its old history is refused: it is never made without it.
/// (Break: a missing table taken for no old history.)
#[test]
fn an_owner_backup_is_never_made_without_the_old_history() {
    for statement in [
        "DROP TABLE unverified_log_archive;",
        "PRAGMA foreign_keys = OFF; DROP TABLE unverified_log_import;",
        "DROP TABLE unverified_log_archive; DROP TABLE unverified_log_import;",
    ] {
        let f = restored(&wide(4));
        edit(&f, statement);
        let (made, file) = made(&f);
        assert!(
            matches!(made, Err(Error::BackupFailed { .. })),
            "{statement}: {made:?}"
        );
        assert!(file.is_none());
    }
}

/// What a backup says that carries everything as it was imported.
const AS_IMPORTED: CarriedHistory = CarriedHistory {
    import_lost: false,
    entries_of_unknown: 0,
    unknown_without_entries: 0,
    entries_missing: 0,
};

const UNKNOWN: MessageId = MessageId::BackupOldHistoryUnknown;
const MISSING: MessageId = MessageId::BackupOldHistoryMissing;

/// What the outcome says of the old history, and what the owner is told of it.
fn told(outcome: &BackupOutcome) -> (CarriedHistory, Vec<MessageId>) {
    let ids = outcome.messages.iter().map(|message| message.id);
    let shown = ids.filter(|id| [UNKNOWN, MISSING].contains(id)).collect();
    (outcome.old_history.unwrap(), shown)
}

/// Entries that are gone while their import stayed are counted and told, all of them or one, and the import, which is
/// there, is not blamed. With another import lost as well, both are told. Entries that are gone with their import
/// cannot be counted, and are told too, up to the whole old history. (Breaks: taken for as imported; one of the two
/// told for both; nothing told of the largest loss.)
#[test]
fn an_owner_backup_says_that_old_entries_are_missing() {
    let all = "DELETE FROM unverified_log_archive;";
    let one = "DELETE FROM unverified_log_archive WHERE id = 3;";
    let both = "PRAGMA foreign_keys = OFF; DELETE FROM unverified_log_archive WHERE id = 3;
        DELETE FROM unverified_log_import WHERE id = 1;";
    let missing = |entries_missing| CarriedHistory {
        entries_missing,
        ..AS_IMPORTED
    };
    let and_lost = CarriedHistory {
        import_lost: true,
        entries_of_unknown: 2,
        ..missing(1)
    };
    let first = "DELETE FROM unverified_log_archive WHERE import_id = 1;
        DELETE FROM unverified_log_import WHERE id = 1;";
    let everything = "DELETE FROM unverified_log_archive; DELETE FROM unverified_log_import;";
    let first_and_next =
        "PRAGMA foreign_keys = OFF; DELETE FROM unverified_log_import WHERE id < 3;
        DELETE FROM unverified_log_archive WHERE import_id = 1;";
    let lost_whole = CarriedHistory {
        import_lost: true,
        unknown_without_entries: 1,
        ..AS_IMPORTED
    };
    let and_marked = CarriedHistory {
        entries_of_unknown: 2,
        ..lost_whole
    };
    for (count, statement, carried, shown) in [
        (4, all, missing(4), vec![MISSING]),
        (4, one, missing(1), vec![MISSING]),
        (4, both, and_lost, vec![UNKNOWN, MISSING]),
        (4, first, lost_whole, vec![MISSING]),
        (4, everything, lost_whole, vec![MISSING]),
        (6, first_and_next, and_marked, vec![UNKNOWN, MISSING]),
    ] {
        let f = restored(&wide(count));
        assert_eq!(told(&made(&f).0.unwrap()), (AS_IMPORTED, Vec::new()));
        edit(&f, statement);
        let expected = (carried, shown);
        assert_eq!(told(&made(&f).0.unwrap()), expected, "{statement}");
    }
}

/// FR-037: the read-me of an owner backup speaks of old history exactly when the backup holds entries of it. (Breaks:
/// left out; said of every backup; said of a file whose list is empty.)
#[test]
fn the_read_me_speaks_of_old_history_when_the_backup_holds_it() {
    let sentence = "\n\nThis backup also holds old history from a damaged store, in \
        unverified-history/change-log.json. Meep could not verify it. It is kept only as a record.\n\n";
    let words = |text: &str| text.replace("\n\n", "\u{b6}").replace('\n', " ");
    let without_entries = OldArchive {
        imports: vec![empty_import()],
        entries: Vec::new(),
    };
    for (f, holds_file, expected) in [
        (restored(&wide(4)), true, 1),
        (restored(&without_entries), true, 0),
        (Fixture::new(Case::Healthy), false, 0),
    ] {
        let file = made(&f).1.unwrap();
        let read_me = String::from_utf8(part(&file, "READ-ME-FIRST.txt").unwrap()).unwrap();
        let found = words(&read_me).matches(&words(sentence)).count();
        assert_eq!(found, expected, "{read_me}");
        assert_eq!(part(&file, HISTORY).is_some(), holds_file);
    }
}

/// An import of a history that was too large: it brought no entry.
fn empty_import() -> OldImport {
    OldImport {
        read_to_end: Some(false),
        too_large: Some(true),
        ..whole_import(0)
    }
}

/// `wide(4)` after an import that brought nothing.
fn after_an_empty_import() -> OldArchive {
    let mut archive = wide(4);
    archive.imports.insert(0, empty_import());
    archive
}

/// Owner, 2026-12-31: "Back up and say so." What the store knew of an import is gone: the backup is made, with every
/// entry, that import as unknown, and the outcome says it. The restored store then keeps the unknown import, so the
/// loss is not forgotten. (Breaks: the backup refused; an entry left out; the outcome or the file silent; an import
/// without entries passed over, so that nothing tells of it after a restore.)
#[test]
fn an_owner_backup_carries_entries_whose_import_is_gone_and_says_so() {
    let known = whole_import(2);
    let alone = OldArchive {
        imports: vec![empty_import()],
        entries: Vec::new(),
    };
    for (archive, statement, imports) in [
        (
            wide(4),
            "PRAGMA foreign_keys = OFF; DELETE FROM unverified_log_import WHERE id = 1;",
            vec![OldImport::unknown(2), known.clone()],
        ),
        (
            wide(4),
            "UPDATE unverified_log_import SET entry_count = 1 WHERE id = 2;",
            vec![known.clone(), OldImport::unknown(2)],
        ),
        (
            after_an_empty_import(),
            "DELETE FROM unverified_log_import WHERE id = 1;",
            vec![OldImport::unknown(0), known.clone(), known.clone()],
        ),
        (
            alone,
            "DELETE FROM unverified_log_import;",
            vec![OldImport::unknown(0)],
        ),
    ] {
        let f = restored(&archive);
        assert_eq!(told(&made(&f).0.unwrap()), (AS_IMPORTED, Vec::new()));
        edit(&f, statement);
        let (outcome, file) = made(&f);
        // One import is lost here. Without entries no part is marked for it, and whether it had any nobody can tell.
        let held = imports.iter().find(|import| import.is_unknown());
        let held = held.unwrap().held;
        let lost = CarriedHistory {
            import_lost: true,
            entries_of_unknown: held,
            unknown_without_entries: u64::from(held == 0),
            ..AS_IMPORTED
        };
        let shown = vec![if held > 0 { UNKNOWN } else { MISSING }];
        assert_eq!(told(&outcome.unwrap()), (lost, shown), "{statement}");
        let file = file.unwrap();
        let (notes, tasks) = kit::fragments();
        verify_bytes(&file, &[&notes, &tasks]).unwrap();
        let found = history(&file);
        assert_eq!(found["read_to_end"], json!(false), "{statement}");
        assert_eq!(found["imports"], json!(imports), "{statement}");
        assert_eq!(found["earlier_archive"], json!(archive.entries));

        let again = restored(&kept_of_owner(&file));
        let last = history(&owner_backup(&again));
        assert_eq!(last["imports"], json!(imports), "{statement}");
        assert_eq!(last["earlier_archive"], json!(archive.entries));
        // The restored store has lost nothing itself; its unknown import tells of the earlier loss.
        assert_eq!(last["read_to_end"], json!(true), "{statement}");
        let kept = CarriedHistory {
            import_lost: false,
            ..lost
        };
        assert_eq!(told(&made(&again).0.unwrap()), (kept, Vec::new()));
    }
}

fn whole(archive: OldArchive) -> KeptArchive {
    KeptArchive {
        archive,
        read_to_end: true,
    }
}

/// The old history is read only as far as a backup can hold it. (Break: read whole into memory first.)
#[test]
fn an_old_history_over_the_limit_is_too_large_for_a_backup() {
    let f = restored(&wide(4));
    let records = f.kit.records();
    let snapshot = records.snapshot().unwrap();
    assert!(matches!(
        snapshot.old_archive(9000),
        Err(Error::BackupTooLarge { .. })
    ));
    assert!(snapshot.old_archive(20_000).unwrap() == Some(whole(wide(4))));
}

/// The snapshot shows one moment, the old history included, though it never changes in use.
#[test]
fn the_old_history_is_read_at_the_snapshots_moment() {
    let f = restored(&wide(4));
    let records = f.kit.records();
    let snapshot = records.snapshot().unwrap();
    edit(&f, "DELETE FROM unverified_log_archive;");
    assert!(snapshot.old_archive(u64::MAX).unwrap() == Some(whole(wide(4))));
}

/// `f`'s history and the reasons its rescue backup gives.
fn rescued(f: &Fixture) -> (Value, String) {
    let bytes = rescue(f);
    let manifest: Value = serde_json::from_slice(&part(&bytes, "manifest.json").unwrap()).unwrap();
    (history(&bytes), manifest["rescue"]["left_out"].to_string())
}

/// Past a damaged page the archive keeps its other rows under their own imports, and the backup says that not all
/// was read. (Breaks: the rows after the page lost, or given to another import.)
#[test]
fn a_damaged_page_of_the_archive_leaves_the_other_rows_with_their_imports() {
    let f = restored(&wide(6));
    damage_kit::damage_leaf(&f.kit.dir, &f.data_key, "unverified_log_archive", 2);
    let (found, left_out) = rescued(&f);
    let seqs = found["earlier_archive"].as_array().unwrap();
    let seqs: Vec<i64> = seqs.iter().map(|e| e["seq"].as_i64().unwrap()).collect();
    assert_eq!(seqs, [0, 1, 3, 4, 5]);
    let imports = found["imports"].as_array().unwrap();
    let held: Vec<_> = imports.iter().map(|i| i["held"].clone()).collect();
    assert_eq!(held, [2, 1, 2]);
    assert!(imports.iter().all(|i| i["entry_count"] == json!(2)));
    assert_eq!(found["read_to_end"], json!(false));
    assert!(left_out.contains("history-part"), "{left_out}");
}

/// What is lost of the imports is unknown, never made up, and the backup says that not all was read; the entries
/// stay. (Breaks: entries dropped with their import; an import that contradicts them believed, so that the writer
/// refuses its own file; a store that lost both tables told as one that never had them.)
#[test]
fn a_lost_import_leaves_its_entries_and_is_told() {
    let unknown = json!(OldImport::unknown(2));
    let known = json!(whole_import(2));
    for (statement, entries, imports) in [
        (
            "PRAGMA foreign_keys = OFF; DELETE FROM unverified_log_import WHERE id = 1;",
            4,
            json!([unknown, known]),
        ),
        (
            "PRAGMA foreign_keys = OFF; DROP TABLE unverified_log_import;",
            4,
            json!([unknown, unknown]),
        ),
        (
            "UPDATE unverified_log_import SET entry_count = 1 WHERE id = 2;",
            4,
            json!([known, unknown]),
        ),
        (
            "UPDATE unverified_log_import SET too_large = 1 WHERE id = 1;",
            4,
            json!([unknown, known]),
        ),
        ("DROP TABLE unverified_log_archive;", 0, json!(null)),
        (
            "DROP TABLE unverified_log_archive; DROP TABLE unverified_log_import;",
            0,
            json!([]),
        ),
    ] {
        let f = restored(&wide(4));
        edit(&f, statement);
        kit::save(
            &f.kit.records(),
            kit::NOTES,
            "synthetic",
            Provenance::Entered,
        );
        damage_kit::break_history(&f.kit.dir, &f.data_key);
        let (found, left_out) = rescued(&f);
        assert_eq!(
            found["earlier_archive"].as_array().unwrap().len(),
            entries,
            "{statement}"
        );
        if !imports.is_null() {
            assert_eq!(found["imports"], imports, "{statement}");
        }
        assert_eq!(found["read_to_end"], json!(false), "{statement}");
        assert!(left_out.contains("history-part"), "{statement}: {left_out}");
    }
}

/// An import without entries, as of a history that was too large, is missed by its number, and a rescue says that not
/// all was read. (Breaks: only imports that entries name are missed; a table that lost its only row taken for whole.)
#[test]
fn a_lost_import_without_entries_is_told() {
    let alone = OldArchive {
        imports: vec![empty_import()],
        entries: Vec::new(),
    };
    let known = whole_import(2);
    let gap = vec![OldImport::unknown(0), known.clone(), known];
    for (archive, imports) in [(after_an_empty_import(), gap), (alone, Vec::new())] {
        let f = restored(&archive);
        edit(&f, "DELETE FROM unverified_log_import WHERE id = 1;");
        let records = f.kit.records();
        kit::save(&records, kit::NOTES, "synthetic", Provenance::Entered);
        drop(records);
        damage_kit::break_history(&f.kit.dir, &f.data_key);
        let (found, left_out) = rescued(&f);
        assert_eq!(found["read_to_end"], json!(false));
        assert_eq!(found["imports"], json!(imports));
        assert!(left_out.contains("history-part"), "{left_out}");
        let kept = found["earlier_archive"].as_array().unwrap();
        assert_eq!(kept.len(), archive.entries.len());
    }
}

/// When a later rescue cannot hold the entries, it still tells what was imported before. (Break: the imports lost
/// with the entries, or one that contradicts itself passed on.)
#[test]
fn a_rescue_too_large_for_the_entries_keeps_the_imports() {
    let f = restored(&wide(4));
    edit(
        &f,
        "UPDATE unverified_log_import SET too_large = 1 WHERE id = 2;",
    );
    kit::save(
        &f.kit.records(),
        kit::NOTES,
        "synthetic",
        Provenance::Entered,
    );
    damage_kit::break_history(&f.kit.dir, &f.data_key);
    let found = history(&rescue_within(&f, 5000));
    assert_eq!(found["too_large"], json!(true));
    assert_eq!(found["earlier_archive"], json!([]));
    let mut emptied = whole_import(2);
    emptied.held = 0;
    assert_eq!(found["imports"], json!([emptied, OldImport::unknown(0)]));
}
