//! Every message has the severity of the reviewed table (spec 010 T004; FR-033, UIP-5).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_core::messages::{MessageId, Severity};
use std::collections::{BTreeMap, BTreeSet};

const TABLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/010-shared-ui/contracts/message-severity.md"
);

/// The table's rows, which start with the message ID in code marks: `` | `id` | severity | ``.
fn reviewed() -> BTreeMap<String, Severity> {
    let text = std::fs::read_to_string(TABLE).expect("the severity table");
    let mut rows = BTreeMap::new();
    for row in text.lines().filter_map(|line| line.strip_prefix("| `")) {
        let (id, rest) = row.split_once("` | ").expect("an ID, then a severity");
        let (word, _) = rest.split_once(" | ").expect("a severity, then a status");
        let earlier = rows.insert(
            id.to_string(),
            Severity::from_code(word).expect("a severity"),
        );
        assert!(earlier.is_none(), "{id} has two rows");
    }
    rows
}

/// ERR-01 item 7: four levels, from the least to the most serious. (Break: the order of the list changed.)
#[test]
fn there_are_four_levels_in_order() {
    let words: Vec<&str> = Severity::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(words, ["info", "warning", "error", "blocking"]);
    assert!(Severity::ALL.is_sorted());
}

#[test]
fn the_table_has_exactly_the_messages_in_the_code() {
    let in_table: BTreeSet<String> = reviewed().into_keys().collect();
    let in_code: BTreeSet<String> = MessageId::ALL
        .iter()
        .map(|id| id.as_str().to_string())
        .collect();
    assert_eq!(in_table, in_code);
}

#[test]
fn every_message_has_the_severity_of_its_row() {
    let reviewed = reviewed();
    for id in MessageId::ALL {
        let name = id.as_str();
        assert_eq!(Some(&id.severity()), reviewed.get(name), "{name}");
    }
}

/// The failures that FR-032 names (ERR-01 item 7, as the owner amended it on 2026-12-31), so that a change
/// of the table and the code together cannot move them unseen: a store that cannot be opened blocks, one
/// that can only be read warns, and a refused write, a failed save and a failed backup are errors.
#[test]
fn the_failures_that_the_spec_names_keep_their_severity() {
    let named = [
        (MessageId::StoreWrongKey, Severity::Blocking),
        (MessageId::StoreUnreadable, Severity::Blocking),
        (MessageId::StoreDamagedReadonly, Severity::Warning),
        (MessageId::StoreDamagedReadonlyInterim, Severity::Warning),
        (MessageId::RecordsMissingReadonly, Severity::Warning),
        (MessageId::HistoryDoesNotVerify, Severity::Warning),
        (MessageId::RestoreFinishedReadOnly, Severity::Warning),
        (MessageId::StoreReadOnly, Severity::Error),
        (MessageId::SaveFailed, Severity::Error),
        (MessageId::BackupFailed, Severity::Error),
    ];
    for (id, severity) in named {
        assert_eq!(id.severity(), severity, "{}", id.as_str());
    }
}
