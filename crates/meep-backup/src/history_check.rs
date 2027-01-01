//! Checking a rescue backup's `unverified-history/change-log.json` (spec 002 T105; FR-031; contracts/
//! backup-archive-format.md). Only its shape: the history is kept as it was found, so gaps, duplicates and
//! details that do not read are right, and no link of the old chain is followed.
//!
//! The file may be as large as a data file, so it is read as a stream: each import and entry is handed on as it
//! is read, one at a time, and nothing is kept but what is counted.

use crate::rescue::HistoryKept;
use meep_core::rescue::{OLD_ROW_LIMIT, OldArchive, OldEntries, OldEntry, OldImport};
use serde::Deserialize as _;
use serde::Deserializer as _;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};
use std::fmt;
use std::io::{self, BufReader, Read};

/// The longest text `to_rfc3339` gives.
pub(crate) const LONGEST_MOMENT: &str = "9999-12-31T23:59:59.999999999Z";

/// The members an entry of one list has.
struct Members {
    always: [&'static str; 9],
    /// Both or neither.
    together: Option<[&'static str; 2]>,
}

/// An entry of the store's own change log.
const LIVE: Members = Members {
    always: [
        "seq",
        "ts",
        "record_id",
        "kind",
        "details",
        "stored_prev_hash",
        "stored_hash",
        "actor",
        "outcome",
    ],
    together: None,
};

/// An entry that an earlier rescue restore had archived (data-model.md `unverified_log_archive`). An archive that
/// did not keep who and how it ended gives neither.
const ARCHIVED: Members = Members {
    always: [
        "seq",
        "ts",
        "record_id",
        "kind",
        "details",
        "stored_prev_hash",
        "stored_hash",
        "source_as_of",
        "imported_at",
    ],
    together: Some(["actor", "outcome"]),
};

/// The old history a rescue backup holds, counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryFound {
    pub kept: HistoryKept,
    /// The entries of the damaged store's own change log.
    pub entries: u64,
    /// The entries an earlier rescue restore had archived in that store.
    pub earlier_archive: u64,
}

/// A part of the file, in file order: every import first.
pub(crate) enum Part {
    Import(OldImport),
    /// An entry of the damaged store's own change log.
    Own(OldEntry),
    /// An entry an earlier restore had archived. The imports, oldest first, say which it came with.
    Earlier(OldEntry),
}

impl Part {
    fn size_in_store(&self) -> u64 {
        match self {
            Part::Import(import) => import_size(import),
            Part::Own(entry) | Part::Earlier(entry) => entry_size(entry),
        }
    }
}

/// Whether each entry and import of `history` fits in a row of `row_limit` bytes. A file with one that does not is
/// refused when it is read.
pub(crate) fn fits_rows(history: &OldEntries, row_limit: u64) -> bool {
    let OldArchive { imports, entries } = &history.earlier;
    let mut entries = history.entries.iter().chain(entries);
    entries.all(|entry| entry_size(entry) <= row_limit)
        && imports
            .iter()
            .all(|import| import_size(import) <= row_limit)
}

/// The bytes the values of `import` take as a row of a store, beside a few numbers.
pub(crate) fn import_size(import: &OldImport) -> u64 {
    let times = [&import.source_as_of, &import.imported_at];
    times.into_iter().flatten().map(|time| len(time)).sum()
}

/// The bytes the values of `entry` take as a row of a store. A time that a restore adds counts as the longest one.
pub(crate) fn entry_size(entry: &OldEntry) -> u64 {
    let always = [
        &entry.seq,
        &entry.ts,
        &entry.record_id,
        &entry.kind,
        &entry.details,
        &entry.stored_prev_hash,
        &entry.stored_hash,
    ];
    let who = [&entry.actor, &entry.outcome].into_iter().flatten();
    let times = [&entry.source_as_of, &entry.imported_at]
        .map(|time| time.as_ref().map_or(len(LONGEST_MOMENT), value_size));
    let values = always.into_iter().chain(who).map(value_size);
    values.chain(times).sum()
}

/// The bytes `value` takes in a store: a text and bytes what they have, a number at most eight.
fn value_size(value: &Value) -> u64 {
    match value {
        Value::Null => 0,
        Value::String(text) => len(text),
        other => match other.get("hex").and_then(Value::as_str) {
            Some(hex) => len(hex) / 2,
            None => 8,
        },
    }
}

fn len(text: &str) -> u64 {
    u64::try_from(text.len()).unwrap_or(u64::MAX)
}

/// Takes the parts as they are read. Nothing is known of the file yet: its size and SHA-256 are checked after it.
type Take<'t> = dyn FnMut(Part) + 't;

/// A history file that reads.
pub(crate) struct HistoryFile {
    pub(crate) found: HistoryFound,
    /// The imports its earlier archive came from.
    pub(crate) imports: u64,
    /// Whether it has members this Meep does not know. Their names and values are not kept.
    pub(crate) unknown_members: bool,
    /// Whether it has a whole number that no store can hold, in any member (`WholeNumbers`).
    pub(crate) unfit_number: bool,
}

/// The history file in `reader`, or `None` when it is not in the shape Meep writes: a member that is missing or
/// there twice, imports that do not come before both lists, a value no stored value has, a claim that it is
/// verified, flags or imports that contradict the lists, or an entry or import that no store can hold
/// (`OLD_ROW_LIMIT`). `take` has then been given parts of it already.
pub(crate) fn read(reader: impl Read, take: &mut Take<'_>) -> Option<HistoryFile> {
    read_within(reader, OLD_ROW_LIMIT, take)
}

/// `read` with another limit for an entry or import, so no test needs a gigabyte. One over it is not handed on.
pub(crate) fn read_within(
    reader: impl Read,
    row_limit: u64,
    take: &mut Take<'_>,
) -> Option<HistoryFile> {
    let mut all_fit = true;
    let mut take_fitting = |part: Part| {
        if part.size_in_store() > row_limit {
            all_fit = false;
        } else {
            take(part);
        }
    };
    let file = read_shape(reader, &mut take_fitting);
    file.filter(|_| all_fit)
}

/// `read` without a limit for an entry or import.
fn read_shape(reader: impl Read, take: &mut Take<'_>) -> Option<HistoryFile> {
    let mut numbers = WholeNumbers::of(reader);
    let file = {
        let mut json = serde_json::Deserializer::from_reader(BufReader::new(&mut numbers));
        let file = json.deserialize_map(FileVisitor(take)).ok()?;
        json.end().ok()?;
        file
    };
    if file.verified {
        return None;
    }
    let nothing_held = file.entries.count == 0 && file.earlier_archive.count == 0;
    let kept = match (file.too_large, file.read_to_end) {
        (false, true) => HistoryKept::Whole,
        (false, false) => HistoryKept::Part,
        (true, false) if nothing_held => HistoryKept::TooLarge,
        (true, _) => return None,
    };
    let imports = file.imports;
    if imports.held != Some(file.earlier_archive.count) {
        return None;
    }
    Some(HistoryFile {
        imports: imports.count,
        found: HistoryFound {
            kept,
            entries: file.entries.count,
            earlier_archive: file.earlier_archive.count,
        },
        unknown_members: file.unknown_members
            || imports.unknown_members
            || file.entries.unknown_members
            || file.earlier_archive.unknown_members,
        unfit_number: numbers.unfit,
    })
}

/// The file's members as they stand.
struct RawFile {
    verified: bool,
    too_large: bool,
    read_to_end: bool,
    imports: Imports,
    entries: Tally,
    earlier_archive: Tally,
    unknown_members: bool,
}

/// A list of entries, counted.
#[derive(Default)]
struct Tally {
    count: u64,
    unknown_members: bool,
}

/// The imports, counted.
#[derive(Clone, Copy)]
struct Imports {
    count: u64,
    /// The entries they hold together; `None` when one contradicts itself, or when no archive can hold as many.
    held: Option<u64>,
    unknown_members: bool,
}

impl Default for Imports {
    fn default() -> Imports {
        Imports {
            count: 0,
            held: Some(0),
            unknown_members: false,
        }
    }
}

struct FileVisitor<'t, 'a>(&'t mut Take<'a>);

impl<'de> Visitor<'de> for FileVisitor<'_, '_> {
    type Value = RawFile;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an old change log")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawFile, A::Error> {
        let (mut verified, mut too_large, mut read_to_end) = (None, None, None);
        let (mut imports, mut entries, mut earlier_archive) = (None, None, None);
        let mut unknown_members = false;
        while let Some(member) = map.next_key::<String>()? {
            match member.as_str() {
                "verified" => set_once::<_, A::Error>(&mut verified, map.next_value()?)?,
                "too_large" => set_once::<_, A::Error>(&mut too_large, map.next_value()?)?,
                "read_to_end" => set_once::<_, A::Error>(&mut read_to_end, map.next_value()?)?,
                "imports" => {
                    set_once::<_, A::Error>(&mut imports, map.next_value_seed(ImportList(self.0))?)?
                }
                "entries" | "earlier_archive" if imports.is_none() => {
                    return Err(de::Error::custom("the imports come first"));
                }
                "entries" => {
                    let list = EntryList(&LIVE, Part::Own, self.0);
                    set_once::<_, A::Error>(&mut entries, map.next_value_seed(list)?)?
                }
                "earlier_archive" => {
                    let list = EntryList(&ARCHIVED, Part::Earlier, self.0);
                    set_once::<_, A::Error>(&mut earlier_archive, map.next_value_seed(list)?)?
                }
                _ => {
                    map.next_value::<IgnoredAny>()?;
                    unknown_members = true;
                }
            }
        }
        let missing = <A::Error as de::Error>::missing_field;
        Ok(RawFile {
            verified: verified.ok_or_else(|| missing("verified"))?,
            too_large: too_large.ok_or_else(|| missing("too_large"))?,
            read_to_end: read_to_end.ok_or_else(|| missing("read_to_end"))?,
            imports: imports.ok_or_else(|| missing("imports"))?,
            entries: entries.ok_or_else(|| missing("entries"))?,
            earlier_archive: earlier_archive.ok_or_else(|| missing("earlier_archive"))?,
            unknown_members,
        })
    }
}

/// Put `value` in `slot`; an error when a member before it has filled it.
fn set_once<T, E: de::Error>(slot: &mut Option<T>, value: T) -> Result<(), E> {
    match slot.replace(value) {
        None => Ok(()),
        Some(_) => Err(E::custom("a member is there twice")),
    }
}

struct ImportList<'t, 'a>(&'t mut Take<'a>);

impl<'de> DeserializeSeed<'de> for ImportList<'_, '_> {
    type Value = Imports;

    fn deserialize<D: serde::Deserializer<'de>>(self, list: D) -> Result<Imports, D::Error> {
        list.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ImportList<'_, '_> {
    type Value = Imports;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of imports")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Imports, A::Error> {
        let mut imports = Imports::default();
        while let Some((import, unknown_members)) = list.next_element_seed(Import)? {
            imports.count += 1;
            let held = import.is_sound().then_some(import.held);
            imports.held = imports
                .held
                .zip(held)
                .and_then(|(all, held)| all.checked_add(held));
            imports.unknown_members |= unknown_members;
            self.0(Part::Import(import));
        }
        Ok(imports)
    }
}

/// One import, and whether it has members this Meep does not know.
struct Import;

impl<'de> DeserializeSeed<'de> for Import {
    type Value = (OldImport, bool);

    fn deserialize<D: serde::Deserializer<'de>>(
        self,
        import: D,
    ) -> Result<(OldImport, bool), D::Error> {
        import.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Import {
    type Value = (OldImport, bool);

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an import")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(OldImport, bool), A::Error> {
        let (mut source_as_of, mut imported_at) = (None, None);
        let (mut read_to_end, mut too_large, mut entry_count) = (None, None, None);
        let mut held = None;
        let mut unknown_members = false;
        while let Some(member) = map.next_key::<String>()? {
            match member.as_str() {
                "source_as_of" => set_once::<_, A::Error>(&mut source_as_of, map.next_value()?)?,
                "imported_at" => set_once::<_, A::Error>(&mut imported_at, map.next_value()?)?,
                "read_to_end" => set_once::<_, A::Error>(&mut read_to_end, map.next_value()?)?,
                "too_large" => set_once::<_, A::Error>(&mut too_large, map.next_value()?)?,
                "entry_count" => set_once::<_, A::Error>(&mut entry_count, map.next_value()?)?,
                "held" => set_once::<_, A::Error>(&mut held, map.next_value()?)?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                    unknown_members = true;
                }
            }
        }
        let missing = <A::Error as de::Error>::missing_field;
        let import = OldImport {
            source_as_of: source_as_of.ok_or_else(|| missing("source_as_of"))?,
            imported_at: imported_at.ok_or_else(|| missing("imported_at"))?,
            read_to_end: read_to_end.ok_or_else(|| missing("read_to_end"))?,
            too_large: too_large.ok_or_else(|| missing("too_large"))?,
            entry_count: entry_count.ok_or_else(|| missing("entry_count"))?,
            held: held.ok_or_else(|| missing("held"))?,
        };
        Ok((import, unknown_members))
    }
}

/// A list of entries, each with exactly these members, and perhaps some this Meep does not know.
struct EntryList<'t, 'a>(&'static Members, fn(OldEntry) -> Part, &'t mut Take<'a>);

impl<'de> DeserializeSeed<'de> for EntryList<'_, '_> {
    type Value = Tally;

    fn deserialize<D: serde::Deserializer<'de>>(self, list: D) -> Result<Tally, D::Error> {
        list.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for EntryList<'_, '_> {
    type Value = Tally;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of old entries")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Tally, A::Error> {
        let mut tally = Tally::default();
        while let Some((entry, unknown_members)) = list.next_element_seed(Entry(self.0))? {
            tally.count += 1;
            tally.unknown_members |= unknown_members;
            self.2(self.1(entry));
        }
        Ok(tally)
    }
}

/// One entry, and whether it has members this Meep does not know, which are not in it.
struct Entry(&'static Members);

impl<'de> DeserializeSeed<'de> for Entry {
    type Value = (OldEntry, bool);

    fn deserialize<D: serde::Deserializer<'de>>(
        self,
        entry: D,
    ) -> Result<(OldEntry, bool), D::Error> {
        entry.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Entry {
    type Value = (OldEntry, bool);

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an old entry")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(OldEntry, bool), A::Error> {
        let Members { always, together } = self.0;
        let mut members = Map::new();
        let mut unknown_members = false;
        while let Some(member) = map.next_key::<String>()? {
            let mut known = always.iter().chain(together.iter().flatten());
            if known.any(|name| *name == member) {
                let Stored(value) = map.next_value()?;
                if members.insert(member, value).is_some() {
                    return Err(de::Error::custom("a member is there twice"));
                }
            } else {
                map.next_value::<IgnoredAny>()?;
                unknown_members = true;
            }
        }
        let has = |name: &&str| members.contains_key(*name);
        let one_of_two = together.is_some_and(|[one, other]| has(&one) != has(&other));
        if one_of_two || !always.iter().all(has) {
            return Err(de::Error::custom("an entry lacks a member"));
        }
        // A null `actor`, `outcome` or time is a member that is there, which `OldEntry` reads as one that is not.
        let null = |name: &str| (members.get(name) == Some(&Value::Null)).then_some(Value::Null);
        let (actor, outcome) = (null("actor"), null("outcome"));
        let (source_as_of, imported_at) = (null("source_as_of"), null("imported_at"));
        let entry = OldEntry::deserialize(Value::Object(members)).map_err(de::Error::custom)?;
        let entry = OldEntry {
            actor: entry.actor.or(actor),
            outcome: entry.outcome.or(outcome),
            source_as_of: entry.source_as_of.or(source_as_of),
            imported_at: entry.imported_at.or(imported_at),
            ..entry
        };
        Ok((entry, unknown_members))
    }
}

/// A stored value as a rescue gives it: text, a number, null, `{"real": "inf"}` or `{"real": "-inf"}` for an
/// infinite number, or `{"hex": "..."}` for anything else.
struct Stored(Value);

impl<'de> de::Deserialize<'de> for Stored {
    fn deserialize<D: serde::Deserializer<'de>>(value: D) -> Result<Stored, D::Error> {
        value.deserialize_any(StoredVisitor)
    }
}

struct StoredVisitor;

impl<'de> Visitor<'de> for StoredVisitor {
    type Value = Stored;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("text, a number, null, an infinite number or hexadecimal bytes")
    }

    fn visit_unit<E>(self) -> Result<Stored, E> {
        Ok(Stored(Value::Null))
    }

    fn visit_i64<E>(self, n: i64) -> Result<Stored, E> {
        Ok(Stored(n.into()))
    }

    fn visit_u64<E>(self, n: u64) -> Result<Stored, E> {
        Ok(Stored(n.into()))
    }

    fn visit_f64<E>(self, n: f64) -> Result<Stored, E> {
        Ok(Stored(n.into()))
    }

    fn visit_str<E>(self, text: &str) -> Result<Stored, E> {
        Ok(Stored(text.into()))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Stored, A::Error> {
        let known = match map.next_entry::<String, String>()? {
            Some((member, bytes)) if member == "hex" && is_hex(&bytes) => {
                Value::Object(Map::from_iter([(member, Value::String(bytes))]))
            }
            Some((member, number)) if member == "real" && (number == "inf" || number == "-inf") => {
                json!({"real": number})
            }
            _ => return Err(de::Error::custom("not a stored value")),
        };
        if map.next_key::<IgnoredAny>()?.is_some() {
            return Err(de::Error::custom("not a stored value"));
        }
        Ok(Stored(known))
    }
}

/// Whether `text` is whole bytes in lowercase hexadecimal, as Meep writes them.
fn is_hex(text: &str) -> bool {
    text.len().is_multiple_of(2)
        && text
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Passes JSON on and notes a whole number outside what a store can hold (`i64`). Meep writes none, and the
/// parser would give one past 64 bits as a rounded real number, so it is looked for in the text itself. A real
/// number has a `.` or an exponent. A number's text is kept only as far as it takes to know.
struct WholeNumbers<R> {
    inner: R,
    in_text: bool,
    escaped: bool,
    real: bool,
    number: String,
    unfit: bool,
}

/// One more than the longest `i64` has, so a longer number stays too long.
const TOO_LONG: usize = "-9223372036854775808".len() + 1;

impl<R> WholeNumbers<R> {
    fn of(inner: R) -> WholeNumbers<R> {
        WholeNumbers {
            inner,
            in_text: false,
            escaped: false,
            real: false,
            number: String::new(),
            unfit: false,
        }
    }

    /// Look at the next byte. Every number in the file is followed by another byte, because the file is an object.
    fn take(&mut self, byte: u8) {
        if self.in_text {
            self.in_text = self.escaped || byte != b'"';
            self.escaped = !self.escaped && byte == b'\\';
            return;
        }
        match byte {
            b'0'..=b'9' | b'-' if self.number.len() < TOO_LONG => self.number.push(byte.into()),
            b'0'..=b'9' | b'-' => {}
            // The `e` of `true` too, which is no number.
            b'.' | b'e' | b'E' | b'+' => self.real = true,
            _ => {
                let fits =
                    self.real || self.number.is_empty() || self.number.parse::<i64>().is_ok();
                self.unfit |= !fits;
                self.number.clear();
                self.real = false;
                self.in_text = byte == b'"';
            }
        }
    }
}

impl<R: Read> Read for WholeNumbers<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        buf[..read].iter().for_each(|byte| self.take(*byte));
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// Whether `json` passes, read `at_once` bytes at a time.
    fn passes(json: &str, at_once: usize) -> bool {
        let mut reader = WholeNumbers::of(json.as_bytes());
        let mut buf = vec![0; at_once];
        while reader.read(&mut buf).unwrap() > 0 {}
        !reader.unfit
    }

    /// An entry or import whose values are larger than a row of a store may be is damage, and is not handed on.
    /// (Breaks: no limit; one value judged by itself; hexadecimal counted as text; the times that a restore adds left
    /// out; an import, or an entry of one of the two lists, not judged.)
    #[test]
    fn an_entry_that_no_store_can_hold_is_refused() {
        let entry = json!({
            "seq": 1, "ts": "then", "record_id": null, "kind": "old", "details": {"hex": "00ff"},
            "stored_prev_hash": "aa", "stored_hash": "bb"
        });
        let with = |more: Value| {
            let mut entry = entry.clone();
            for (name, value) in more.as_object().unwrap() {
                entry[name.as_str()] = value.clone();
            }
            entry
        };
        let own = with(json!({"actor": "owner", "outcome": "ok"}));
        let earlier = with(json!({"source_as_of": "0123456789", "imported_at": {"real": "inf"}}));
        let import = |time: &str, held: u64| {
            json!({
                "source_as_of": time, "imported_at": null, "read_to_end": null, "too_large": null,
                "entry_count": null, "held": held
            })
        };
        // 8 for the number, 4, 3, 2 for the four hexadecimal digits, 2 and 2; then what each has more.
        let common = 21;
        for (file, parts, largest) in [
            (json!([[], [own], []]), 1, common + 7 + 2 * 30),
            (json!([[import("", 1)], [], [earlier]]), 2, common + 10 + 8),
            (json!([[import("0123456789", 0)], [], []]), 1, 10),
        ] {
            let json = format!(
                "{{\"verified\": false, \"too_large\": false, \"read_to_end\": true,
                \"imports\": {}, \"entries\": {}, \"earlier_archive\": {}}}",
                file[0], file[1], file[2]
            );
            let read_with = |row_limit: u64| {
                let mut taken = 0;
                let file = read_within(json.as_bytes(), row_limit, &mut |_| taken += 1);
                (file.is_some(), taken)
            };
            assert_eq!(read_with(OLD_ROW_LIMIT), (true, parts), "{json}");
            assert_eq!(read_with(largest), (true, parts), "{json}");
            assert_eq!(read_with(largest - 1), (false, parts - 1), "{json}");
        }
    }

    /// An earlier entry with a null time counts what it has in the store, which is nothing for the time, when it is
    /// built and when it is checked. (Breaks: a null time read as no time, which the check counts as the longest.)
    #[test]
    fn a_null_time_of_an_earlier_entry_counts_nothing() {
        let import = json!({
            "source_as_of": "", "imported_at": null, "read_to_end": null, "too_large": null,
            "entry_count": null, "held": 1
        });
        let earlier = json!({
            "seq": 1, "ts": "then", "record_id": null, "kind": "old", "details": {"hex": "00ff"},
            "stored_prev_hash": "aa", "stored_hash": "bb", "source_as_of": null, "imported_at": null
        });
        let json = format!(
            "{{\"verified\": false, \"too_large\": false, \"read_to_end\": true,
            \"imports\": [{import}], \"entries\": [], \"earlier_archive\": [{earlier}]}}"
        );
        // 8 for the number, 4, 3, 2 for the four hexadecimal digits, 2 and 2, and nothing for the times.
        let largest = 21;
        let read_with = |row_limit: u64| {
            let mut taken = 0;
            let file = read_within(json.as_bytes(), row_limit, &mut |_| taken += 1);
            (file.is_some(), taken)
        };
        assert_eq!(read_with(largest + 1), (true, 2), "one byte above");
        assert_eq!(read_with(largest), (true, 2), "at the limit");
        assert_eq!(read_with(largest - 1), (false, 1), "one byte below");
    }

    /// (Breaks: digits in a text judged; an escaped quote taken for the end of a text; a real number refused; a
    /// number cut by the end of a read judged in halves; a very long one cut to one that fits.)
    #[test]
    fn only_a_whole_number_that_no_store_can_hold_is_noted() {
        let held = [
            "{\"n\": -9223372036854775808}",
            "{\"n\":[9223372036854775807,0,-7]}",
            "{\"n\": 1e300, \"m\": 9223372036854775808.0, \"o\": true}",
            "{\"9223372036854775808\": \"\\\" 99999999999999999999 \\\\\", \"n\": null}",
        ];
        let not_held = [
            "{\"n\": 9223372036854775808}",
            "{\"n\":[-9223372036854775809]}",
            "{\"n\":\"\\\\\",\"m\":18446744073709551616}",
            "{\"n\": 1.5, \"m\": 100000000000000000000000000000000000000000}",
        ];
        for at_once in [1, 7, 1024] {
            for json in held {
                assert!(passes(json, at_once), "{json}");
            }
            for json in not_held {
                assert!(!passes(json, at_once), "{json}");
            }
        }
    }
}
