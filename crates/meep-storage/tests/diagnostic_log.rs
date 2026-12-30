//! The Diagnostic log (spec 002 T132; LOG-01, PLAN-28, FR-027, FR-046, FR-047): encrypted under a
//! key of its own, trimmed oldest first at its cap, and replaced when this key cannot read it.
//! Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::alias::Alias;
use meep_core::detail::PartRole;
use meep_core::errors::{Cause, Error};
use meep_core::log::{self, DiagnosticCode, FieldRef, Level, RuleId, ScriptClass, Shape};
use meep_storage::diagnostic::{DIAGNOSTIC_FILE, DiagnosticLog, SizeCap};
use meep_storage::keys::DataKey;
use std::path::Path;
use std::sync::Arc;

const DATA_KEY: [u8; 32] = [0x5A; 32];

fn open_with(dir: &Path, data_key: [u8; 32], cap: SizeCap) -> DiagnosticLog {
    let key = DataKey::from_bytes(data_key).diagnostic_key().unwrap();
    DiagnosticLog::open(dir, key, cap, Arc::new(support::clock()))
}

fn open(dir: &Path) -> DiagnosticLog {
    open_with(dir, DATA_KEY, SizeCap::default())
}

fn write(log: &DiagnosticLog, error: &Error) {
    log::write(
        |entry| log.append(entry),
        Level::Error,
        error,
        None,
        None,
        None,
        None,
    );
}

fn codes(log: &DiagnosticLog) -> Vec<&'static str> {
    let reading = log.read().expect("the log reads");
    assert_eq!(reading.left_out, 0);
    reading
        .entries
        .iter()
        .map(|logged| logged.entry.event().code())
        .collect()
}

/// Every byte of the log on disk, side files included.
fn raw(dir: &Path) -> Vec<u8> {
    ["", "-wal", "-shm"]
        .iter()
        .filter_map(|side| std::fs::read(dir.join(format!("{DIAGNOSTIC_FILE}{side}"))).ok())
        .flatten()
        .collect()
}

/// #176: the code of a backup that counts as made but could not be flushed can be kept and read.
#[test]
fn an_entry_is_read_back_after_a_restart_with_its_time_and_every_fact() {
    let dir = tempfile::tempdir().unwrap();
    let alias = Alias::new();
    let log = open(dir.path());
    log::write(
        |entry| log.append(entry),
        Level::Warn,
        &Error::StoreFailed {
            cause: Cause::Sqlite(13),
        },
        Some(FieldRef::NamePart {
            index: 1,
            role: PartRole::Family,
        }),
        Some(alias.clone()),
        Some(RuleId::NameVal03),
        Some(Shape {
            grapheme_count: 4,
            byte_count: 5,
            script: ScriptClass::Latin,
            nfc_changed: false,
        }),
    );
    let flush = DiagnosticCode::find("E-BACKUP-FLUSH-UNCONFIRMED").unwrap();
    log::write_code(|entry| log.append(entry), flush);
    drop(log);

    let reading = open(dir.path()).read().unwrap();
    let [first, second] = reading.entries.as_slice() else {
        panic!("two entries, not {}", reading.entries.len());
    };
    assert_eq!(first.at, support::CREATED_AT);
    assert!(!first.from_boot_log);
    assert_eq!(first.entry.level(), Level::Warn);
    assert_eq!(first.entry.event().code(), "E-STORE-WRITE-FAILED");
    assert_eq!(first.entry.cause(), Cause::Sqlite(13));
    assert_eq!(first.entry.record_alias(), Some(&alias));
    assert_eq!(first.entry.rule(), Some(RuleId::NameVal03));
    assert_eq!(first.entry.shape().unwrap().byte_count, 5);
    assert_eq!(second.entry.event().code(), "E-BACKUP-FLUSH-UNCONFIRMED");
}

/// FR-046, FR-047: neither the encrypted bytes, side files included, nor the decrypted rows show
/// what an error carries for its owner message; and the bytes show no code either.
#[test]
fn the_files_hold_no_plaintext_and_the_rows_no_record_id() {
    let dir = tempfile::tempdir().unwrap();
    let id = meep_core::ids::RecordId::new();
    let alias = Alias::new();
    let log = open(dir.path());
    log::write(
        |entry| log.append(entry),
        Level::Error,
        &Error::Unreadable { id },
        None,
        Some(alias.clone()),
        None,
        None,
    );
    let plain = [
        "E-RECORD-UNREADABLE".to_owned(),
        alias.as_str().to_owned(),
        id.to_string(),
        support::CREATED_AT.to_owned(),
        "diagnostic_log".to_owned(),
        "SQLite format 3".to_owned(),
    ];
    let check = |when: &str| {
        let bytes = raw(dir.path());
        assert!(bytes.len() >= 4096, "{when}: there is a log to scan");
        for text in &plain {
            assert!(
                !support::contains(&bytes, text.as_bytes()),
                "{when}: {text}"
            );
        }
    };
    check("open, with its side files");
    let rows = format!("{:?}", log.read().unwrap());
    assert!(rows.contains(alias.as_str()), "the scan can find text");
    assert!(!rows.contains(&id.to_string()));
    drop(log);
    check("closed");
}

/// The Diagnostic log's key is its own: the store's database key does not open it.
#[test]
fn the_stores_database_key_does_not_open_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    write(&log, &Error::Stale);
    drop(log);
    let store_file = dir.path().join(support::STORE_FILE);
    std::fs::rename(dir.path().join(DIAGNOSTIC_FILE), store_file).unwrap();
    let conn = support::keyed(dir.path(), &DATA_KEY);
    let read = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    });
    assert!(read.is_err());
}

/// A log under another data key (an earlier store's, before a restore) is replaced, and the new one
/// says that entries are missing.
#[test]
fn a_log_under_another_key_is_replaced_and_the_gap_is_marked() {
    let dir = tempfile::tempdir().unwrap();
    let old = open(dir.path());
    write(&old, &Error::Stale);
    drop(old);

    let new = open_with(dir.path(), [0x77; 32], SizeCap::default());
    assert_eq!(codes(&new), Vec::<&str>::new());
    write(&new, &Error::NotFound);
    assert_eq!(codes(&new), ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]);
    assert_eq!(new.lost(), 0, "no entry of this run was lost");
    write(&new, &Error::Stale);
    assert_eq!(codes(&new).len(), 3, "a gap is marked once");
}

/// A damaged log never stays in the way: wherever the damage is, entries are kept again.
#[test]
fn a_damaged_log_is_replaced() {
    for damaged_page in [0_usize, 1, 2, 3] {
        let dir = tempfile::tempdir().unwrap();
        let log = open(dir.path());
        write(&log, &Error::Stale);
        drop(log);
        let path = dir.path().join(DIAGNOSTIC_FILE);
        let mut bytes = std::fs::read(&path).unwrap();
        let Some(page) = bytes.chunks_mut(4096).nth(damaged_page) else {
            assert!(
                damaged_page > 1,
                "the log has a schema page and a table page"
            );
            continue;
        };
        page[100..200].fill(0xEE);
        std::fs::write(&path, bytes).unwrap();

        let log = open(dir.path());
        write(&log, &Error::NotFound);
        assert_eq!(log.lost(), 0, "page {damaged_page}");
        assert_eq!(
            codes(&log).last(),
            Some(&"E-RECORD-NOT-FOUND"),
            "page {damaged_page}"
        );
    }
}

/// Bytes the log takes on disk, side files included.
fn size(dir: &Path) -> u64 {
    u64::try_from(raw(dir).len()).unwrap()
}

/// PLAN-28: the oldest rows go first, and the files stay under the cap at every entry.
#[test]
fn the_oldest_entries_go_first_at_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let cap = SizeCap::new(0);
    let log = open_with(dir.path(), DATA_KEY, cap);
    let sqlite = |code| Error::StoreFailed {
        cause: Cause::Sqlite(code),
    };
    const WRITTEN: i32 = 6000;
    for code in 0..WRITTEN {
        write(&log, &sqlite(code));
        if code % 50 == 0 {
            let bytes = size(dir.path());
            assert!(bytes <= SizeCap::MIN_BYTES, "{bytes} bytes after {code}");
        }
    }
    assert_eq!(log.lost(), 0);
    let kept: Vec<i32> = log
        .read()
        .unwrap()
        .entries
        .iter()
        .map(|logged| match logged.entry.cause() {
            Cause::Sqlite(code) => code,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(kept.len() > 1000, "only {} are left", kept.len());
    assert!(kept.len() < 6000, "nothing was trimmed");
    let newest: Vec<i32> = (WRITTEN - i32::try_from(kept.len()).unwrap()..WRITTEN).collect();
    assert_eq!(
        kept, newest,
        "what is left is the newest, whole and in order"
    );
}

/// The cap is a setting: lowering it shrinks the file at the next start.
#[test]
fn a_lowered_cap_shrinks_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(dir.path());
    for _ in 0..8000 {
        write(&log, &Error::Stale);
    }
    write(&log, &Error::NotFound);
    drop(log);
    assert!(
        size(dir.path()) > SizeCap::MIN_BYTES,
        "large enough to shrink"
    );
    let log = open_with(dir.path(), DATA_KEY, SizeCap::new(SizeCap::MIN_BYTES));
    assert!(size(dir.path()) <= SizeCap::MIN_BYTES);
    assert_eq!(codes(&log).last(), Some(&"E-RECORD-NOT-FOUND"));
}

/// LOG-02 item B: a newer Meep's log is neither read by guess nor thrown away.
#[test]
fn a_newer_layout_is_left_alone_and_entries_count_as_lost() {
    let dir = tempfile::tempdir().unwrap();
    drop(open(dir.path()));
    let store_file = dir.path().join(support::STORE_FILE);
    let log_file = dir.path().join(DIAGNOSTIC_FILE);
    set_user_version(dir.path(), 2);
    let before = std::fs::read(&log_file).unwrap();
    let log = open(dir.path());
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 1);
    assert_eq!(log.read(), None);
    drop(log);
    assert!(std::fs::read(&log_file).unwrap() == before);
    assert!(!store_file.exists());
}

fn set_user_version(dir: &Path, version: i64) {
    use hkdf::Hkdf;
    let mut key: [u8; 32] = rand::random();
    Hkdf::<sha2::Sha256>::new(None, &DATA_KEY)
        .expand(b"meep/diagnostic-log/v1", &mut key)
        .unwrap();
    let conn = rusqlite::Connection::open(dir.join(DIAGNOSTIC_FILE)).unwrap();
    let hex = data_encoding::HEXLOWER.encode(&key);
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{hex}'\"; PRAGMA cipher_compatibility = 4; PRAGMA user_version = {version};"
    ))
    .unwrap();
}

/// A store opened for viewing only: nothing is written beside it, and that is counted.
#[test]
fn a_log_that_is_not_kept_counts_what_it_drops() {
    let log = DiagnosticLog::not_kept(Arc::new(support::clock()));
    write(&log, &Error::Stale);
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 2);
    assert_eq!(log.read(), None);
}

/// A folder that is not there (a pulled drive) costs the entries, never a panic or an error.
#[test]
fn a_log_that_cannot_be_opened_is_tried_again() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("later");
    let log = open(&dir);
    write(&log, &Error::Stale);
    assert_eq!(log.lost(), 1);
    std::fs::create_dir(&dir).unwrap();
    write(&log, &Error::NotFound);
    assert_eq!(codes(&log), ["E-LOG-ENTRIES-LOST", "E-RECORD-NOT-FOUND"]);
    assert_eq!(log.lost(), 1);
}
