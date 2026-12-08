//! Checking a backup before a restore, writing nothing (spec 002 T094, T143; FR-017, FR-019,
//! FR-039; D91-B; WDP-7c Revision 2, wave 7c1). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::build_archive;
use meep_backup::restore_check::{
    Checked, PROBLEM_LIMIT, UNKNOWN_FRAGMENT, check_backup, restore_preview, store_is_empty,
};
use meep_backup::verify::verify_bytes;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{BackupFragment, FormatVersion, LogHead, Problem, Snapshot};
use meep_core::messages::MessageId;
use meep_core::ports::RecordStore;
use meep_core::testing::SampleFragment;
use serde_json::Value;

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
    fn apply(&self, data: &Value, store: &dyn RecordStore) -> Result<(), Error> {
        self.inner.apply(data, store)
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
    fn left_out(&self) -> u64 {
        self.inner.left_out()
    }
    fn key_destroyed(&self) -> &[meep_core::ids::RecordId] {
        self.inner.key_destroyed()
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

fn sample() -> Vec<u8> {
    let (notes, tasks) = support::fragments();
    archive(&[&notes, &tasks])
}

#[test]
fn a_good_backup_is_ready() {
    let (notes, tasks) = support::fragments();
    assert_eq!(
        check_backup(&sample(), &[&notes, &tasks]),
        Ok(Checked::Ready)
    );
}

/// FR-019 (break: an unknown fragment skipped): a fragment this Meep does not know is reported
/// by name, and the restore is refused, never dropped silently.
#[test]
fn an_unknown_fragment_is_reported_by_name() {
    let (notes, _) = support::fragments();
    let Ok(Checked::Refused(report)) = check_backup(&sample(), &[&notes]) else {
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
    let Ok(Checked::Refused(report)) = check_backup(&bytes, &fragments) else {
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
    let Ok(Checked::Refused(report)) = check_backup(&bytes, &[&notes, &tasks]) else {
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

/// D91-B (break: a damaged archive reported as a refusal): a damaged archive is
/// `BackupDamaged`, never a problem list.
#[test]
fn a_damaged_backup_is_backup_damaged() {
    let (notes, tasks) = support::fragments();
    let mut bytes = sample();
    let at = bytes.len() / 2;
    bytes[at] ^= 0x01;
    assert_eq!(
        check_backup(&bytes, &[&notes, &tasks]),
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
    let preview = restore_preview(&snapshot, &sample(), &[&notes, &tasks]).unwrap();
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
        let Ok(Checked::Refused(report)) = check_backup(&bytes, reader) else {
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
        check_backup(&newer, &[&notes, &tasks]),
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
        check_backup(&unlisted, &[&notes, &tasks]),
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
        check_backup(&repeated, &[&notes, &tasks]),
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
        check_backup(&bytes, &[&notes, &tasks]),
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
        check_backup(&bytes, &[&notes, &tasks]),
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
        check_backup(&bytes, &[&notes, &tasks]),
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
        check_backup(&bytes, &[&notes, &tasks]),
        Err(Error::BackupDamaged)
    );
}

/// FR-017: the preview says whether "Replace everything" is needed, and writes nothing.
#[test]
fn the_preview_says_whether_replace_everything_is_needed() {
    let (notes, tasks) = support::fragments();
    let bytes = sample();
    let (empty, _) = support::store(0);
    let preview = restore_preview(&empty.snapshot(), &bytes, &[&notes, &tasks]).unwrap();
    assert_eq!(preview.checked, Checked::Ready);
    assert!(!preview.needs_replace_everything);

    let (full, _) = support::store(1);
    let before = (full.list(None), full.snapshot().log_head());
    let preview = restore_preview(&full.snapshot(), &bytes, &[&notes, &tasks]).unwrap();
    assert!(preview.needs_replace_everything);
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
        check_backup(&bytes, &[&notes, &tasks]),
        Err(Error::BackupTooNew)
    );
}
