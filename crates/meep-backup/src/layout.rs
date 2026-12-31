//! The owner backup's layout (contracts/backup-archive-format.md): the archive's entry names, the
//! SHA-256 hex form its manifest records, and the backup file's own name. The one owner of each, so
//! the writer, its verification and a restore cannot drift apart (clean-code review F10 to F12; owner
//! decision D176 step 1).

use sha2::{Digest, Sha256};
use time::OffsetDateTime;

/// The read-me, first in the archive.
pub(crate) const README: &str = "READ-ME-FIRST.txt";

/// The manifest, which lists every other entry but not itself.
pub(crate) const MANIFEST: &str = "manifest.json";

/// The store's own data id: its data is `data/store.json`; every other `data/<id>.json` is a
/// fragment's. A restore names the store data's problems under this id (WDP-7c N1).
pub(crate) const STORE_DATA: &str = "store";

/// The path of the store's own data file.
pub(crate) const STORE_DATA_PATH: &str = "data/store.json";

/// The manifest's schema.
pub(crate) const MANIFEST_SCHEMA: &str = "schema/manifest.schema.json";

/// The store data's schema.
pub(crate) const STORE_SCHEMA: &str = "schema/store.schema.json";

/// The folder of a rescue backup's old history, which nothing vouches for (FR-031).
const HISTORY_DIR: &str = "unverified-history/";

/// The old change log of a rescue backup, last in the archive.
pub(crate) const HISTORY: &str = "unverified-history/change-log.json";

/// The folder every data file is in.
const DATA_DIR: &str = "data/";

/// The folder every schema is in.
const SCHEMA_DIR: &str = "schema/";

/// The archive's own entries, which no fragment's entry may take.
const ENVELOPE: [&str; 5] = [
    README,
    MANIFEST,
    STORE_DATA_PATH,
    MANIFEST_SCHEMA,
    STORE_SCHEMA,
];

/// What a rescue backup has beside each feature's data and schema and the manifest, which does not list itself.
pub(crate) const RESCUE_ENTRIES: [&str; 5] = [
    README,
    STORE_DATA_PATH,
    MANIFEST_SCHEMA,
    STORE_SCHEMA,
    HISTORY,
];

/// `data/<id>.json`, the data of fragment `id`.
pub(crate) fn data_path(id: &str) -> String {
    format!("{DATA_DIR}{id}.json")
}

/// `schema/<id>.schema.json`, the schema of fragment `id`.
pub(crate) fn schema_path(id: &str) -> String {
    format!("{SCHEMA_DIR}{id}.schema.json")
}

/// Whether `path` is a data file, the store's or a fragment's.
pub(crate) fn is_data(path: &str) -> bool {
    path.starts_with(DATA_DIR)
}

/// Whether `path` is old history that nothing vouches for.
pub(crate) fn is_history(path: &str) -> bool {
    path.starts_with(HISTORY_DIR)
}

/// Whether `path` may be as large as a data file: the data itself, and an old history, which grows with it.
/// The reader's limits and the writer's size check both ask this, so the writer never makes what the reader
/// refuses.
pub(crate) fn has_data_limit(path: &str) -> bool {
    is_data(path) || is_history(path)
}

/// The id of the data file at `path`, `data/<id>.json`; `None` for any other entry.
pub(crate) fn data_id(path: &str) -> Option<&str> {
    path.strip_prefix(DATA_DIR)
        .and_then(|p| p.strip_suffix(".json"))
}

/// Whether a fragment with this id would take one of the archive's own entries: its data or its schema
/// path is an envelope entry (`store` and `manifest`).
pub(crate) fn is_reserved_id(id: &str) -> bool {
    ENVELOPE.contains(&data_path(id).as_str()) || ENVELOPE.contains(&schema_path(id).as_str())
}

/// The SHA-256 of `bytes` (an entry's content, not its compressed bytes) as 64 lowercase hex
/// characters, the form `ChainHash::to_hex` uses.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let mut sha = Sha256::new();
    sha.update(bytes);
    finish_hex(sha)
}

/// The SHA-256 of what `sha` was given, in pieces, in the same hex form (a streamed entry, the whole file).
pub(crate) fn finish_hex(sha: Sha256) -> String {
    sha.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The 32 bytes of a SHA-256 in the form `sha256_hex` writes, or `None` for any other text.
pub(crate) fn sha256_from_hex(text: &str) -> Option<[u8; 32]> {
    if !is_sha256_hex(text) {
        return None;
    }
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).ok()?;
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

/// Whether `text` is in the form `sha256_hex` writes: exactly 64 characters of `0-9a-f`.
pub(crate) fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

const FILE_PREFIX: &str = "meep-backup-";
const RESCUE_PREFIX: &str = "meep-rescue-backup-";
const FILE_SUFFIX: &str = ".zip";
const PARTIAL_SUFFIX: &str = ".partial";

/// A backup file's name, `meep-backup-<as-of compact UTC>.zip`, and the `.partial` name it is written
/// under first. The writer builds it from the snapshot's moment; the stale-partial sweep parses it
/// (D103-A). A rescue backup's name starts `meep-rescue-backup-`, and it alone can end in a number, `Z-2.zip`
/// and on, when the name without one is taken. Parsing checks the shape Meep makes, `YYYYMMDDTHHMMSS`, digit by digit, not the date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BackupFileName {
    prefix: &'static str,
    /// `YYYYMMDDTHHMMSS`.
    stamp: String,
    /// Which backup of that moment it is, from 1; the name says it from 2 on.
    number: u32,
}

impl BackupFileName {
    /// The name of a backup made at `as_of`, which the caller gives in UTC.
    pub(crate) fn at(as_of: OffsetDateTime) -> BackupFileName {
        Self::with_prefix(FILE_PREFIX, as_of)
    }

    /// The name of a rescue backup made at `as_of`, which the caller gives in UTC.
    pub(crate) fn rescue_at(as_of: OffsetDateTime) -> BackupFileName {
        Self::with_prefix(RESCUE_PREFIX, as_of)
    }

    fn with_prefix(prefix: &'static str, as_of: OffsetDateTime) -> BackupFileName {
        BackupFileName {
            prefix,
            stamp: format!(
                "{:04}{:02}{:02}T{:02}{:02}{:02}",
                as_of.year(),
                u8::from(as_of.month()),
                as_of.day(),
                as_of.hour(),
                as_of.minute(),
                as_of.second()
            ),
            number: 1,
        }
    }

    /// The name for one more backup of the same moment.
    pub(crate) fn one_more(self) -> BackupFileName {
        BackupFileName {
            number: self.number.saturating_add(1),
            ..self
        }
    }

    /// Exactly `meep-backup-YYYYMMDDTHHMMSSZ.zip`, or `None`.
    pub(crate) fn parse(name: &str) -> Option<BackupFileName> {
        Self::parse_with(FILE_PREFIX, name).filter(|n| n.number == 1)
    }

    /// Exactly `meep-rescue-backup-YYYYMMDDTHHMMSSZ.zip`, or that with a number from 2 on after the `Z`, or
    /// `None`.
    pub(crate) fn parse_rescue(name: &str) -> Option<BackupFileName> {
        Self::parse_with(RESCUE_PREFIX, name)
    }

    fn parse_with(prefix: &'static str, name: &str) -> Option<BackupFileName> {
        let (stamp, number) = name
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(FILE_SUFFIX))
            .and_then(|rest| rest.split_once('Z'))?;
        let number = match number.strip_prefix('-') {
            Some(number) => number.parse().ok().filter(|n| *n > 1)?,
            None if number.is_empty() => 1,
            None => return None,
        };
        let bytes = stamp.as_bytes();
        let shaped = bytes.len() == 15
            && bytes[8] == b'T'
            && bytes[..8].iter().all(u8::is_ascii_digit)
            && bytes[9..].iter().all(u8::is_ascii_digit);
        let parsed = BackupFileName {
            prefix,
            stamp: stamp.to_string(),
            number,
        };
        // Only the one way Meep writes a number: no `-02`, no `-+2`.
        (shaped && parsed.file_name() == name).then_some(parsed)
    }

    /// Exactly `meep-backup-YYYYMMDDTHHMMSSZ.zip.partial`, or `None`.
    pub(crate) fn parse_partial(name: &str) -> Option<BackupFileName> {
        name.strip_suffix(PARTIAL_SUFFIX).and_then(Self::parse)
    }

    /// The `.partial` name of what `parse_rescue` takes, or `None`.
    pub(crate) fn parse_rescue_partial(name: &str) -> Option<BackupFileName> {
        name.strip_suffix(PARTIAL_SUFFIX)
            .and_then(Self::parse_rescue)
    }

    /// The final name.
    pub(crate) fn file_name(&self) -> String {
        let number = match self.number {
            1 => String::new(),
            n => format!("-{n}"),
        };
        format!("{}{}Z{number}{FILE_SUFFIX}", self.prefix, self.stamp)
    }

    /// The name the file is written under before it is verified and published.
    pub(crate) fn partial_name(&self) -> String {
        format!("{}{PARTIAL_SUFFIX}", self.file_name())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! The layout's own names, spelled out here as the contract writes them, so a renamed entry is
    //! caught (F10 to F12). Synthetic values only.
    use super::{
        BackupFileName, HISTORY, MANIFEST, MANIFEST_SCHEMA, README, STORE_DATA, STORE_DATA_PATH,
        STORE_SCHEMA, data_id, data_path, has_data_limit, is_data, is_history, is_reserved_id,
        is_sha256_hex, schema_path, sha256_hex,
    };
    use meep_core::clock::parse_rfc3339;

    #[test]
    fn the_entry_names_are_the_contracts() {
        assert_eq!(README, "READ-ME-FIRST.txt");
        assert_eq!(MANIFEST, "manifest.json");
        assert_eq!(STORE_DATA_PATH, "data/store.json");
        assert_eq!(MANIFEST_SCHEMA, "schema/manifest.schema.json");
        assert_eq!(STORE_SCHEMA, "schema/store.schema.json");
        assert_eq!(data_path("sample-notes"), "data/sample-notes.json");
        assert_eq!(
            schema_path("sample-notes"),
            "schema/sample-notes.schema.json"
        );
    }

    #[test]
    fn the_store_data_is_the_store_ids_data_file() {
        assert_eq!(data_path(STORE_DATA), STORE_DATA_PATH);
        assert_eq!(schema_path(STORE_DATA), STORE_SCHEMA);
    }

    #[test]
    fn a_data_files_id_reads_back() {
        assert_eq!(data_id(&data_path("sample-notes")), Some("sample-notes"));
        assert_eq!(data_id(STORE_DATA_PATH), Some(STORE_DATA));
        assert_eq!(data_id(&schema_path("sample-notes")), None);
        assert_eq!(data_id(README), None);
        assert_eq!(data_id("data/sample-notes.txt"), None);
        assert!(is_data(&data_path("sample-notes")));
        assert!(!is_data(MANIFEST_SCHEMA));
    }

    #[test]
    fn only_ids_that_take_an_envelope_entry_are_reserved() {
        assert!(is_reserved_id("store"));
        assert!(is_reserved_id("manifest"));
        assert!(!is_reserved_id("sample-notes"));
        assert!(!is_reserved_id("readme"));
    }

    #[test]
    fn the_sha256_hex_is_64_lowercase_characters() {
        // SHA-256 of the empty input (FIPS 180-4 test vector).
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(sha256_hex(b""), empty);
        assert!(is_sha256_hex(&sha256_hex(b"synthetic")));
        assert!(!is_sha256_hex(&empty.to_uppercase()));
        assert!(!is_sha256_hex(&empty[1..]));
        assert!(!is_sha256_hex(&format!("{empty}0")));
        assert!(!is_sha256_hex(&empty.replace('e', "g")));
    }

    /// F10 to F12: the name the writer builds is the name the sweep parses, final and partial.
    #[test]
    fn a_backup_file_name_round_trips() {
        let as_of = parse_rfc3339("2026-11-22T08:05:09Z").unwrap();
        let name = BackupFileName::at(as_of);
        assert_eq!(name.file_name(), "meep-backup-20261122T080509Z.zip");
        assert_eq!(
            name.partial_name(),
            "meep-backup-20261122T080509Z.zip.partial"
        );
        assert_eq!(BackupFileName::parse(&name.file_name()), Some(name.clone()));
        assert_eq!(
            BackupFileName::parse_partial(&name.partial_name()),
            Some(name.clone())
        );
        assert_eq!(BackupFileName::parse(&name.partial_name()), None);
        assert_eq!(BackupFileName::parse_partial(&name.file_name()), None);
    }

    /// A rescue backup's name round-trips too, and neither kind is taken for the other: the ordinary sweep
    /// of stale partials (D103-A) never matches a rescue backup's.
    #[test]
    fn a_rescue_backups_name_is_its_own() {
        let as_of = parse_rfc3339("2026-11-22T08:05:09Z").unwrap();
        let name = BackupFileName::rescue_at(as_of);
        assert_eq!(name.file_name(), "meep-rescue-backup-20261122T080509Z.zip");
        assert_eq!(
            BackupFileName::parse_rescue(&name.file_name()),
            Some(name.clone())
        );
        assert_eq!(BackupFileName::parse(&name.file_name()), None);
        assert_eq!(BackupFileName::parse_partial(&name.partial_name()), None);
        assert_eq!(
            BackupFileName::parse_rescue_partial(&name.partial_name()),
            Some(name.clone())
        );
        assert_eq!(
            BackupFileName::parse_rescue_partial(&name.file_name()),
            None
        );
        let ordinary = BackupFileName::at(as_of).file_name();
        assert_eq!(BackupFileName::parse_rescue(&ordinary), None);
    }

    /// The numbered names of one moment, which only a rescue backup has, and only as Meep writes them.
    #[test]
    fn a_taken_rescue_name_has_a_next_one() {
        let as_of = parse_rfc3339("2026-11-22T08:05:09Z").unwrap();
        let second = BackupFileName::rescue_at(as_of).one_more();
        assert_eq!(
            second.file_name(),
            "meep-rescue-backup-20261122T080509Z-2.zip"
        );
        for name in [second.clone().one_more(), second] {
            assert_eq!(
                BackupFileName::parse_rescue(&name.file_name()),
                Some(name.clone())
            );
            assert_eq!(
                BackupFileName::parse_rescue_partial(&name.partial_name()),
                Some(name)
            );
        }
        for number in ["-", "-0", "-1", "-02", "-+2", "-x", "2", "-2-2"] {
            let name = format!("meep-rescue-backup-20261122T080509Z{number}.zip");
            assert_eq!(BackupFileName::parse_rescue(&name), None, "{name}");
        }
        let ordinary = "meep-backup-20261122T080509Z-2.zip";
        assert_eq!(BackupFileName::parse(ordinary), None);
    }

    /// The old history has a data file's size limit, and no other entry outside `data/` has.
    #[test]
    fn only_data_and_the_old_history_have_the_data_limit() {
        assert!(has_data_limit(&data_path("sample-notes")));
        assert!(is_history(HISTORY) && has_data_limit(HISTORY));
        assert!(!is_data(HISTORY));
        for path in [README, MANIFEST, MANIFEST_SCHEMA, STORE_SCHEMA] {
            assert!(!has_data_limit(path), "{path}");
        }
    }
}
