//! The Fluent loader gives the catalog text for every foundation message (spec 002 T115; R10,
//! PLAN-08, PLAN-26).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::messages::{MessageId, OwnerMessage};
use meep_web::i18n::render;
use std::collections::BTreeMap;

const CATALOG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/locales/en/foundation.ftl");

/// A value for every named value a foundation message uses.
const VALUES: [(&str, &str); 10] = [
    ("seq", "42"),
    ("time", "2026-11-30 09:15"),
    ("problems", "the file is cut short"),
    ("unreadable", "2 records"),
    ("code", "E-KIND-EXISTS"),
    ("group", "7"),
    ("key_id", "1234 5678"),
    ("count", "3"),
    ("folder", "restore.old"),
    // 7c2b2: `restore-no-space` (D170 B4).
    ("needed", "1.2 GB"),
];

/// The catalog's `id = text` lines (every foundation message is a single line).
fn catalog() -> BTreeMap<String, String> {
    std::fs::read_to_string(CATALOG)
        .expect("catalog file")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (id, text) = l.split_once(" = ").expect("`id = text` line");
            (id.to_string(), text.to_string())
        })
        .collect()
}

fn with_values(id: MessageId) -> OwnerMessage {
    OwnerMessage {
        id,
        args: VALUES.iter().map(|(n, v)| (*n, (*v).to_string())).collect(),
    }
}

/// First strong isolate and pop directional isolate: Fluent wraps every named value in them, so
/// right-to-left text in a value cannot reorder the words around it (SEC-05 item 5).
const FSI: &str = "\u{2068}";
const PDI: &str = "\u{2069}";

/// Every message renders as its catalog text, with each named value put in its place inside
/// direction isolation marks.
#[test]
fn every_foundation_message_renders_as_its_catalog_text() {
    let c = catalog();
    for id in MessageId::ALL {
        let mut expected = c[id.as_str()].clone();
        for (name, value) in VALUES {
            expected = expected.replace(&["{ $", name, " }"].concat(), &[FSI, value, PDI].concat());
        }
        assert_eq!(render(&with_values(*id)), Some(expected), "{}", id.as_str());
    }
}

/// The owner-specified text is rendered exactly, and isolation stays on: each named value gets
/// one pair of marks, and a message without values gets none (SEC-05 item 5).
#[test]
fn rendered_text_is_exact_and_values_are_isolated() {
    let none = |id| OwnerMessage {
        id,
        args: Vec::new(),
    };
    assert_eq!(
        render(&none(MessageId::StoreAlreadyOpen)).unwrap(),
        "Meep may already be open. If it isn't, restart your computer and try again."
    );
    let code = OwnerMessage {
        id: MessageId::InternalError,
        args: vec![("code", "E-STORE-TOO-NEW".to_string())],
    };
    assert_eq!(
        render(&code).unwrap(),
        "Something went wrong inside Meep. If this keeps happening, report this code: \u{2068}E-STORE-TOO-NEW\u{2069}"
    );
    let c = catalog();
    for id in MessageId::ALL {
        let text = render(&with_values(*id)).unwrap();
        let values = c[id.as_str()].matches("{ $").count();
        assert_eq!(text.matches(FSI).count(), values, "{}", id.as_str());
        assert_eq!(text.matches(PDI).count(), values, "{}", id.as_str());
    }
}
