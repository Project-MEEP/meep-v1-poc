//! The stored form of an entry: one text or number per member, for the Diagnostic log's fixed
//! columns (LOG-01 item 6, PLAN-28). Every text comes from a closed set with its own stable names,
//! never from `Debug`, so renaming a variant cannot change what is on disk.

use super::{DiagnosticCode, DiagnosticEvent, Entry, FieldRef, Place, RuleId, ScriptClass, Shape};
use crate::alias::Alias;
use crate::detail::{DetailKey, PartRole};
use crate::errors::{Cause, OpenStep};
use crate::messages::Severity;
use std::io::ErrorKind;

/// An entry as text and numbers. `Entry::from_stored` accepts only what `Entry::to_stored` makes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredEntry {
    pub level: String,
    pub code: String,
    pub cause: String,
    pub detail_key: Option<String>,
    pub field: Option<String>,
    pub record_alias: Option<String>,
    pub rule: Option<String>,
    pub grapheme_count: Option<i64>,
    pub byte_count: Option<i64>,
    pub script: Option<String>,
    pub nfc_changed: Option<bool>,
    pub count: Option<i64>,
    pub place: Option<String>,
}

impl Entry {
    pub fn to_stored(&self) -> StoredEntry {
        StoredEntry {
            level: self.level.as_str().to_owned(),
            code: self.event.code().to_owned(),
            cause: cause_text(self.cause),
            detail_key: self.detail_key.map(|key| key.as_str().to_owned()),
            field: self.field.map(field_text),
            record_alias: self.record_alias.as_ref().map(|a| a.as_str().to_owned()),
            rule: self.rule.map(|rule| rule.as_str().to_owned()),
            grapheme_count: self.shape.map(|s| number(s.grapheme_count)),
            byte_count: self.shape.map(|s| number(s.byte_count)),
            script: self.shape.map(|s| s.script.as_str().to_owned()),
            nfc_changed: self.shape.map(|s| s.nfc_changed),
            count: self.count.map(number),
            place: self.place.as_ref().map(|p| p.as_str().to_owned()),
        }
    }

    /// The entry `stored` holds. `None` when a member is not exactly what this version writes: a
    /// newer Meep wrote it, or it was changed outside Meep (LOG-02 item B).
    pub fn from_stored(stored: &StoredEntry) -> Option<Entry> {
        let entry = Entry {
            level: Severity::from_code(&stored.level).ok()?,
            event: DiagnosticEvent::Error(DiagnosticCode::find(&stored.code)?),
            cause: cause_of(&stored.cause)?,
            detail_key: member(&stored.detail_key, |t| DetailKey::from_code(t).ok())?,
            field: member(&stored.field, field_of)?,
            record_alias: member(&stored.record_alias, Alias::from_stored)?,
            rule: member(&stored.rule, |t| {
                RuleId::ALL.iter().copied().find(|rule| rule.as_str() == t)
            })?,
            shape: shape_of(stored)?,
            count: match stored.count {
                None => None,
                Some(n) => Some(u64::try_from(n).ok()?),
            },
            place: member(&stored.place, Place::find)?,
        };
        // Numbers have more than one spelling; only the one written here is accepted.
        (entry.to_stored() == *stored).then_some(entry)
    }
}

/// An absent member stays absent; one that is there must be readable.
fn member<T>(text: &Option<String>, read: impl FnOnce(&str) -> Option<T>) -> Option<Option<T>> {
    match text {
        None => Some(None),
        Some(text) => read(text).map(Some),
    }
}

fn shape_of(stored: &StoredEntry) -> Option<Option<Shape>> {
    match (
        stored.grapheme_count,
        stored.byte_count,
        &stored.script,
        stored.nfc_changed,
    ) {
        (None, None, None, None) => Some(None),
        (Some(graphemes), Some(bytes), Some(script), Some(nfc_changed)) => Some(Some(Shape {
            grapheme_count: usize::try_from(graphemes).ok()?,
            byte_count: usize::try_from(bytes).ok()?,
            script: ScriptClass::from_code(script).ok()?,
            nfc_changed,
        })),
        _ => None,
    }
}

/// A number too large for the column is kept as the largest one that fits.
fn number(n: impl TryInto<i64>) -> i64 {
    n.try_into().unwrap_or(i64::MAX)
}

fn field_text(field: FieldRef) -> String {
    match field {
        FieldRef::NamePart { index, role } => format!("name.part[{index}].{}", role.as_str()),
    }
}

fn field_of(text: &str) -> Option<FieldRef> {
    let (index, role) = text.strip_prefix("name.part[")?.split_once("].")?;
    Some(FieldRef::NamePart {
        index: index.parse().ok()?,
        role: PartRole::from_code(role).ok()?,
    })
}

fn cause_text(cause: Cause) -> String {
    match cause {
        Cause::None => "none".to_owned(),
        Cause::Io(kind) => format!("io:{}", name_in(&IO_KINDS, kind).unwrap_or(OTHER_KIND)),
        Cause::Sqlite(code) => format!("sqlite:{code}"),
        Cause::SqliteAt { step, code } => {
            format!("sqlite:{}:{code}", name_in(&STEPS, step).unwrap_or("step"))
        }
    }
}

fn cause_of(text: &str) -> Option<Cause> {
    if text == "none" {
        return Some(Cause::None);
    }
    match text.split_once(':')? {
        ("io", OTHER_KIND) => Some(Cause::Io(ErrorKind::Other)),
        ("io", kind) => named(&IO_KINDS, kind).map(Cause::Io),
        ("sqlite", rest) => match rest.split_once(':') {
            None => rest.parse().ok().map(Cause::Sqlite),
            Some((step, code)) => Some(Cause::SqliteAt {
                step: named(&STEPS, step)?,
                code: code.parse().ok()?,
            }),
        },
        _ => None,
    }
}

fn name_in<T: PartialEq>(table: &[(T, &'static str)], value: T) -> Option<&'static str> {
    table
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, name)| *name)
}

fn named<T: Copy>(table: &[(T, &'static str)], text: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, name)| *name == text)
        .map(|(v, _)| *v)
}

/// What an I/O kind outside `IO_KINDS` is kept as: `ErrorKind` grows with the compiler.
const OTHER_KIND: &str = "other";

/// The kinds a file operation can end with.
const IO_KINDS: [(ErrorKind, &str); 26] = [
    (ErrorKind::NotFound, "not-found"),
    (ErrorKind::PermissionDenied, "permission-denied"),
    (ErrorKind::AlreadyExists, "already-exists"),
    (ErrorKind::WouldBlock, "would-block"),
    (ErrorKind::NotADirectory, "not-a-directory"),
    (ErrorKind::IsADirectory, "is-a-directory"),
    (ErrorKind::DirectoryNotEmpty, "directory-not-empty"),
    (ErrorKind::ReadOnlyFilesystem, "read-only-filesystem"),
    (ErrorKind::StaleNetworkFileHandle, "stale-network-file"),
    (ErrorKind::InvalidInput, "invalid-input"),
    (ErrorKind::InvalidData, "invalid-data"),
    (ErrorKind::TimedOut, "timed-out"),
    (ErrorKind::WriteZero, "write-zero"),
    (ErrorKind::StorageFull, "storage-full"),
    (ErrorKind::NotSeekable, "not-seekable"),
    (ErrorKind::QuotaExceeded, "quota-exceeded"),
    (ErrorKind::FileTooLarge, "file-too-large"),
    (ErrorKind::ResourceBusy, "resource-busy"),
    (ErrorKind::Deadlock, "deadlock"),
    (ErrorKind::CrossesDevices, "crosses-devices"),
    (ErrorKind::TooManyLinks, "too-many-links"),
    (ErrorKind::BrokenPipe, "broken-pipe"),
    (ErrorKind::Interrupted, "interrupted"),
    (ErrorKind::Unsupported, "unsupported"),
    (ErrorKind::UnexpectedEof, "unexpected-eof"),
    (ErrorKind::OutOfMemory, "out-of-memory"),
];

const STEPS: [(OpenStep, &str); 19] = [
    (OpenStep::Connect, "connect"),
    (OpenStep::CipherLogLevel, "cipher-log-level"),
    (OpenStep::MemorySecurity, "memory-security"),
    (OpenStep::Key, "key"),
    (OpenStep::CipherCompatibility, "cipher-compatibility"),
    (OpenStep::FirstRead, "first-read"),
    (OpenStep::JournalMode, "journal-mode"),
    (OpenStep::Synchronous, "synchronous"),
    (OpenStep::SecureDelete, "secure-delete"),
    (OpenStep::ForeignKeys, "foreign-keys"),
    (OpenStep::BusyTimeout, "busy-timeout"),
    (OpenStep::ReadSettings, "read-settings"),
    (OpenStep::HeaderBegin, "header-begin"),
    (OpenStep::HeaderTable, "header-table"),
    (OpenStep::HeaderRow, "header-row"),
    (OpenStep::ChangeLog, "change-log"),
    (OpenStep::RecordTables, "record-tables"),
    (OpenStep::Genesis, "genesis"),
    (OpenStep::HeaderCommit, "header-commit"),
];
