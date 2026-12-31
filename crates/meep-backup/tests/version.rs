//! Reading a manifest (spec 002 T087, T144 per-fragment versions; FR-039, CHK042, FOUND-05, owner
//! decisions D91-B and D127-A): a greater major version, of the format or of a fragment, is refused
//! and nothing is guessed; a greater minor is read and unknown members are ignored; a manifest that
//! does not read is damaged, never a panic or an internal error.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::{build_archive, check_fragment_versions, read_archive_manifest, read_manifest};
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion};
use meep_core::messages::MessageId;
use meep_core::testing::SampleFragment;
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use support::{README, json, store};

/// A manifest as Meep writes it, with `notes` declaring `version`.
fn manifest_with(version: FormatVersion) -> Value {
    let (store, _) = store(2);
    let notes = SampleFragment::notes().with_version(version);
    let tasks = SampleFragment::tasks();
    let archive = build_archive(&store.snapshot(), &[&notes, &tasks], README).unwrap();
    json(&archive, "manifest.json")
}

fn manifest() -> Value {
    manifest_with(FormatVersion::new(1, 0))
}

/// Read `manifest` as a restore will: the format first, then each fragment's version against
/// `notes`, the only fragment this reader registers.
fn read(manifest: &Value, notes: &SampleFragment) -> Result<(), Error> {
    let fragments: [&dyn BackupFragment; 1] = [notes];
    let read = read_manifest(manifest.to_string().as_bytes())?;
    check_fragment_versions(&read, &fragments)
}

#[test]
fn the_manifest_carries_the_format_version() {
    let (store, _) = store(2);
    let notes = SampleFragment::notes();
    let archive = build_archive(&store.snapshot(), &[&notes], README).unwrap();
    let manifest = read_archive_manifest(&archive).unwrap();
    assert_eq!(manifest.format_version, "1.0");
    assert_eq!(meep_backup::FORMAT_VERSION, FormatVersion::new(1, 0));
}

#[test]
fn a_newer_major_format_is_refused_with_restore_version_too_new() {
    let mut newer = manifest();
    newer["format_version"] = json!("2.0");
    assert_eq!(
        read(&newer, &SampleFragment::notes()),
        Err(Error::BackupTooNew)
    );
    assert_eq!(
        Error::BackupTooNew.message().map(|m| m.id),
        Some(MessageId::RestoreVersionTooNew)
    );
    // Nothing is guessed: a newer major that does not parse as 1.0 is still too new, not damaged.
    let other = json!({ "format_version": "2.0", "files": "laid out another way" });
    assert_eq!(
        read(&other, &SampleFragment::notes()),
        Err(Error::BackupTooNew)
    );
}

#[test]
fn a_newer_minor_format_is_read_and_unknown_members_are_ignored() {
    let mut newer = manifest();
    newer["format_version"] = json!("1.7");
    newer["added_in_1_7"] = json!({ "anything": [1, 2, 3] });
    newer["features"][0]["added_in_1_7"] = json!(true);
    newer["files"][0]["added_in_1_7"] = json!("x");
    let read = read_manifest(newer.to_string().as_bytes()).unwrap();
    assert_eq!(read.format_version, "1.7");
    assert_eq!(read.features.len(), 2);
}

/// The format reads; only the fragment's own version is too new (CHK042), and
/// `check_fragment_versions` is the one place that judges it.
#[test]
fn a_newer_major_fragment_is_refused() {
    let written = manifest_with(FormatVersion::new(2, 0));
    let read_alone = read_manifest(written.to_string().as_bytes()).unwrap();
    assert_eq!(read_alone.features[0].fragment_version, "2.0");
    assert_eq!(
        read(&written, &SampleFragment::notes()),
        Err(Error::BackupTooNew)
    );
}

#[test]
fn an_older_fragment_version_is_read() {
    let written = manifest_with(FormatVersion::new(1, 0));
    let reader = SampleFragment::notes().with_version(FormatVersion::new(2, 0));
    assert_eq!(read(&written, &reader), Ok(()));
}

/// CHK042 is silent on a newer fragment minor; owner decision D127-A applies the format's own
/// rule (FR-039): it is read.
#[test]
fn a_newer_minor_fragment_is_read() {
    let written = manifest_with(FormatVersion::new(1, 3));
    assert_eq!(read(&written, &SampleFragment::notes()), Ok(()));
}

/// A fragment no registered feature matches is read here and reported by name at restore (T094).
#[test]
fn a_fragment_this_meep_does_not_know_is_left_for_the_restore() {
    let written = manifest_with(FormatVersion::new(9, 0));
    let read = read_manifest(written.to_string().as_bytes()).unwrap();
    assert_eq!(check_fragment_versions(&read, &[]), Ok(()));
}

#[test]
fn format_versions_parse_strictly() {
    for good in ["0.1", "1.0", "10.20", "65535.0"] {
        let v = FormatVersion::parse(good).unwrap();
        assert_eq!(v.to_string(), good);
    }
    for bad in [
        "", "1", "1.", ".1", "1.0.0", "01.0", "1.00", "-1.0", "+1.0", "1.x", " 1.0", "65536.0",
    ] {
        assert_eq!(FormatVersion::parse(bad), None, "{bad:?}");
    }
}

/// PL-64: every way a manifest can fail to read lands on the one damaged outcome (D91-B).
#[test]
fn each_damaged_manifest_is_refused_the_same_way() {
    let good = manifest();
    let mut cases: Vec<(&str, Vec<u8>)> = vec![
        ("not UTF-8", vec![0xff, 0xfe, b'{']),
        ("not JSON", b"{ not json".to_vec()),
    ];
    let mut edit = |label, change: &dyn Fn(&mut Value)| {
        let mut m = good.clone();
        change(&mut m);
        cases.push((label, m.to_string().into_bytes()));
    };
    edit("format_version missing", &|m| {
        m.as_object_mut().unwrap().remove("format_version");
    });
    edit("format_version malformed", &|m| {
        m["format_version"] = json!("1")
    });
    edit("format_version not text", &|m| {
        m["format_version"] = json!(1.0)
    });
    edit("a member of the wrong type", &|m| m["files"] = json!("x"));
    edit("kind unknown", &|m| m["kind"] = json!("partial-backup"));
    edit("as_of not RFC 3339", &|m| m["as_of"] = json!("22 Nov 2026"));
    edit("as_of after the last year of UTC", &|m| {
        m["as_of"] = json!("9999-12-31T23:59:59-01:00")
    });
    edit("as_of before the first year of UTC", &|m| {
        m["as_of"] = json!("0000-01-01T00:00:00+01:00")
    });
    edit("account_id not an ID", &|m| m["account_id"] = json!("abc"));
    edit("head hash too short", &|m| {
        m["change_log_head"]["hash"] = json!("ab".repeat(31) + "a")
    });
    edit("file hash in capitals", &|m| {
        let upper = m["files"][0]["sha256"].as_str().unwrap().to_uppercase();
        m["files"][0]["sha256"] = json!(upper);
    });
    edit("negative count", &|m| {
        m["features"][0]["record_count"] = json!(-1)
    });
    edit("count too large", &|m| {
        m["features"][0]["record_count"] = json!(1e30)
    });
    edit("fragment version malformed", &|m| {
        m["features"][0]["fragment_version"] = json!("v1")
    });
    for (label, bytes) in cases {
        assert_eq!(read_manifest(&bytes), Err(Error::BackupDamaged), "{label}");
    }
    assert_eq!(
        Error::BackupDamaged.message().map(|m| m.id),
        Some(MessageId::RestoreBackupDamaged)
    );
}

/// FOUND-10: an owner backup always records the change-log head; one without it is damaged.
#[test]
fn an_owner_backup_without_a_head_is_damaged() {
    let mut headless = manifest();
    headless.as_object_mut().unwrap().remove("change_log_head");
    assert_eq!(
        read_manifest(headless.to_string().as_bytes()),
        Err(Error::BackupDamaged)
    );
}

/// `manifest()` as a rescue backup's.
fn rescue_manifest() -> Value {
    let mut rescue = manifest();
    let held: u64 = rescue["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["record_count"].as_u64().unwrap())
        .sum();
    rescue["kind"] = json!("rescue-backup");
    rescue.as_object_mut().unwrap().remove("change_log_head");
    rescue["rescue"] = json!({
        "record_count": held,
        "left_out": [{"reason": "a-reason-of-a-newer-minor"}],
        "record_warnings": {"count": 0, "records": []},
        "warning": {"message_id": "synthetic-warning", "unreadable": "synthetic"}
    });
    rescue
}

/// A rescue backup's old history is not verified, so its manifest carries no head (7e, D131). A reason this
/// Meep does not know reads (FR-039).
#[test]
fn a_rescue_backup_manifest_has_no_head() {
    let read = read_manifest(rescue_manifest().to_string().as_bytes()).unwrap();
    assert_eq!(read.change_log_head, None);
    assert_eq!(
        read.rescue.unwrap().left_out[0].reason,
        "a-reason-of-a-newer-minor"
    );
}

/// FR-030, D91-B: a rescue backup that does not say what it left out, claims a head, or counts its records
/// wrongly is damaged, and so is an owner backup with a rescue section.
#[test]
fn a_manifest_that_mixes_the_two_kinds_is_damaged() {
    let head = manifest()["change_log_head"].clone();
    let section = rescue_manifest()["rescue"].clone();
    let without_section = |mut m: Value| {
        m.as_object_mut().unwrap().remove("rescue");
        m
    };
    let with = |mut m: Value, member: &str, value: &Value| {
        m[member] = value.clone();
        m
    };
    let mut wrong_count = rescue_manifest();
    wrong_count["rescue"]["record_count"] = json!(9999);
    let mixed = [
        ("no section", without_section(rescue_manifest())),
        ("a head", with(rescue_manifest(), "change_log_head", &head)),
        ("a wrong count", wrong_count),
        ("an owner backup's", with(manifest(), "rescue", &section)),
    ];
    for (what, m) in mixed {
        assert_eq!(
            read_manifest(m.to_string().as_bytes()),
            Err(Error::BackupDamaged),
            "{what}"
        );
    }
}

#[test]
fn an_archive_without_a_readable_manifest_is_damaged() {
    assert_eq!(
        read_archive_manifest(b"not a zip at all"),
        Err(Error::BackupDamaged)
    );
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "READ-ME-FIRST.txt",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(README.as_bytes()).unwrap();
    let without = zip.finish().unwrap().into_inner();
    assert_eq!(read_archive_manifest(&without), Err(Error::BackupDamaged));
}

#[test]
fn a_manifest_entry_over_the_limit_is_damaged_even_with_a_valid_prefix() {
    // A valid manifest padded with spaces to one byte past the 16 MiB limit, then junk: a reader
    // that stops at the limit, or reads past it without checking, parses the valid prefix and
    // misses the junk (Codex P2 on #119). The whole entry is over the limit, so it is damaged.
    const LIMIT: usize = 16 * 1024 * 1024;
    let mut bytes = manifest().to_string().into_bytes();
    bytes.resize(LIMIT + 1, b' ');
    bytes.push(b'x');
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "manifest.json",
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )
    .unwrap();
    zip.write_all(&bytes).unwrap();
    let oversized = zip.finish().unwrap().into_inner();
    assert_eq!(read_archive_manifest(&oversized), Err(Error::BackupDamaged));
}
