//! The owner's choices of theme and language (spec 010 T020; data-model.md "Settings", FR-008, FR-034, FR-038).
//! They are one ordinary record, which is not there until the owner changes something.
//! The product registers `fragment::register_addresses` where the store registers its addresses at start (T020).
//! Nothing calls it yet: no start-up code opens the store and registers addresses today. Until it does, the
//! product cannot store a setting. The backup part `interface` (`fragment.rs`) claims the record.

use crate::detail::{StoredValueError, closed_set, code_grammar};
use crate::errors::Error;
use crate::ports::{Provenance, Record, RecordStore};
use serde_json::{Map, Value};
use std::fmt;

/// The address of the one record that holds the settings.
pub const ADDRESS: &str = "Alpha.Meep.Personal.Interface.Settings";

const THEME: &str = "theme";
const LANGUAGE: &str = "language";

closed_set! {
    /// Which theme the pages use (UI-01). `Device` follows the device's own setting.
    Theme ['-'] {
        Light => "light",
        Dark => "dark",
        Device => "device",
    }
}

impl Theme {
    pub const DEFAULT: Theme = Theme::Device;
}

closed_set! {
    /// The language of Meep's own texts, by its code (LANG-02). It never changes a name (FR-035).
    Language ['-'] {
        English => "en",
    }
}

impl Language {
    pub const DEFAULT: Language = Language::English;
}

/// One change the owner makes on the Settings page or with the theme button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Theme(Theme),
    Language(Language),
}

impl Choice {
    fn field(self) -> &'static str {
        match self {
            Choice::Theme(_) => THEME,
            Choice::Language(_) => LANGUAGE,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Choice::Theme(theme) => theme.as_str(),
            Choice::Language(language) => language.as_str(),
        }
    }

    fn is_default(self) -> bool {
        match self {
            Choice::Theme(theme) => theme == Theme::DEFAULT,
            Choice::Language(language) => language == Language::DEFAULT,
        }
    }
}

/// The settings as stored: a JSON object with a member for each setting the owner changed. A member that is
/// missing, or has a value this Meep does not know, shows as the default, and every member stays as
/// it is until the owner changes that one.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Settings {
    stored: Map<String, Value>,
}

/// Only the codes in use. What a newer Meep or damage left in the record is not shown (FR-038).
impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field(THEME, &self.theme())
            .field(LANGUAGE, &self.language())
            .finish_non_exhaustive()
    }
}

impl Settings {
    /// Without a record, the defaults. Content that is no JSON object is damage and shows as the defaults too.
    fn of(record: Option<&Record>) -> Settings {
        record
            .and_then(|record| serde_json::from_slice(&record.content).ok())
            .map(|stored| Settings { stored })
            .unwrap_or_default()
    }

    fn to_stored(&self) -> Vec<u8> {
        Value::Object(self.stored.clone()).to_string().into_bytes()
    }

    pub fn theme(&self) -> Theme {
        self.code(THEME)
            .and_then(|code| Theme::from_code(code).ok())
            .unwrap_or(Theme::DEFAULT)
    }

    pub fn language(&self) -> Language {
        self.code(LANGUAGE)
            .and_then(|code| Language::from_code(code).ok())
            .unwrap_or(Language::DEFAULT)
    }

    fn code(&self, field: &str) -> Option<&str> {
        self.stored.get(field)?.as_str()
    }

    /// These settings with `choice` made; `None` when it is made already. The default is made already
    /// where nothing is stored, and not where an unknown value only shows as the default.
    fn with(&self, choice: Choice) -> Option<Settings> {
        let made = match self.stored.get(choice.field()) {
            Some(value) => value.as_str() == Some(choice.code()),
            None => choice.is_default(),
        };
        (!made).then(|| {
            let mut stored = self.stored.clone();
            stored.insert(choice.field().to_string(), Value::from(choice.code()));
            Settings { stored }
        })
    }
}

/// The settings in `store`, or the defaults when the owner never changed any. Reading stores nothing. A
/// record that cannot be decrypted shows as the defaults, like any other damage, so that the pages of a
/// damaged store still have a theme.
pub fn load(store: &impl RecordStore) -> Result<Settings, Error> {
    match stored(store) {
        Ok(record) => Ok(Settings::of(record.as_ref())),
        Err(Error::Unreadable { .. } | Error::RecordKeyDestroyed) => Ok(Settings::default()),
        Err(error) => Err(error),
    }
}

/// Make `choice` and return the settings as they are now. A choice that changes nothing stores nothing.
///
/// When another tab saved in between, the settings are read again and the choice is made on those, once:
/// a setting has no text to lose. `Stale` comes back only when they changed a second time. A record that
/// cannot be decrypted stays as it is, and its error comes back.
///
/// The caller holds one lock around every call: the store cannot refuse a second settings record, which two
/// very first changes at the same moment would save.
pub fn change(store: &impl RecordStore, choice: Choice) -> Result<Settings, Error> {
    match change_once(store, choice) {
        Err(Error::Stale) => change_once(store, choice),
        done => done,
    }
}

fn change_once(store: &impl RecordStore, choice: Choice) -> Result<Settings, Error> {
    let record = stored(store)?;
    let before = Settings::of(record.as_ref());
    let Some(after) = before.with(choice) else {
        return Ok(before);
    };
    let content = after.to_stored();
    match record {
        Some(Record { envelope, .. }) => {
            store.update(envelope.id, envelope.updated_at, content, Vec::new())?
        }
        None => store.save(ADDRESS, content, Provenance::Entered, Vec::new())?,
    };
    Ok(after)
}

/// The settings record. Should there be two all the same, the one changed last counts, here and for every
/// later change.
fn stored(store: &impl RecordStore) -> Result<Option<Record>, Error> {
    store
        .list(Some(ADDRESS))
        .into_iter()
        .max_by_key(|envelope| (envelope.updated_at, envelope.id))
        .map(|envelope| store.read(envelope.id))
        .transpose()
}
