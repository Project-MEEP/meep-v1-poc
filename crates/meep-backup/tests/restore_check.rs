//! Checking a backup before a restore, writing nothing (spec 002 T094, T143, T159; FR-017, FR-019,
//! FR-039; D91-B, D153; WDP-7c Revision 2, waves 7c1 and 7c2a: N1, N3, R5, R6). Synthetic values
//! only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::build_archive;
use meep_backup::manifest::{Kind, Manifest};
use meep_backup::restore_check::{
    ArchiveSource, Checked, History, LiveStore, PROBLEM_LIMIT, Preview, ProblemReport,
    UNKNOWN_FRAGMENT, check_backup, history, restore_preview, store_is_empty,
};
use meep_backup::restore_import::StreamingImport;
use meep_backup::verify::verify_bytes;
use meep_core::change_log::ChainHash;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{BackupFragment, FormatVersion, LogHead, Problem, RestoreSink, Snapshot};
use meep_core::ids::AccountId;
use meep_core::messages::MessageId;
use meep_core::ports::RecordStore;
use meep_core::restore::{LiveAccount, LiveHead, RestoreImport};
use meep_core::testing::{FakeOldHistory, FakeRestoreSink, FakeStore, SampleFragment};
use serde_json::{Value, json};
use std::cell::Cell;
use std::io::{Cursor, Read, Seek, SeekFrom};

/// The notes fragment, with `validate` returning `n` synthetic problems.
struct Strict {
    inner: SampleFragment,
    n: usize,
}

impl BackupFragment for Strict {
    fn fragment_id(&self) -> &str {
        self.inner.fragment_id()
    }
    fn fragment_version(&self) -> FormatVersion {
        self.inner.fragment_version()
    }
    fn addresses(&self) -> Vec<meep_core::address::Address> {
        self.inner.addresses()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        self.inner.record_count(data)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<meep_core::ids::RecordId>> {
        self.inner.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        self.inner.export(snapshot)
    }
    fn schema(&self) -> Value {
        self.inner.schema()
    }
    fn readme_section(&self) -> String {
        self.inner.readme_section()
    }
    fn validate(&self, _data: &Value) -> Vec<Problem> {
        (0..self.n)
            .map(|i| Problem {
                rule_id: "SAMPLE-09".to_string(),
                location: format!("records[{i}]"),
            })
            .collect()
    }
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        self.inner.unknown_members(data)
    }
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        self.inner.apply(data, sink)
    }
}

/// A sample fragment that counts how often the archive check reads its data (`record_count`) and
/// checks it (`validate`), so a test can see how many times one preview checked the archive (R6).
struct Counted {
    inner: SampleFragment,
    counted: Cell<u32>,
    validated: Cell<u32>,
}

impl BackupFragment for Counted {
    fn fragment_id(&self) -> &str {
        self.inner.fragment_id()
    }
    fn fragment_version(&self) -> FormatVersion {
        self.inner.fragment_version()
    }
    fn addresses(&self) -> Vec<meep_core::address::Address> {
        self.inner.addresses()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        self.counted.set(self.counted.get() + 1);
        self.inner.record_count(data)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<meep_core::ids::RecordId>> {
        self.inner.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        self.inner.export(snapshot)
    }
    fn schema(&self) -> Value {
        self.inner.schema()
    }
    fn readme_section(&self) -> String {
        self.inner.readme_section()
    }
    fn validate(&self, data: &Value) -> Vec<Problem> {
        self.validated.set(self.validated.get() + 1);
        self.inner.validate(data)
    }
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        self.inner.unknown_members(data)
    }
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        self.inner.apply(data, sink)
    }
}

/// A stand-in snapshot (WDP-7c N2): a fake snapshot whose log head is replaced by `head`, created
/// directly in the test for a state that neither the fake nor the real store can reach.
struct WithHead<'a> {
    inner: &'a dyn Snapshot,
    head: Option<LogHead>,
}

impl Snapshot for WithHead<'_> {
    fn as_of(&self) -> time::OffsetDateTime {
        self.inner.as_of()
    }
    fn list(&self, address_prefix: Option<&str>) -> Vec<meep_core::ports::Envelope> {
        self.inner.list(address_prefix)
    }
    fn read(&self, id: meep_core::ids::RecordId) -> Result<meep_core::ports::Record, Error> {
        self.inner.read(id)
    }
    fn account_id(&self) -> meep_core::ids::AccountId {
        self.inner.account_id()
    }
    fn log_head(&self) -> Option<LogHead> {
        self.head
    }
    fn log_hash_at(&self, seq: u64) -> Result<Option<ChainHash>, Error> {
        self.inner.log_hash_at(seq)
    }
    fn left_out(&self) -> u64 {
        self.inner.left_out()
    }
    fn opened_read_only_for_damage(&self) -> bool {
        self.inner.opened_read_only_for_damage()
    }
    fn key_destroyed(&self) -> &[meep_core::ids::RecordId] {
        self.inner.key_destroyed()
    }
    fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
        self.inner.old_archive(limit)
    }
    fn note(&self, entry: meep_core::log::Entry) {
        self.inner.note(entry);
    }
}

fn archive(fragments: &[&dyn BackupFragment]) -> Vec<u8> {
    let (store, _) = support::store(2);
    support::save(&store, support::TASKS, "synthetic task");
    build_archive(&store.snapshot(), fragments, support::README).unwrap()
}

/// The archive `bytes` with its manifest changed by `change`, every other entry as it was.
fn rewrite_manifest(bytes: &[u8], change: impl Fn(&mut Value)) -> Vec<u8> {
    let mut rewritten = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in support::entries(bytes) {
        let content = if name == "manifest.json" {
            let mut manifest: Value = serde_json::from_slice(&content).unwrap();
            change(&mut manifest);
            serde_json::to_vec(&manifest).unwrap()
        } else {
            content
        };
        rewritten
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut rewritten, &content).unwrap();
    }
    rewritten.finish().unwrap().into_inner()
}

/// The archive `bytes` with the entry at `path` replaced by `content`, and the manifest's size and SHA-256
/// for it updated to match, so the size is the only thing a check can object to.
fn rewrite_entry(bytes: &[u8], path: &str, content: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let sha: String = Sha256::digest(content)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let size = content.len() as u64;
    let mut rewritten = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, old) in support::entries(bytes) {
        let new = if name == path {
            content.to_vec()
        } else if name == "manifest.json" {
            let mut manifest: Value = serde_json::from_slice(&old).unwrap();
            for file in manifest["files"].as_array_mut().unwrap() {
                if file["path"] == path {
                    file["size"] = Value::from(size);
                    file["sha256"] = Value::from(sha.clone());
                }
            }
            serde_json::to_vec(&manifest).unwrap()
        } else {
            old
        };
        rewritten
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut rewritten, &new).unwrap();
    }
    rewritten.finish().unwrap().into_inner()
}

/// The archive `bytes` without the entry at `path`, and without its line in the manifest's `files`.
fn remove_entry(bytes: &[u8], path: &str) -> Vec<u8> {
    let mut rewritten = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in support::entries(bytes) {
        let content = if name == path {
            continue;
        } else if name == "manifest.json" {
            let mut manifest: Value = serde_json::from_slice(&content).unwrap();
            let files = manifest["files"].as_array_mut().unwrap();
            files.retain(|f| f["path"] != path);
            serde_json::to_vec(&manifest).unwrap()
        } else {
            content
        };
        rewritten
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut rewritten, &content).unwrap();
    }
    rewritten.finish().unwrap().into_inner()
}

fn sample() -> Vec<u8> {
    let (notes, tasks) = support::fragments();
    archive(&[&notes, &tasks])
}

/// A backup of `store` as it is now, made with both sample fragments by the product's own builder.
fn backup_of(store: &FakeStore) -> Vec<u8> {
    let (notes, tasks) = support::fragments();
    build_archive(&store.snapshot(), &[&notes, &tasks], support::README).unwrap()
}

/// The in-memory archive source the preview reads (the streaming review's test double).
fn source(bytes: &[u8]) -> Cursor<Vec<u8>> {
    Cursor::new(bytes.to_vec())
}

/// Preview restoring `bytes` into `store`, with both sample fragments.
fn preview(store: &FakeStore, bytes: &[u8]) -> Preview {
    let (notes, tasks) = support::fragments();
    restore_preview(&store.snapshot(), &mut source(bytes), &[&notes, &tasks]).unwrap()
}

/// The archive `bytes` with `data/store.json` replaced by `content`, its size and SHA-256 in the
/// manifest updated to match, so only the store data's own checks (N1) can object to it.
fn with_store_data(bytes: &[u8], content: &[u8]) -> Vec<u8> {
    rewrite_entry(bytes, "data/store.json", content)
}

/// The archive `bytes` with its own store data's members changed by `change`, the rest as it was.
fn change_store_data(bytes: &[u8], change: impl Fn(&mut Value)) -> Vec<u8> {
    let mut data = store_data_of(bytes);
    change(&mut data);
    with_store_data(bytes, &serde_json::to_vec(&data).unwrap())
}

/// The `data/store.json` members an archive holds.
fn store_data_of(bytes: &[u8]) -> Value {
    support::json(bytes, "data/store.json")
}

/// What a restore's check of `bytes` finds, with both sample fragments.
fn check_of(bytes: &[u8]) -> Result<Checked, Error> {
    let (notes, tasks) = support::fragments();
    check_backup(&mut source(bytes), &[&notes, &tasks])
}

/// A refusal naming one problem with the store's own data, and nothing else.
fn refused_for_store(rule_id: &str, location: &str) -> Result<Checked, Error> {
    Ok(Checked::Refused(ProblemReport {
        groups: vec![(
            "store".to_string(),
            vec![Problem {
                rule_id: rule_id.to_string(),
                location: location.to_string(),
            }],
        )],
        more: 0,
    }))
}

#[test]
fn a_good_backup_is_ready() {
    let (notes, tasks) = support::fragments();
    assert_eq!(
        check_backup(&mut source(&sample()), &[&notes, &tasks]),
        Ok(Checked::Ready)
    );
}

/// FR-019 (break: an unknown fragment skipped): a fragment this Meep does not know is reported
/// by name, and the restore is refused, never dropped silently.
#[test]
fn an_unknown_fragment_is_reported_by_name() {
    let (notes, _) = support::fragments();
    let Ok(Checked::Refused(report)) = check_backup(&mut source(&sample()), &[&notes]) else {
        panic!("an unknown fragment must refuse the restore");
    };
    assert_eq!(
        report.groups,
        vec![(
            "sample-tasks".to_string(),
            vec![Problem {
                rule_id: UNKNOWN_FRAGMENT.to_string(),
                location: "sample-tasks".to_string(),
            }]
        )]
    );
}

/// D91-B: the writer still calls an archive with a fragment it does not know a failure, while a
/// restore names it (one check, two readings).
#[test]
fn the_writer_still_fails_on_an_unknown_fragment() {
    let (notes, _) = support::fragments();
    assert_eq!(
        verify_bytes(&sample(), &[&notes]),
        Err(Error::BackupFailed { cause: Cause::None })
    );
}

/// FR-017, T143 (breaks: the limit removed; the rest not counted): every problem is either
/// listed or counted, at most 100 are listed, and the message names the count of the rest.
#[test]
fn at_most_100_problems_are_listed_and_the_rest_counted() {
    let strict = Strict {
        inner: SampleFragment::notes(),
        n: 150,
    };
    let tasks = SampleFragment::tasks();
    let fragments: [&dyn BackupFragment; 2] = [&strict, &tasks];
    let bytes = archive(&fragments);
    let Ok(Checked::Refused(report)) = check_backup(&mut source(&bytes), &fragments) else {
        panic!("problems must refuse the restore");
    };
    let listed: usize = report.groups.iter().map(|(_, p)| p.len()).sum();
    assert_eq!(listed, PROBLEM_LIMIT);
    assert_eq!(report.more, 50);
    assert_eq!(report.total(), 150);
    let message = report.message();
    assert_eq!(message.id, MessageId::RestoreRefused);
    assert!(message.args[0].1.ends_with("; +50"));
    assert!(
        message.args[0]
            .1
            .starts_with("sample-notes: SAMPLE-09 at records[0]")
    );
}

/// FR-017, T143: problems are grouped by fragment, in manifest order, each fragment once.
#[test]
fn problems_are_grouped_by_fragment_in_manifest_order() {
    let notes = Strict {
        inner: SampleFragment::notes(),
        n: 3,
    };
    let tasks = Strict {
        inner: SampleFragment::tasks(),
        n: 2,
    };
    let bytes = archive(&[&notes, &tasks]);
    let Ok(Checked::Refused(report)) = check_backup(&mut source(&bytes), &[&notes, &tasks]) else {
        panic!("problems must refuse the restore");
    };
    let shape: Vec<(String, usize)> = report
        .groups
        .iter()
        .map(|(id, p)| (id.clone(), p.len()))
        .collect();
    assert_eq!(
        shape,
        [
            ("sample-notes".to_string(), 3),
            ("sample-tasks".to_string(), 2)
        ]
    );
    assert_eq!(report.more, 0);
}

/// The address of a sample note in a backup from a Meep that keeps notes at one more address.
const LATER_ADDRESS: &str = "Alpha.Meep.Sample.Notes.Later";

/// The sample backup with its first `count` notes at `address`, and those notes' record ids.
fn with_notes_at(address: &str, count: usize) -> (Vec<u8>, Vec<String>) {
    let bytes = sample();
    let mut data = support::json(&bytes, "data/sample-notes.json");
    let mut ids = Vec::new();
    for note in data["records"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .take(count)
    {
        note["address"] = json!(address);
        ids.push(note["id"].as_str().unwrap().to_string());
    }
    let content = serde_json::to_vec(&data).unwrap();
    (
        rewrite_entry(&bytes, "data/sample-notes.json", &content),
        ids,
    )
}

/// T154, FOUND-13, FR-017 (owner, 2026-12-31): a backup with records at an address this version does not know
/// is refused whole. Each such record is listed with its diagnostic code, and the address itself is not told.
#[test]
fn records_at_an_unknown_address_refuse_the_backup_and_are_each_listed() {
    let (bytes, ids) = with_notes_at(LATER_ADDRESS, 2);
    let (store, _) = support::store(0);
    let preview = preview(&store, &bytes);
    assert_eq!(preview.pin, None, "a refused backup can never be restored");
    let Checked::Refused(report) = preview.checked else {
        panic!("an unknown address must refuse the restore");
    };
    let listed: Vec<Problem> = ids
        .iter()
        .map(|id| Problem {
            rule_id: "E-ADDRESS-UNREGISTERED".to_string(),
            location: format!("records[{id}].address"),
        })
        .collect();
    assert_eq!(report.groups, [("sample-notes".to_string(), listed)]);
    assert_eq!(report.more, 0);
    let message = report.message();
    assert_eq!(message.id, MessageId::RestoreRefused);
    assert!(!message.args[0].1.contains("Later"), "the address is told");
}

/// T154, FR-017 (break: the rest not counted): a backup of very many records at an unknown address lists
/// `PROBLEM_LIMIT` and counts every other one.
#[test]
fn very_many_unknown_addresses_are_listed_up_to_the_limit_and_counted() {
    let many = PROBLEM_LIMIT * 2 + 50;
    let (store, _) = support::store(many);
    let bytes = backup_of(&store);
    let mut data = support::json(&bytes, "data/sample-notes.json");
    for note in data["records"].as_array_mut().unwrap() {
        note["address"] = json!(LATER_ADDRESS);
    }
    let content = serde_json::to_vec(&data).unwrap();
    let bytes = rewrite_entry(&bytes, "data/sample-notes.json", &content);
    let Ok(Checked::Refused(report)) = check_of(&bytes) else {
        panic!("unknown addresses must refuse the restore");
    };
    let listed: usize = report.groups.iter().map(|(_, p)| p.len()).sum();
    assert_eq!(listed, PROBLEM_LIMIT);
    assert_eq!(report.total(), u64::try_from(many).unwrap());
}

/// T154: one record at an unknown address is enough, whatever else the backup holds.
#[test]
fn one_record_at_an_unknown_address_refuses_the_whole_backup() {
    let (bytes, _) = with_notes_at(LATER_ADDRESS, 1);
    let Ok(Checked::Refused(report)) = check_of(&bytes) else {
        panic!("an unknown address must refuse the restore");
    };
    assert_eq!(report.total(), 1);
}

/// FOUND-13 item 3: a known address in another case is the same address.
#[test]
fn a_known_address_in_another_case_is_ready() {
    let (bytes, _) = with_notes_at("alpha.MEEP.sample.notes.ITEM", 2);
    assert_eq!(check_of(&bytes), Ok(Checked::Ready));
}

/// FR-017: a fragment's own problems and its records at an unknown address are listed together.
#[test]
fn an_unknown_address_is_listed_beside_the_fragments_own_problems() {
    let (bytes, _) = with_notes_at(LATER_ADDRESS, 1);
    let strict = Strict {
        inner: SampleFragment::notes(),
        n: 1,
    };
    let tasks = SampleFragment::tasks();
    let Ok(Checked::Refused(report)) = check_backup(&mut source(&bytes), &[&strict, &tasks]) else {
        panic!("problems must refuse the restore");
    };
    let rules: Vec<&str> = report.groups[0]
        .1
        .iter()
        .map(|p| p.rule_id.as_str())
        .collect();
    assert_eq!(rules, ["SAMPLE-09", "E-ADDRESS-UNREGISTERED"]);
}

/// D152: a record that no rule objects to and that still does not read refuses the backup at the check, not
/// after the owner confirmed. Where a rule names a problem, the problems are listed.
#[test]
fn a_record_that_cannot_be_applied_is_never_called_ready() {
    let bytes = sample();
    let mut data = support::json(&bytes, "data/sample-notes.json");
    let first = data["records"][0].as_object_mut().unwrap();
    first.remove("text").unwrap();
    let content = serde_json::to_vec(&data).unwrap();
    let bytes = rewrite_entry(&bytes, "data/sample-notes.json", &content);
    let check = |n| {
        let strict = Strict {
            inner: SampleFragment::notes(),
            n,
        };
        let tasks = SampleFragment::tasks();
        check_backup(&mut source(&bytes), &[&strict, &tasks])
    };
    assert_eq!(check(0), Err(Error::BackupDamaged));
    assert!(matches!(check(1), Ok(Checked::Refused(report)) if report.total() == 1));
}

/// D91-B (break: a damaged archive reported as a refusal): a damaged archive is
/// `BackupDamaged`, never a problem list.
#[test]
fn a_damaged_backup_is_backup_damaged() {
    let (notes, tasks) = support::fragments();
    let mut bytes = sample();
    let at = bytes.len() / 2;
    bytes[at] ^= 0x01;
    assert_eq!(
        check_backup(&mut source(&bytes), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// T143 (break: the log head ignored): "empty" means no records, none left out, and no log entry
/// beyond the first. A store whose only record was deleted still holds history, so it is not
/// empty.
#[test]
fn empty_means_no_records_and_no_history_beyond_the_first_entry() {
    let (store, _) = support::store(0);
    assert!(store_is_empty(&store.snapshot()));

    let (saved, _) = support::store(1);
    assert!(!store_is_empty(&saved.snapshot()));

    let id = saved.list(None)[0].id;
    saved.delete(id, vec![]).unwrap();
    let snapshot = saved.snapshot();
    assert!(snapshot.list(None).is_empty());
    assert!(!store_is_empty(&snapshot), "history beyond the first entry");
}

/// FR-042, T021, D208 (break: settings counted): the preview asks for no typed words over a store that holds only
/// settings, and asks for them when anything else is there: a record, a deleted record, a record that does not
/// read, an entry of a kind nobody here makes.
#[test]
fn the_preview_asks_for_the_words_unless_only_settings_exist() {
    use meep_core::address::Address;
    use meep_core::ports::{ChangeLog, EventKind, FoundationLog, Provenance};
    use meep_core::ui::settings::{self, Choice, Theme};
    let (notes, tasks) = support::fragments();
    let needs = |snapshot: &dyn Snapshot| {
        restore_preview(
            LiveStore::Read(snapshot),
            &mut source(&sample()),
            &[&notes, &tasks],
        )
        .unwrap()
        .needs_replace_everything
    };
    let made = || {
        let (store, _) = support::store(0);
        store
            .register_address(Address::parse(settings::ADDRESS).unwrap())
            .unwrap();
        settings::change(&store, Choice::Theme(Theme::Dark)).unwrap();
        store
    };
    let store = made();
    let snapshot = store.snapshot();
    assert!(store_is_empty(&snapshot));
    assert!(!needs(&snapshot), "only settings: no words");

    let store = made();
    store
        .save(
            support::NOTES,
            b"synthetic note".to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap();
    assert!(needs(&store.snapshot()), "a record");
    let id = store.list(Some(support::NOTES))[0].id;
    store.delete(id, vec![]).unwrap();
    assert!(needs(&store.snapshot()), "a deleted record");

    let store = made();
    let mut snapshot = store.snapshot();
    let settings_id = snapshot.list(None)[0].id;
    snapshot.set_unreadable(settings_id);
    assert!(needs(&snapshot), "a settings record that does not read");

    let store = made();
    store
        .register_kind(EventKind::new("future_kind"), &[])
        .unwrap();
    store
        .append(EventKind::new("future_kind"), None, vec![])
        .unwrap();
    assert!(needs(&store.snapshot()), "an entry of an unknown kind");
}

/// T143 (break: left-out rows ignored): a store whose only record could not be read is not empty.
/// The other two clauses are pinned to "empty" first, so only the left-out count can decide. A
/// consistent store with a record saved has history beyond its first entry, so the head is pinned
/// through a stand-in snapshot that reports a new store's genesis head (WDP-7c N2).
#[test]
fn a_store_with_a_record_left_out_is_not_empty() {
    let (store, _) = support::store(1);
    let mut inner = store.snapshot();
    let id = inner.list(None)[0].id;
    inner.leave_out(id);
    let (new_store, _) = support::store(0);
    let snapshot = WithHead {
        inner: &inner,
        head: new_store.snapshot().log_head(),
    };
    assert!(snapshot.list(None).is_empty());
    assert_eq!(
        snapshot.log_head().map(|head| head.seq),
        Some(0),
        "the stand-in reports the genesis head, so the log head says empty"
    );
    assert_eq!(snapshot.left_out(), 1);
    assert!(!store_is_empty(&snapshot));
}

/// T143 (break: the record list ignored): a store with a record listed is not empty. The other
/// two clauses are pinned to "empty" first, none left out and a new store's genesis head through
/// a stand-in snapshot, so only the record list can decide (WDP-7c N2).
#[test]
fn a_store_with_a_record_listed_is_not_empty() {
    let (store, _) = support::store(1);
    let inner = store.snapshot();
    let (new_store, _) = support::store(0);
    let snapshot = WithHead {
        inner: &inner,
        head: new_store.snapshot().log_head(),
    };
    assert_eq!(snapshot.list(None).len(), 1);
    assert_eq!(snapshot.left_out(), 0);
    assert_eq!(
        snapshot.log_head().map(|head| head.seq),
        Some(0),
        "the stand-in reports the genesis head, so the log head says empty"
    );
    assert!(!store_is_empty(&snapshot));
}

/// WDP-7c N2, D152 (break: a missing head read as empty): a snapshot with no log head is a broken
/// store, never an empty one, so the preview asks for "Replace everything". The stand-in has no
/// records, none left out and no head, a state the fake, like the real store, cannot reach.
#[test]
fn a_store_with_no_log_head_is_not_empty() {
    let (notes, tasks) = support::fragments();
    let (store, _) = support::store(0);
    let inner = store.snapshot();
    let snapshot = WithHead {
        inner: &inner,
        head: None,
    };
    assert!(snapshot.list(None).is_empty());
    assert_eq!(snapshot.left_out(), 0);
    assert!(!store_is_empty(&snapshot));
    let preview = restore_preview(&snapshot, &mut source(&sample()), &[&notes, &tasks]).unwrap();
    assert!(preview.needs_replace_everything);
}

/// FR-017 (break: unknown fragments listed first): problems follow manifest order whether the
/// fragment is known or not, an unknown one after a known one and before one.
#[test]
fn unknown_and_known_fragments_keep_manifest_order() {
    let notes = Strict {
        inner: SampleFragment::notes(),
        n: 1,
    };
    let tasks = Strict {
        inner: SampleFragment::tasks(),
        n: 1,
    };
    let writer: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive(&writer);
    let order = |reader: &[&dyn BackupFragment]| -> Vec<(String, String)> {
        let Ok(Checked::Refused(report)) = check_backup(&mut source(&bytes), reader) else {
            panic!("problems must refuse the restore");
        };
        report
            .groups
            .iter()
            .map(|(id, p)| (id.clone(), p[0].rule_id.clone()))
            .collect()
    };
    assert_eq!(
        order(&[&notes]),
        [
            ("sample-notes".to_string(), "SAMPLE-09".to_string()),
            ("sample-tasks".to_string(), UNKNOWN_FRAGMENT.to_string()),
        ]
    );
    assert_eq!(
        order(&[&tasks]),
        [
            ("sample-notes".to_string(), UNKNOWN_FRAGMENT.to_string()),
            ("sample-tasks".to_string(), "SAMPLE-09".to_string()),
        ]
    );
}

/// FR-039, D91-B: an archive whose format major version is newer is `BackupTooNew`.
#[test]
fn a_newer_format_major_is_backup_too_new() {
    let (notes, tasks) = support::fragments();
    let newer = rewrite_manifest(&sample(), |m| m["format_version"] = Value::from("2.0"));
    assert_eq!(
        check_backup(&mut source(&newer), &[&notes, &tasks]),
        Err(Error::BackupTooNew)
    );
}

/// FR-017, FR-019 (Codex review of #139, P1; break: the data files not reconciled): a fragment's data file
/// with no fragment listed in the manifest is damage, never `Ready`, though its checksum is right.
#[test]
fn a_data_file_with_no_fragment_listed_is_damaged() {
    let (notes, tasks) = support::fragments();
    let unlisted = rewrite_manifest(&sample(), |m| {
        let features = m["features"].as_array_mut().unwrap();
        features.retain(|f| f["fragment_id"] != "sample-tasks");
    });
    assert_eq!(
        check_backup(&mut source(&unlisted), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
    assert_eq!(
        verify_bytes(&unlisted, &[&notes, &tasks]),
        Err(Error::BackupFailed { cause: Cause::None })
    );
}

/// Codex review of #139, P2 (break: repeated fragments allowed): a fragment listed twice is damage, found
/// before any data is loaded.
#[test]
fn a_fragment_listed_twice_is_damaged() {
    let (notes, tasks) = support::fragments();
    let repeated = rewrite_manifest(&sample(), |m| {
        let features = m["features"].as_array_mut().unwrap();
        let first = features[0].clone();
        features.push(first);
    });
    assert_eq!(
        check_backup(&mut source(&repeated), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// An entry whose name is there twice is damage, though both hold the same bytes: the ZIP reader would show one of
/// them and say nothing of the other. (Break: the entries not counted against the end record.)
#[test]
fn an_entry_there_twice_is_damaged() {
    let (path, other) = ("data/store.json", "data/twice.json");
    let mut entries = support::entries(&sample());
    let (_, content) = entries
        .iter()
        .find(|(name, _)| name == path)
        .unwrap()
        .clone();
    entries.push((other.to_string(), content));
    let mut twice = support::zipped(&entries);
    let places: Vec<usize> = (0..=twice.len() - other.len())
        .filter(|&at| twice[at..].starts_with(other.as_bytes()))
        .collect();
    // Its own header and its line in the central directory.
    assert_eq!(places.len(), 2);
    for at in places {
        twice[at..at + path.len()].copy_from_slice(path.as_bytes());
    }
    let (notes, tasks) = support::fragments();
    assert_eq!(
        check_backup(&mut source(&twice), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// D159 (Codex security review of #139): a read-me over 1 MiB is damage, though its size and SHA-256 match
/// the manifest; the writer refuses the same archive (both sides).
#[test]
fn an_oversized_readme_is_refused_on_both_sides() {
    let (notes, tasks) = support::fragments();
    let big = vec![b' '; 1024 * 1024 + 1];
    let bytes = rewrite_entry(&sample(), "READ-ME-FIRST.txt", &big);
    assert_eq!(
        check_backup(&mut source(&bytes), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
    assert_eq!(
        verify_bytes(&bytes, &[&notes, &tasks]),
        Err(Error::BackupFailed { cause: Cause::None })
    );
}

/// D159: a data file the manifest says is over 1 GiB is refused before anything is read or allocated.
#[test]
fn an_oversized_data_entry_is_refused_before_reading() {
    let (notes, tasks) = support::fragments();
    let bytes = rewrite_manifest(&sample(), |m| {
        for file in m["files"].as_array_mut().unwrap() {
            if file["path"] == "data/sample-notes.json" {
                file["size"] = Value::from(1024u64 * 1024 * 1024 + 1);
            }
        }
    });
    assert_eq!(
        check_backup(&mut source(&bytes), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// D159: sizes that are each within their limit but together over 2 GiB are refused before reading.
#[test]
fn sizes_together_over_2_gib_are_refused_before_reading() {
    let (notes, tasks) = support::fragments();
    let bytes = rewrite_manifest(&sample(), |m| {
        for file in m["files"].as_array_mut().unwrap() {
            if file["path"].as_str().unwrap().starts_with("data/") {
                file["size"] = Value::from(1024u64 * 1024 * 1024);
            }
        }
    });
    assert_eq!(
        check_backup(&mut source(&bytes), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// D159 (break: neither the ZIP's own size nor the length read is compared): a manifest size that disagrees
/// with the entry is refused, though the SHA-256 still matches the entry's real content.
#[test]
fn a_declared_size_that_disagrees_is_refused() {
    let (notes, tasks) = support::fragments();
    let bytes = rewrite_manifest(&sample(), |m| {
        for file in m["files"].as_array_mut().unwrap() {
            if file["path"] == "READ-ME-FIRST.txt" {
                let size = file["size"].as_u64().unwrap();
                file["size"] = Value::from(size + 1);
            }
        }
    });
    assert_eq!(
        check_backup(&mut source(&bytes), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// FR-017: the preview says whether "Replace everything" is needed, and writes nothing.
#[test]
fn the_preview_says_whether_replace_everything_is_needed() {
    let (notes, tasks) = support::fragments();
    let bytes = sample();
    let (empty, _) = support::store(0);
    let preview =
        restore_preview(&empty.snapshot(), &mut source(&bytes), &[&notes, &tasks]).unwrap();
    assert_eq!(preview.checked, Checked::Ready);
    assert!(!preview.needs_replace_everything);
    assert_eq!(preview.history, Some(History::Empty));

    let (full, _) = support::store(1);
    let before = (full.list(None), full.snapshot().log_head());
    let preview =
        restore_preview(&full.snapshot(), &mut source(&bytes), &[&notes, &tasks]).unwrap();
    assert!(preview.needs_replace_everything);
    assert_eq!(
        preview.history,
        Some(History::OtherAccount),
        "each store made here has an account of its own"
    );
    assert_eq!(
        (full.list(None), full.snapshot().log_head()),
        before,
        "a preview writes nothing: the same records and the same log head"
    );
}

/// FR-039, D91-B (break: a newer archive reported as damaged): a fragment written with a newer
/// major version is `BackupTooNew`, never `BackupDamaged` and never a problem list.
#[test]
fn a_newer_fragment_major_is_backup_too_new() {
    let newer = SampleFragment::notes().with_version(FormatVersion::new(2, 0));
    let tasks = SampleFragment::tasks();
    let bytes = archive(&[&newer, &tasks]);
    let (notes, tasks) = support::fragments();
    assert_eq!(
        check_backup(&mut source(&bytes), &[&notes, &tasks]),
        Err(Error::BackupTooNew)
    );
}

/// R5, D153 (break: an empty store compared anyway): restoring into an empty store loses nothing,
/// so the preview makes no comparison and shows no history text. The backup is another account's, and an
/// empty store has no data of its own to protect from it (D167 C1 b).
#[test]
fn the_preview_of_an_empty_store_makes_no_comparison() {
    let (empty, _) = support::store(0);
    let preview = preview(&empty, &sample());
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.history, Some(History::Empty));
    assert_eq!(History::Empty.message(), None);
    assert!(!preview.needs_replace_everything);
    let pin = preview.pin.unwrap();
    assert_ne!(pin.account_id, empty.account_id());
    assert_eq!(pin.live_account, LiveAccount::NoData);
}

/// D153, Q6 (break: no "same" case, so nothing saved since reads as zero changes back): a backup of
/// the live store with nothing saved since holds the same history, and says so.
#[test]
fn the_preview_of_the_same_history_says_so() {
    let (store, _) = support::store(2);
    let bytes = backup_of(&store);
    let preview = preview(&store, &bytes);
    assert_eq!(preview.history, Some(History::Same));
    let message = History::Same.message().unwrap();
    assert_eq!(message.id, MessageId::RestoreSameHistory);
    assert!(message.args.is_empty());
}

/// D153, FOUND-10 (break: the count off by one): two saves after the backup put it two changes
/// back, and the text carries that count.
#[test]
fn the_preview_counts_how_far_back_a_backup_goes() {
    let (store, _) = support::store(2);
    let bytes = backup_of(&store);
    support::save(&store, support::NOTES, "saved after the backup");
    support::save(&store, support::TASKS, "also saved after the backup");
    let preview = preview(&store, &bytes);
    assert_eq!(preview.history, Some(History::Back(2)));
    let message = History::Back(2).message().unwrap();
    assert_eq!(message.id, MessageId::RestoreGoesBack);
    assert_eq!(message.args, vec![("count", "2".to_string())]);
}

/// The archive `bytes` as a backup of `account`: rewritten in the manifest and in `data/store.json` alike,
/// so the store data's own checks pass.
fn of_account(bytes: &[u8], account: AccountId) -> Vec<u8> {
    let id = account.to_string();
    let bytes = change_store_data(bytes, |d| d["account_id"] = Value::from(id.clone()));
    rewrite_manifest(&bytes, |m| m["account_id"] = Value::from(id.clone()))
}

/// The manifest of the archive `bytes`, but a rescue backup's, which records no head (7c2a Q9).
fn without_head(bytes: &[u8]) -> Manifest {
    let mut manifest = meep_backup::read_archive_manifest(bytes).unwrap();
    manifest.kind = Kind::RescueBackup;
    manifest.change_log_head = None;
    manifest
}

/// D167 C1 b, XDL13 (break 1: the account not compared): a backup of another account is named as that,
/// though its head is the live store's, and the pin holds both accounts for prepare to check again.
#[test]
fn another_accounts_backup_is_named() {
    let (store, _) = support::store(2);
    let other = AccountId::new();
    let preview = preview(&store, &of_account(&backup_of(&store), other));
    assert_eq!(preview.checked, Checked::Ready);
    assert!(preview.needs_replace_everything);
    assert_eq!(preview.history, Some(History::OtherAccount));
    let message = History::OtherAccount.message().unwrap();
    assert_eq!(message.id, MessageId::RestoreOtherAccount);
    assert!(message.args.is_empty());
    let pin = preview.pin.unwrap();
    assert_eq!(pin.live_account, LiveAccount::Of(store.account_id()));
    assert_eq!(pin.account_id, other);
}

/// D167 C1 b, 7c2a Q9 (break 5: the account compared only where the histories are): a rescue backup, with
/// no head to compare, is still named when it is another account's. The owner's own cannot be compared.
#[test]
fn a_backup_with_no_head_still_names_another_account() {
    let (store, _) = support::store(2);
    let own = without_head(&backup_of(&store));
    let found = |account| history(&store.snapshot(), &own, account);
    assert_eq!(found(store.account_id()), Ok(History::CannotCompare));
    let message = History::CannotCompare.message().unwrap();
    assert_eq!(message.id, MessageId::RestoreCannotCompare);
    assert!(message.args.is_empty());
    assert_eq!(found(AccountId::new()), Ok(History::OtherAccount));
}

/// D167 C1 b, D197 (break 5): a live store that opened, but whose history cannot be read, still has a
/// known account, so another account's backup is named and not hidden behind the damage.
#[test]
fn a_damaged_history_does_not_hide_another_account() {
    let (store, _) = support::store(2);
    let bytes = of_account(&backup_of(&store), AccountId::new());
    let inner = store.snapshot();
    let (notes, tasks) = support::fragments();
    let preview = restore_preview(
        &HistoryUnread(&inner),
        &mut source(&bytes),
        &[&notes, &tasks],
    )
    .unwrap();
    assert_eq!(preview.history, Some(History::OtherAccount));
    let pin = preview.pin.unwrap();
    assert_eq!(pin.head_seq, LiveHead::Unreadable);
    assert_eq!(pin.live_account, LiveAccount::Of(store.account_id()));
}

/// Item 12 (break: the entry at the backup's head not compared): a backup whose head names another
/// entry at the same seq is from another history, so it cannot be compared.
#[test]
fn another_history_at_that_seq_cannot_be_compared() {
    let (store, _) = support::store(2);
    let bytes = rewrite_manifest(&backup_of(&store), |m| {
        m["change_log_head"]["hash"] = Value::from("ab".repeat(32));
    });
    let preview = preview(&store, &bytes);
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.history, Some(History::CannotCompare));
}

/// Item 12: a backup whose head is past the live store's cannot be compared. Pinned here; it rests
/// on `log_hash_at` giving no entry past the head (breaks R1 and R2).
#[test]
fn a_backup_ahead_of_the_live_store_cannot_be_compared() {
    let (store, _) = support::store(2);
    let live = store.snapshot().log_head().unwrap();
    let bytes = rewrite_manifest(&backup_of(&store), |m| {
        m["change_log_head"]["seq"] = Value::from(live.seq + 1);
    });
    let preview = preview(&store, &bytes);
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.history, Some(History::CannotCompare));
}

/// N3 (break: a fragment named `store` dropped): `store` is the store's own data, never a fragment,
/// so a manifest listing a fragment `store` names it as unknown, and its data is not read as a
/// fragment's.
#[test]
fn a_manifest_fragment_named_store_is_reported_unknown() {
    let (notes, tasks) = support::fragments();
    let bytes = rewrite_manifest(&sample(), |m| {
        m["features"].as_array_mut().unwrap().push(json!({
            "fragment_id": "store",
            "fragment_version": "1.0",
            "record_count": 0,
        }));
    });
    let Ok(Checked::Refused(report)) = check_backup(&mut source(&bytes), &[&notes, &tasks]) else {
        panic!("a fragment named store must refuse the restore");
    };
    assert_eq!(
        report.groups,
        vec![(
            "store".to_string(),
            vec![Problem {
                rule_id: UNKNOWN_FRAGMENT.to_string(),
                location: "store".to_string(),
            }]
        )]
    );
}

/// N1a, DL21 (break: missing store data accepted): a backup without `data/store.json`, neither in
/// the archive nor in its manifest, is refused, naming the missing file.
#[test]
fn store_data_missing_is_refused() {
    let bytes = remove_entry(&sample(), "data/store.json");
    assert_eq!(
        check_of(&bytes),
        refused_for_store("STOREVAL-01", "data/store.json")
    );
}

/// N1b, DL21 (break: the store data's shape not checked): store data that is not a JSON object
/// holding `account_id` and `format_version` as text is refused, each shape the same way.
#[test]
fn store_data_that_is_not_the_store_shape_is_refused() {
    let base = sample();
    let no_account = change_store_data(&base, |d| {
        d.as_object_mut().unwrap().remove("account_id");
    });
    let numeric_format = change_store_data(&base, |d| d["format_version"] = Value::from(1));
    for (shape, bytes) in [
        ("not JSON", with_store_data(&base, b"not json")),
        ("an array", with_store_data(&base, b"[]")),
        ("no account_id", no_account),
        ("a numeric format_version", numeric_format),
    ] {
        assert_eq!(
            check_of(&bytes),
            refused_for_store("STOREVAL-02", "data/store.json"),
            "{shape}"
        );
    }
}

/// N1c, DL21 (break: the account id's form not checked): an `account_id` that is not an account id
/// is refused at that member.
#[test]
fn store_data_with_a_malformed_account_id_is_refused() {
    let bytes = change_store_data(&sample(), |d| {
        d["account_id"] = Value::from("not-an-account-id");
    });
    assert_eq!(
        check_of(&bytes),
        refused_for_store("STOREVAL-03", "account_id")
    );
}

/// N1d, Q1 (c) (break: the account not compared with the manifest's): store data naming another
/// valid account than the manifest is refused at that member.
#[test]
fn store_data_naming_another_account_is_refused() {
    let bytes = change_store_data(&sample(), |d| {
        d["account_id"] = Value::from(AccountId::new().to_string());
    });
    assert_eq!(
        check_of(&bytes),
        refused_for_store("STOREVAL-04", "account_id")
    );
}

/// N1e, Q1 (c) (break: the format version not checked): a `format_version` that does not read, or
/// differs from the manifest's, is refused at that member.
#[test]
fn store_data_with_another_format_is_refused() {
    let base = sample();
    for version in ["1.1", "one"] {
        let bytes = change_store_data(&base, |d| d["format_version"] = Value::from(version));
        assert_eq!(
            check_of(&bytes),
            refused_for_store("STOREVAL-05", "format_version"),
            "{version}"
        );
    }
}

/// N1f, D152, XDL11 (break: unknown members dropped silently): members of the store data this Meep
/// does not know are never ignored silently. They do not refuse the restore: the preview is ready
/// and carries one named warning listing them in sorted order.
#[test]
fn store_data_with_unknown_members_is_a_named_warning() {
    let base = sample();
    let bytes = change_store_data(&base, |d| {
        d["zeta_member"] = Value::from(1);
        d["alpha_member"] = Value::from("synthetic");
    });
    let (empty, _) = support::store(0);
    assert!(preview(&empty, &base).warnings.is_empty());
    let warned = preview(&empty, &bytes);
    assert_eq!(warned.checked, Checked::Ready);
    assert_eq!(
        warned.warnings,
        vec![Problem {
            rule_id: "STOREVAL-06".to_string(),
            location: "alpha_member, zeta_member".to_string(),
        }]
    );
}

/// XDL11's second half (EXE review of R7; break XW1: the preview drops a fragment's warnings): members
/// of a known fragment's data this Meep does not read are a named warning in the preview, after the
/// store data's, and never refuse it: the restore still needs the typed confirmation.
#[test]
fn a_fragments_unknown_members_are_a_preview_warning() {
    let base = sample();
    let mut data = support::json(&base, "data/sample-notes.json");
    data["records"][0]["mood"] = Value::from("synthetic");
    let bytes = rewrite_entry(
        &base,
        "data/sample-notes.json",
        &serde_json::to_vec(&data).unwrap(),
    );
    let (empty, _) = support::store(0);
    let warned = preview(&empty, &bytes);
    assert_eq!(warned.checked, Checked::Ready);
    assert_eq!(
        warned.warnings,
        vec![Problem {
            rule_id: "SAMPLE-07".to_string(),
            location: "records[0].mood".to_string(),
        }]
    );
}

/// N11, D168 (break PIN1: the pin's head taken from the backup, not the live store): a ready preview
/// pins what prepare must find again: the file's SHA-256 (the preview's own `file_sha256`), the live
/// store's head seq, the backup's account, and the known fragments' data size, D168's estimate. A
/// refused backup is pinned to nothing.
#[test]
fn the_preview_pins_the_file_the_live_head_and_the_account() {
    use sha2::{Digest, Sha256};
    let bytes = sample();
    let (live, _) = support::store(3);
    let found = preview(&live, &bytes);
    let pin = found.pin.expect("a ready backup is pinned");
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    assert_eq!(pin.archive_sha256, digest);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(found.file_sha256, hex);
    assert_eq!(
        pin.head_seq,
        LiveHead::At(live.snapshot().log_head().map(|h| h.seq))
    );
    assert_eq!(pin.head_seq, LiveHead::At(Some(3)));
    let manifest = support::json(&bytes, "manifest.json");
    assert_eq!(
        pin.account_id.to_string(),
        manifest["account_id"].as_str().unwrap()
    );
    let data_sizes: u64 = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| {
            let path = f["path"].as_str().unwrap();
            path == "data/sample-notes.json" || path == "data/sample-tasks.json"
        })
        .map(|f| f["size"].as_u64().unwrap())
        .sum();
    assert_eq!(
        pin.compared_at,
        manifest["change_log_head"]["seq"].as_u64(),
        "the entry the two histories are compared at"
    );
    assert!(pin.compared_at.is_some());
    assert_eq!(pin.known_data_bytes, data_sizes);
    assert!(data_sizes > 0);

    let refused = preview(&live, &with_store_data(&bytes, b"[]"));
    assert!(matches!(refused.checked, Checked::Refused(_)));
    assert_eq!(refused.pin, None);
}

/// A stand-in snapshot that opened and lists, but whose history cannot be read (D197), as a damaged page
/// of the change log leaves it. Created directly in the test; the fake has no damage.
struct HistoryUnread<'a>(&'a dyn Snapshot);

impl Snapshot for HistoryUnread<'_> {
    fn as_of(&self) -> time::OffsetDateTime {
        self.0.as_of()
    }
    fn list(&self, address_prefix: Option<&str>) -> Vec<meep_core::ports::Envelope> {
        self.0.list(address_prefix)
    }
    fn read(&self, id: meep_core::ids::RecordId) -> Result<meep_core::ports::Record, Error> {
        self.0.read(id)
    }
    fn account_id(&self) -> AccountId {
        self.0.account_id()
    }
    fn log_head(&self) -> Option<LogHead> {
        self.0.log_head()
    }
    fn log_hash_at(&self, _: u64) -> Result<Option<ChainHash>, Error> {
        Err(Error::StoreFailed {
            cause: Cause::Sqlite(11),
        })
    }
    fn left_out(&self) -> u64 {
        self.0.left_out()
    }
    fn opened_read_only_for_damage(&self) -> bool {
        self.0.opened_read_only_for_damage()
    }
    fn key_destroyed(&self) -> &[meep_core::ids::RecordId] {
        self.0.key_destroyed()
    }
    fn old_archive(&self, limit: u64) -> Result<Option<meep_core::rescue::KeptArchive>, Error> {
        self.0.old_archive(limit)
    }
    fn note(&self, entry: meep_core::log::Entry) {
        self.0.note(entry);
    }
}

/// What the preview says of a live store it cannot read: its own answer and text, the typed
/// confirmation, and a pin that says so. Never "cannot compare", which says the histories differ.
fn says_unreadable(preview: &Preview) {
    assert_eq!(preview.checked, Checked::Ready);
    assert!(preview.needs_replace_everything);
    assert_eq!(preview.history, Some(History::LiveUnreadable));
    let message = preview.history.unwrap().message().unwrap();
    assert_eq!(message.id, MessageId::RestoreLiveUnreadable);
    assert!(message.args.is_empty());
    assert_eq!(preview.pin.unwrap().head_seq, LiveHead::Unreadable);
}

/// The preview of `bytes` over a live store no snapshot can be taken of, whose header names `account`.
fn over_unreadable(account: Option<AccountId>, bytes: &[u8]) -> Preview {
    let (notes, tasks) = support::fragments();
    let live = LiveStore::Unreadable { account };
    restore_preview(live, &mut source(bytes), &[&notes, &tasks]).unwrap()
}

/// D167 C1 b, D197, XDL13 (break: the account the header names left out of the answer): a live store no
/// snapshot can be taken of still has the account its header names, so another account's backup is named,
/// and the store's own backup is previewed as over any unreadable store.
#[test]
fn an_unreadable_store_with_a_known_account_still_names_another() {
    let bytes = sample();
    let backup = over_unreadable(None, &bytes).pin.unwrap().account_id;

    let own = over_unreadable(Some(backup), &bytes);
    says_unreadable(&own);
    assert_eq!(own.pin.unwrap().live_account, LiveAccount::Of(backup));

    let live = AccountId::new();
    let another = over_unreadable(Some(live), &bytes);
    assert!(another.needs_replace_everything);
    assert_eq!(another.history, Some(History::OtherAccount));
    let pin = another.pin.unwrap();
    assert_eq!(pin.live_account, LiveAccount::Of(live));
    assert_eq!(pin.head_seq, LiveHead::Unreadable);
}

/// D197, XDL12 (break LU1: a live store that cannot be read counts as empty): a live store whose snapshot
/// cannot be taken, and whose header cannot be read, is previewed as unreadable. "Replace everything" is
/// needed, and nothing is said about how far back the backup goes.
#[test]
fn a_live_store_that_cannot_be_read_is_previewed_as_unreadable() {
    let preview = over_unreadable(None, &sample());
    says_unreadable(&preview);
    // Whose data it holds is not known, so the backup is not called another account's (D167 C1 b).
    assert_eq!(preview.pin.unwrap().live_account, LiveAccount::Unreadable);
    // A refused backup is still refused, with no comparison and no pin (7c2a Q2).
    let refused = over_unreadable(None, &with_store_data(&sample(), b"[]"));
    assert!(matches!(refused.checked, Checked::Refused(_)));
    assert!(refused.needs_replace_everything);
    assert_eq!(refused.history, None);
    assert_eq!(refused.pin, None);
}

/// D197, amending 7c2a Q4 (break LU2: a history read that fails shown as "cannot compare"): a snapshot
/// that opened, but whose history cannot be read, gives the same answer as one that did not open.
#[test]
fn a_history_read_that_fails_is_previewed_as_unreadable() {
    let (store, _) = support::store(2);
    let bytes = backup_of(&store);
    let inner = store.snapshot();
    let (notes, tasks) = support::fragments();
    let preview = restore_preview(
        &HistoryUnread(&inner),
        &mut source(&bytes),
        &[&notes, &tasks],
    )
    .unwrap();
    says_unreadable(&preview);
    // An empty store's history is never compared, so nothing of it is read.
    let (empty, _) = support::store(0);
    let inner = empty.snapshot();
    let preview = restore_preview(
        &HistoryUnread(&inner),
        &mut source(&bytes),
        &[&notes, &tasks],
    )
    .unwrap();
    assert_eq!(preview.history, Some(History::Empty));
    assert_eq!(preview.pin.unwrap().head_seq, LiveHead::At(Some(0)));
}

/// N1, D91-B (break: the writer's verify skips the store data): a file the writer made must be
/// perfect, so store data that a restore would refuse or warn about fails the writer's own verify.
#[test]
fn the_writer_fails_its_own_verify_on_bad_store_data() {
    let (notes, tasks) = support::fragments();
    let base = sample();
    assert_eq!(verify_bytes(&base, &[&notes, &tasks]).map(|_| ()), Ok(()));
    let another = change_store_data(&base, |d| {
        d["account_id"] = Value::from(AccountId::new().to_string());
    });
    let extra = change_store_data(&base, |d| d["extra_member"] = Value::from(true));
    for (case, bytes) in [("another account", another), ("an unknown member", extra)] {
        assert_eq!(
            verify_bytes(&bytes, &[&notes, &tasks]),
            Err(Error::BackupFailed { cause: Cause::None }),
            "{case}"
        );
    }
}

/// R6, DL32 (break: the preview checks the archive a second time): one preview reads and checks
/// each fragment's data once, and its checked result and history both come from that one check.
#[test]
fn the_preview_keeps_the_checked_result() {
    let (store, _) = support::store(2);
    let bytes = backup_of(&store);
    let notes = Counted {
        inner: SampleFragment::notes(),
        counted: Cell::new(0),
        validated: Cell::new(0),
    };
    let tasks = SampleFragment::tasks();
    let preview =
        restore_preview(&store.snapshot(), &mut source(&bytes), &[&notes, &tasks]).unwrap();
    assert_eq!(
        (notes.counted.get(), notes.validated.get()),
        (1, 1),
        "one check: the notes data read and checked once"
    );
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.history, Some(History::Same));
}

/// Q2: a refused backup is never compared, so its preview carries no history.
#[test]
fn a_refused_backup_has_no_history() {
    let (store, _) = support::store(2);
    let strict = Strict {
        inner: SampleFragment::notes(),
        n: 1,
    };
    let tasks = SampleFragment::tasks();
    let bytes = archive(&[&strict, &tasks]);
    let preview =
        restore_preview(&store.snapshot(), &mut source(&bytes), &[&strict, &tasks]).unwrap();
    assert!(matches!(preview.checked, Checked::Refused(_)));
    assert_eq!(preview.history, None);
}

/// The streaming review's amendment: the preview reads a backup file through the same source, which the
/// check streams (the streaming design, 4.1).
#[test]
fn the_preview_reads_a_backup_file() {
    let (store, _) = support::store(2);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthetic-backup.zip");
    std::fs::write(&path, backup_of(&store)).unwrap();
    let mut file = std::fs::File::open(&path).unwrap();
    let (notes, tasks) = support::fragments();
    let preview = restore_preview(&store.snapshot(), &mut file, &[&notes, &tasks]).unwrap();
    assert_eq!(preview.checked, Checked::Ready);
    assert_eq!(preview.history, Some(History::Same));
}

/// A test double for a backup file cut short after its length was read: it states one byte more
/// than it holds. Created directly in the test; neither the fake nor a real file stays in this state.
struct CutShort(Cursor<Vec<u8>>);

impl Read for CutShort {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Seek for CutShort {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

impl ArchiveSource for CutShort {
    fn byte_len(&self) -> std::io::Result<u64> {
        Ok(self.0.get_ref().len() as u64 + 1)
    }
}

/// D91-B (break: the length read not compared): a source that reads shorter than its stated length
/// is damaged, never checked as the part that was read, even when that part is a whole archive.
#[test]
fn a_source_that_reads_shorter_than_its_length_is_damaged() {
    let (store, _) = support::store(2);
    let (notes, tasks) = support::fragments();
    let mut cut = CutShort(source(&backup_of(&store)));
    assert_eq!(
        restore_preview(&store.snapshot(), &mut cut, &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// A test double for a backup file that states `len` bytes and counts every read, holding a small
/// archive whatever it states. Created directly in the test: no real file this size is made.
struct Stated {
    inner: Cursor<Vec<u8>>,
    len: u64,
    reads: u32,
}

impl Read for Stated {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.reads += 1;
        self.inner.read(buf)
    }
}

impl Seek for Stated {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl ArchiveSource for Stated {
    fn byte_len(&self) -> std::io::Result<u64> {
        Ok(self.len)
    }
}

/// D159 and D168, the streaming design step 1 (breaks: the length not checked before opening; the limit
/// read as "below"; the archive-overhead allowance dropped): a source longer than D159's 2 GiB total plus
/// D168's 64 MiB archive overhead is refused, `BackupDamaged`, before a byte is read, so the central
/// directory is bounded before anything is allocated on it. One at exactly that length is read (and then
/// refused, being shorter than it states).
#[test]
fn a_file_larger_than_the_total_and_envelope_is_refused_before_opening() {
    const D168_LIMIT: u64 = (2048 + 64) * 1024 * 1024;
    let (store, _) = support::store(2);
    let (notes, tasks) = support::fragments();
    let bytes = backup_of(&store);
    let mut over = Stated {
        inner: source(&bytes),
        len: D168_LIMIT + 1,
        reads: 0,
    };
    assert_eq!(
        restore_preview(&store.snapshot(), &mut over, &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
    assert_eq!(over.reads, 0, "over the limit: refused before reading");
    let mut at = Stated {
        inner: source(&bytes),
        len: D168_LIMIT,
        reads: 0,
    };
    assert_eq!(
        restore_preview(&store.snapshot(), &mut at, &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
    assert!(at.reads > 0, "at the limit: the source is read");
}

/// The streaming design, step 5 (break: the digest comparison dropped): a fragment's data with one
/// character changed, its length, record count and ZIP CRC all still right, is refused by its SHA-256,
/// and what was parsed from it is never checked or used.
#[test]
fn an_entry_whose_digest_differs_is_refused_and_its_parse_unused() {
    let (store, _) = support::store(2);
    let bytes = backup_of(&store);
    let path = "data/sample-notes.json";
    let mut changed = support::entries(&bytes);
    let slot = changed.iter_mut().find(|(n, _)| n == path).unwrap();
    let text = String::from_utf8(slot.1.clone()).unwrap();
    slot.1 = text
        .replacen("synthetic note 0", "synthetic note 9", 1)
        .into_bytes();
    assert_eq!(slot.1.len(), text.len());
    let mut rebuilt = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in &changed {
        rebuilt
            .start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut rebuilt, content).unwrap();
    }
    let tampered = rebuilt.finish().unwrap().into_inner();
    let notes = Counted {
        inner: SampleFragment::notes(),
        counted: Cell::new(0),
        validated: Cell::new(0),
    };
    let tasks = SampleFragment::tasks();
    assert_eq!(
        check_backup(&mut source(&tampered), &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
    assert_eq!(
        (notes.counted.get(), notes.validated.get()),
        (0, 0),
        "the parse is never counted or checked"
    );
}

/// The owner's texts for the store data's rules, word for word (owner decision D170: owner-text
/// batch 2, items A1 to A6, with A6 option (a), the warning naming the members).
const STOREVAL_TEXTS: [(&str, &str); 6] = [
    (
        "STOREVAL-01",
        "This backup is missing its store information.",
    ),
    (
        "STOREVAL-02",
        "This backup's store information is not in the form Meep expects.",
    ),
    ("STOREVAL-03", "This backup's account ID is not valid."),
    (
        "STOREVAL-04",
        "This backup's store information names a different account than the rest of the backup.",
    ),
    (
        "STOREVAL-05",
        "This backup's store information names a different format than the rest of the backup.",
    ),
    (
        "STOREVAL-06",
        "This backup holds information this version of Meep can't restore: { $members }. If you continue, that information is left out. To keep it, update Meep first.",
    ),
];

/// D170, NAMING.md `<DOMAIN>VAL-NN` (breaks: a text that is not the owner's; the texts still marked
/// Proposed): the archive-format contract documents each store data rule under its STOREVAL id with
/// the owner's Confirmed text, word for word, and no rule keeps its old `STORE-nn` id.
#[test]
fn the_store_data_rules_carry_the_confirmed_texts() {
    let contract = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/002-foundation/contracts/backup-archive-format.md"
    ))
    .unwrap();
    let header = contract
        .lines()
        .find(|line| line.starts_with("| Rule | Check | Kind | Location | Text"))
        .expect("the store data rule table");
    assert!(header.contains("**Confirmed (D170)**"), "{header}");
    let rows: Vec<(String, String)> = contract
        .lines()
        .filter(|line| line.starts_with("| `STOREVAL-"))
        .map(|line| {
            let cells: Vec<&str> = line.trim_end_matches(" |").split(" | ").collect();
            let id = cells[0].trim_start_matches("| ").trim_matches('`');
            let text = cells[cells.len() - 1].trim_matches('"');
            (id.to_string(), text.to_string())
        })
        .collect();
    let expected: Vec<(String, String)> = STOREVAL_TEXTS
        .iter()
        .map(|(id, text)| (id.to_string(), text.to_string()))
        .collect();
    assert_eq!(rows, expected);
    assert!(!contract.contains("`STORE-0"), "an old STORE-nn id is left");
}

/// The notes fragment under another id, to give a reader an id the writer would refuse (FRAG-01).
struct Renamed {
    inner: SampleFragment,
    id: &'static str,
}

impl BackupFragment for Renamed {
    fn fragment_id(&self) -> &str {
        self.id
    }
    fn fragment_version(&self) -> FormatVersion {
        self.inner.fragment_version()
    }
    fn addresses(&self) -> Vec<meep_core::address::Address> {
        self.inner.addresses()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        self.inner.record_count(data)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<meep_core::ids::RecordId>> {
        self.inner.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        self.inner.export(snapshot)
    }
    fn schema(&self) -> Value {
        self.inner.schema()
    }
    fn readme_section(&self) -> String {
        self.inner.readme_section()
    }
    fn validate(&self, data: &Value) -> Vec<Problem> {
        self.inner.validate(data)
    }
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        self.inner.unknown_members(data)
    }
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        self.inner.apply(data, sink)
    }
}

/// What the preview's check and the import make of a good backup read with a fragment called `id`:
/// the check's result, the import's result, and how many records the import wrote.
fn read_with_id(id: &'static str) -> (Result<Checked, Error>, Result<(), Error>, usize) {
    let bytes = sample();
    let (_, tasks) = support::fragments();
    let named = Renamed {
        inner: SampleFragment::notes(),
        id,
    };
    let checked = check_backup(&mut source(&bytes), &[&named, &tasks]);
    let sink = FakeRestoreSink::new();
    let mut src = source(&bytes);
    let fragments: [&dyn BackupFragment; 2] = [&named, &tasks];
    let imported = StreamingImport::new(&mut src, &fragments)
        .import(&sink, &FakeOldHistory::at(support::taken_at()))
        .map(|_| ());
    (checked, imported, sink.records().len())
}

/// FRAG-01 (break: the reader does not apply the writer's id rule): a reserved id is refused when
/// read, in the preview's check and in the import, with the writer's error, and nothing is written.
#[test]
fn a_reserved_fragment_id_is_refused_when_read() {
    for id in ["store", "manifest"] {
        let (checked, imported, written) = read_with_id(id);
        assert_eq!(checked, Err(Error::BackupBuildRefused), "check of {id}");
        assert_eq!(imported, Err(Error::BackupBuildRefused), "import of {id}");
        assert_eq!(written, 0, "records written for {id}");
    }
}

/// FRAG-01: the preview refuses it too, and the same ids as the writer's rule: capitals and Unicode
/// look-alikes are malformed ids, which the writer refuses.
#[test]
fn the_preview_refuses_what_the_writer_refuses() {
    for id in ["store", "manifest", "Store", "MANIFEST", "st\u{43e}re"] {
        let named = Renamed {
            inner: SampleFragment::notes(),
            id,
        };
        let (store, _) = support::store(2);
        let result = restore_preview(&store.snapshot(), &mut source(&sample()), &[&named]);
        assert_eq!(
            result.err(),
            Some(Error::BackupBuildRefused),
            "preview of {id}"
        );
    }
}

/// FRAG-01: a similar, allowed id is not refused by this rule: `stores` reads as any other
/// fragment (here, one the backup does not hold), and `Store` is refused as the writer refuses it.
#[test]
fn a_similar_allowed_fragment_id_is_not_refused() {
    let (checked, imported, _) = read_with_id("stores");
    assert_ne!(checked, Err(Error::BackupBuildRefused));
    assert_ne!(imported, Err(Error::BackupBuildRefused));
    let (checked, imported, _) = read_with_id("Store");
    assert_eq!(checked, Err(Error::BackupBuildRefused));
    assert_eq!(imported, Err(Error::BackupBuildRefused));
}
