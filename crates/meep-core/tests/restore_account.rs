//! Whose data a restore would replace, and the confirmation that needs (owner decision D167 C1 b, known
//! issue XDL13; FR-017). Needs the `testing` feature. Synthetic values only.

#![cfg(feature = "testing")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::ids::AccountId;
use meep_core::ports::{ChangeLog, Provenance, RecordStore};
use meep_core::restore::{
    LiveAccount, LiveHead, LiveStore, PreviewPin, REPLACE_EVERYTHING, ReplaceConfirmation,
    RestoredFrom, live_account,
};
use meep_core::testing::FakeStore;
use std::sync::Arc;
use time::macros::datetime;

const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";

/// A preview of another account's backup over a store that holds data.
fn pin() -> PreviewPin {
    PreviewPin {
        archive_sha256: [0x5e; 32],
        head_seq: LiveHead::At(Some(7)),
        compared_at: Some(5),
        live_account: LiveAccount::Of(AccountId::new()),
        account_id: AccountId::new(),
        known_data_bytes: 4096,
        restored_from: RestoredFrom::OwnerBackup,
    }
}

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

/// D167 C1 b, D197 (break: a store no snapshot can be taken of called of no known account): its header's
/// account counts, and only a header that cannot be read either leaves the account unknown.
#[test]
fn damage_does_not_hide_the_account_the_header_names() {
    let account = AccountId::new();
    for (header, expected) in [
        (Some(account), LiveAccount::Of(account)),
        (None, LiveAccount::Unreadable),
    ] {
        let live = LiveStore::Unreadable { account: header };
        assert_eq!(live.account(), expected);
        assert_eq!(live.head(Some(3)), LiveHead::Unreadable);
    }
}

/// D167 C1 b (break 4: the second answer not compared): both answers must be the exact words, or there is
/// no confirmation at all.
#[test]
fn typed_twice_needs_the_exact_words_both_times() {
    let pin = pin();
    let words = REPLACE_EVERYTHING;
    for (first, second) in [
        (words, ""),
        ("", words),
        (words, "replace everything"),
        (words, "Replace everything "),
        ("Replace  everything", words),
    ] {
        assert_eq!(
            ReplaceConfirmation::typed_twice(first, second, &pin),
            None,
            "{first:?}, {second:?}"
        );
    }
    let both = ReplaceConfirmation::typed_twice(words, words, &pin).unwrap();
    assert!(both.replaces_everything(&pin));
    assert!(both.replaces_another_account(&pin));
}

/// D167 C1 b (break: the pin the words were typed on not compared): the two answers confirm the preview
/// they were typed on and no other, whether the backup, the live store's account or its head differs.
#[test]
fn typed_twice_confirms_only_the_preview_it_was_typed_on() {
    let shown = pin();
    let words = REPLACE_EVERYTHING;
    let typed = ReplaceConfirmation::typed_twice(words, words, &shown).unwrap();
    for (what, other) in [
        (
            "another backup file",
            PreviewPin {
                archive_sha256: [0x5f; 32],
                ..shown
            },
        ),
        (
            "a backup of another account",
            PreviewPin {
                account_id: AccountId::new(),
                ..shown
            },
        ),
        (
            "another live account",
            PreviewPin {
                live_account: LiveAccount::Of(AccountId::new()),
                ..shown
            },
        ),
        (
            "another live head",
            PreviewPin {
                head_seq: LiveHead::At(Some(8)),
                ..shown
            },
        ),
    ] {
        assert!(!typed.replaces_everything(&other), "{what}");
        assert!(!typed.replaces_another_account(&other), "{what}");
    }
}

/// "Replace everything" stays a whole phrase (owner, 2026-12-31): the verb alone, which confirms other actions
/// (spec 010 Q2), or any other part of the phrase, replaces nothing.
#[test]
fn a_part_of_the_phrase_replaces_nothing() {
    let pin = pin();
    for part in ["Replace", "replace", "everything", ""] {
        let typed = ReplaceConfirmation::Typed(part.to_string());
        assert!(!typed.replaces_everything(&pin), "{part:?}");
        assert_eq!(
            ReplaceConfirmation::typed_twice(part, part, &pin),
            None,
            "{part:?}"
        );
    }
}

/// D167 C1 b: one answer replaces the owner's own data, never another account's.
#[test]
fn one_answer_does_not_replace_another_accounts_data() {
    let pin = pin();
    let once = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    assert!(once.replaces_everything(&pin));
    assert!(!once.replaces_another_account(&pin));
    let none = ReplaceConfirmation::NotNeeded;
    assert!(!none.replaces_everything(&pin));
    assert!(!none.replaces_another_account(&pin));
}
