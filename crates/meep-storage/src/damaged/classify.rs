//! T100, T103. The store and connection never leave the inspection.
use super::{CheckFolder, private, run};
use crate::{
    keychain::KeyStore, keys::DataKey, log_store, records, recovery::RecoveryKey, slots, sql,
    startup::Refusal, store::Store,
};
use meep_core::{
    errors::{Cause, Error},
    ids::RecordId,
    messages::{MessageId, OwnerMessage},
    ports::Record,
};
use std::{io, path::Path};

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
    failed_check: bool,
}

impl Inspection {
    pub fn state(&self) -> State {
        if self.failed_check || !self.unreadable.is_empty() {
            if self.readable.is_empty() {
                State::Unreadable
            } else {
                State::ReadOnly
            }
        } else if self.first_broken.is_some() {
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
    run(dir, folder, |copy| Ok(inspect(dir, copy, unlock, validate))).map_err(
        |error| match error.kind() {
            io::ErrorKind::WouldBlock => Refusal::AlreadyOpen,
            kind => Refusal::Failed(Error::StoreOpenFailed {
                cause: Cause::Io(kind),
            }),
        },
    )?
}

fn data_key(dir: &Path, unlock: Unlock<'_>) -> Result<DataKey, Refusal> {
    match unlock {
        Unlock::Keychain(keys) => match slots::unwrap_with_keychain(dir, keys) {
            Ok(Some(key)) => Ok(key),
            Ok(None) | Err(Error::StoreKeyRejected) => Err(Refusal::NeedsRecoveryKey),
            Err(other) => Err(Refusal::Failed(other)),
        },
        Unlock::Recovery(key) => slots::unwrap_with_recovery(dir, key).map_err(|e| match e {
            Error::StoreKeyRejected => Refusal::WrongKey,
            other => Refusal::Failed(other),
        }),
    }
}

fn inspect(
    dir: &Path,
    copy: &Path,
    unlock: Unlock<'_>,
    validate: impl Fn(&Record) -> Vec<&'static str>,
) -> Result<Inspection, Refusal> {
    let key = data_key(dir, unlock)?;
    let store_id = slots::read(dir).map_err(Refusal::Failed)?.store_id;
    let db_key = key.db_key().map_err(Refusal::Failed)?;
    let unreadable = || Inspection {
        failed_check: true,
        ..Inspection::default()
    };
    // A proven slot with an unreadable database is not a wrong recovery key.
    let store = match Store::open_read_only(copy, &db_key) {
        Ok(store) => store,
        Err(Error::StoreTooNew) => return Err(Refusal::Failed(Error::StoreTooNew)),
        Err(_) => return Ok(unreadable()),
    };
    let Ok(header) = store.header() else {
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
    let pages = sql::query_rows(conn, "PRAGMA cipher_integrity_check", [], text);
    let structure = sql::query_rows(conn, "PRAGMA integrity_check", [], text);
    let mut report = Inspection {
        failed_check: !matches!(pages, Ok(rows) if rows.is_empty())
            || !matches!(structure, Ok(rows) if rows == ["ok"]),
        ..Inspection::default()
    };
    match log_store::verify_store(conn) {
        Ok(_) => {}
        Err(Error::ChainBroken { first_seq }) => report.first_broken = Some(first_seq),
        Err(_) => report.failed_check = true,
    }
    let wrap = key.record_wrap_subkey().map_err(Refusal::Failed)?;
    // Do not use list(): it omits damaged envelopes and makes a failed query
    // look empty. Try the primary-key index if the table walk itself fails.
    let id = |r: &rusqlite::Row<'_>| {
        Ok(r.get_ref(0)?
            .as_str()
            .ok()
            .and_then(|s| s.parse::<RecordId>().ok()))
    };
    let ids =
        sql::query_rows(conn, "SELECT id FROM records ORDER BY rowid", [], id).or_else(|_| {
            report.failed_check = true;
            sql::query_rows(conn, "SELECT id FROM records ORDER BY id", [], id)
        });
    let Ok(ids) = ids else { return Ok(report) };
    for id in ids {
        let Some(id) = id else {
            report.failed_check = true;
            continue;
        };
        match records::read_in(&wrap, header.account_id, conn, id) {
            Ok(record) => {
                report.readable.push(id);
                report
                    .warnings
                    .extend(validate(&record).into_iter().map(|rule| (id, rule)));
            }
            Err(_) => report.unreadable.push(id),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_scan_keeps_its_prefix() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        let id = RecordId::new();
        sql::execute(&db, "CREATE TABLE sample (id TEXT)", []).unwrap();
        sql::execute(&db, "INSERT INTO sample VALUES (?1)", [id.to_string()]).unwrap();
        // SQLite reports integer overflow on the next row, after the first was delivered.
        let scan = scan_ids(
            &db,
            "SELECT rowid,id FROM sample UNION ALL SELECT abs(-9223372036854775808),id FROM sample",
        );
        assert!(scan.failed);
        assert_eq!(scan.found, [(1, id)]);
    }
}
