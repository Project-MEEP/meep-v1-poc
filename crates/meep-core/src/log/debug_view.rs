//! The data of the owner-only debug view (spec 002 T135; LOG-01 item 8, FR-049). Pure code: the
//! screen is spec 010's, and the store that knows the records supplies the [`AliasResolver`].
//!
//! The entries hold aliases only. An alias is resolved to a value only by [`DebugView::display`],
//! which takes the resolver. [`DebugView::export`] takes none, so the text it gives has no way to
//! reach a value. A record that is deleted resolves to nothing, so its line shows the alias alone.

use super::Entry;
use crate::alias::Alias;

/// Gives the value a record alias stands for, at the moment a line is displayed. The store
/// implements it over its records; it answers `None` for an alias with no live record, as after a
/// delete.
pub trait AliasResolver {
    fn resolve(&self, alias: &Alias) -> Option<String>;
}

/// One line of the view as displayed: the same text the export has, and the value of the line's
/// alias when there is one to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayedLine {
    pub text: String,
    pub value: Option<String>,
}

/// The entries the owner is looking at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugView {
    entries: Vec<Entry>,
}

impl DebugView {
    pub fn new(entries: Vec<Entry>) -> DebugView {
        DebugView { entries }
    }

    /// The lines with each alias resolved, for the owner's screen only. The resolver is asked once
    /// for each line that has an alias, now, and nothing it answers is kept.
    pub fn display(&self, resolver: &impl AliasResolver) -> Vec<DisplayedLine> {
        self.entries
            .iter()
            .map(|entry| DisplayedLine {
                text: line_text(entry),
                value: entry
                    .record_alias()
                    .and_then(|alias| resolver.resolve(alias)),
            })
            .collect()
    }

    /// The debug text for export: aliases and typed members only, one line for each entry. It takes
    /// no resolver, so it cannot hold a value.
    ///
    /// ```compile_fail
    /// use meep_core::alias::Alias;
    /// use meep_core::log::{AliasResolver, DebugView};
    /// struct Nothing;
    /// impl AliasResolver for Nothing {
    ///     fn resolve(&self, _: &Alias) -> Option<String> {
    ///         None
    ///     }
    /// }
    /// DebugView::new(Vec::new()).export(&Nothing);
    /// ```
    pub fn export(&self) -> String {
        self.entries
            .iter()
            .map(line_text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// `level code`, then each member the entry has as `name=text`, from the stored form so the words
/// are the log's own.
fn line_text(entry: &Entry) -> String {
    let stored = entry.to_stored();
    let mut text = format!("{} {}", stored.level, stored.code);
    let members = [
        ("field", &stored.field),
        ("alias", &stored.record_alias),
        ("rule", &stored.rule),
    ];
    for (name, member) in members {
        if let Some(member) = member {
            text.push_str(&format!(" {name}={member}"));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::Error;
    use crate::log::{Level, RuleId, write};
    use std::cell::Cell;
    use std::collections::HashMap;

    const VALUE: &str = "Synthetic Value";

    fn entry_for(alias: Option<Alias>) -> Entry {
        write(
            |entry| entry,
            Level::Warn,
            &Error::NotFound,
            None,
            alias,
            Some(RuleId::NameVal03),
            None,
        )
    }

    struct Records {
        live: HashMap<Alias, String>,
        asked: Cell<usize>,
    }

    impl Records {
        fn with(alias: &Alias) -> Records {
            Records {
                live: HashMap::from([(alias.clone(), VALUE.to_string())]),
                asked: Cell::new(0),
            }
        }
    }

    impl AliasResolver for Records {
        fn resolve(&self, alias: &Alias) -> Option<String> {
            self.asked.set(self.asked.get() + 1);
            self.live.get(alias).cloned()
        }
    }

    #[test]
    fn display_resolves_the_alias_to_its_value_and_asks_once_per_line() {
        let alias = Alias::new();
        let records = Records::with(&alias);
        let view = DebugView::new(vec![entry_for(Some(alias.clone())), entry_for(None)]);
        let lines = view.display(&records);
        assert_eq!(lines[0].value.as_deref(), Some(VALUE));
        assert!(lines[0].text.contains(alias.as_str()));
        assert_eq!(lines[1].value, None);
        assert_eq!(records.asked.get(), 1);
    }

    #[test]
    fn export_holds_the_alias_and_never_the_value() {
        let alias = Alias::new();
        let records = Records::with(&alias);
        let view = DebugView::new(vec![entry_for(Some(alias.clone()))]);
        let shown = view.display(&records);
        let exported = view.export();
        assert_eq!(shown[0].value.as_deref(), Some(VALUE));
        assert!(exported.contains(alias.as_str()));
        assert!(!exported.contains(VALUE));
        assert_eq!(exported, shown[0].text);
        assert_eq!(records.asked.get(), 1);
    }

    #[test]
    fn a_deleted_record_resolves_to_nothing_and_the_line_keeps_its_alias() {
        let alias = Alias::new();
        let mut records = Records::with(&alias);
        records.live.clear();
        let view = DebugView::new(vec![entry_for(Some(alias.clone()))]);
        let lines = view.display(&records);
        assert_eq!(lines[0].value, None);
        assert!(lines[0].text.contains(alias.as_str()));
    }
}
