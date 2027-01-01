//! The backup part `interface`, version 1.0 (spec 010 T019, T020, T038; data-model.md "In the backup",
//! FR-036, FR-037, FR-038). It holds the settings record and the notice records, which a backup must claim: a
//! record that no part claims makes every backup refuse (`BackupRecordsUnclaimed`, D152).
//!
//! The data is `{"settings": [record, ...], "notices": [record, ...]}`, both lists always there, each empty
//! when the store has none. A record is `id`, `address`, `provenance`, `created_at`,
//! `updated_at`, and then either `values`, the stored settings as a JSON object, or `text`, for content that
//! is valid UTF-8 but no JSON object (damage, or a form `values` would not give back byte for byte), kept
//! as it is so no backup refuses for it; a damaged notice therefore hides no other and stops no backup.
//! Members of `values` that this Meep does not know travel as they are (data-model.md, FR-038), and so
//! does a notice with a code this Meep does not know. Nothing of the content of a notice is checked: it
//! is whatever the store holds.
//!
//! `validate` refuses only what no store can hold. A state a store can hold, such as two settings records
//! or a very long value, is no problem: the writer never calls `validate`, so refusing it would make a
//! backup that succeeds and can never be restored (ports.md, `validate`).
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
use crate::ui::{notices, settings};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// The id of this part: `data/interface.json` in a backup.
pub const FRAGMENT_ID: &str = "interface";

/// The version of this part's data.
pub const VERSION: FormatVersion = FormatVersion::new(1, 0);

const SETTINGS: &str = "settings";
const NOTICES: &str = "notices";
const VALUES: &str = "values";
const TEXT: &str = "text";

/// The two lists of the part: the member that holds each, and the address of its records.
const LISTS: [(&str, &str); 2] = [(SETTINGS, settings::ADDRESS), (NOTICES, notices::ADDRESS)];

/// The members a settings record has in this version; any other is unknown (`INTERFACE-09`).
const RECORD_MEMBERS: [&str; 7] = [
    "id",
    "address",
    "provenance",
    "created_at",
    "updated_at",
    VALUES,
    TEXT,
];

/// The most member names one `INTERFACE-09` warning lists, and the most characters of each.
const MAX_LISTED: usize = 20;
const MAX_LISTED_NAME: usize = 64;

/// Register the addresses this part owns, once, where the store registers its addresses at start
/// (FOUND-13, R16). A second call is refused, as for any address.
pub fn register_addresses(log: &impl ChangeLog) -> Result<(), Error> {
    log.register_address(Address::parse(settings::ADDRESS)?)?;
    log.register_address(Address::parse(notices::ADDRESS)?)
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

    /// The same addresses as `register_addresses`. One that does not parse would be left out, and every restore
    /// of its records refused.
    fn addresses(&self) -> Vec<Address> {
        LISTS
            .iter()
            .filter_map(|(_, address)| Address::parse(address).ok())
            .collect()
    }

    fn record_count(&self, data: &Value) -> Option<u64> {
        let (settings, notices) = lists_of(data)?;
        u64::try_from(settings.len() + notices.len()).ok()
    }

    fn record_ids(&self, data: &Value) -> Option<Vec<RecordId>> {
        let (settings, notices) = lists_of(data)?;
        settings
            .iter()
            .chain(notices)
            .map(|record| field(record, "id")?.parse().ok())
            .collect()
    }

    /// Every record at the settings address and at the notices address, each list by id. A record whose key alone was destroyed is skipped
    /// (D147). One that does not read, or whose content is not UTF-8, is an error, so the backup refuses (D145-C).
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        let destroyed = snapshot.key_destroyed();
        let mut data = Map::new();
        for (member, address) in LISTS {
            let mut envelopes = snapshot.list(Some(address));
            // The address has five segments, so the prefix of five means this address and no other.
            envelopes.retain(|e| !destroyed.contains(&e.id));
            envelopes.sort_by_key(|e| e.id);
            let records = envelopes
                .iter()
                .map(|e| exported(snapshot, e))
                .collect::<Result<Vec<Value>, Error>>()?;
            data.insert(member.to_string(), Value::Array(records));
        }
        Ok(Value::Object(data))
    }

    fn schema(&self) -> Value {
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "required": [SETTINGS, NOTICES],
            "properties": {
                SETTINGS: list_schema(settings::ADDRESS),
                NOTICES: list_schema(notices::ADDRESS)
            }
        })
    }

    /// Proposed: the owner has not read this text yet (spec 010 T020).
    fn readme_section(&self) -> String {
        README_SECTION.to_string()
    }

    /// `INTERFACE-01`: the data is not an object with a `settings` list and a `notices` list, located at the
    /// list that is missing; `-02`: a record is not an
    /// object; `-03`: its id is not a record id; `-04`: its address is not the address of its list;
    /// `-05`: its provenance is not one Meep keeps; `-06`: a time is not RFC 3339, once per field;
    /// `-07`: the record does not hold exactly one of `values` (an object) and `text` (a string), located
    /// at `values`; `-08`: an id is repeated, in a list or between the two. Nothing a store can hold is
    /// refused, and the content of a notice is not looked at.
    fn validate(&self, data: &Value) -> Vec<Problem> {
        if let Some((member, _)) = LISTS
            .iter()
            .find(|(member, _)| list_of(data, member).is_none())
        {
            return vec![problem("INTERFACE-01", (*member).to_string())];
        }
        let mut problems = Vec::new();
        let mut seen = BTreeSet::new();
        for (member, address) in LISTS {
            if let Some(records) = list_of(data, member) {
                for (i, record) in records.iter().enumerate() {
                    problems.extend(check_record(member, address, i, record));
                    if let Some(id) = field(record, "id")
                        && !seen.insert(id)
                    {
                        problems.push(problem("INTERFACE-08", format!("{member}[{i}].id")));
                    }
                }
            }
        }
        problems
    }

    /// `INTERFACE-09`: members this version does not read, at the top level or in a record, as one
    /// warning whose location names them, sorted: a top-level member by its name, a record's as
    /// `settings[i].<name>` or `notices[i].<name>`. Names only, never values; a name that is long or holds anything but
    /// plain ASCII is listed as `?`, and at most 20 are listed (XDL11). Members of `values` are not
    /// listed: a value this Meep does not know is kept as it is (FR-038).
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        let mut names: Vec<String> = Vec::new();
        if let Some(top) = data.as_object() {
            names.extend(
                top.keys()
                    .filter(|name| !LISTS.iter().any(|(member, _)| *member == name.as_str()))
                    .map(|n| plain(n)),
            );
        }
        for (member, _) in LISTS {
            for (i, record) in list_of(data, member).into_iter().flatten().enumerate() {
                let members = record.as_object().into_iter().flat_map(|m| m.keys());
                names.extend(
                    members
                        .filter(|name| !RECORD_MEMBERS.contains(&name.as_str()))
                        .map(|name| format!("{member}[{i}].{}", plain(name))),
                );
            }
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
        vec![problem("INTERFACE-09", location)]
    }

    /// Hands each record to `sink` as the backup holds it (validated data only; D154 a). A record
    /// that does not read is `BackupDamaged`, never skipped (D152).
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        for (member, address) in LISTS {
            for record in list_of(data, member).ok_or(Error::BackupDamaged)? {
                sink.restore(restored(address, record).ok_or(Error::BackupDamaged)?)?;
            }
        }
        Ok(())
    }
}

/// Proposed: the part of READ-ME-FIRST.txt for the settings (ASCII; the same text is
/// `docs/format/fragments/interface.txt`).
const README_SECTION: &str = "\
Interface settings and notices (data/interface.json)
Your choices of theme and language are in settings. They are there only after you change one. \
In values, theme is light, dark or device, and language is a language code such as en. \
A setting you did not change is missing, and Meep uses its default. \
Values Meep does not know are kept as they are. \
The entries of the notification tray are in notices: each has the code of its notice, the times and numbers its text needs (args), the time it was raised (raised_at) and the order it was raised in (order), and no text. \
Each record also has an id, an address, where it came from (entered, imported or restored), \
and the time it was made and the time it last changed, in RFC 3339, UTC. \
If what Meep held was not in the form Meep writes, it is kept unchanged under the name text, in place of values.";

/// The list `member` of `data`, when it is there and is a list.
fn list_of<'a>(data: &'a Value, member: &str) -> Option<&'a Vec<Value>> {
    data.get(member)?.as_array()
}

/// Both lists, when both are there.
fn lists_of(data: &Value) -> Option<(&Vec<Value>, &Vec<Value>)> {
    Some((list_of(data, SETTINGS)?, list_of(data, NOTICES)?))
}

/// The schema of one list: records with the address of that list.
fn list_schema(address: &str) -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "required": ["id", "address", "provenance", "created_at", "updated_at"],
            "oneOf": [{ "required": [VALUES] }, { "required": [TEXT] }],
            "properties": {
                "id": { "type": "string" },
                "address": { "const": address },
                "provenance": { "enum": ["entered", "imported", "restored"] },
                "created_at": { "type": "string" },
                "updated_at": { "type": "string" },
                VALUES: { "type": "object" },
                TEXT: { "type": "string" }
            }
        }
    })
}

/// The deepest nesting of `values` the part carries as an object. The record's own object is the first
/// level. The finished file holds it three levels down (the data, the list, the record), and a reader's
/// parse stops at 128 levels (serde_json), so a deeper object is carried as `text`, which a file of any
/// depth holds. Well under 125, so the limit holds with room.
pub const MAX_VALUES_DEPTH: usize = 100;

/// Whether `value` nests at most `limit` levels of arrays and objects, looked at without recursion.
fn within_depth(value: &Value, limit: usize) -> bool {
    let mut pending = vec![(value, 1usize)];
    while let Some((value, depth)) = pending.pop() {
        let children: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            Value::Object(members) => members.values().collect(),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => continue,
        };
        if depth > limit {
            return false;
        }
        pending.extend(children.into_iter().map(|child| (child, depth + 1)));
    }
    true
}

/// One record as a backup holds it. Content that is a JSON object and is written back byte for byte by
/// `Value::to_string` (the form `settings` writes) is `values`; any other UTF-8 content is `text`, as it
/// is, and so is an object nested deeper than `MAX_VALUES_DEPTH`. Content that is not UTF-8 is `Unreadable`, so the backup refuses (D145-C).
fn exported(snapshot: &dyn Snapshot, envelope: &Envelope) -> Result<Value, Error> {
    let record = snapshot.read(envelope.id)?;
    let object = serde_json::from_slice::<Value>(&record.content)
        .ok()
        .filter(|value| {
            value.is_object()
                && within_depth(value, MAX_VALUES_DEPTH)
                && value.to_string().as_bytes() == record.content
        });
    let (member, content) = match object {
        Some(values) => (VALUES, values),
        None => {
            let text = String::from_utf8(record.content)
                .map_err(|_| Error::Unreadable { id: envelope.id })?;
            (TEXT, Value::String(text))
        }
    };
    let time = |t| to_rfc3339(t).map_err(|_| Error::BackupBuildRefused);
    Ok(json!({
        "id": envelope.id.to_string(),
        "address": envelope.address.as_str(),
        "provenance": envelope.provenance.as_str(),
        "created_at": time(envelope.created_at)?,
        "updated_at": time(envelope.updated_at)?,
        member: content,
    }))
}

/// Every problem of one record (`INTERFACE-02` to `-07`).
fn check_record(list: &str, address: &str, i: usize, record: &Value) -> Vec<Problem> {
    let at = |member: &str| format!("{list}[{i}].{member}");
    if !record.is_object() {
        return vec![problem("INTERFACE-02", format!("{list}[{i}]"))];
    }
    let mut problems = Vec::new();
    if field(record, "id")
        .and_then(|t| t.parse::<RecordId>().ok())
        .is_none()
    {
        problems.push(problem("INTERFACE-03", at("id")));
    }
    let own_address =
        field(record, "address").is_some_and(|given| given.eq_ignore_ascii_case(address));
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
    let one_of_two = matches!(
        (record.get(VALUES), record.get(TEXT)),
        (Some(Value::Object(_)), None) | (None, Some(Value::String(_)))
    );
    if !one_of_two {
        problems.push(problem("INTERFACE-07", at(VALUES)));
    }
    problems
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
fn restored(list_address: &str, record: &Value) -> Option<RestoredRecord> {
    let time = |name| field(record, name).and_then(|t| parse_rfc3339(t).ok());
    let address = Address::parse(field(record, "address")?).ok()?;
    if !address.as_str().eq_ignore_ascii_case(list_address) {
        return None;
    }
    let content = match (record.get(VALUES), record.get(TEXT)) {
        // The form `settings` writes: compact JSON, so an unknown member is as it was.
        (Some(Value::Object(values)), None) => {
            Value::Object(values.clone()).to_string().into_bytes()
        }
        (None, Some(Value::String(text))) => text.clone().into_bytes(),
        _ => return None,
    };
    Some(RestoredRecord {
        id: field(record, "id")?.parse().ok()?,
        address,
        provenance: Provenance::from_stored(field(record, "provenance")?)?,
        created_at: time("created_at")?,
        updated_at: time("updated_at")?,
        content,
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
