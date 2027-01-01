//! The backup part `interface`, version 1.0 (spec 010 T019, T020; data-model.md "In the backup", FR-036,
//! FR-037, FR-038). It holds the settings record, which a backup must claim: a record that no part
//! claims makes every backup refuse (`BackupRecordsUnclaimed`, D152).
//!
//! The data is `{"settings": [record, ...]}`. A record is `id`, `address`, `provenance`, `created_at`,
//! `updated_at` and `values`, the stored settings as a JSON object. Members of `values` that this Meep
//! does not know travel as they are (data-model.md, FR-038). The array has room for one more kind of
//! record beside it later (notices, T036 to T038); nothing for it is built here.
//!
//! A problem names its rule and a fixed field path, never a value and never a member name taken from
//! the data (the `Problem` contract).

use crate::address::Address;
use crate::clock::{parse_rfc3339, to_rfc3339};
use crate::errors::Error;
use crate::fragment::{
    BackupFragment, FormatVersion, Problem, RestoreSink, RestoredRecord, Snapshot,
};
use crate::ids::RecordId;
use crate::ports::{ChangeLog, Envelope, Provenance};
use crate::ui::settings;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// The id of this part: `data/interface.json` in a backup.
pub const FRAGMENT_ID: &str = "interface";

/// The version of this part's data.
pub const VERSION: FormatVersion = FormatVersion::new(1, 0);

const SETTINGS: &str = "settings";
const VALUES: &str = "values";

/// The members a settings record has in this version; any other is unknown (`INTERFACE-13`).
const RECORD_MEMBERS: [&str; 6] = [
    "id",
    "address",
    "provenance",
    "created_at",
    "updated_at",
    VALUES,
];

/// The most bytes in one text of `values`, a member name or a string. Settings are short codes.
const MAX_TEXT: usize = 256;
/// The most values in one `values`, counting every one inside it. Settings are a handful.
const MAX_NODES: usize = 1024;
/// The most member names one `INTERFACE-13` warning lists, and the most characters of each.
const MAX_LISTED: usize = 20;
const MAX_LISTED_NAME: usize = 64;

/// Register the addresses this part owns, once, where the store registers its addresses at start
/// (FOUND-13, R16). A second call is refused, as for any address.
pub fn register_addresses(log: &impl ChangeLog) -> Result<(), Error> {
    log.register_address(Address::parse(settings::ADDRESS)?)
}

/// The backup part `interface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct InterfaceFragment;

impl BackupFragment for InterfaceFragment {
    fn fragment_id(&self) -> &str {
        FRAGMENT_ID
    }

    fn fragment_version(&self) -> FormatVersion {
        VERSION
    }

    fn record_count(&self, data: &Value) -> Option<u64> {
        u64::try_from(settings_of(data)?.len()).ok()
    }

    fn record_ids(&self, data: &Value) -> Option<Vec<RecordId>> {
        settings_of(data)?
            .iter()
            .map(|record| field(record, "id")?.parse().ok())
            .collect()
    }

    /// Every record at the settings address, by id. A record whose key alone was destroyed is skipped
    /// (D147); one that does not read, or is no JSON object, is an error, so the backup refuses (D145-C).
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        let destroyed = snapshot.key_destroyed();
        let mut envelopes = snapshot.list(Some(settings::ADDRESS));
        envelopes.retain(|e| {
            !destroyed.contains(&e.id) && e.address.as_str().eq_ignore_ascii_case(settings::ADDRESS)
        });
        envelopes.sort_by_key(|e| e.id);
        let records = envelopes
            .iter()
            .map(|e| exported(snapshot, e))
            .collect::<Result<Vec<Value>, Error>>()?;
        let mut data = Map::new();
        data.insert(SETTINGS.to_string(), Value::Array(records));
        Ok(Value::Object(data))
    }

    fn schema(&self) -> Value {
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "required": [SETTINGS],
            "properties": {
                SETTINGS: {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "address", "provenance", "created_at", "updated_at", VALUES],
                        "properties": {
                            "id": { "type": "string" },
                            "address": { "const": settings::ADDRESS },
                            "provenance": { "enum": ["entered", "imported", "restored"] },
                            "created_at": { "type": "string" },
                            "updated_at": { "type": "string" },
                            VALUES: { "type": "object" }
                        }
                    }
                }
            }
        })
    }

    /// Proposed: the owner has not read this text yet (spec 010 T020).
    fn readme_section(&self) -> String {
        README_SECTION.to_string()
    }

    /// `INTERFACE-01`: the data is not an object with a `settings` list; `-02`: a record is not an
    /// object; `-03`: its id is not a record id; `-04`: its address is not the settings address;
    /// `-05`: its provenance is not one Meep keeps; `-06`: a time is not RFC 3339, once per field;
    /// `-07`: `values` is not an object; `-08`: an id is repeated; `-09`: there is more than one
    /// settings record; `-10`: a text in `values` is longer than 256 bytes; `-11`: a text in `values`
    /// holds a control or direction character; `-12`: `values` holds more than 1024 values.
    fn validate(&self, data: &Value) -> Vec<Problem> {
        let Some(records) = settings_of(data) else {
            return vec![problem("INTERFACE-01", SETTINGS.to_string())];
        };
        let mut problems = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, record) in records.iter().enumerate() {
            problems.extend(check_record(i, record));
            if let Some(id) = field(record, "id")
                && !seen.insert(id)
            {
                problems.push(problem("INTERFACE-08", format!("{SETTINGS}[{i}].id")));
            }
        }
        if records.len() > 1 {
            problems.push(problem("INTERFACE-09", SETTINGS.to_string()));
        }
        problems
    }

    /// `INTERFACE-13`: members this version does not read, at the top level or in a record, as one
    /// warning whose location names them, sorted: a top-level member by its name, a record's as
    /// `settings[i].<name>`. Names only, never values; a name that is long or holds anything but
    /// plain ASCII is listed as `?`, and at most 20 are listed (XDL11). Members of `values` are not
    /// listed: a value this Meep does not know is kept as it is (FR-038).
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        let mut names: Vec<String> = Vec::new();
        if let Some(top) = data.as_object() {
            names.extend(
                top.keys()
                    .filter(|name| *name != SETTINGS)
                    .map(|n| plain(n)),
            );
        }
        for (i, record) in settings_of(data).into_iter().flatten().enumerate() {
            let members = record.as_object().into_iter().flat_map(|m| m.keys());
            names.extend(
                members
                    .filter(|name| !RECORD_MEMBERS.contains(&name.as_str()))
                    .map(|name| format!("{SETTINGS}[{i}].{}", plain(name))),
            );
        }
        if names.is_empty() {
            return Vec::new();
        }
        names.sort();
        let more = names.len().saturating_sub(MAX_LISTED);
        names.truncate(MAX_LISTED);
        let mut location = names.join(", ");
        if more > 0 {
            location.push_str(&format!(" and {more} more"));
        }
        vec![problem("INTERFACE-13", location)]
    }

    /// Hands each record to `sink` as the backup holds it (validated data only; D154 a). A record
    /// that does not read is `BackupDamaged`, never skipped (D152).
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        for record in settings_of(data).ok_or(Error::BackupDamaged)? {
            sink.restore(restored(record).ok_or(Error::BackupDamaged)?)?;
        }
        Ok(())
    }
}

/// Proposed: the part of READ-ME-FIRST.txt for the settings (ASCII; the same text is
/// `docs/format/fragments/interface.txt`).
const README_SECTION: &str = "\
Interface settings (data/interface.json)
Your choices of theme and language. They are there only after you change one. \
In values, theme is light, dark or device, and language is a language code such as en. \
A setting you did not change is missing, and Meep uses its default. \
Values Meep does not know are kept as they are. Times are RFC 3339, in UTC.";

/// The records of `data`, when it has the shape `{"settings": [...]}`.
fn settings_of(data: &Value) -> Option<&Vec<Value>> {
    data.get(SETTINGS)?.as_array()
}

/// One record as a backup holds it. Content that is no JSON object is damage the backup cannot
/// carry, so the record is `Unreadable` and the backup refuses (D145-C).
fn exported(snapshot: &dyn Snapshot, envelope: &Envelope) -> Result<Value, Error> {
    let record = snapshot.read(envelope.id)?;
    let values = match serde_json::from_slice::<Value>(&record.content) {
        Ok(values @ Value::Object(_)) => values,
        _ => return Err(Error::Unreadable { id: envelope.id }),
    };
    let time = |t| to_rfc3339(t).map_err(|_| Error::BackupBuildRefused);
    Ok(json!({
        "id": envelope.id.to_string(),
        "address": envelope.address.as_str(),
        "provenance": envelope.provenance.as_str(),
        "created_at": time(envelope.created_at)?,
        "updated_at": time(envelope.updated_at)?,
        VALUES: values,
    }))
}

/// Every problem of one record (`INTERFACE-02` to `-07`, `-10` to `-12`).
fn check_record(i: usize, record: &Value) -> Vec<Problem> {
    let at = |member: &str| format!("{SETTINGS}[{i}].{member}");
    if !record.is_object() {
        return vec![problem("INTERFACE-02", format!("{SETTINGS}[{i}]"))];
    }
    let mut problems = Vec::new();
    if field(record, "id")
        .and_then(|t| t.parse::<RecordId>().ok())
        .is_none()
    {
        problems.push(problem("INTERFACE-03", at("id")));
    }
    let own_address = field(record, "address")
        .is_some_and(|address| address.eq_ignore_ascii_case(settings::ADDRESS));
    if !own_address {
        problems.push(problem("INTERFACE-04", at("address")));
    }
    if field(record, "provenance")
        .and_then(Provenance::from_stored)
        .is_none()
    {
        problems.push(problem("INTERFACE-05", at("provenance")));
    }
    for name in ["created_at", "updated_at"] {
        if field(record, name)
            .and_then(|t| parse_rfc3339(t).ok())
            .is_none()
        {
            problems.push(problem("INTERFACE-06", at(name)));
        }
    }
    match record.get(VALUES).and_then(Value::as_object) {
        None => problems.push(problem("INTERFACE-07", at(VALUES))),
        Some(values) => {
            let found = scan(values);
            for (seen, rule) in [
                (found.too_long, "INTERFACE-10"),
                (found.bad_character, "INTERFACE-11"),
                (found.too_many, "INTERFACE-12"),
            ] {
                if seen {
                    problems.push(problem(rule, at(VALUES)));
                }
            }
        }
    }
    problems
}

/// What `scan` found in `values`.
#[derive(Default)]
struct Found {
    too_long: bool,
    bad_character: bool,
    too_many: bool,
}

/// Look at every member name and string inside `values`, without recursion and without looking at more
/// than `MAX_NODES` values, so no hostile depth or width costs more than that.
fn scan(values: &Map<String, Value>) -> Found {
    let mut found = Found::default();
    let mut pending: Vec<&Value> = Vec::new();
    for (name, value) in values {
        note_text(&mut found, name);
        pending.push(value);
    }
    let mut nodes = 0usize;
    while let Some(value) = pending.pop() {
        nodes += 1;
        if nodes > MAX_NODES {
            found.too_many = true;
            break;
        }
        match value {
            Value::String(text) => note_text(&mut found, text),
            Value::Array(items) => pending.extend(items),
            Value::Object(members) => {
                for (name, value) in members {
                    note_text(&mut found, name);
                    pending.push(value);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
    found
}

fn note_text(found: &mut Found, text: &str) {
    found.too_long |= text.len() > MAX_TEXT;
    // Only what fits is looked at for characters: a text that is too long is refused already.
    found.bad_character |= text
        .chars()
        .take(MAX_TEXT)
        .any(|c| c.is_control() || is_direction(c));
}

/// The characters that change how text reads: the Arabic letter mark, the left-to-right and
/// right-to-left marks, the embeddings and overrides, and the isolates.
fn is_direction(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// A member name for a warning: itself when it is short plain ASCII, else `?`.
fn plain(name: &str) -> String {
    let fits = name.len() <= MAX_LISTED_NAME && name.bytes().all(|b| b.is_ascii_graphic());
    if fits {
        name.to_string()
    } else {
        "?".to_string()
    }
}

/// One exported record as the backup holds it; `None` when any field does not read.
fn restored(record: &Value) -> Option<RestoredRecord> {
    let time = |name| field(record, name).and_then(|t| parse_rfc3339(t).ok());
    let address = Address::parse(field(record, "address")?).ok()?;
    if !address.as_str().eq_ignore_ascii_case(settings::ADDRESS) {
        return None;
    }
    let values = record.get(VALUES)?.as_object()?;
    Some(RestoredRecord {
        id: field(record, "id")?.parse().ok()?,
        address,
        provenance: Provenance::from_stored(field(record, "provenance")?)?,
        created_at: time("created_at")?,
        updated_at: time("updated_at")?,
        // The form `settings` writes: compact JSON, so an unknown member is as it was.
        content: Value::Object(values.clone()).to_string().into_bytes(),
    })
}

/// One member of a record, when it is text.
fn field<'a>(record: &'a Value, name: &str) -> Option<&'a str> {
    record.get(name).and_then(Value::as_str)
}

fn problem(rule_id: &str, location: String) -> Problem {
    Problem {
        rule_id: rule_id.to_string(),
        location,
    }
}
