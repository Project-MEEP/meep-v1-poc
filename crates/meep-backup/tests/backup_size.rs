//! A backup that would pass the reader's size limit is refused before anything is written, with its
//! own message, and one from 80 percent of a limit on is written with a warning (issue #177 variant a;
//! owner decision 2026-12-29, "warn now, raise later"; CWE-400 limits D159 and D168). Both limits count:
//! the largest data part and the whole. The limits are small here, set one byte from the measured sizes of a
//! synthetic backup, so no test needs gigabytes. Run with `--features failpoints`. Synthetic values only.

#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::{BackupOutcome, SizeLimits, write_backup_within};
use meep_core::errors::Error;
use meep_core::messages::MessageId;
use std::path::Path;

const HUGE: u64 = u64::MAX / 200;

/// A backup of the synthetic store into `dir` under `limits`.
fn backup(dir: &Path, limits: SizeLimits) -> Result<BackupOutcome, Error> {
    let (store, clock) = support::store(40);
    let (notes, tasks) = support::fragments();
    write_backup_within(
        &store.snapshot(),
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir,
        limits,
    )
}

/// The sizes a backup of the synthetic store has: the largest data part and the whole (uncompressed, as
/// the reader's limits count them), read back from a backup written with limits no test reaches.
fn measured() -> (u64, u64) {
    let dir = tempfile::tempdir().unwrap();
    let outcome = backup(
        dir.path(),
        SizeLimits {
            data: HUGE,
            total: HUGE,
        },
    )
    .unwrap();
    let bytes = std::fs::read(dir.path().join(outcome.file_name)).unwrap();
    let entries = support::entries(&bytes);
    let part = entries
        .iter()
        .filter(|(name, _)| name.starts_with("data/"))
        .map(|(_, content)| content.len() as u64)
        .max()
        .unwrap();
    let whole = entries
        .iter()
        .map(|(_, content)| content.len() as u64)
        .sum();
    (part, whole)
}

fn within(data: u64, total: u64) -> SizeLimits {
    SizeLimits { data, total }
}

fn warning(outcome: &BackupOutcome) -> Option<String> {
    let found: Vec<_> = outcome
        .messages
        .iter()
        .filter(|m| m.id == MessageId::BackupNearlyTooLarge)
        .collect();
    assert!(found.len() <= 1, "at most one warning: {found:?}");
    found.first().map(|m| {
        assert_eq!(m.args.len(), 1);
        assert_eq!(m.args[0].0, "percent");
        m.args[0].1.clone()
    })
}

/// The name the synthetic backup gets (the clock is fixed, so it is the same on every run).
fn its_file_name() -> String {
    let dir = tempfile::tempdir().unwrap();
    let limits = SizeLimits {
        data: HUGE,
        total: HUGE,
    };
    backup(dir.path(), limits).unwrap().file_name
}

/// A backup over the limit gives the new error and writes nothing: no backup file, no partial of its
/// own. An earlier backup of the very same name stays byte for byte as it was. A stale partial of that
/// name, left by an earlier crash, is removed by step 1's sweep (D103-A), which runs before any size
/// is known; that is the one thing a refused attempt changes, and it is the sweep every attempt
/// makes, not a write of this one. (Planted fault: the early check removed, so the backup is written
/// and the reader's check refuses it late as `BackupFailed`; or the sweep skipped.)
#[test]
fn a_backup_over_the_limit_is_refused_and_leaves_nothing() {
    let (part, whole) = measured();
    let name = its_file_name();
    for limits in [within(HUGE, whole - 1), within(part - 1, HUGE)] {
        let dir = tempfile::tempdir().unwrap();
        let earlier = dir.path().join(&name);
        std::fs::write(&earlier, b"synthetic earlier backup of the same name").unwrap();
        let stale = dir.path().join(format!("{name}.partial"));
        std::fs::write(&stale, b"synthetic stale partial").unwrap();
        let result = backup(dir.path(), limits);
        assert_eq!(
            result.unwrap_err(),
            Error::BackupTooLarge { records_fit: false }
        );
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(
            left,
            std::slice::from_ref(&name),
            "no new file and no partial remain"
        );
        assert_eq!(
            std::fs::read(&earlier).unwrap(),
            b"synthetic earlier backup of the same name"
        );
        assert!(
            !stale.exists(),
            "the stale partial is swept, as in any attempt"
        );
    }
}

/// The refusal has its own code and message, which carries the code. (Planted fault: the old
/// `BackupFailed`, whose text says "try again".)
#[test]
fn the_refusal_has_its_own_code_and_message() {
    assert_eq!(
        Error::BackupTooLarge { records_fit: false }.diagnostic_code(),
        "E-BACKUP-TOO-LARGE"
    );
    let message = Error::BackupTooLarge { records_fit: false }
        .message()
        .unwrap();
    assert_eq!(message.id, MessageId::BackupTooLarge);
    assert_eq!(message.args, [("code", "E-BACKUP-TOO-LARGE".to_string())]);
}

/// Exactly at a limit passes, one byte over fails, for each limit on its own. (Planted fault: `>`
/// against `>=`, or `<` against `<=`, at either border.)
#[test]
fn exactly_at_each_limit_passes_and_one_byte_over_fails() {
    let (part, whole) = measured();
    let dir = tempfile::tempdir().unwrap();
    assert!(backup(dir.path(), within(part, HUGE)).is_ok());
    let dir = tempfile::tempdir().unwrap();
    assert!(backup(dir.path(), within(HUGE, whole)).is_ok());
    let dir = tempfile::tempdir().unwrap();
    assert!(backup(dir.path(), within(part, whole)).is_ok());
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        backup(dir.path(), within(part - 1, whole)).unwrap_err(),
        Error::BackupTooLarge { records_fit: false }
    );
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        backup(dir.path(), within(part, whole - 1)).unwrap_err(),
        Error::BackupTooLarge { records_fit: false }
    );
}

/// Whole percent of `limit` that `used` is, rounded down: the rule the warning states, written out again.
fn percent(used: u64, limit: u64) -> String {
    (u128::from(used) * 100 / u128::from(limit)).to_string()
}

/// A limit that `used` fills to exactly 80 percent or just above it (the largest limit that still warns).
fn limit_at_80(used: u64) -> u64 {
    used * 5 / 4
}

/// Just under 80 percent of a limit gives no warning; at 80 it does, for each limit on its own.
/// (Planted fault: the old start at 50 percent, or only one of the two limits looked at.)
#[test]
fn the_warning_starts_at_80_percent_of_either_limit() {
    let (part, whole) = measured();
    assert!(
        part >= 20 && whole >= 20,
        "big enough for the rounding below"
    );
    for (under, at, used, limit) in [
        (
            within(limit_at_80(part) + 1, HUGE),
            within(limit_at_80(part), HUGE),
            part,
            limit_at_80(part),
        ),
        (
            within(HUGE, limit_at_80(whole) + 1),
            within(HUGE, limit_at_80(whole)),
            whole,
            limit_at_80(whole),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let outcome = backup(dir.path(), under).unwrap();
        assert_eq!(warning(&outcome), None);
        let dir = tempfile::tempdir().unwrap();
        let outcome = backup(dir.path(), at).unwrap();
        let said = warning(&outcome).unwrap();
        assert_eq!(said, percent(used, limit));
        assert!(said.parse::<u8>().unwrap() >= 80);
    }
}

/// Half of a limit, which used to warn, says nothing now. (Planted fault: the start left at 50 percent.)
#[test]
fn half_of_a_limit_gives_no_warning() {
    let (part, whole) = measured();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        warning(&backup(dir.path(), within(2 * part, 2 * whole)).unwrap()),
        None
    );
}

/// The warning goes with a backup that was written: the file is there and reads back. It is no
/// error. (Planted fault: the warning turned into an error.)
#[test]
fn a_warned_backup_is_written() {
    let (_, whole) = measured();
    let dir = tempfile::tempdir().unwrap();
    let outcome = backup(dir.path(), within(HUGE, whole + 1)).unwrap();
    assert_eq!(warning(&outcome).as_deref(), Some("99"));
    assert!(dir.path().join(&outcome.file_name).is_file());
    let (notes, tasks) = support::fragments();
    meep_backup::verify::verify_file(&dir.path().join(&outcome.file_name), &[&notes, &tasks])
        .unwrap();
}

/// The percentage is of whichever limit is closest, rounded down, and a written backup never says
/// 100. (Planted fault: the first limit or the last one used, rounding up; 99 and 100 are checked here and in
/// `a_warned_backup_is_written`.)
#[test]
fn the_percentage_is_of_the_closest_limit_rounded_down_and_never_100() {
    let (part, whole) = measured();
    assert!(
        part >= 600 && whole >= 600,
        "the synthetic backup is big enough for the rounding below"
    );
    // Data limit at about 90 percent used, total limit at about 30: the data limit is the closest.
    let (data, total) = (part * 10 / 9, whole * 3);
    let dir = tempfile::tempdir().unwrap();
    let outcome = backup(dir.path(), within(data, total)).unwrap();
    assert_eq!(warning(&outcome), Some(percent(part, data)));
    // The other way round.
    let (data, total) = (part * 3, whole * 10 / 9);
    let dir = tempfile::tempdir().unwrap();
    let outcome = backup(dir.path(), within(data, total)).unwrap();
    assert_eq!(warning(&outcome), Some(percent(whole, total)));
    // Exactly at both limits: 100 would say it is refused, and it was written.
    let dir = tempfile::tempdir().unwrap();
    let outcome = backup(dir.path(), within(part, whole)).unwrap();
    assert_eq!(warning(&outcome).as_deref(), Some("99"));
}

/// The warning comes after `backup-made` and before the changes-after pair.
#[test]
fn the_warning_follows_backup_made() {
    let (_, whole) = measured();
    let dir = tempfile::tempdir().unwrap();
    let outcome = backup(dir.path(), within(HUGE, whole)).unwrap();
    let ids: Vec<_> = outcome.messages.iter().map(|m| m.id).collect();
    assert_eq!(
        ids,
        [
            MessageId::BackupNotEncryptedWarning,
            MessageId::BackupMade,
            MessageId::BackupNearlyTooLarge,
        ]
    );
}

/// A small backup under the real limits has no warning and is written as before.
#[test]
fn under_the_real_limits_a_small_backup_has_no_warning() {
    let (store, clock) = support::store(2);
    let (notes, tasks) = support::fragments();
    let dir = tempfile::tempdir().unwrap();
    let outcome = meep_backup::write_backup(
        &store.snapshot(),
        &[&notes, &tasks],
        &store,
        clock.as_ref(),
        dir.path(),
    )
    .unwrap();
    assert_eq!(warning(&outcome), None);
}

/// Only `data/` entries count against the data limit: a small store, whose read-me is larger than its
/// largest data part, fits at exactly that part's size. (Planted fault: every entry judged as data.)
#[test]
fn the_read_me_and_the_schemas_do_not_count_against_the_data_limit() {
    let (store, clock) = support::store(1);
    let (notes, tasks) = support::fragments();
    let write = |limits| {
        let dir = tempfile::tempdir().unwrap();
        write_backup_within(
            &store.snapshot(),
            &[&notes, &tasks],
            &store,
            clock.as_ref(),
            dir.path(),
            limits,
        )
        .map(|outcome| std::fs::read(dir.path().join(outcome.file_name)).unwrap())
    };
    let entries = support::entries(&write(within(HUGE, HUGE)).unwrap());
    let largest = |data: bool| {
        entries
            .iter()
            .filter(|(name, _)| name.starts_with("data/") == data)
            .map(|(_, content)| content.len() as u64)
            .max()
            .unwrap()
    };
    assert!(
        largest(false) > largest(true),
        "the setup must tell them apart"
    );
    assert!(write(within(largest(true), HUGE)).is_ok());
}
