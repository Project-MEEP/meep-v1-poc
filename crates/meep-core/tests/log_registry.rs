//! The registry of event kinds and their detail keys (spec 002 T073, T078; FR-014, FOUND-01,
//! FOUND-08, R8, D47-A): a feature registers a kind with the only detail keys it may carry; an
//! unknown kind, an unregistered key or a repeated key is refused; and the foundation's own kinds
//! are exactly the list in contracts/change-log-entry.md.
//!
//! Covered elsewhere, not repeated here:
//! - Detail values cannot hold free text, content or key material: every value is typed, and
//!   stored text is accepted back only in its canonical form (`detail_key.rs`:
//!   `a_key_shaped_value_is_refused_for_every_key`, `synthetic_surnames_are_refused_under_every_detail_key`,
//!   `each_key_accepts_only_canonical_text_of_its_own_type`; `detail_props.rs`).
//! - An address detail must be a registered address (`registered_addresses.rs`).
//! - A value that fails its own stored round trip, such as 21 changed parts, is refused
//!   (`fakes.rs`: `changed_parts_outside_one_to_twenty_pairs_are_refused`).
//! - A later change or deletion of an entry is refused: the `ChangeLog` port has no operation to
//!   change or remove one, and the store's triggers refuse every UPDATE and DELETE of a
//!   `change_log` row (`crates/meep-storage/tests/log_store.rs`: `triggers_refuse_any_update_or_delete`).
//!
//! Synthetic values only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::change_log::Registry;
use meep_core::detail::{DetailKey, DetailValue, PartRole};
use meep_core::errors::Error;
use meep_core::ports::EventKind;
use std::collections::{BTreeMap, BTreeSet};

/// #173: a feature may not send a foundation kind as its own event; a later restore, or a store never
/// restored, would raise a permanent false missing-records alarm. The refusal is `KindExists`, as
/// registering the same kind is.
#[test]
fn a_feature_event_may_not_carry_a_foundation_kind() {
    let registry = Registry::new();
    for (name, _) in registry
        .kinds()
        .map(|(n, k)| (n.to_string(), k.clone()))
        .collect::<Vec<_>>()
    {
        let event = meep_core::ports::Event {
            kind: kind(&name),
            details: vec![],
        };
        assert_eq!(
            registry.check_events(&[event]),
            Err(Error::KindExists),
            "{name}"
        );
    }
}

/// Spec 010 FR-014: a deletion may carry `notice_dismissed`, so that a dismissal is in the transaction of the
/// deletion, and only with its allowed detail. Through `save` and `update` (`check_events`) the kind is still
/// refused, and so is every other foundation kind, also for a deletion.
#[test]
fn a_deletion_may_carry_notice_dismissed_with_its_detail_only() {
    let registry = Registry::new();
    let event = |name: &str, details| meep_core::ports::Event {
        kind: kind(name),
        details,
    };
    let notice = DetailValue::NoticeId(meep_core::detail::NoticeId::SaveFailed);
    let dismissed = |details| event("notice_dismissed", details);
    assert_eq!(
        registry.check_delete_events(&[dismissed(vec![notice.clone()])]),
        Ok(())
    );
    assert_eq!(registry.check_delete_events(&[dismissed(vec![])]), Ok(()));
    assert_eq!(
        registry
            .check_delete_events(&[dismissed(vec![notice.clone(), DetailValue::RecordCount(1)])]),
        Err(Error::DetailRefused {
            key: DetailKey::RecordCount
        })
    );
    assert_eq!(
        registry.check_events(&[dismissed(vec![notice])]),
        Err(Error::KindExists)
    );
    let names: Vec<String> = registry.kinds().map(|(n, _)| n.to_string()).collect();
    for name in names.iter().filter(|n| *n != "notice_dismissed") {
        assert_eq!(
            registry.check_delete_events(&[event(name, vec![])]),
            Err(Error::KindExists),
            "{name}"
        );
    }
}

const NAMES: &str = "Alpha.Meep.Personal.Identity.Names";
const CONTRACT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/002-foundation/contracts/change-log-entry.md"
);

fn kind(name: &str) -> EventKind {
    EventKind::new(name)
}

/// A registry with the fixture address and a feature kind `name_edited` that may carry only
/// `changed_parts`.
fn registry() -> Registry {
    let mut registry = Registry::new();
    registry
        .register_address(&Address::parse(NAMES).unwrap())
        .unwrap();
    registry
        .register_kind(&kind("name_edited"), &[DetailKey::ChangedParts])
        .unwrap();
    registry
}

fn parts(pairs: &[(PartRole, u16)]) -> DetailValue {
    DetailValue::ChangedParts(pairs.to_vec())
}

// FR-014, FOUND-01: a feature's kind carries only the detail keys it registered.
#[test]
fn a_registered_kind_takes_only_its_own_detail_keys() {
    let registry = registry();
    assert_eq!(
        registry.check_details(&kind("name_edited"), &[parts(&[(PartRole::Family, 2)])]),
        Ok(())
    );
    assert_eq!(registry.check_details(&kind("name_edited"), &[]), Ok(()));
    assert_eq!(
        registry.check_details(
            &kind("name_edited"),
            &[DetailValue::Address(Address::parse(NAMES).unwrap())]
        ),
        Err(Error::DetailRefused {
            key: DetailKey::Address
        })
    );
}

// FR-014: a kind nobody registered is refused, whatever its details.
#[test]
fn an_unknown_kind_is_refused() {
    let registry = registry();
    assert_eq!(
        registry.check_details(&kind("name_retired"), &[]),
        Err(Error::UnknownKind)
    );
    assert_eq!(
        registry.check_details(&kind("Record_Created"), &[]),
        Err(Error::UnknownKind)
    );
}

// FR-014: a kind is registered once; a feature cannot redefine a foundation kind.
#[test]
fn a_kind_is_registered_only_once() {
    let mut registry = registry();
    assert_eq!(
        registry.register_kind(&kind("name_edited"), &[DetailKey::Date]),
        Err(Error::KindExists)
    );
    assert_eq!(
        registry.register_kind(&kind("record_created"), &[DetailKey::ChangedParts]),
        Err(Error::KindExists)
    );
}

// FR-014, contracts/change-log-entry.md ("Only keys registered for that kind"): the details are one
// value per key, so a repeated key is refused before anything is written, by the same check the
// fakes and the real store share (D47-A, FOUND-08).
#[test]
fn a_repeated_detail_key_is_refused() {
    let registry = registry();
    assert_eq!(
        registry.check_details(
            &kind("name_edited"),
            &[
                parts(&[(PartRole::Family, 2)]),
                parts(&[(PartRole::Given, 1)])
            ]
        ),
        Err(Error::DetailRefused {
            key: DetailKey::ChangedParts
        })
    );
}

/// The kinds and their detail keys in contracts/change-log-entry.md, "Registered kinds in v1.0".
/// The allowed keys are the backticked codes before the first full stop of the third column, so
/// explanatory text after it (such as `record_updated`'s note on D52-A) is not read as a key.
fn contract_kinds() -> BTreeMap<String, BTreeSet<DetailKey>> {
    let text = std::fs::read_to_string(CONTRACT).unwrap();
    let section = text
        .split("## Registered kinds in v1.0")
        .nth(1)
        .unwrap()
        .split("\n## ")
        .next()
        .unwrap();
    let mut kinds = BTreeMap::new();
    for line in section.lines().filter(|l| l.starts_with("| `")) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let name = cells[1].trim_matches('`').to_string();
        let allowed = cells[3].split(". ").next().unwrap();
        let keys = allowed
            .split('`')
            .skip(1)
            .step_by(2)
            .map(|code| DetailKey::from_code(code).unwrap())
            .collect();
        kinds.insert(name, keys);
    }
    kinds
}

// T078: the foundation registers exactly the v1.0 kinds of the contract, each with exactly the
// detail keys the contract allows.
#[test]
fn the_foundation_kinds_are_the_contracts() {
    let contract = contract_kinds();
    assert_eq!(
        contract.len(),
        8,
        "the contract lists eight foundation kinds"
    );
    let registered: BTreeMap<String, BTreeSet<DetailKey>> = Registry::new()
        .kinds()
        .map(|(name, keys)| (name.to_string(), keys.clone()))
        .collect();
    assert_eq!(registered, contract);
}

// FOUND-08, D47-A: the fakes share the registry, so they refuse a repeated key as the real store
// does, and nothing is stored.
#[cfg(feature = "testing")]
#[test]
fn the_fakes_refuse_a_repeated_detail_key_too() {
    use meep_core::clock::FixedClock;
    use meep_core::ports::{ChangeLog, Event, Provenance, RecordStore};
    use meep_core::testing::FakeStore;
    use std::sync::Arc;
    use time::macros::datetime;

    let store = FakeStore::new(Arc::new(FixedClock::new(
        datetime!(2026-11-29 15:00:00 UTC),
    )));
    store
        .register_address(Address::parse(NAMES).unwrap())
        .unwrap();
    store
        .register_kind(kind("name_edited"), &[DetailKey::ChangedParts])
        .unwrap();
    let before = store.read_log(0..u64::MAX).len();
    let event = Event {
        kind: kind("name_edited"),
        details: vec![
            parts(&[(PartRole::Family, 2)]),
            parts(&[(PartRole::Given, 1)]),
        ],
    };
    assert_eq!(
        store.save(
            NAMES,
            b"synthetic".to_vec(),
            Provenance::Entered,
            vec![event]
        ),
        Err(Error::DetailRefused {
            key: DetailKey::ChangedParts
        })
    );
    assert!(store.list(None).is_empty());
    assert_eq!(store.read_log(0..u64::MAX).len(), before);
}

// T155: a kind name must be one that a stored entry can be read back under, so it is refused when it is
// registered: a feature's kind that read back as damage would be left out of the history.
#[test]
fn a_kind_that_is_not_a_well_formed_name_is_refused() {
    let too_long = "a".repeat(65);
    for bad in [
        "Bad-Kind",
        "has space",
        "9lives",
        "",
        "a.b",
        "_a",
        too_long.as_str(),
    ] {
        let mut registry = registry();
        assert_eq!(
            registry.register_kind(&kind(bad), &[]),
            Err(Error::UnknownKind),
            "{bad:?}"
        );
        assert!(registry.kinds().all(|(name, _)| name != bad), "{bad:?}");
    }
    let longest = "a".repeat(64);
    for good in ["name_noted", "a", "a1_b2", longest.as_str()] {
        assert_eq!(registry().register_kind(&kind(good), &[]), Ok(()), "{good}");
    }
}
