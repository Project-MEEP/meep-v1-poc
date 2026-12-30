//! T101, M1: a rescue backup stopped hard at every point (as `crash/backup.rs` does for an ordinary one). A child
//! process is terminated at the failpoint; what it leaves is checked, and the next rescue of the same store,
//! which finds the same damage, leaves exactly one good file and every leftover as it was. These tests prove the order of
//! the steps when a process dies, not what a power loss keeps. Synthetic values only.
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
use meep_backup::verify::verify_file;
use meep_core::ports::Provenance;
use std::path::Path;
use support::child_exit::{OK, REFUSED, TERMINATED};

const FIRST: &str = "2026-12-30T10:00:00Z";
const SECOND: &str = "2026-12-30T11:00:00Z";
const FIRST_FILE: &str = "meep-rescue-backup-20261230T100000Z.zip";
const FIRST_PARTIAL: &str = "meep-rescue-backup-20261230T100000Z.zip.partial";
const SECOND_FILE: &str = "meep-rescue-backup-20261230T110000Z.zip";
/// The writer's chunk: `backup.partial.write` is hit once per chunk.
const CHUNK: u64 = 64 * 1024;

/// A store with a broken history and enough records that do not compress for a backup of two chunks.
fn store() -> Fixture {
    let f = Fixture::new(Case::Healthy);
    let records = f.kit.records();
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    for _ in 0..360 {
        let mut text = String::new();
        while text.len() < 1024 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            text.push_str(&format!("{x:016x}"));
        }
        kit::save(&records, kit::NOTES, &text, Provenance::Entered);
    }
    drop(records);
    damage_kit::break_history(&f.kit.dir, &f.data_key);
    f
}

/// Rescue the store in a child process with the failpoints in `spec`; its exit code.
fn rescue(f: &Fixture, target: &Path, as_of: &str, spec: &str) -> i32 {
    let child = support::launch(
        std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
            .arg("rescue")
            .arg(&f.kit.dir)
            .arg("0")
            .arg(target)
            .arg(as_of)
            .arg(f.kit.dir.with_file_name("keychain.json"))
            .env(meep_core::failpoint::FAILPOINTS_ENV, spec),
    );
    let out = child.wait_with_output().expect("the child ends");
    out.status.code().unwrap_or(-1)
}

fn names(target: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(target)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Stop at `spec`, find `left` in the folder, and rescue again.
fn stopped(spec: &str, left: &[&str]) {
    let f = store();
    let before = damage_kit::store_bytes(&f.kit.dir);
    let target = tempfile::tempdir().unwrap();
    assert_eq!(rescue(&f, target.path(), FIRST, spec), TERMINATED, "{spec}");
    assert_eq!(names(target.path()), left, "{spec}: left by the stop");
    if spec.ends_with("@2") {
        let torn = std::fs::metadata(target.path().join(FIRST_PARTIAL)).unwrap();
        assert_eq!(torn.len(), CHUNK, "{spec}: cut short");
    }
    let leftover = std::fs::read(target.path().join(FIRST_PARTIAL)).unwrap();
    let published = left.contains(&FIRST_FILE);
    let (exit, kept) = if published {
        (REFUSED, FIRST_FILE)
    } else {
        (OK, SECOND_FILE)
    };
    assert_eq!(rescue(&f, target.path(), SECOND, ""), exit, "{spec}: again");
    let mut expected = vec![FIRST_PARTIAL, kept];
    expected.sort();
    assert_eq!(names(target.path()), expected, "{spec}: one good file");
    assert!(
        std::fs::read(target.path().join(FIRST_PARTIAL)).unwrap() == leftover,
        "{spec}: the leftover stays"
    );
    let (notes, tasks) = kit::fragments();
    assert!(
        verify_file(&target.path().join(kept), &[&notes, &tasks]).is_ok(),
        "{spec}"
    );
    assert!(
        damage_kit::store_bytes(&f.kit.dir) == before,
        "{spec}: original"
    );
}

#[test]
fn stopped_before_the_first_write() {
    stopped("backup.partial.write=terminate", &[FIRST_PARTIAL]);
}

#[test]
fn stopped_in_the_middle_of_writing() {
    stopped("backup.partial.write=terminate@2", &[FIRST_PARTIAL]);
}

#[test]
fn stopped_before_the_flush() {
    stopped("backup.partial.sync=terminate", &[FIRST_PARTIAL]);
}

#[test]
fn stopped_after_writing() {
    stopped("backup.partial.written=terminate", &[FIRST_PARTIAL]);
}

#[test]
fn stopped_after_verifying() {
    stopped("backup.verified=terminate", &[FIRST_PARTIAL]);
}

#[test]
fn stopped_before_publishing() {
    stopped("backup.publish=terminate", &[FIRST_PARTIAL]);
}

/// The file has both names.
#[test]
fn stopped_just_after_publishing() {
    stopped("backup.published=terminate", &[FIRST_FILE, FIRST_PARTIAL]);
}
