//! Checking a rescue backup's `unverified-history/change-log.json` (spec 002 T105; FR-031; contracts/
//! backup-archive-format.md). Only its shape: the history is kept as it was found, so gaps, duplicates and
//! details that do not read are right, and no link of the old chain is followed.
//!
//! The file may be as large as a data file, so it is read as a stream: one stored value is held at a time and
//! nothing is kept but what is counted.

use crate::rescue::HistoryKept;
use meep_core::rescue::OldImport;
use serde::Deserializer as _;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::fmt;
use std::io::{self, BufReader, Read};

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

/// A history file that reads.
pub(crate) struct HistoryFile {
    pub(crate) found: HistoryFound,
    /// The imports its earlier archive came from; `None` when the file does not say.
    pub(crate) imports: Option<u64>,
    /// Whether it has members this Meep does not know. Their names and values are not kept.
    pub(crate) unknown_members: bool,
    /// Whether it has a whole number that no store can hold, in any member (`WholeNumbers`).
    pub(crate) unfit_number: bool,
}

/// The history file in `reader`, or `None` when it is not in the shape Meep writes: a member that is missing or
/// there twice, a value no stored value has, a claim that it is verified, or flags or imports that contradict the
/// lists.
pub(crate) fn read(reader: impl Read) -> Option<HistoryFile> {
    let mut numbers = WholeNumbers::of(reader);
    let file = {
        let mut json = serde_json::Deserializer::from_reader(BufReader::new(&mut numbers));
        let file = json.deserialize_map(FileVisitor).ok()?;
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
    let imports = file.imports.unwrap_or_default();
    if file.imports.is_some() && imports.held != Some(file.earlier_archive.count) {
        return None;
    }
    Some(HistoryFile {
        imports: file.imports.map(|imports| imports.count),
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
    imports: Option<Imports>,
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

struct FileVisitor;

impl<'de> Visitor<'de> for FileVisitor {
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
                    set_once::<_, A::Error>(&mut imports, map.next_value_seed(ImportList)?)?
                }
                "entries" => {
                    set_once::<_, A::Error>(&mut entries, map.next_value_seed(EntryList(&LIVE))?)?
                }
                "earlier_archive" => set_once::<_, A::Error>(
                    &mut earlier_archive,
                    map.next_value_seed(EntryList(&ARCHIVED))?,
                )?,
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
            imports,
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

struct ImportList;

impl<'de> DeserializeSeed<'de> for ImportList {
    type Value = Imports;

    fn deserialize<D: serde::Deserializer<'de>>(self, list: D) -> Result<Imports, D::Error> {
        list.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ImportList {
    type Value = Imports;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of imports")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Imports, A::Error> {
        let mut imports = Imports::default();
        while let Some(import) = list.next_element_seed(Import)? {
            imports.count += 1;
            imports.held = imports
                .held
                .zip(import.held)
                .and_then(|(all, held)| all.checked_add(held));
            imports.unknown_members |= import.unknown_members;
        }
        Ok(imports)
    }
}

/// One import; its value is what it adds to the count.
struct Import;

struct FoundImport {
    /// `None` when it contradicts itself.
    held: Option<u64>,
    unknown_members: bool,
}

impl<'de> DeserializeSeed<'de> for Import {
    type Value = FoundImport;

    fn deserialize<D: serde::Deserializer<'de>>(self, import: D) -> Result<FoundImport, D::Error> {
        import.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Import {
    type Value = FoundImport;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an import")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FoundImport, A::Error> {
        let (mut source_as_of, mut imported_at) = (None, None);
        let (mut read_to_end, mut too_large, mut entry_count) = (None, None, None);
        let mut held = None;
        let mut unknown_members = false;
        while let Some(member) = map.next_key::<String>()? {
            match member.as_str() {
                "source_as_of" => {
                    map.next_value::<Option<String>>()?;
                    set_once::<_, A::Error>(&mut source_as_of, ())?;
                }
                "imported_at" => {
                    map.next_value::<Option<String>>()?;
                    set_once::<_, A::Error>(&mut imported_at, ())?;
                }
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
        source_as_of.ok_or_else(|| missing("source_as_of"))?;
        imported_at.ok_or_else(|| missing("imported_at"))?;
        let import = OldImport {
            read_to_end: read_to_end.ok_or_else(|| missing("read_to_end"))?,
            too_large: too_large.ok_or_else(|| missing("too_large"))?,
            entry_count: entry_count.ok_or_else(|| missing("entry_count"))?,
            ..OldImport::unknown(held.ok_or_else(|| missing("held"))?)
        };
        Ok(FoundImport {
            held: import.is_sound().then_some(import.held),
            unknown_members,
        })
    }
}

/// A list of entries, each with exactly these members, and perhaps some this Meep does not know.
struct EntryList(&'static Members);

impl<'de> DeserializeSeed<'de> for EntryList {
    type Value = Tally;

    fn deserialize<D: serde::Deserializer<'de>>(self, list: D) -> Result<Tally, D::Error> {
        list.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for EntryList {
    type Value = Tally;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of old entries")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Tally, A::Error> {
        let mut tally = Tally::default();
        while let Some(unknown_members) = list.next_element_seed(Entry(self.0))? {
            tally.count += 1;
            tally.unknown_members |= unknown_members;
        }
        Ok(tally)
    }
}

/// One entry; its value says whether it has members this Meep does not know.
struct Entry(&'static Members);

impl<'de> DeserializeSeed<'de> for Entry {
    type Value = bool;

    fn deserialize<D: serde::Deserializer<'de>>(self, entry: D) -> Result<bool, D::Error> {
        entry.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Entry {
    type Value = bool;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an old entry")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
        let (mut always, mut together) = ([None::<()>; 9], [None::<()>; 2]);
        let mut unknown_members = false;
        while let Some(member) = map.next_key::<String>()? {
            let paired = self.0.together.iter().flatten().zip(&mut together);
            let mut members = self.0.always.iter().zip(&mut always).chain(paired);
            if let Some((_, slot)) = members.find(|(m, _)| **m == member) {
                map.next_value::<Stored>()?;
                set_once::<_, A::Error>(slot, ())?;
            } else {
                map.next_value::<IgnoredAny>()?;
                unknown_members = true;
            }
        }
        let one_of_two = together[0] != together[1];
        if always.contains(&None) || one_of_two {
            return Err(de::Error::custom("an entry lacks a member"));
        }
        Ok(unknown_members)
    }
}

/// A stored value as a rescue gives it: text, a number, null, `{"real": "inf"}` or `{"real": "-inf"}` for an
/// infinite number, or `{"hex": "..."}` for anything else.
struct Stored;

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
        Ok(Stored)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Stored, E> {
        Ok(Stored)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Stored, E> {
        Ok(Stored)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Stored, E> {
        Ok(Stored)
    }

    fn visit_str<E>(self, _: &str) -> Result<Stored, E> {
        Ok(Stored)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Stored, A::Error> {
        let known = match map.next_entry::<String, String>()? {
            Some((member, bytes)) if member == "hex" => is_hex(&bytes),
            Some((member, number)) if member == "real" => number == "inf" || number == "-inf",
            _ => false,
        };
        if !known || map.next_key::<IgnoredAny>()?.is_some() {
            return Err(de::Error::custom("not a stored value"));
        }
        Ok(Stored)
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
