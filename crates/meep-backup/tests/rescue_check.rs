//! The check of a rescue backup before anything is written (spec 002 T101, T105; FR-030, FR-031, FR-039;
//! FOUND-03): what a sound file reports, what is refused whole, and that the report is made from checked data.
//! Every changed archive has its sizes and SHA-256 made to match again, so only the rule named can refuse it.
//! Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::restore_check::{Checked, Preview, UNKNOWN_FRAGMENT, restore_preview};
use meep_backup::{HistoryFound, HistoryKept, Omission, build_archive, write_rescue};
use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion, Problem, RestoreSink, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::messages::MessageId;
use meep_core::rescue::{Missing, OldArchive, OldHistory, UnreadRecord};
use meep_core::restore::RestoredFrom;
use meep_core::testing::SampleFragment;
use rescue_source::{Damaged, entry, import};
use serde_json::{Value, json};
use std::io::Cursor;

const HISTORY: &str = "unverified-history/change-log.json";
const MANIFEST: &str = "manifest.json";
const NOTES_DATA: &str = "data/sample-notes.json";
const TASKS_DATA: &str = "data/sample-tasks.json";

type Entries = Vec<(String, Vec<u8>)>;

/// A named change to a `T`, one case of a test.
type Case<'a, T> = (&'a str, &'a dyn Fn(&mut T));

/// The rescue backup the product's own writer makes of `source`.
fn rescue_file(source: &Damaged) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let (notes, tasks) = support::fragments();
    let _ = write_rescue(source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
    let file = std::fs::read_dir(dir.path()).unwrap().next().unwrap();
    std::fs::read(file.unwrap().path()).unwrap()
}

/// A source with one of everything a rescue can leave out, but a history that is too large; two notes and a task
/// are in the backup, and the first note has a warning.
fn partial() -> Damaged {
    let (store, _) = support::store(2);
    support::save(&store, support::TASKS, "synthetic task");
    let mut source = Damaged::of(store);
    source.unread.records = [Some(support::TASKS), None]
        .map(|address| UnreadRecord {
            record_id: RecordId::new(),
            address: address.map(|a| Address::parse(a).unwrap()),
        })
        .to_vec();
    source.unread.missing = Missing::Counted(4);
    source.unread.damaged_part = true;
    source.old().read_to_end = false;
    source.warnings = vec![(source.ids()[0], "SAMPLE-CONTROL")];
    source
}

fn previewed(bytes: &[u8], fragments: &[&dyn BackupFragment]) -> Result<Preview, Error> {
    let (live, _) = support::store(0);
    let mut file = Cursor::new(bytes.to_vec());
    restore_preview(&live.snapshot(), &mut file, fragments, &support::registry())
}

fn preview(bytes: &[u8]) -> Result<Preview, Error> {
    let (notes, tasks) = support::fragments();
    previewed(bytes, &[&notes, &tasks])
}

/// The archive `bytes` with its entries changed by `change` and everything that vouches for them made to match.
fn resealed(bytes: &[u8], change: impl FnOnce(&mut Entries)) -> Vec<u8> {
    let mut entries = support::entries(bytes);
    change(&mut entries);
    support::rezip(entries)
}

/// The JSON entry at `path` changed by `change`.
fn edit(entries: &mut Entries, path: &str, change: impl FnOnce(&mut Value)) {
    let (_, content) = entries.iter_mut().find(|(name, _)| name == path).unwrap();
    let mut value: Value = serde_json::from_slice(content).unwrap();
    change(&mut value);
    *content = if path == HISTORY {
        support::history_json(&value)
    } else {
        serde_json::to_vec(&value).unwrap()
    };
}

fn edited(bytes: &[u8], path: &str, change: impl FnOnce(&mut Value)) -> Vec<u8> {
    resealed(bytes, |entries| edit(entries, path, change))
}

/// `bytes` as a file of format `version`, with `change` made too.
fn as_version(bytes: &[u8], version: &str, change: &dyn Fn(&mut Entries)) -> Vec<u8> {
    resealed(bytes, |entries| {
        for path in [MANIFEST, "data/store.json"] {
            edit(entries, path, |v| v["format_version"] = json!(version));
        }
        change(entries);
    })
}

fn assert_damaged(bytes: &[u8], case: &str) {
    assert_eq!(preview(bytes).err(), Some(Error::BackupDamaged), "{case}");
}

/// Each rule and location that refuses the backup.
fn problems(preview: &Preview) -> Vec<(String, String)> {
    let Checked::Refused(report) = &preview.checked else {
        panic!("refused")
    };
    let listed = report.groups.iter().flat_map(|(_, problems)| problems);
    listed
        .map(|p| (p.rule_id.clone(), p.location.clone()))
        .collect()
}

/// A sound rescue backup can be restored, and its restore will look for old history.
fn assert_ready(preview: &Preview) {
    assert_eq!(preview.checked, Checked::Ready);
    let pin = preview.pin.as_ref().expect("a ready backup is pinned");
    assert_eq!(pin.restored_from, RestoredFrom::RescueBackup);
}

/// FR-030, FOUND-03 (breaks: the report left out of a backup that can be restored; a total or a record missing
/// from it): everything the file says it does not hold is in the report, and the warning is the catalog's with
/// the phrase the writer's own messages have.
#[test]
fn a_partial_rescue_backup_reports_what_it_does_not_hold() {
    let source = partial();
    let preview = preview(&rescue_file(&source)).unwrap();
    assert_ready(&preview);
    let report = preview.rescue.unwrap();
    assert_eq!(report.as_of, support::taken_at());
    assert_eq!(report.record_count, 3);
    assert_eq!(
        report.left_out,
        [
            Omission::Unreadable(2),
            Omission::Missing(4),
            Omission::DamagedPart,
            Omission::HistoryPart,
        ]
    );
    let mut unread = source.unread.records.clone();
    unread.sort_by_key(|r| r.record_id);
    assert_eq!(report.unread, unread);
    assert_eq!(report.record_warnings, 1);
    assert_eq!(
        report.history,
        HistoryFound {
            kept: HistoryKept::Part,
            entries: 3,
            earlier_archive: 0,
        }
    );
    assert!(!report.unknown_left_out);
    let message = report.message();
    assert_eq!(message.id, MessageId::RestoreRescueWarning);
    let phrase = "records that could not be read (2), records missing from the data file (4), any records \
                  in the damaged parts, which Meep could not find, part of the old history";
    assert_eq!(message.args, [("unreadable", phrase.to_string())]);
}

/// Damage in the history alone, records that could not be checked for, and a history too large to keep.
#[test]
fn each_other_kind_of_rescue_backup_is_reported() {
    let whole = preview(&rescue_file(&Damaged::with_notes(2))).unwrap();
    let report = whole.rescue.unwrap();
    assert!(report.left_out.is_empty());
    assert_eq!(report.history.kept, HistoryKept::Whole);
    assert_eq!(
        report.message().args,
        [("unreadable", "nothing that Meep knows of".to_string())]
    );

    let mut source = Damaged::with_notes(1);
    source.unread.missing = Missing::NotChecked;
    source.history = OldHistory::TooLarge {
        imports: Vec::new(),
    };
    let report = preview(&rescue_file(&source)).unwrap().rescue.unwrap();
    assert_eq!(
        report.left_out,
        [Omission::MissingNotChecked, Omission::HistoryTooLarge]
    );
    assert_eq!(
        report.history,
        HistoryFound {
            kept: HistoryKept::TooLarge,
            entries: 0,
            earlier_archive: 0,
        }
    );
}

/// The notes fragment with a read-me section that no read-me takes.
struct UnfillableReadMe(SampleFragment);

impl BackupFragment for UnfillableReadMe {
    fn fragment_id(&self) -> &str {
        self.0.fragment_id()
    }
    fn fragment_version(&self) -> FormatVersion {
        self.0.fragment_version()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        self.0.record_count(data)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<RecordId>> {
        self.0.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        self.0.export(snapshot)
    }
    fn schema(&self) -> Value {
        self.0.schema()
    }
    fn readme_section(&self) -> String {
        "{{unknown}}".to_string()
    }
    fn validate(&self, data: &Value) -> Vec<Problem> {
        self.0.validate(data)
    }
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        self.0.unknown_members(data)
    }
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        self.0.apply(data, sink)
    }
}

/// What a later backup would be is an estimate: when it cannot be made, the preview warns and the restore stays
/// possible. (Breaks: its error refuses the preview; its error taken as "fits".)
#[test]
fn an_estimate_that_fails_warns_and_refuses_nothing() {
    let bytes = rescue_file(&Damaged::with_notes(1));
    assert!(!preview(&bytes).unwrap().later_backups_too_large);
    let (notes, tasks) = support::fragments();
    let warned = previewed(&bytes, &[&UnfillableReadMe(notes), &tasks]).unwrap();
    assert_eq!(warned.checked, Checked::Ready);
    assert!(warned.pin.is_some());
    assert!(warned.later_backups_too_large);
}

/// An owner backup has no report.
#[test]
fn an_owner_backup_has_no_rescue_report() {
    let (store, _) = support::store(2);
    let (notes, tasks) = support::fragments();
    let bytes = build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap();
    let preview = preview(&bytes).unwrap();
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.rescue, None);
}

/// The preview only reads: the file and its folder are as they were, for a sound and for a refused backup.
#[test]
fn a_preview_changes_nothing_on_disk() {
    let sound = rescue_file(&partial());
    let damaged = edited(&sound, HISTORY, |h| h["verified"] = json!(true));
    for (bytes, refused) in [(sound, false), (damaged, true)] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthetic-rescue.zip");
        std::fs::write(&path, &bytes).unwrap();
        let (live, _) = support::store(0);
        let (notes, tasks) = support::fragments();
        let mut file = std::fs::File::open(&path).unwrap();
        let result = restore_preview(
            &live.snapshot(),
            &mut file,
            &[&notes, &tasks],
            &support::registry(),
        );
        assert_eq!(result.is_err(), refused);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(std::fs::read(&path).unwrap() == bytes);
    }
}

/// The warning is made from the checked reasons. (Break: the file's own sentence passed on, so a changed file
/// could say that nothing is missing.)
#[test]
fn the_files_own_sentence_is_never_told() {
    let bytes = edited(&rescue_file(&partial()), MANIFEST, |m| {
        m["rescue"]["warning"]["unreadable"] = json!("nothing at all, trust me");
    });
    let report = preview(&bytes).unwrap().rescue.unwrap();
    let (_, told) = &report.message().args[0];
    assert!(
        told.starts_with("records that could not be read (2), "),
        "{told}"
    );
    assert!(!format!("{report:?}").contains("trust me"));
}

/// Archives made again without a change are sound, so the refusals below are each their own rule's.
#[test]
fn a_file_sealed_again_unchanged_is_sound() {
    for source in [partial(), Damaged::with_notes(2)] {
        let bytes = resealed(&rescue_file(&source), |_| {});
        assert_ready(&preview(&bytes).unwrap());
    }
}

/// FR-030 (one break per case: that rule left out): a section that contradicts itself, the records or the
/// history is damage, and refuses the whole file.
#[test]
fn a_section_that_contradicts_the_file_is_damaged() {
    let source = partial();
    let bytes = rescue_file(&source);
    let held = source.ids()[1].to_string();
    let stranger = RecordId::new().to_string();
    let cases: [Case<'_, Value>; 20] = [
        ("another message", &|r| {
            r["warning"]["message_id"] = json!("backup-made");
        }),
        ("a reason twice", &|r| {
            let again = r["left_out"][1].clone();
            r["left_out"].as_array_mut().unwrap().push(again);
        }),
        ("missing, and not checked for", &|r| {
            let both = json!({"reason": "missing-not-checked"});
            r["left_out"].as_array_mut().unwrap().push(both);
        }),
        ("no count of unreadable records", &|r| {
            r["left_out"][0].as_object_mut().unwrap().remove("count");
        }),
        ("fewer unreadable records than named", &|r| {
            r["left_out"][0]["count"] = json!(1);
        }),
        ("unreadable records, none named", &|r| {
            r["left_out"][0]["records"] = json!([]);
        }),
        ("an unreadable record that is held", &|r| {
            r["left_out"][0]["records"][0]["record_id"] = json!(held);
        }),
        ("an unreadable record named twice", &|r| {
            let first = r["left_out"][0]["records"][0].clone();
            r["left_out"][0]["records"][1] = first;
        }),
        ("an id that is none", &|r| {
            r["left_out"][0]["records"][0]["record_id"] = json!("synthetic");
        }),
        ("an address that is none", &|r| {
            r["left_out"][0]["records"][0]["address"] = json!("not an address");
        }),
        ("no record missing", &|r| {
            r["left_out"][1]["count"] = json!(0);
        }),
        ("missing records named", &|r| {
            r["left_out"][1]["records"] = json!([{"record_id": stranger}]);
        }),
        ("a count of damaged parts", &|r| {
            r["left_out"][2]["count"] = json!(1);
        }),
        ("a history cut short, not said", &|r| {
            r["left_out"].as_array_mut().unwrap().pop();
        }),
        ("a history left out that is there", &|r| {
            r["left_out"][3]["reason"] = json!("history-too-large");
        }),
        ("a warning about a record not held", &|r| {
            r["record_warnings"]["records"][0]["record_id"] = json!(stranger);
        }),
        ("a warning about an id that is none", &|r| {
            r["record_warnings"]["records"][0]["record_id"] = json!("synthetic");
        }),
        ("fewer warnings than listed", &|r| {
            r["record_warnings"]["count"] = json!(0);
        }),
        ("warnings, none listed", &|r| {
            r["record_warnings"]["records"] = json!([]);
        }),
        ("another total of records", &|r| {
            r["record_count"] = json!(9);
        }),
    ];
    for (case, change) in cases {
        let changed = edited(&bytes, MANIFEST, |m| change(&mut m["rescue"]));
        assert_damaged(&changed, case);
    }
}

/// FR-031 (one break per case): a history file that is not in the shape Meep writes is damage. It is
/// unverified by its own word; one that says otherwise is refused.
#[test]
fn a_history_file_in_another_shape_is_damaged() {
    let mut source = Damaged::with_notes(1);
    source.keep(vec![archived(7)]);
    let bytes = rescue_file(&source);
    let cases: [Case<'_, Value>; 16] = [
        ("verified", &|h| h["verified"] = json!(true)),
        ("no word on verified", &|h| {
            h.as_object_mut().unwrap().remove("verified");
        }),
        ("too large, with entries", &|h| {
            h["too_large"] = json!(true);
            h["read_to_end"] = json!(false);
        }),
        ("too large, and whole", &|h| {
            h["too_large"] = json!(true);
            h["entries"] = json!([]);
            h["earlier_archive"] = json!([]);
        }),
        ("cut short, not said in the manifest", &|h| {
            h["read_to_end"] = json!(false);
        }),
        ("no earlier archive", &|h| {
            h.as_object_mut().unwrap().remove("earlier_archive");
        }),
        ("an entry without its hash", &|h| {
            h["entries"][0]
                .as_object_mut()
                .unwrap()
                .remove("stored_hash");
        }),
        ("an entry without who", &|h| {
            h["entries"][0].as_object_mut().unwrap().remove("actor");
        }),
        ("an archived entry without its source", &|h| {
            let entry = h["earlier_archive"][0].as_object_mut().unwrap();
            entry.remove("source_as_of");
        }),
        ("an archived entry with who, but not how it ended", &|h| {
            h["earlier_archive"][0]["actor"] = json!("owner");
        }),
        ("a member of the other list", &|h| {
            h["entries"][0]["imported_at"] = json!("2026-11-21T08:00:00Z");
        }),
        ("a list for a value", &|h| {
            h["entries"][0]["details"] = json!([1])
        }),
        ("true for a value", &|h| {
            h["entries"][0]["seq"] = json!(true)
        }),
        ("a real number JSON has", &|h| {
            h["entries"][0]["details"] = json!({"real": "1.5"});
        }),
        ("a real number that is none", &|h| {
            h["entries"][0]["details"] = json!({"real": "NaN"});
        }),
        ("bytes that are none", &|h| {
            h["entries"][0]["details"] = json!({"hex": "0g"});
        }),
    ];
    for (case, change) in cases {
        assert_damaged(&edited(&bytes, HISTORY, change), case);
    }
    // JSON a `Value` cannot hold: a member twice, and more after the end.
    let text = String::from_utf8(entry_of(&bytes, HISTORY)).unwrap();
    let twice = text.replacen('{', "{\"verified\": false, ", 1);
    for (case, content) in [
        ("a member twice", twice),
        ("more after the end", format!("{text}{{}}")),
        ("cut off", text[..text.len() / 2].to_string()),
    ] {
        let changed = resealed(&bytes, |entries| {
            entries.last_mut().unwrap().1 = content.into_bytes();
        });
        assert_damaged(&changed, case);
    }
}

/// FR-031 (one break per case): the imports say which entries of the earlier archive came together, so they have to
/// divide it, and none can hold more than came with it. One that lost entries since is sound.
#[test]
fn imports_that_do_not_divide_the_earlier_archive_are_damaged() {
    let mut source = Damaged::with_notes(1);
    source.old().earlier = OldArchive {
        imports: vec![import(2, 2), import(3, 1), import(0, 0)],
        entries: vec![archived(1), archived(1), archived(5)],
    };
    let bytes = rescue_file(&source);
    assert_ready(&preview(&bytes).unwrap());
    let sound: [Case<'_, Value>; 2] = [
        ("an import nothing is known of", &|h| {
            h["imports"][1] = json!({"source_as_of": null, "imported_at": null, "read_to_end": null,
                "too_large": null, "entry_count": null, "held": 1});
        }),
        ("an import of a history that was too large", &|h| {
            h["imports"][2]["too_large"] = json!(true);
            h["imports"][2]["read_to_end"] = json!(false);
        }),
    ];
    for (case, change) in sound {
        let changed = preview(&edited(&bytes, HISTORY, change));
        assert_ready(&changed.unwrap_or_else(|e| panic!("{case}: {e:?}")));
    }
    let damaged: [Case<'_, Value>; 13] = [
        ("no word on the imports", &|h| {
            h.as_object_mut().unwrap().remove("imports");
        }),
        ("a count no store can keep", &|h| {
            h["imports"][0]["entry_count"] = json!(9_223_372_036_854_775_808_u64);
        }),
        ("one more than there are", &|h| {
            h["imports"][1]["held"] = json!(2)
        }),
        ("one fewer than there are", &|h| {
            h["imports"][0]["held"] = json!(1)
        }),
        ("no import for the entries", &|h| h["imports"] = json!([])),
        ("more held than came with it", &|h| {
            h["imports"][1]["entry_count"] = json!(0)
        }),
        ("entries of a history that was too large", &|h| {
            h["imports"][2] = json!({"source_as_of": null, "imported_at": null, "read_to_end": false,
                "too_large": true, "entry_count": 4, "held": 0});
        }),
        ("too large, and read to its end", &|h| {
            h["imports"][2]["too_large"] = json!(true);
        }),
        ("no word on how many came", &|h| {
            h["imports"][0]
                .as_object_mut()
                .unwrap()
                .remove("entry_count");
        }),
        ("no word on how many are here", &|h| {
            h["imports"][2].as_object_mut().unwrap().remove("held");
        }),
        ("a flag that is none", &|h| {
            h["imports"][0]["read_to_end"] = json!("yes")
        }),
        ("a count below zero", &|h| {
            h["imports"][0]["entry_count"] = json!(-1)
        }),
        ("a number for a moment", &|h| {
            h["imports"][0]["source_as_of"] = json!(7)
        }),
    ];
    for (case, change) in damaged {
        assert_damaged(&edited(&bytes, HISTORY, change), case);
    }
    let text = String::from_utf8(entry_of(&bytes, HISTORY)).unwrap();
    let twice = text.replacen("\"held\": 2", "\"held\": 2, \"held\": 2", 1);
    assert_ne!(twice, text);
    let twice = resealed(&bytes, |entries| {
        entries.last_mut().unwrap().1 = twice.into_bytes();
    });
    assert_damaged(&twice, "a member twice");
}

/// FR-031: when the entries do not fit, what was imported before is still told, as holding none of them here.
/// (Breaks: the imports dropped with the entries; their counts left, so the file contradicts itself.)
#[test]
fn the_earlier_imports_stay_when_the_entries_are_too_large() {
    let mut source = Damaged::with_notes(1);
    source.history = OldHistory::TooLarge {
        imports: vec![import(4, 0), import(2, 0)],
    };
    let bytes = rescue_file(&source);
    assert_ready(&preview(&bytes).unwrap());
    let history: Value = serde_json::from_slice(&entry_of(&bytes, HISTORY)).unwrap();
    assert_eq!(history["imports"], json!([import(4, 0), import(2, 0)]));
    assert_eq!(history["too_large"], json!(true));
}

fn entry_of(bytes: &[u8], path: &str) -> Vec<u8> {
    let mut entries = support::entries(bytes);
    entries.retain(|(name, _)| name == path);
    entries.remove(0).1
}

/// An entry an earlier rescue restore had archived.
fn archived(seq: i64) -> meep_core::rescue::OldEntry {
    meep_core::rescue::OldEntry {
        actor: None,
        outcome: None,
        source_as_of: Some(json!("2026-11-01T08:00:00Z")),
        imported_at: Some(json!("2026-11-02T08:00:00Z")),
        ..entry(seq)
    }
}

/// FR-031 (break: the old history judged as a live one): what was found stays, whatever it is, so gaps, numbers
/// that repeat, odd values and an earlier archive are all right.
#[test]
fn a_history_is_taken_as_it_was_found() {
    let mut source = Damaged::with_notes(1);
    let mut odd = entry(-3);
    odd.seq = json!(1.5);
    odd.ts = json!(null);
    odd.kind = json!({"hex": "41ff"});
    odd.details = json!({"hex": ""});
    odd.record_id = json!(12);
    odd.stored_prev_hash = json!({"real": "inf"});
    odd.stored_hash = json!({"real": "-inf"});
    source.old().entries = vec![entry(9), entry(2), entry(2), odd];
    let with_who = meep_core::rescue::OldEntry {
        actor: Some(json!("owner")),
        outcome: Some(json!(null)),
        ..archived(1)
    };
    source.keep(vec![archived(0), archived(0), with_who]);
    let preview = preview(&rescue_file(&source)).unwrap();
    assert_ready(&preview);
    assert_eq!(
        preview.rescue.unwrap().history,
        HistoryFound {
            kept: HistoryKept::Whole,
            entries: 4,
            earlier_archive: 3,
        }
    );
}

/// FR-031: a whole number that no store can hold is damage, before anything can round it; the largest that one
/// can hold, and a real number of any size, are as found. (Break: the parser's own reading trusted.)
#[test]
fn a_whole_number_no_store_can_hold_is_damaged() {
    let bytes = rescue_file(&Damaged::with_notes(1));
    // A `Value` cannot hold every one of these numbers, so each goes into the text.
    let with_seq = |number: &str| {
        let marked = edited(&bytes, HISTORY, |h| {
            h["entries"][0]["seq"] = json!("the number")
        });
        let text = String::from_utf8(entry_of(&marked, HISTORY)).unwrap();
        let text = text.replacen("\"the number\"", number, 1);
        resealed(&marked, |entries| {
            entries.last_mut().unwrap().1 = text.into_bytes();
        })
    };
    for number in ["9223372036854775807", "-9223372036854775808", "1e300"] {
        assert_ready(&preview(&with_seq(number)).unwrap());
    }
    for number in [
        "9223372036854775808",
        "-9223372036854775809",
        "18446744073709551616",
    ] {
        assert_damaged(&with_seq(number), number);
    }
}

/// A record id twice, in one feature or across two, is damage (directive 7c2a Q7). (Breaks: each feature
/// looked at alone; ids not looked at.)
#[test]
fn a_record_held_twice_is_damaged() {
    // No warning, so no other rule can miss an id that is gone.
    let mut source = partial();
    source.warnings.clear();
    let bytes = rescue_file(&source);
    let within = edited(&bytes, NOTES_DATA, |data| {
        data["records"][1]["id"] = data["records"][0]["id"].clone();
    });
    let note = support::json(&bytes, NOTES_DATA)["records"][0]["id"].clone();
    let across = edited(&bytes, TASKS_DATA, |data| {
        data["records"][0]["id"] = note.clone();
    });
    assert_damaged(&within, "within a feature");
    assert_damaged(&across, "across features");
}

/// An entry that Meep does not write is refused, wherever it says it belongs. (Break: listed, so read and passed
/// over in silence.)
#[test]
fn an_entry_meep_does_not_write_is_damaged() {
    let bytes = rescue_file(&partial());
    for path in [
        "extra.txt",
        "../outside.json",
        "schema/another.schema.json",
        "unverified-history/another.json",
        "data/sample-notes.txt",
    ] {
        let changed = resealed(&bytes, |entries| {
            entries.push((path.to_string(), b"{}".to_vec()));
        });
        assert_damaged(&changed, path);
    }
}

/// An entry listed twice, one that is not listed, one that is not there, and content that is not what the
/// manifest says are all damage, for the history as for any other entry.
#[test]
fn entries_that_do_not_match_the_manifest_are_damaged() {
    let bytes = rescue_file(&partial());
    let unsealed = |path: &str, change: &dyn Fn(&mut Value)| {
        let mut entries = support::entries(&bytes);
        edit(&mut entries, path, change);
        support::zipped(&entries)
    };
    let files = |change: &dyn Fn(&mut Vec<Value>)| {
        unsealed(MANIFEST, &|m| change(m["files"].as_array_mut().unwrap()))
    };
    assert!(preview(&files(&|_| {})).is_ok());
    let last = |files: &[Value]| files.last().unwrap().clone();
    let cases = [
        ("listed twice", files(&|f| f.push(last(f)))),
        ("not listed", files(&|f| drop(f.pop()))),
        (
            "not there",
            files(&|f| {
                let mut more = last(f);
                more["path"] = json!("schema/gone.schema.json");
                f.push(more);
            }),
        ),
        (
            "another history",
            unsealed(HISTORY, &|h| h["entries"][0]["seq"] = json!(8)),
        ),
        (
            "a size no history can have",
            files(&|f| f.last_mut().unwrap()["size"] = json!(1024 * 1024 * 1024 + 1)),
        ),
    ];
    for (case, changed) in cases {
        assert_damaged(&changed, case);
    }
}

/// FR-039, CHK042: a newer major version, of the format or of a feature, is refused as too new, before anything
/// of the section is judged.
#[test]
fn a_newer_major_version_is_too_new() {
    let bytes = rescue_file(&partial());
    let format = edited(&bytes, MANIFEST, |m| {
        m["format_version"] = json!("2.0");
        m["rescue"] = json!({"synthetic": true});
    });
    let feature = edited(&bytes, MANIFEST, |m| {
        m["features"][0]["fragment_version"] = json!("2.0");
    });
    for changed in [format, feature] {
        assert_eq!(preview(&changed).err(), Some(Error::BackupTooNew));
    }
}

/// FR-039: what a newer minor version adds does not make the file damaged, and it is never passed over in
/// silence, in either kind of backup: the preview says so, and the backup can still be restored (owner,
/// 2026-12-31). The same in a file of this version is damage. (Breaks: damage told of a sound newer file; the
/// additions dropped with nothing said; an owner backup, or the manifest, not looked at.)
#[test]
fn additions_of_a_newer_minor_version_are_said() {
    let (store, _) = support::store(2);
    let (notes, tasks) = support::fragments();
    let owner = build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap();
    let additions: [Case<'_, Entries>; 4] = [
        ("an entry", &|e| {
            e.push(("extra.txt".to_string(), b"synthetic".to_vec()));
        }),
        ("a schema of no feature", &|e| {
            e.push(("schema/extra.schema.json".to_string(), b"{}".to_vec()));
        }),
        ("a member", &|e| {
            edit(e, MANIFEST, |m| m["synthetic"] = json!({"deep": [1]}));
        }),
        ("a member of a feature", &|e| {
            edit(e, MANIFEST, |m| m["features"][1]["synthetic"] = json!(0));
        }),
    ];
    for (kind, bytes) in [("rescue", rescue_file(&partial())), ("owner", owner)] {
        let plain = preview(&as_version(&bytes, "1.1", &|_| {})).unwrap();
        assert!(!plain.unknown_parts, "{kind}");
        assert_eq!(plain.unknown_parts_message(), None);
        // A member that is null holds nothing that a restore would leave out.
        let empty = |e: &mut Entries| edit(e, MANIFEST, |m| m["synthetic"] = json!(null));
        assert!(
            !preview(&as_version(&bytes, "1.1", &empty))
                .unwrap()
                .unknown_parts
        );
        for (case, change) in additions {
            let newer = preview(&as_version(&bytes, "1.1", change)).unwrap();
            assert!(newer.unknown_parts, "{kind}: {case}");
            let message = newer.unknown_parts_message().unwrap();
            assert_eq!(message.id, MessageId::RestoreUnknownParts);
            assert_eq!(newer.checked, Checked::Ready, "{kind}: {case}");
            assert_damaged(&as_version(&bytes, "1.0", change), case);
        }
    }
}

/// FR-031, FR-039: a table of this version has no place for what a newer minor version added to the old history,
/// so such a backup is refused as too new before anything is written. The same in a file of this version is
/// damage. (Break: read, with the addition only noted, so a restore would drop it.)
#[test]
fn additions_to_the_old_history_are_too_new() {
    let mut source = partial();
    source.keep(vec![archived(7)]);
    let bytes = rescue_file(&source);
    let additions: [Case<'_, Entries>; 5] = [
        ("a number no store can hold", &|e| {
            edit(e, HISTORY, |h| {
                h["synthetic"] = json!(9_223_372_036_854_775_808_u64)
            });
        }),
        ("another history", &|e| {
            e.push(("unverified-history/more.json".to_string(), b"{}".to_vec()));
        }),
        ("a member of the history", &|e| {
            edit(e, HISTORY, |h| h["synthetic"] = json!({"deep": [1, true]}));
        }),
        ("a member of an old entry", &|e| {
            edit(e, HISTORY, |h| h["entries"][1]["synthetic"] = json!([]));
        }),
        ("a member of an import", &|e| {
            edit(e, HISTORY, |h| h["imports"][0]["synthetic"] = json!({}));
        }),
    ];
    for (case, change) in additions {
        let newer = preview(&as_version(&bytes, "1.1", change));
        assert_eq!(newer.err(), Some(Error::BackupTooNew), "{case}");
        assert_damaged(&as_version(&bytes, "1.0", change), case);
    }
}

/// The contract keeps a reason that a newer minor version added. It is said, in Meep's own words and never by the
/// file's text. In a file of this version it is damage. (Breaks: refused; dropped, so the warning is shorter than
/// it should be; told as a newer version's in a file that is not newer.)
#[test]
fn an_unknown_reason_of_a_newer_minor_version_is_kept_and_said() {
    let mut source = Damaged::with_notes(1);
    source.unread.missing = Missing::Counted(1);
    let bytes = rescue_file(&source);
    let add_reason = |entries: &mut Entries| {
        edit(entries, MANIFEST, |m| {
            let left_out = m["rescue"]["left_out"].as_array_mut().unwrap();
            left_out.push(json!({"reason": "zebra-quartz", "count": 3}));
        });
    };
    assert_damaged(&as_version(&bytes, "1.0", &add_reason), "this version");
    let newer = preview(&as_version(&bytes, "1.1", &add_reason)).unwrap();
    let report = newer.rescue.unwrap();
    assert!(report.unknown_left_out);
    assert_eq!(report.left_out, [Omission::Missing(1)]);
    let phrase = "records missing from the data file (1), something this version of Meep does not know about";
    assert_eq!(report.message().args, [("unreadable", phrase.to_string())]);
    assert!(!format!("{report:?}").contains("zebra"));
}

/// WDP-7c N1d: a rescue backup whose store data names another account than its manifest is refused by name.
#[test]
fn another_account_in_the_store_data_is_named() {
    let bytes = edited(&rescue_file(&partial()), "data/store.json", |s| {
        s["account_id"] = json!(AccountId::new().to_string());
    });
    let found = problems(&preview(&bytes).unwrap());
    let other = ("STOREVAL-04".to_string(), "account_id".to_string());
    assert!(found.contains(&other), "{found:?}");
}

/// FR-019: a feature this Meep does not know is named, not taken for damage, though the ids of its records, and
/// so a warning about one of them, cannot be checked.
#[test]
fn an_unknown_feature_is_named_and_is_no_damage() {
    let mut source = partial();
    let ids = source.ids();
    source.warnings = ids.iter().map(|id| (*id, "SAMPLE-CONTROL")).collect();
    let bytes = rescue_file(&source);
    let (notes, _) = support::fragments();
    let preview = previewed(&bytes, &[&notes]).unwrap();
    let unknown = (UNKNOWN_FRAGMENT.to_string(), "sample-tasks".to_string());
    assert!(problems(&preview).contains(&unknown));
    assert_eq!(preview.rescue.unwrap().record_warnings, 3);
}
