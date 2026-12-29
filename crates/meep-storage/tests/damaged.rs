//! Spec 002 T098 (FOUND-03, SC-010, SC-012). Check each generated store before using it for rescue.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture};
use meep_core::errors::{Cause, Error};
use meep_core::messages::MessageId;
use meep_core::ports::RecordStore;
use meep_storage::startup::{self, Recovery, Refusal};
use std::collections::BTreeSet;

#[test]
fn committed_record_requires_the_pending_log() {
    let fixture = Fixture::new(Case::PendingLog);
    let db_only = tempfile::tempdir().unwrap();
    for name in [damage_kit::DB, damage_kit::KEYS] {
        std::fs::copy(fixture.kit.dir.join(name), db_only.path().join(name)).unwrap();
    }
    let expected = fixture.ids.iter().copied().collect::<BTreeSet<_>>();
    let ids = |records: &meep_storage::records::Records| {
        records
            .list(None)
            .into_iter()
            .map(|row| row.id)
            .collect::<BTreeSet<_>>()
    };
    let clock: std::sync::Arc<dyn meep_core::clock::Clock> = fixture.kit.clock.clone();
    let (without, _) = damage_kit::records(db_only.path(), &fixture.kit.keys, &clock).unwrap();
    assert_eq!(ids(&without), fixture.ids[..2].iter().copied().collect());
    let full = fixture.kit.records();
    assert_eq!(ids(&full), expected, "the committed WAL record is missing");
    assert_eq!(
        full.read(fixture.ids[2]).unwrap().content,
        b"synthetic last"
    );
}

fn check_records(case: Case) {
    let fixture = Fixture::new(case);
    let records = fixture.kit.records();
    let ids = &fixture.ids;
    let expected = if case == Case::Empty { 0 } else { 3 };
    assert_eq!(ids.len(), expected);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), expected);
    let found = records.list(None);
    assert_eq!(found.len(), expected);
    assert_eq!(
        found.iter().map(|row| row.id).collect::<BTreeSet<_>>(),
        ids.iter().copied().collect()
    );
    for (index, &id) in ids.iter().enumerate() {
        let read = records.read(id);
        if index == 1 && matches!(case, Case::Record | Case::Both) {
            assert!(matches!(read, Err(Error::Unreadable { id: bad }) if bad == id));
            continue;
        }
        let content = read.unwrap().content;
        let text = std::str::from_utf8(&content).unwrap();
        // T098 checks the fixture and its own warning double only. Piece 3 (T100/T103)
        // must replace this with the product classification check.
        let warning = damaged::sample_warning(text);
        if case == Case::Warning && index == 1 {
            assert_eq!(text, "synthetic\0middle");
            assert_eq!(warning, Some("SAMPLE-CONTROL"));
        } else {
            assert_eq!(
                text,
                ["synthetic first", "synthetic middle", "synthetic last"][index]
            );
            assert_eq!(warning, None);
        }
    }
    if matches!(case, Case::History | Case::Both) {
        assert!(matches!(
            records.verify(),
            Err(Error::ChainBroken { first_seq: 2 })
        ));
    } else {
        assert!(records.verify().is_ok());
    }
}

#[test]
fn empty_control() {
    check_records(Case::Empty);
}

#[test]
fn healthy_control() {
    check_records(Case::Healthy);
}

#[test]
fn unreadable_middle_record_only() {
    check_records(Case::Record);
}

#[test]
fn history_alone_breaks_at_two() {
    check_records(Case::History);
}

#[test]
fn record_and_history_defects_coexist() {
    check_records(Case::Both);
}

#[test]
fn warning_keeps_the_original_value() {
    check_records(Case::Warning);
}

#[test]
fn wrong_recovery_key_leaves_the_store_readable_with_its_own_key() {
    let fixture = Fixture::new(Case::BadKey);
    let kit = &fixture.kit;
    let elsewhere = tempfile::tempdir().unwrap();
    let keys = kit::LogKeys::at(&elsewhere.path().join("unused.json"));
    let wrong = fixture.wrong_key.as_ref().unwrap();
    let refusal = startup::start(&kit.dir, &keys, Recovery::Key(wrong), kit.clock.as_ref())
        .err()
        .unwrap();
    assert_eq!(refusal, Refusal::WrongKey);
    let records = kit.records();
    for id in fixture.ids {
        assert!(records.read(id).is_ok());
    }
}

#[test]
fn unreadable_file_with_valid_slots() {
    let fixture = Fixture::new(Case::Unreadable);
    let kit = &fixture.kit;
    assert!(kit.dir.join(damage_kit::DB).is_file());
    assert!(
        meep_storage::slots::unwrap_with_keychain(&kit.dir, &kit.keys)
            .unwrap()
            .is_some()
    );
    let refusal = support::start(&kit.dir, &kit.keys, kit.clock.as_ref())
        .err()
        .unwrap();
    assert_eq!(
        refusal,
        Refusal::Failed(Error::StoreOpenFailed { cause: Cause::None })
    );
    assert_eq!(refusal.message().id, MessageId::StoreUnreadable);
}
