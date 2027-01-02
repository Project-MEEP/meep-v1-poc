//! The Fluent loader gives the catalog text for every foundation message (spec 002 T115; R10,
//! PLAN-08, PLAN-26).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::messages::{MessageId, OwnerMessage};
use meep_web::i18n::render;
use std::collections::BTreeMap;

const CATALOGS: [&str; 2] = [
    include_str!("../locales/en/foundation.ftl"),
    include_str!("../locales/en/ui.ftl"),
];

/// A value for every named value a message uses.
const VALUES: [(&str, &str); 18] = [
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
    // #177: `backup-nearly-too-large`.
    ("percent", "63"),
    // T142: `rescue-backup-already-there`.
    ("file", "meep-rescue-backup-20261122T080000Z.zip"),
    // Spec 010 U8a: `log-filter-area`, `log-count`.
    ("area", "backup"),
    ("matching", "60"),
    ("total", "180"),
    // U8b: `log-made-filter`.
    ("filter", "All"),
    // U8c: `log-print-limited`.
    ("shown", "2000"),
    ("left_out", "1"),
];

/// The catalog's `id = text` lines (every foundation message is a single line).
fn catalog() -> BTreeMap<String, String> {
    CATALOGS
        .iter()
        .flat_map(|file| file.lines())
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
fn every_message_renders_as_its_catalog_text() {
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
    // The two backup size texts, confirmed word for word by the owner on 2026-12-29 (#177).
    let too_large = OwnerMessage {
        id: MessageId::BackupTooLarge,
        args: vec![("code", "E-BACKUP-TOO-LARGE".to_string())],
    };
    assert_eq!(
        render(&too_large).unwrap(),
        "Your data is larger than a Meep backup can hold, so no backup file was made. Your data is unchanged. Trying again will not help. Keep your earlier backups, and report this code: \u{2068}E-BACKUP-TOO-LARGE\u{2069}"
    );
    // Confirmed word for word by the owner on 2026-12-31 (T105).
    let with_old_history = OwnerMessage {
        id: MessageId::BackupTooLargeOldHistory,
        args: vec![("code", "E-BACKUP-TOO-LARGE".to_string())],
    };
    assert_eq!(
        render(&with_old_history).unwrap(),
        "Your data and its old, unverified history are together larger than a Meep backup can hold, so no backup file was made. Your data is unchanged. Trying again will not help. Keep your earlier backups, and report this code: \u{2068}E-BACKUP-TOO-LARGE\u{2069}"
    );
    let unknown_import = OwnerMessage {
        id: MessageId::BackupOldHistoryUnknown,
        args: Vec::new(),
    };
    assert_eq!(
        render(&unknown_import).unwrap(),
        "Meep can no longer tell where part of your old, unverified history came from, so this backup marks that part as from an unknown import. Your current records are in the backup and are not affected."
    );
    let missing_entries = OwnerMessage {
        id: MessageId::BackupOldHistoryMissing,
        args: Vec::new(),
    };
    assert_eq!(
        render(&missing_entries).unwrap(),
        "Part of the old, unverified history that Meep kept is missing, so it is not in this backup. Your current records are in the backup and are not affected."
    );
    let unknown_parts = OwnerMessage {
        id: MessageId::RestoreUnknownParts,
        args: Vec::new(),
    };
    assert_eq!(
        render(&unknown_parts).unwrap(),
        "This backup comes from a newer version of Meep. It holds parts that this version does not know, and they will not be restored. To keep them, update Meep first."
    );
    let too_large_later = OwnerMessage {
        id: MessageId::RestoreLaterBackupsTooLarge,
        args: Vec::new(),
    };
    assert_eq!(
        render(&too_large_later).unwrap(),
        "After this restore, your data and its old, unverified history will together be larger than a Meep backup can hold. Meep will not be able to make new backups of it."
    );
    let nearly = OwnerMessage {
        id: MessageId::BackupNearlyTooLarge,
        args: vec![("percent", "63".to_string())],
    };
    assert_eq!(
        render(&nearly).unwrap(),
        "Your backup was saved, but it has reached \u{2068}63\u{2069} percent of the most a Meep backup can hold. Past that, Meep cannot make new backups. Check for a newer version of Meep."
    );
    // The text of `records-missing-readonly`, confirmed word for word by the owner on 2026-12-29 (#173).
    let missing = OwnerMessage {
        id: MessageId::RecordsMissingReadonly,
        args: vec![("count", "3".to_string())],
    };
    assert_eq!(
        render(&missing).unwrap(),
        "Records missing from your data file: \u{2068}3\u{2069}. Your history shows no deletion for them. The most likely causes are a software fault or the store being edited outside Meep. You can view the rest, but you cannot make changes. Keep all your earlier backups: the missing records may be in them."
    );
    // The two rescue backup texts, confirmed word for word by the owner on 2026-12-30 (T105, T142).
    let made = with_values(MessageId::RescueBackupMade);
    assert_eq!(
        render(&made).unwrap(),
        "Rescue backup saved. Records in it: \u{2068}3\u{2069}, as of \u{2068}2026-11-30 09:15\u{2069}. It does not include: \u{2068}2 records\u{2069}. Keep your earlier backups: they may hold what is not in this one."
    );
    let already = with_values(MessageId::RescueBackupAlreadyThere);
    assert_eq!(
        render(&already).unwrap(),
        "Meep made no new rescue backup, because this folder already has one with the same content: \u{2068}meep-rescue-backup-20261122T080000Z.zip\u{2069}. It does not include: \u{2068}2 records\u{2069}."
    );
    // Confirmed word for word by the owner on 2026-12-30 (T142).
    assert_eq!(
        render(&none(MessageId::BackupUnconfirmed)).unwrap(),
        "Meep could not confirm the backup. A file may still be in the folder. Your data is unchanged. Try again."
    );
    let c = catalog();
    for id in MessageId::ALL {
        let text = render(&with_values(*id)).unwrap();
        let values = c[id.as_str()].matches("{ $").count();
        assert_eq!(text.matches(FSI).count(), values, "{}", id.as_str());
        assert_eq!(text.matches(PDI).count(), values, "{}", id.as_str());
    }
}

/// T155: the approved wording for history a newer Meep wrote renders letter for letter.
#[test]
fn newer_history_renders_its_approved_text() {
    let message = OwnerMessage {
        id: MessageId::HistoryFromNewerVersion,
        args: Vec::new(),
    };
    assert_eq!(
        render(&message).unwrap(),
        "Some history was written by a newer version of Meep. It is kept unchanged. Update Meep to see it."
    );
}
