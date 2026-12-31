//! Checking a rescue backup's `unverified-history/change-log.json` (spec 002 T105; FR-031; contracts/
//! backup-archive-format.md). Only its shape: the history is kept as it was found, so gaps, duplicates and
//! details that do not read are right, and no link of the old chain is followed.
//!
//! The file may be as large as a data file, so it is read as a stream: one stored value is held at a time and
//! nothing is kept but what is counted.

use crate::rescue::HistoryKept;
use serde::Deserializer as _;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::fmt;
use std::io::{BufReader, Read};

/// The members of an entry of the store's own change log.
const LIVE: [&str; 9] = [
    "seq",
    "ts",
    "record_id",
    "kind",
    "details",
    "stored_prev_hash",
    "stored_hash",
    "actor",
    "outcome",
];

/// The members of an entry that an earlier rescue restore had archived (data-model.md
/// `unverified_log_archive`).
const ARCHIVED: [&str; 9] = [
    "seq",
    "ts",
    "record_id",
    "kind",
    "details",
    "stored_prev_hash",
    "stored_hash",
    "source_as_of",
    "imported_at",
];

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
    /// Whether it has members this Meep does not know. Their names and values are not kept.
    pub(crate) unknown_members: bool,
}

/// The history file in `reader`, or `None` when it is not in the shape Meep writes: a member that is missing or
/// there twice, a value no stored value has, a claim that it is verified, or flags that contradict the lists.
pub(crate) fn read(reader: impl Read) -> Option<HistoryFile> {
    let mut json = serde_json::Deserializer::from_reader(BufReader::new(reader));
    let file = json.deserialize_map(FileVisitor).ok()?;
    json.end().ok()?;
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
    Some(HistoryFile {
        found: HistoryFound {
            kept,
            entries: file.entries.count,
            earlier_archive: file.earlier_archive.count,
        },
        unknown_members: file.unknown_members
            || file.entries.unknown_members
            || file.earlier_archive.unknown_members,
    })
}

/// The file's members as they stand.
struct RawFile {
    verified: bool,
    too_large: bool,
    read_to_end: bool,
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

struct FileVisitor;

impl<'de> Visitor<'de> for FileVisitor {
    type Value = RawFile;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an old change log")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawFile, A::Error> {
        let (mut verified, mut too_large, mut read_to_end) = (None, None, None);
        let (mut entries, mut earlier_archive) = (None, None);
        let mut unknown_members = false;
        while let Some(member) = map.next_key::<String>()? {
            match member.as_str() {
                "verified" => set_once::<_, A::Error>(&mut verified, map.next_value()?)?,
                "too_large" => set_once::<_, A::Error>(&mut too_large, map.next_value()?)?,
                "read_to_end" => set_once::<_, A::Error>(&mut read_to_end, map.next_value()?)?,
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

/// A list of entries, each with exactly these members, and perhaps some this Meep does not know.
struct EntryList(&'static [&'static str; 9]);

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
struct Entry(&'static [&'static str; 9]);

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
        let mut seen = [None::<()>; 9];
        let mut unknown_members = false;
        while let Some(member) = map.next_key::<String>()? {
            let known = self.0.iter().zip(&mut seen).find(|(m, _)| **m == member);
            if let Some((_, slot)) = known {
                map.next_value::<Stored>()?;
                set_once::<_, A::Error>(slot, ())?;
            } else {
                map.next_value::<IgnoredAny>()?;
                unknown_members = true;
            }
        }
        if seen.contains(&None) {
            return Err(de::Error::custom("an entry lacks a member"));
        }
        Ok(unknown_members)
    }
}

/// A stored value as a rescue gives it: text, a number, null, or `{"hex": "..."}` for anything else.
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
        f.write_str("text, a number, null or hexadecimal bytes")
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
        let bytes = match map.next_entry::<String, String>()? {
            Some((member, bytes)) if member == "hex" => bytes,
            _ => return Err(de::Error::custom("not a stored value")),
        };
        if !is_hex(&bytes) || map.next_key::<IgnoredAny>()?.is_some() {
            return Err(de::Error::custom("not hexadecimal bytes"));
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
