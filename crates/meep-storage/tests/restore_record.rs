//! The restore record in generations (spec 002 T095, T097; WDP-7c Revision 5 section 1, V1, V2,
//! D1, D2; build criterion R5). Written ahead and flushed before the old generation goes; read
//! from the highest generation only; swept only after an acting route. Run over the in-memory
//! persistence model (V10), so every crash point and every persisted subset is checked.
//! Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;
#[path = "support/restore_kit.rs"]
mod restore_kit;

use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_storage::restore::at_start::{Proceed, at_start};
use meep_storage::restore::fs::RestoreFs;
use meep_storage::restore::record::{
    self, Hashes, Phase, RecordRead, RestoreRecord, SafetyCopy, file_name,
};
use model_fs::{ModelFs, Op};
use restore_kit::{IdKeys, OLD_DB, OLD_KEYS, OTHER, THIS};
use std::path::Path;

const DIR: &str = "store";

fn model() -> ModelFs {
    ModelFs::new(Path::new(DIR))
}

/// The model's root folder, holding the old store's files.
fn with_old_store() -> ModelFs {
    let fs = model();
    fs.put("store.db", OLD_DB);
    fs.put("store.keys", OLD_KEYS);
    fs
}

fn dir() -> &'static Path {
    Path::new(DIR)
}

fn highest(fs: &ModelFs) -> RecordRead {
    record::read_highest(fs, dir()).unwrap()
}

fn generation_of(read: &RecordRead) -> Option<u64> {
    match read {
        RecordRead::Valid(r) => Some(r.generation),
        _ => None,
    }
}

/// Rev 5 section 1 and X3: generation N+1 is written to its temporary name and flushed, linked to
/// its own name with the folder flushed, and only then is generation N removed. So at every crash
/// point, in every persisted subset of the unflushed name operations, the highest generation is a
/// valid N or N+1: never none, never unreadable.
#[test]
fn a_record_write_is_flushed_before_the_old_generation_goes() {
    let fs = with_old_store();
    let first = restore_kit::record(1, Phase::Prepared, THIS);
    let mut second = first.clone();
    second.generation = 2;
    second.phase = Phase::Staged;
    second.staged_files = Some(restore_kit::new_hashes());
    record::write_next(&fs, dir(), &first).unwrap();
    fs.clear_log();
    let mut crash_points = 0;
    let mut states = 0;
    for k in 0.. {
        let run = fs.clone();
        run.crash_after(k);
        let done = record::write_next(&run, dir(), &second).is_ok();
        for state in run.crash_states() {
            states += 1;
            match highest(&state) {
                RecordRead::Valid(r) if r == first || r == second => {}
                other => panic!("crash after {k} steps left {other:?}"),
            }
        }
        crash_points += 1;
        if done {
            break;
        }
    }
    assert!(crash_points > 6, "{crash_points}");
    assert!(states > crash_points, "{states}");
    // The order, from the log of the full write: the folder flush that holds generation 2's name
    // comes before generation 1's removal.
    let full = fs.clone();
    full.clear_log();
    record::write_next(&full, dir(), &second).unwrap();
    let log = full.log();
    let linked = log
        .iter()
        .position(|op| *op == Op::Link("store.restore.2.tmp".into(), "store.restore.2".into()))
        .unwrap();
    let flushed = log[linked..]
        .iter()
        .position(|op| *op == Op::FlushDir(String::new()))
        .unwrap()
        + linked;
    let removed = log
        .iter()
        .position(|op| *op == Op::Remove("store.restore.1".into()))
        .unwrap();
    assert!(flushed < removed, "{log:?}");
}

/// D1, V3 a: the highest generation file decides. A torn, garbage, tampered or misnamed highest
/// generation is unreadable, never a fall back to the one below; and the start refuses, changing
/// nothing.
#[test]
fn a_torn_or_higher_unreadable_generation_refuses() {
    let good = restore_kit::record(1, Phase::Swapping, THIS);
    let mut next = good.clone();
    next.generation = 2;
    let bytes = record::encode(&next).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let tampered = text.replacen("\"swapping\"", "\"prepared\"", 1);
    assert_ne!(tampered, text);
    let mut misnamed = good.clone();
    misnamed.generation = 2;
    let cases: Vec<(&str, String, Vec<u8>)> = vec![
        ("torn", file_name(2), bytes[..bytes.len() / 2].to_vec()),
        ("garbage", file_name(2), b"not a record".to_vec()),
        ("tampered", file_name(2), tampered.into_bytes()),
        ("misnamed", file_name(3), record::encode(&misnamed).unwrap()),
        ("empty", file_name(2), Vec::new()),
    ];
    for (case, name, content) in cases {
        let fs = with_old_store();
        fs.put(&file_name(1), &record::encode(&good).unwrap());
        fs.put(&name, &content);
        assert_eq!(highest(&fs), RecordRead::Unreadable, "{case}");
        let before = fs.tree();
        let keys = IdKeys::with(Some(THIS));
        assert_eq!(
            at_start(&fs, dir(), &keys),
            Err(Error::RestoreRecordUnreadable),
            "{case}"
        );
        assert_eq!(fs.tree(), before, "{case}");
        assert_eq!(keys.calls(), ["computer_id"], "{case}");
    }
    // A lone torn generation is unreadable too (V3 a), never "no record".
    let fs = with_old_store();
    fs.put(&file_name(1), &record::encode(&good).unwrap()[..10]);
    assert_eq!(highest(&fs), RecordRead::Unreadable);
}

/// `record` re-encoded as format `version`, with `extra` members, and a checksum that is valid for
/// what it holds: a record as a newer Meep would write it.
fn as_version(record: &RestoreRecord, version: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let serde_json::Value::Object(mut m) =
        serde_json::from_slice(&record::encode(record).unwrap()).unwrap()
    else {
        panic!("a record is a JSON object");
    };
    m.remove("checksum");
    m.insert("format_version".into(), version.into());
    for (k, v) in extra {
        m.insert((*k).into(), (*v).into());
    }
    let text = serde_json_canonicalizer::to_string(&serde_json::Value::Object(m.clone())).unwrap();
    let sum = data_encoding::HEXLOWER.encode(&restore_kit::sha(text.as_bytes()));
    m.insert("checksum".into(), sum.into());
    serde_json_canonicalizer::to_string(&serde_json::Value::Object(m))
        .unwrap()
        .into_bytes()
}

/// TPM ruling 10 on 7c2b1 (N21, D152): a record whose format has a newer MINOR version is refused as
/// too new, never read with its unknown members ignored, because records drive deletions and a
/// misread must never act. (Backup data keeps FR-039's newer-minor tolerance; this is the record
/// only.) A newer major is refused the same way, and the start changes nothing.
#[test]
fn a_record_with_a_newer_minor_is_refused_too_new() {
    let good = restore_kit::record(3, Phase::Swapping, THIS);
    let cases = [
        ("newer minor", as_version(&good, "1.1", &[])),
        (
            "newer minor, unknown member",
            as_version(&good, "1.1", &[("future_member", "synthetic")]),
        ),
        ("newer major", as_version(&good, "2.0", &[])),
    ];
    for (case, bytes) in cases {
        let fs = with_old_store();
        fs.put(&file_name(3), &bytes);
        assert_eq!(highest(&fs), RecordRead::TooNew, "{case}");
        let before = fs.tree();
        let keys = IdKeys::with(Some(THIS));
        assert_eq!(
            at_start(&fs, dir(), &keys),
            Err(Error::RestoreTooNew),
            "{case}"
        );
        assert_eq!(fs.tree(), before, "{case}");
        assert_eq!(keys.calls(), ["computer_id"], "{case}");
    }
    // This version's own record still reads.
    let fs = with_old_store();
    fs.put(&file_name(3), &as_version(&good, "1.0", &[]));
    assert_eq!(highest(&fs), RecordRead::Valid(good));
}

/// R5: a `*.tmp` file is never read as a record, whatever it holds.
#[test]
fn a_tmp_file_is_never_a_record() {
    let four = restore_kit::record(4, Phase::Staged, THIS);
    let mut five = four.clone();
    five.generation = 5;
    let fs = with_old_store();
    fs.put(&file_name(4), &record::encode(&four).unwrap());
    fs.put("store.restore.5.tmp", &record::encode(&five).unwrap());
    fs.put("store.restore.6.tmp", b"torn");
    assert_eq!(highest(&fs), RecordRead::Valid(four));
    let only = with_old_store();
    only.put("store.restore.5.tmp", &record::encode(&five).unwrap());
    assert_eq!(highest(&only), RecordRead::None);
}

/// R5: generation numbers are parsed as integers: 10 is above 9.
#[test]
fn generations_parse_as_integers() {
    let nine = restore_kit::record(9, Phase::Prepared, THIS);
    let mut ten = nine.clone();
    ten.generation = 10;
    ten.phase = Phase::Staged;
    ten.staged_files = Some(restore_kit::new_hashes());
    let fs = with_old_store();
    fs.put(&file_name(9), &record::encode(&nine).unwrap());
    fs.put(&file_name(10), &record::encode(&ten).unwrap());
    assert_eq!(generation_of(&highest(&fs)), Some(10));
    let mut big = nine.clone();
    big.generation = 100;
    fs.put(&file_name(100), &record::encode(&big).unwrap());
    assert_eq!(generation_of(&highest(&fs)), Some(100));
}

/// R5, D1: a name in the record's namespace that is no generation number this Meep writes (a
/// leading zero, a number past u64, letters) cannot be placed below or above the others, so it
/// is unreadable, never ignored.
#[test]
fn a_name_that_is_no_generation_number_is_unreadable() {
    let one = restore_kit::record(1, Phase::Prepared, THIS);
    for name in [
        "store.restore.01",
        "store.restore.18446744073709551616",
        "store.restore.x",
        "store.restore.",
        "store.restore.-1",
    ] {
        let fs = with_old_store();
        fs.put(&file_name(1), &record::encode(&one).unwrap());
        fs.put(name, &record::encode(&one).unwrap());
        assert_eq!(highest(&fs), RecordRead::Unreadable, "{name}");
    }
}

/// D2, M10: a start that refuses deletes no generation, and touches nothing in the folder or the
/// keychain but the computer-id read.
#[test]
fn a_refusing_start_deletes_no_generation() {
    let one = restore_kit::record(1, Phase::Swapping, THIS);
    let mut two = one.clone();
    two.generation = 2;
    let mut lost = two.clone();
    lost.old_files = Hashes {
        db: [0xAB; 32],
        keys: [0xCD; 32],
        log: None,
    };
    let cases: Vec<(
        &str,
        RestoreRecord,
        Option<meep_storage::keychain::ComputerId>,
        Error,
    )> = vec![
        (
            "another computer",
            two.clone(),
            Some(OTHER),
            Error::RestoreOtherComputer,
        ),
        (
            "old files not proven",
            lost,
            Some(THIS),
            Error::RestoreInconsistent,
        ),
    ];
    for (case, top, id, refusal) in cases {
        let fs = with_old_store();
        fs.put(&file_name(1), &record::encode(&one).unwrap());
        fs.put(&file_name(2), &record::encode(&top).unwrap());
        fs.put("store.restore.2.tmp", b"leftover");
        let before = fs.tree();
        let keys = IdKeys::with(id);
        assert_eq!(at_start(&fs, dir(), &keys), Err(refusal), "{case}");
        assert_eq!(fs.tree(), before, "{case}");
        assert_eq!(keys.calls(), ["computer_id"], "{case}");
    }
}

/// V1 amended by D2: after an acting route, every generation below the chosen one is removed by
/// its exact name, and every temporary record file at or below it, and the folder is flushed, before
/// anything else. Nothing else is touched. (7c2b3: the route then acts, so the start rolls the restore
/// back, its own record included; changed on purpose from 7c2b1's stand-in refusal.)
#[test]
fn stale_generations_are_all_swept_after_an_acting_route() {
    let fs = with_old_store();
    for generation in 1..=3 {
        let mut r = restore_kit::record(generation, Phase::Swapping, THIS);
        r.old_files = restore_kit::old_hashes();
        fs.put(&file_name(generation), &record::encode(&r).unwrap());
    }
    fs.put("store.restore.2.tmp", b"leftover");
    fs.put("store.restore.3.tmp", b"leftover");
    fs.put("store.restore.4.tmp", b"leftover");
    fs.put("store.db.bak", b"decoy");
    let keys = IdKeys::with(Some(THIS));
    fs.clear_log();
    assert_eq!(
        at_start(&fs, dir(), &keys),
        Ok(Proceed::RolledBack {
            beside_record: false
        })
    );
    // The newest record's name is flushed before any older record goes, and the removals after.
    let flush = || std::iter::once(Op::FlushDir(String::new()));
    let removed = [
        "store.restore.1",
        "store.restore.2",
        "store.restore.2.tmp",
        "store.restore.3.tmp",
    ]
    .iter()
    .map(|n| Op::Remove((*n).to_string()));
    let swept: Vec<Op> = flush().chain(removed).chain(flush()).collect();
    assert_eq!(fs.log()[..swept.len()], swept[..]);
    assert_eq!(
        fs.list(dir()).unwrap(),
        ["store.db", "store.db.bak", "store.keys"]
    );
    assert_eq!(fs.read(&dir().join("store.db.bak")).unwrap(), b"decoy");
    assert_eq!(keys.calls(), ["computer_id", "delete"]);
}

/// V2: a new generation must be the highest, or it would never be read. A write at or below a
/// generation already there, or beside a name in the record's namespace that is no generation
/// number, is refused and writes nothing.
#[test]
fn a_write_that_would_not_be_the_highest_generation_is_refused() {
    let five = restore_kit::record(5, Phase::Prepared, THIS);
    for (generation, extra) in [(5, None), (4, None), (6, Some("store.restore.01"))] {
        let fs = with_old_store();
        fs.put(&file_name(5), &record::encode(&five).unwrap());
        if let Some(name) = extra {
            fs.put(name, b"unplaceable");
        }
        let before = fs.tree();
        let mut next = five.clone();
        next.generation = generation;
        assert_eq!(
            record::write_next(&fs, dir(), &next),
            Err(Error::RestoreInconsistent),
            "{generation}"
        );
        assert_eq!(fs.tree(), before, "{generation}");
    }
}

/// Rev 5 section 1: a record keeps every field exactly, through its write and its read, in every
/// phase. D197 (breaks RC11, RC12: the log's hash, or `verified`, not written): with and without the
/// hash of a damaged store's log, and for a copy that verified and one that did not.
#[test]
fn a_record_round_trips_every_field() {
    for (i, phase) in [
        Phase::Prepared,
        Phase::Staged,
        Phase::Swapping,
        Phase::Committed,
        Phase::RollingBack,
        Phase::Done,
    ]
    .into_iter()
    .enumerate()
    {
        let fs = model();
        let mut r = restore_kit::record(u64::MAX - 10 + i as u64, phase, OTHER);
        r.adopted_by_recovery_key = true;
        let damaged = i % 2 == 1;
        r.old_files.log = damaged.then_some([0x10; 32]);
        r.keychain_pending = vec![StoreId::new(), StoreId::new()];
        r.safety = Some(SafetyCopy {
            folder: "safety/20261208T235959Z".to_string(),
            old_store_id: r.old_store_id,
            hashes: r.old_files,
            verified: !damaged,
        });
        record::write_next(&fs, dir(), &r).unwrap();
        assert_eq!(highest(&fs), RecordRead::Valid(r), "{phase:?}");
    }
}

/// N7, D197 (break RC13: a staged store's log hash accepted): a staged store is closed with no log, so a
/// record that names one is not one Meep wrote, and is unreadable rather than half-understood.
#[test]
fn a_record_whose_staged_store_names_a_log_is_unreadable() {
    let fs = model();
    let mut r = restore_kit::record(1, Phase::Staged, THIS);
    r.staged_files = Some(Hashes {
        log: Some([0x10; 32]),
        ..restore_kit::new_hashes()
    });
    fs.put(&file_name(1), &record::encode(&r).unwrap());
    assert_eq!(highest(&fs), RecordRead::Unreadable);
}
