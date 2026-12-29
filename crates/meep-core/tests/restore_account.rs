//! Whose data a restore would replace, and the confirmation that needs (owner decision D167 C1 b, known
//! issue XDL13; FR-017). Needs the `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::ids::AccountId;
use meep_core::ports::{ChangeLog, Provenance, RecordStore};
use meep_core::restore::{LiveAccount, REPLACE_EVERYTHING, ReplaceConfirmation, live_account};
use meep_core::testing::FakeStore;
use std::sync::Arc;
use time::macros::datetime;

const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";

/// XDL13 (break 2: an empty store read as an account's): a new store has an account id of its own but no
/// data, so there is no other account to protect. Once it holds a record, its account counts.
#[test]
fn only_a_store_that_holds_data_has_an_account_to_protect() {
    let store = FakeStore::new(Arc::new(FixedClock::new(datetime!(2026-12-29 09:00 UTC))));
    assert_eq!(live_account(&store.snapshot()), LiveAccount::NoData);
    store
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    store
        .save(
            NOTES,
            b"synthetic note".to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap();
    assert_eq!(
        live_account(&store.snapshot()),
        LiveAccount::Of(store.account_id())
    );
}

/// XDL13 (break 3: a store that cannot be read called another account's): only a store known to hold
/// another account's data is another account's. One that cannot be read still counts as holding data (D197).
#[test]
fn only_a_known_account_that_differs_is_another() {
    let (backup, other) = (AccountId::new(), AccountId::new());
    for (live, holds_data, is_other) in [
        (LiveAccount::NoData, false, false),
        (LiveAccount::Of(backup), true, false),
        (LiveAccount::Of(other), true, true),
        (LiveAccount::Unreadable, true, false),
    ] {
        assert_eq!(live.holds_data(), holds_data, "{live:?}");
        assert_eq!(live.is_other_than(backup), is_other, "{live:?}");
    }
}

/// D167 C1 b (break 4: the second answer not compared): both answers must be the exact words, or there is
/// no confirmation at all.
#[test]
fn typed_twice_needs_the_exact_words_both_times() {
    let words = REPLACE_EVERYTHING;
    for (first, second) in [
        (words, ""),
        ("", words),
        (words, "replace everything"),
        (words, "Replace everything "),
        ("Replace  everything", words),
    ] {
        assert_eq!(
            ReplaceConfirmation::typed_twice(first, second),
            None,
            "{first:?}, {second:?}"
        );
    }
    let both = ReplaceConfirmation::typed_twice(words, words).unwrap();
    assert!(both.replaces_everything());
    assert!(both.replaces_another_account());
}

/// D167 C1 b: one answer replaces the owner's own data, never another account's.
#[test]
fn one_answer_does_not_replace_another_accounts_data() {
    let once = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    assert!(once.replaces_everything());
    assert!(!once.replaces_another_account());
    let none = ReplaceConfirmation::NotNeeded;
    assert!(!none.replaces_everything());
    assert!(!none.replaces_another_account());
}
