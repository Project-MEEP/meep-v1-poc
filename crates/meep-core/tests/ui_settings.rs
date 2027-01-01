//! The theme and language settings (spec 010 T018; data-model.md "Settings", FR-008, FR-034, FR-038). Needs
//! the `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_core::ports::{
    ApplyError, Change, ChangeLog, Envelope, Event, Provenance, Record, RecordStore,
};
use meep_core::testing::FakeStore;
use meep_core::ui::settings::{self, ADDRESS, Choice, Language, Settings, Theme};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use time::OffsetDateTime;
use time::macros::datetime;

const DARK: Choice = Choice::Theme(Theme::Dark);
const LIGHT: &str = r#"{"theme":"light"}"#;

/// A store in which the settings may be saved, as it will be in the product once T020 is whole.
fn store() -> FakeStore {
    let store = FakeStore::new(Arc::new(FixedClock::new(datetime!(2027-01-01 08:00 UTC))));
    store
        .register_address(Address::parse(ADDRESS).unwrap())
        .unwrap();
    store
}

fn save(store: &FakeStore, content: &str) -> Envelope {
    store
        .save(ADDRESS, content.into(), Provenance::Entered, vec![])
        .unwrap()
}

/// The content of the one settings record.
fn content(store: &impl RecordStore) -> String {
    let records = store.list(None);
    assert_eq!(records.len(), 1);
    String::from_utf8(store.read(records[0].id).unwrap().content).unwrap()
}

#[test]
fn without_a_record_the_defaults_hold_and_reading_stores_nothing() {
    let store = store();
    let log = store.log_text();

    let settings = settings::load(&store).unwrap();

    assert_eq!(settings.theme(), Theme::Device);
    assert_eq!(settings.language(), Language::English);
    assert!(store.list(None).is_empty());
    assert_eq!(store.log_text(), log);
}

/// Choosing what is already so is no change, with no record and with one.
#[test]
fn a_choice_that_changes_nothing_stores_nothing() {
    let store = store();
    let log = store.log_text();
    for choice in [
        Choice::Theme(Theme::Device),
        Choice::Language(Language::English),
    ] {
        assert_eq!(
            settings::change(&store, choice),
            Ok(Settings::default()),
            "{choice:?}"
        );
    }
    assert!(store.list(None).is_empty());
    assert_eq!(store.log_text(), log);

    settings::change(&store, DARK).unwrap();
    let log = store.log_text();
    settings::change(&store, DARK).unwrap();
    assert_eq!(store.log_text(), log);
}

#[test]
fn a_change_is_stored_and_read_again_from_one_record() {
    let store = store();
    for theme in [Theme::Dark, Theme::Light, Theme::Device] {
        let changed = settings::change(&store, Choice::Theme(theme)).unwrap();
        assert_eq!(changed.theme(), theme);
        assert_eq!(settings::load(&store), Ok(changed));
        assert_eq!(content(&store), format!(r#"{{"theme":"{theme}"}}"#));
    }
}

/// An unknown value shows as the default and stays as it is until the owner changes that setting. So do
/// members of the record that this Meep does not know.
#[test]
fn an_unknown_value_shows_as_the_default_and_stays_until_it_is_changed() {
    let store = store();
    save(
        &store,
        r#"{"language":"xx-new","text_size":3,"theme":"sepia"}"#,
    );

    let settings = settings::load(&store).unwrap();
    assert_eq!(settings.theme(), Theme::Device);
    assert_eq!(settings.language(), Language::English);

    settings::change(&store, DARK).unwrap();
    assert_eq!(
        content(&store),
        r#"{"language":"xx-new","text_size":3,"theme":"dark"}"#
    );

    // Choosing the value that already shows is a change here, because something else is stored.
    settings::change(&store, Choice::Language(Language::English)).unwrap();
    assert_eq!(
        content(&store),
        r#"{"language":"en","text_size":3,"theme":"dark"}"#
    );
}

#[test]
fn a_damaged_record_shows_the_defaults_and_can_be_changed() {
    for damaged in ["", "no json", "[1]", r#"{"theme":"#] {
        let store = store();
        save(&store, damaged);
        assert_eq!(
            settings::load(&store),
            Ok(Settings::default()),
            "{damaged:?}"
        );
        settings::change(&store, DARK).unwrap();
        assert_eq!(content(&store), r#"{"theme":"dark"}"#, "{damaged:?}");
    }
    for no_code in ["7", "null", r#"["dark"]"#] {
        let store = store();
        save(&store, &format!(r#"{{"theme":{no_code}}}"#));
        let theme = settings::load(&store).unwrap().theme();
        assert_eq!(theme, Theme::Device, "{no_code}");
    }
}

/// FR-038: what stands in the record and is no known code reaches neither `Debug` nor the History.
#[test]
fn only_fixed_codes_can_be_logged() {
    let store = store();
    save(&store, r#"{"canary":"canary","theme":"canary"}"#);
    let settings = settings::change(&store, DARK).unwrap();

    let shown = format!("{settings:?}");
    assert!(!shown.contains("canary"), "{shown}");
    assert!(shown.contains("Dark"), "{shown}");
    assert!(!store.log_text().contains("canary"));
}

/// FR-038 (spec 010 T024): the language is named only by its fixed code. Its `Display`, which a log line
/// uses, is the code; a stored value that is no known code shows as the default and reaches nothing. What
/// is not testable yet: that a log call takes `as_str()` (T023 writes the first such call, and must add its test).
#[test]
fn the_language_is_named_only_by_its_fixed_code() {
    for language in Language::ALL {
        let code = language.as_str();
        assert_eq!(language.to_string(), code);
        assert!(
            (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_lowercase()),
            "{code}"
        );
        assert_eq!(Language::from_code(code), Ok(*language));
    }
    let store = store();
    save(&store, r#"{"language":"canary-language"}"#);
    let settings = settings::load(&store).unwrap();
    assert_eq!(settings.language(), Language::DEFAULT);
    assert!(!format!("{settings:?}").contains("canary"));
}

#[test]
fn a_setting_that_cannot_be_saved_gives_the_reason_and_changes_nothing() {
    let store = store();
    store.set_read_only(true);
    assert_eq!(settings::change(&store, DARK), Err(Error::StoreReadOnly));
    assert_eq!(settings::load(&store), Ok(Settings::default()));
}

/// A damaged store is open for reading only, and its pages still need a theme (data-model.md: damage shows
/// as the default). A change does not hide the damage, and any other failure to read is an error.
#[test]
fn a_record_that_cannot_be_decrypted_shows_the_defaults_and_is_not_changed() {
    let id = RecordId::new();
    for unread in [Error::Unreadable { id }, Error::RecordKeyDestroyed] {
        let store = Disturbed::unread(unread.clone());
        assert_eq!(
            settings::load(&store),
            Ok(Settings::default()),
            "{unread:?}"
        );
        assert_eq!(settings::change(&store, DARK), Err(unread));
        assert_eq!(content(&store.store), LIGHT);
    }
    let store = Disturbed::unread(Error::NotFound);
    assert_eq!(settings::load(&store), Err(Error::NotFound));
}

/// The lock around every change keeps it to one record. Should there be two, the one changed last counts.
#[test]
fn of_two_records_the_one_changed_last_counts() {
    let store = store();
    let first = save(&store, r#"{"theme":"light"}"#);
    let second = save(&store, r#"{"theme":"light"}"#);
    // Updated, so later than the other, whichever of the two ids is the greater.
    for (changed, other) in [(&first, &second), (&second, &first)] {
        let now = store.read(changed.id).unwrap().envelope.updated_at;
        let later = now.max(store.read(other.id).unwrap().envelope.updated_at);
        let mut at = now;
        while at <= later {
            at = store
                .update(changed.id, at, br#"{"theme":"dark"}"#.to_vec(), vec![])
                .unwrap()
                .updated_at;
        }
        let before = store.read(other.id).unwrap();

        assert_eq!(settings::load(&store).unwrap().theme(), Theme::Dark);
        settings::change(&store, Choice::Theme(Theme::Light)).unwrap();

        assert_eq!(settings::load(&store).unwrap().theme(), Theme::Light);
        assert_eq!(store.read(other.id).unwrap(), before);
    }
}

/// A store that holds [`LIGHT`], in which something goes on beside us.
struct Disturbed {
    store: FakeStore,
    /// What another tab saves, one just before each of our updates.
    contents: RefCell<Vec<&'static str>>,
    /// Why no record can be read.
    unread: Option<Error>,
    updates: Cell<u32>,
}

impl Disturbed {
    fn by_another_tab(contents: &[&'static str]) -> Disturbed {
        let store = store();
        save(&store, LIGHT);
        Disturbed {
            store,
            contents: RefCell::new(contents.iter().rev().copied().collect()),
            unread: None,
            updates: Cell::new(0),
        }
    }

    fn unread(error: Error) -> Disturbed {
        Disturbed {
            unread: Some(error),
            ..Disturbed::by_another_tab(&[])
        }
    }
}

impl RecordStore for Disturbed {
    fn save(
        &self,
        address: &str,
        content: Vec<u8>,
        provenance: Provenance,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.store.save(address, content, provenance, events)
    }

    fn update(
        &self,
        id: RecordId,
        expected_updated_at: OffsetDateTime,
        content: Vec<u8>,
        events: Vec<Event>,
    ) -> Result<Envelope, Error> {
        self.updates.set(self.updates.get() + 1);
        if let Some(theirs) = self.contents.borrow_mut().pop() {
            let now = self.store.read(id)?.envelope.updated_at;
            self.store.update(id, now, theirs.into(), vec![])?;
        }
        self.store.update(id, expected_updated_at, content, events)
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        match &self.unread {
            Some(error) => Err(error.clone()),
            None => self.store.read(id),
        }
    }

    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        self.store.list(address_prefix)
    }

    fn delete(&self, id: RecordId, events: Vec<Event>) -> Result<(), Error> {
        self.store.delete(id, events)
    }

    fn apply(&self, changes: Vec<Change>) -> Result<Vec<Envelope>, ApplyError> {
        self.store.apply(changes)
    }
}

#[test]
fn a_change_refused_as_out_of_date_is_made_on_what_the_other_tab_saved() {
    let tabs = Disturbed::by_another_tab(&[r#"{"text_size":3,"theme":"light"}"#]);
    let settings = settings::change(&tabs, DARK).unwrap();
    assert_eq!(settings.theme(), Theme::Dark);
    assert_eq!(content(&tabs), r#"{"text_size":3,"theme":"dark"}"#);
    assert_eq!(tabs.updates.get(), 2);
}

#[test]
fn a_change_is_tried_twice_and_not_for_ever() {
    let theirs = r#"{"text_size":3,"theme":"light"}"#;
    let tabs = Disturbed::by_another_tab(&[theirs, theirs, theirs]);
    assert_eq!(settings::change(&tabs, DARK), Err(Error::Stale));
    assert_eq!(content(&tabs), theirs);
    assert_eq!(tabs.updates.get(), 2);
}
