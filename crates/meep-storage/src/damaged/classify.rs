//! T100, T103. The store and connection never leave the inspection.
use super::{CheckFolder, private, run};
use crate::{
    keychain::KeyStore,
    keys::DataKey,
    log_store, missing_records, records,
    recovery::RecoveryKey,
    slots, sql,
    startup::{FromKeychain, Refusal},
    store::Store,
};
use meep_core::{
    errors::{Cause, Error},
    ids::RecordId,
    messages::{MessageId, OwnerMessage},
    ports::Record,
};
use std::num::NonZeroU64;
use std::path::Path;

pub enum Unlock<'a> {
    Keychain(&'a dyn KeyStore),
    Recovery(&'a RecoveryKey),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum State {
    Healthy,
    ReadOnly,
    Unreadable,
}

/// Save only the classification, record IDs and rule IDs, never decrypted content.
#[derive(Default)]
pub struct Inspection {
    pub readable: Vec<RecordId>,
    pub unreadable: Vec<RecordId>,
    pub warnings: Vec<(RecordId, &'static str)>,
    pub first_broken: Option<u64>,
    /// How many records the history says should exist whose rows are gone (#173). Asked only when
    /// the pages and the history both passed, as at a start, by the same rule.
    pub missing: Option<NonZeroU64>,
    /// Whether that was asked and answered. Without it `missing: None` does not mean that none is.
    pub(super) missing_checked: bool,
    /// Part of the data file failed a check, so there may be records that nothing names.
    pub(super) failed_check: bool,
}

impl Inspection {
    pub fn state(&self) -> State {
        if self.failed_check || !self.unreadable.is_empty() {
            if self.readable.is_empty() {
                State::Unreadable
            } else {
                State::ReadOnly
            }
        } else if self.first_broken.is_some() || self.missing.is_some() {
            State::ReadOnly
        } else {
            State::Healthy
        }
    }

    /// D75-A: keep the interim warning until rescue is offered. FR-033 requires
    /// both causes independently, including when no record can be recovered.
    pub fn messages(&self) -> Vec<OwnerMessage> {
        let mut messages = Vec::new();
        let plain = |id| OwnerMessage {
            id,
            args: Vec::new(),
        };
        if self.failed_check || !self.unreadable.is_empty() {
            messages.push(plain(if self.state() == State::Unreadable {
                MessageId::StoreUnreadable
            } else {
                MessageId::StoreDamagedReadonlyInterim
            }));
        }
        if let Some(seq) = self.first_broken {
            let history_only = messages.is_empty();
            messages.push(OwnerMessage {
                id: MessageId::HistoryDoesNotVerify,
                args: vec![("seq", seq.to_string())],
            });
            if history_only {
                messages.push(plain(MessageId::StoreReadOnly));
            }
        }
        if let Some(count) = self.missing {
            messages.extend(Error::RecordsMissing { count: count.get() }.message());
        }
        messages
    }
}

/// Inspect under the store lock. The feature supplies current validation
/// warnings for readable values (FR-053). They never count as corruption.
pub fn classify(
    dir: &Path,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<Inspection, Refusal> {
    classify_with(dir, private, unlock, validate)
}

/// Test-only substitute for the platform folder judgement.
#[cfg(feature = "failpoints")]
pub fn classify_fixture(
    dir: &Path,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<Inspection, Refusal> {
    classify_with(dir, super::fixture_folder, unlock, validate)
}

fn classify_with(
    dir: &Path,
    folder: CheckFolder,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<Inspection, Refusal> {
    run(dir, folder, |copy| Ok(inspect(dir, copy, unlock, validate)))
        .map_err(super::Failure::refusal)?
}

pub(super) fn data_key(dir: &Path, unlock: Unlock<'_>) -> Result<DataKey, Refusal> {
    match unlock {
        Unlock::Keychain(keys) => {
            let slots = slots::read(dir).map_err(Refusal::Failed)?;
            match crate::startup::keychain_data_key(&slots, keys)? {
                FromKeychain::Found(data_key) => Ok(data_key),
                FromKeychain::Missing => Err(Refusal::NeedsRecoveryKey),
                FromKeychain::Unreachable => Err(Refusal::KeychainUnreachable),
            }
        }
        Unlock::Recovery(key) => slots::unwrap_with_recovery(dir, key).map_err(|e| match e {
            Error::StoreKeyRejected => Refusal::WrongKey,
            other => Refusal::Failed(other),
        }),
    }
}

// An I/O failure opening a temporary file is not evidence that the
// original is unreadable. Keep the full extended SQLite code for diagnostics.
fn copy_open<T>(result: Result<T, Error>) -> Result<Option<T>, Refusal> {
    copy_result(result).map_err(Refusal::Failed)
}

// Only positive evidence of damage can take a record out of the rescue set.
// Match extended codes exactly. Unknown extensions are machine errors.
pub(super) fn copy_result<T>(result: Result<T, Error>) -> Result<Option<T>, Error> {
    use rusqlite::ffi::{
        SQLITE_ABORT, SQLITE_AUTH, SQLITE_BUSY, SQLITE_CANTOPEN, SQLITE_CONSTRAINT, SQLITE_CORRUPT,
        SQLITE_DONE, SQLITE_EMPTY, SQLITE_ERROR, SQLITE_FORMAT, SQLITE_FULL, SQLITE_INTERNAL,
        SQLITE_INTERRUPT, SQLITE_IOERR, SQLITE_LOCKED, SQLITE_MISMATCH, SQLITE_MISUSE,
        SQLITE_NOLFS, SQLITE_NOMEM, SQLITE_NOTADB, SQLITE_NOTFOUND, SQLITE_NOTICE, SQLITE_OK,
        SQLITE_PERM, SQLITE_PROTOCOL, SQLITE_RANGE, SQLITE_READONLY, SQLITE_ROW, SQLITE_SCHEMA,
        SQLITE_TOOBIG, SQLITE_WARNING,
    };
    let error = match result {
        Ok(value) => return Ok(Some(value)),
        Err(Error::StoreTooNew) => return Err(Error::StoreTooNew),
        Err(Error::StoreMissing) => {
            return Err(Error::WorkCopyFailed {
                cause: Cause::Io(std::io::ErrorKind::NotFound),
            });
        }
        Err(Error::Unreadable { .. } | Error::StoreKeyRejected | Error::NotFound) => {
            return Ok(None);
        }
        // Header and row decoders return a content error without an OS code.
        Err(Error::StoreFailed { cause: Cause::None }) => return Ok(None),
        Err(error) => error,
    };
    let cause = error.cause();
    let failed = Error::WorkCopyFailed { cause };
    let reason = match cause {
        Cause::Io(std::io::ErrorKind::StorageFull) => Error::WorkCopyNoSpace { cause },
        Cause::Io(_) | Cause::None => failed,
        Cause::Sqlite(code) | Cause::SqliteAt { code, .. } => match code {
            SQLITE_CORRUPT
            | SQLITE_NOTADB
            | rusqlite::ffi::SQLITE_CORRUPT_INDEX
            | rusqlite::ffi::SQLITE_CORRUPT_VTAB
            | rusqlite::ffi::SQLITE_CORRUPT_SEQUENCE => return Ok(None),
            SQLITE_FULL => Error::WorkCopyNoSpace { cause },
            SQLITE_OK | SQLITE_ERROR | SQLITE_INTERNAL | SQLITE_PERM | SQLITE_ABORT
            | SQLITE_BUSY | SQLITE_LOCKED | SQLITE_NOMEM | SQLITE_READONLY | SQLITE_INTERRUPT
            | SQLITE_IOERR | SQLITE_NOTFOUND | SQLITE_CANTOPEN | SQLITE_PROTOCOL | SQLITE_EMPTY
            | SQLITE_SCHEMA | SQLITE_TOOBIG | SQLITE_CONSTRAINT | SQLITE_MISMATCH
            | SQLITE_MISUSE | SQLITE_NOLFS | SQLITE_AUTH | SQLITE_FORMAT | SQLITE_RANGE
            | SQLITE_NOTICE | SQLITE_WARNING | SQLITE_ROW | SQLITE_DONE => failed,
            _ => failed,
        },
    };
    Err(reason)
}

fn checked<T>(result: rusqlite::Result<T>) -> Result<Option<T>, Refusal> {
    copy_open(result.map_err(|e| log_store::store_failed(&e)))
}

fn columns(conn: &rusqlite::Connection, table: &str, required: &[&str]) -> Result<bool, Refusal> {
    Ok(copy_open(crate::store::has_columns(conn, table, required))? == Some(true))
}

/// The start's rule, on the copy: only after the pages and the history both passed (#173).
fn check_missing_records(
    conn: &rusqlite::Connection,
    report: &mut Inspection,
) -> Result<(), Refusal> {
    match missing_records::missing_records(conn) {
        Ok(missing) => {
            report.missing = missing;
            report.missing_checked = true;
        }
        Err(Error::ChainBroken { first_seq }) => report.first_broken = Some(first_seq),
        Err(error) => {
            copy_open::<()>(Err(error))?;
            report.failed_check = true;
        }
    }
    Ok(())
}

fn check_history(conn: &rusqlite::Connection) -> Result<Option<u64>, Refusal> {
    // Without the tables and a unique head no history prefix is verified.
    if !columns(
        conn,
        "change_log",
        &[
            "seq",
            "ts",
            "record_alias",
            "actor",
            "outcome",
            "kind",
            "details",
            "prev_hash",
            "hash",
        ],
    )? || !columns(conn, "change_log_head", &["id", "seq", "hash"])?
        || checked(sql::query_row(
            conn,
            "SELECT count(*) FROM change_log_head NOT INDEXED",
            [],
            |r| r.get::<_, i64>(0),
        ))? != Some(1)
    {
        return Ok(Some(0));
    }
    match log_store::verify_store(conn) {
        Ok(_) => Ok(None),
        Err(Error::ChainBroken { first_seq }) => Ok(Some(first_seq)),
        Err(error) => {
            copy_open::<()>(Err(error))?;
            Ok(Some(0))
        }
    }
}

fn inspect(
    dir: &Path,
    copy: &Path,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<Inspection, Refusal> {
    let key = data_key(dir, unlock)?;
    inspect_with_key(dir, copy, &key, validate, &mut Places::default())
}

#[derive(Clone, Copy)]
pub(super) struct Place {
    pub row: i64,
    pub key_row: Option<i64>,
    pub via_row: bool,
}

pub(super) type Places = std::collections::BTreeMap<RecordId, Place>;

pub(super) fn inspect_with_key(
    dir: &Path,
    copy: &Path,
    key: &DataKey,
    validate: impl Fn(&Record) -> Vec<&'static str>,
    places: &mut Places,
) -> Result<Inspection, Refusal> {
    let store_id = slots::read(dir).map_err(Refusal::Failed)?.store_id;
    let db_key = key.db_key().map_err(Refusal::Failed)?;
    let unreadable = || Inspection {
        failed_check: true,
        ..Inspection::default()
    };
    // A proven slot with an unreadable database is not a wrong recovery key.
    let fresh = || copy_open(Store::inspect_copy(copy, &db_key));
    let Some(store) = fresh()? else {
        return Ok(unreadable());
    };
    let Some(header) = copy_open(store.header())? else {
        return Ok(unreadable());
    };
    if header.store_id != store_id {
        return Ok(unreadable());
    }
    let conn = store.conn();
    if !matches!(conn.is_readonly("main"), Ok(true)) {
        return Err(Refusal::Failed(Error::StoreOpenFailed {
            cause: Cause::None,
        }));
    }
    let text = |r: &rusqlite::Row<'_>| r.get::<_, String>(0);
    let pages = checked(sql::query_rows(
        conn,
        "PRAGMA cipher_integrity_check",
        [],
        text,
    ))?;
    let structure = checked(sql::query_rows(conn, "PRAGMA integrity_check", [], text))?;
    let mut report = Inspection {
        failed_check: !matches!(pages, Some(rows) if rows.is_empty())
            || !matches!(structure, Some(rows) if rows == ["ok"]),
        ..Inspection::default()
    };
    // A page I/O failure can affect subsequent queries on the same
    // connection. Give independent checks a fresh read-only view of the copy.
    let history = fresh()?;
    report.first_broken = check_history(history.as_ref().map(Store::conn).unwrap_or(conn))?;
    let wrap = key.record_wrap_subkey().map_err(Refusal::Failed)?;
    let schema = fresh()?;
    let conn_schema = schema.as_ref().map(Store::conn).unwrap_or(conn);
    if !columns(
        conn_schema,
        "records",
        &[
            "id",
            "alias",
            "address",
            "provenance",
            "authority",
            "created_at",
            "updated_at",
            "content_ct",
            "content_nonce",
        ],
    )? || !columns(
        conn_schema,
        "record_keys",
        &["record_id", "wrapped_key", "wrap_nonce"],
    )? {
        report.failed_check = true;
        return Ok(report);
    }
    // The view may differ from the start on index-only damage: its own integrity check is stricter
    // than the start's `quick_check`, so it can skip this rule where the start would run it.
    // As at a start: only when the pages and the history both passed, and, here, only once the two
    // record tables are known to have their columns, so the rule reads tables that exist (#173).
    if !report.failed_check && report.first_broken.is_none() {
        check_missing_records(conn_schema, &mut report)?;
    }
    let row_index = has_index(conn_schema, "records", "sqlite_autoindex_records_1", "id")?;
    let key_index = has_index(
        conn_schema,
        "record_keys",
        "sqlite_autoindex_record_keys_1",
        "record_id",
    )?;
    let rows = locations(
        conn,
        &fresh,
        "SELECT rowid,id FROM records NOT INDEXED ORDER BY rowid",
        "SELECT rowid,id FROM records NOT INDEXED ORDER BY rowid DESC",
        row_index.then_some(
            "SELECT rowid,id FROM records INDEXED BY sqlite_autoindex_records_1 ORDER BY id",
        ),
        &mut report,
    )?;
    let keys = locations(
        conn,
        &fresh,
        "SELECT rowid,record_id FROM record_keys NOT INDEXED ORDER BY rowid",
        "SELECT rowid,record_id FROM record_keys NOT INDEXED ORDER BY rowid DESC",
        key_index.then_some("SELECT rowid,record_id FROM record_keys INDEXED BY sqlite_autoindex_record_keys_1 ORDER BY record_id"),
        &mut report,
    )?;
    let mut ordered: Vec<_> = rows.into_iter().collect();
    ordered.sort_by_key(|(_, row)| *row);
    let mut by_row = None;
    for (id, row) in ordered {
        let indexed = if row_index && key_index {
            copy_open(records::read_in(&wrap, header.account_id, conn, id))?
        } else {
            None
        };
        let via_row = indexed.is_none();
        let record = if via_row && let Some(&key) = keys.get(&id) {
            if by_row.is_none() {
                by_row = fresh()?;
            }
            let read = copy_open(records::read_by_rowid(
                &wrap,
                header.account_id,
                by_row.as_ref().map(Store::conn).unwrap_or(conn),
                id,
                row,
                key,
            ))?;
            // Read by its row and not by its index: the index is damaged. Read by neither: the record
            // is, which `unreadable` says, and nothing else is in doubt for it.
            report.failed_check |= read.is_some();
            if read.is_none() {
                by_row = None;
            }
            read
        } else {
            indexed
        };
        match record {
            Some(record) => {
                places.insert(
                    id,
                    Place {
                        row,
                        key_row: keys.get(&id).copied(),
                        via_row,
                    },
                );
                report.readable.push(id);
                report
                    .warnings
                    .extend(validate(&record).into_iter().map(|rule| (id, rule)));
            }
            None => report.unreadable.push(id),
        }
    }
    Ok(report)
}

#[derive(Default)]
struct Scan {
    found: Vec<(i64, RecordId)>,
    failed: bool,
}

/// Keep each ID as SQLite delivers it. A later page failure must not erase
/// a readable prefix. A malformed ID must not end the scan either.
fn scan_ids(conn: &rusqlite::Connection, statement: &'static str) -> Result<Scan, Refusal> {
    let mut scan = Scan::default();
    let result = sql::query_rows(conn, statement, [], |r| {
        let id = r
            .get_ref(1)?
            .as_str()
            .ok()
            .and_then(|s| s.parse::<RecordId>().ok());
        if let Some(id) = id {
            scan.found.push((r.get(0)?, id));
        } else {
            scan.failed = true;
        }
        Ok(())
    });
    if checked(result)?.is_none() {
        scan.failed = true;
    }
    Ok(scan)
}

// A rebuilt table may still contain valid rows. Check the schema before
// preparing INDEXED BY so we never mistake a generic SQL error for damage.
fn has_index(
    conn: &rusqlite::Connection,
    table: &str,
    index: &str,
    column: &str,
) -> Result<bool, Refusal> {
    Ok(checked(sql::query_row(
        conn,
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='index' AND tbl_name=?1 AND name=?2)
         AND (SELECT count(*)=1 AND coalesce(min(name)=?3,0) FROM pragma_index_info(?2))",
        [table, index, column],
        |r| r.get::<_, bool>(0),
    ))? == Some(true))
}

/// Walk the table from both ends and merge with the index. Prefer a
/// location taken from the table itself if a damaged index disagrees.
fn locations(
    conn: &rusqlite::Connection,
    fresh: &impl Fn() -> Result<Option<Store>, Refusal>,
    table: &'static str,
    reverse: &'static str,
    index: Option<&'static str>,
    report: &mut Inspection,
) -> Result<std::collections::BTreeMap<RecordId, i64>, Refusal> {
    let mut locations = std::collections::BTreeMap::new();
    report.failed_check |= index.is_none();
    for statement in [table, reverse].into_iter().chain(index) {
        let separate = fresh()?;
        let scan = scan_ids(
            separate.as_ref().map(Store::conn).unwrap_or(conn),
            statement,
        )?;
        report.failed_check |= scan.failed;
        for (row, id) in scan.found {
            let known = locations.entry(id).or_insert(row);
            report.failed_check |= *known != row;
        }
    }
    Ok(locations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_the_copy_keeps_disk_failures_distinct_from_damage() {
        use meep_core::errors::OpenStep;
        use std::io::ErrorKind;
        for cause in [
            Cause::Io(ErrorKind::StorageFull),
            Cause::Sqlite(13),
            Cause::SqliteAt {
                step: OpenStep::Connect,
                code: 13,
            },
        ] {
            let err = copy_open::<()>(Err(Error::StoreOpenFailed { cause })).unwrap_err();
            assert_eq!(err, Refusal::Failed(Error::WorkCopyNoSpace { cause }));
        }
        for cause in [
            Cause::Io(ErrorKind::PermissionDenied),
            Cause::Sqlite(10),
            Cause::SqliteAt {
                step: OpenStep::FirstRead,
                code: 266,
            },
            Cause::Sqlite(14),
        ] {
            let err = copy_open::<()>(Err(Error::StoreOpenFailed { cause })).unwrap_err();
            assert_eq!(err, Refusal::Failed(Error::WorkCopyFailed { cause }));
        }
        assert!(
            copy_open::<()>(Err(Error::StoreOpenFailed {
                cause: Cause::Sqlite(11)
            }))
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn inspection_and_later_reads_keep_machine_failures_out_of_the_unread_list() {
        for code in (0..=28).chain([100, 101, 517, 262, 522, 777, 255, -1, 267, 523, 779, 1035]) {
            let cause = Cause::Sqlite(code);
            let failure = || Err::<(), _>(Error::StoreFailed { cause });
            let expected = match code {
                11 | 26 | 267 | 523 | 779 => Ok(None),
                13 => Err(Error::WorkCopyNoSpace { cause }),
                _ => Err(Error::WorkCopyFailed { cause }),
            };
            assert_eq!(
                copy_open(failure()),
                expected.clone().map_err(Refusal::Failed)
            );
            assert_eq!(copy_result(failure()), expected);
        }
    }

    #[test]
    fn sqlite_step_failure_does_not_become_a_damaged_page() {
        for code in [5, 6, 7, 10, 14, 517, 262] {
            let error = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
            assert_eq!(
                checked::<()>(Err(error)),
                Err(Refusal::Failed(Error::WorkCopyFailed {
                    cause: Cause::Sqlite(code)
                }))
            );
        }
    }

    #[test]
    fn reverse_scan_recovers_the_tail_when_both_forward_paths_break() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        let ids = [RecordId::new(), RecordId::new(), RecordId::new()];
        sql::execute(&db, "CREATE TABLE sample (id TEXT)", []).unwrap();
        for id in ids {
            sql::execute(&db, "INSERT INTO sample VALUES (?1)", [id.to_string()]).unwrap();
        }
        // A statement error in the middle leaves a different end visible
        // from each direction. The failed index yields nothing.
        let mut report = Inspection::default();
        let found = locations(&db,&|| Ok(None),
            "SELECT CASE rowid WHEN 2 THEN 'bad row' ELSE rowid END,id FROM sample NOT INDEXED ORDER BY rowid",
            "SELECT CASE rowid WHEN 2 THEN 'bad row' ELSE rowid END,id FROM sample NOT INDEXED ORDER BY rowid DESC",
            Some("SELECT NULL,id FROM sample"), &mut report).unwrap();
        assert!(report.failed_check);
        assert_eq!(found.len(), 2);
        assert_eq!(found[&ids[0]], 1);
        assert_eq!(found[&ids[2]], 3);
    }

    #[test]
    fn a_failed_scan_keeps_its_prefix() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        let id = RecordId::new();
        sql::execute(&db, "CREATE TABLE sample (id TEXT)", []).unwrap();
        sql::execute(&db, "INSERT INTO sample VALUES (?1)", [id.to_string()]).unwrap();
        // SQLite returns a non-integer rowid on the next row, after the first was delivered.
        let scan = scan_ids(
            &db,
            "SELECT rowid,id FROM sample UNION ALL SELECT 'bad row',id FROM sample",
        )
        .unwrap();
        assert!(scan.failed);
        assert_eq!(scan.found, [(1, id)]);
    }
}
