//! The recovery key as the owner types it, and the recovery prompt (spec 002 T151, T152; FR-056,
//! FR-032, PLAN-29, owner decisions D37-A, D38-B and D39-A).
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::Error;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::keychain::KeyStore;
use meep_storage::recovery::{self, FormatError, RecoveryKey};
use meep_storage::startup::{self, Recovery, Refusal};
use support::startup_kit::*;

/// The printed key with one digit changed in each of `groups` (counted from 1, as printed).
fn mistyped(printed: &str, groups: &[usize]) -> String {
    let mut chars: Vec<char> = printed.chars().collect();
    for group in groups {
        // Each group is 7 digits followed by one space.
        let at = (group - 1) * 8;
        let digit = chars[at].to_digit(10).unwrap();
        chars[at] = char::from_digit((digit + 1) % 10, 10).unwrap();
    }
    chars.into_iter().collect()
}

fn group_message(group: &str) -> OwnerMessage {
    OwnerMessage {
        id: MessageId::RecoveryKeyGroupMistyped,
        args: vec![("group", group.to_string())],
    }
}

fn not_valid() -> Vec<OwnerMessage> {
    vec![OwnerMessage {
        id: MessageId::RecoveryKeyNotValid,
        args: Vec::new(),
    }]
}

fn key_id_message(key: &RecoveryKey) -> OwnerMessage {
    OwnerMessage {
        id: MessageId::RecoveryKeyId,
        args: vec![("key_id", key.key_id().to_string())],
    }
}

/// D39-A: every mistyped group gets its own line, in group order, naming the group.
#[test]
fn each_mistyped_group_is_named_in_its_own_message() {
    let printed = RecoveryKey::from_bytes(RECOVERY_KEY).printed();
    let error = RecoveryKey::parse(&mistyped(&printed, &[2, 5])).unwrap_err();
    assert_eq!(error, FormatError::MistypedGroups(vec![2, 5]));
    assert_eq!(
        error.messages(),
        vec![group_message("2"), group_message("5")]
    );
}

/// D38-B: text that is not a recovery key at all gets `recovery-key-not-valid`, never
/// `store-wrong-key`, because the key was never read.
#[test]
fn text_that_is_not_a_recovery_key_gets_the_not_valid_message() {
    let other_characters = RecoveryKey::parse("1234567 abcdefg").unwrap_err();
    assert_eq!(other_characters, FormatError::NotDigits);
    let too_short = RecoveryKey::parse("1234567 1234567").unwrap_err();
    assert_eq!(too_short, FormatError::WrongLength { digits: 14 });
    // 13 groups of 999999, each with its correct check digit: every check passes, but the
    // number does not fit in 256 bits.
    let group = [
        "999999",
        &recovery::check_digit("999999").unwrap().to_string(),
    ]
    .concat();
    let too_large = RecoveryKey::parse(&vec![group.as_str(); 13].join(" ")).unwrap_err();
    assert_eq!(too_large, FormatError::OutOfRange);
    for error in [other_characters, too_short, too_large] {
        assert_eq!(error.messages(), not_valid(), "{error:?}");
    }
}

/// T151: a key that passes every check digit but is not this store's fails to unwrap, is
/// refused with `store-wrong-key`, and changes nothing but the boot log.
#[test]
fn a_key_that_passes_every_check_digit_but_is_wrong_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();
    let before = files(dir.path());

    let typed = RecoveryKey::from_bytes([0x18; 32]).printed();
    let wrong = RecoveryKey::parse(&typed).expect("every check digit passes");
    let refusal = start(dir.path(), &keys, Recovery::Key(&wrong))
        .err()
        .unwrap();
    assert_eq!(refusal, Refusal::WrongKey);
    assert_eq!(refusal.message().id, MessageId::StoreWrongKey);
    let lines = ["E-STORE-KEY-REJECTED"];
    assert_eq!(files(dir.path()), with_boot_log(before, dir.path(), &lines));
    assert!(keys.get(&store_id).unwrap().is_none(), "nothing was stored");
}

/// FR-056, D37-A: the recovery prompt leads with why the key is asked for, then lists the key
/// ID of every recovery slot (one in v1.0), as printed with the key. It reads `store.keys`
/// only and changes nothing.
#[test]
fn the_recovery_prompt_lists_the_key_id_of_every_recovery_slot() {
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::new();
    let store_id = made_store(dir.path(), &keys);
    keys.delete(&store_id).unwrap();
    let before = files(dir.path());

    let lead = Refusal::NeedsRecoveryKey.message();
    let prompt = startup::recovery_prompt(dir.path(), vec![lead.clone()]).unwrap();
    let expected = key_id_message(&RecoveryKey::from_bytes(RECOVERY_KEY));
    assert_eq!(prompt, vec![lead, expected.clone()]);

    let shown = &expected.args[0].1;
    assert_eq!(shown.len(), 9, "{shown}");
    assert!(
        shown
            .char_indices()
            .all(|(i, c)| if i == 4 { c == ' ' } else { c.is_ascii_digit() }),
        "{shown}"
    );
    assert_eq!(files(dir.path()), before);
}

/// FR-056: the key ID is listed at every recovery prompt, whatever led to it: a wrong key, or
/// mistyped groups.
#[test]
fn the_key_id_follows_every_kind_of_recovery_prompt() {
    let dir = tempfile::tempdir().unwrap();
    made_store(dir.path(), &Keys::new());
    let id_line = key_id_message(&RecoveryKey::from_bytes(RECOVERY_KEY));

    let wrong = Refusal::WrongKey.message();
    assert_eq!(
        startup::recovery_prompt(dir.path(), vec![wrong.clone()]).unwrap(),
        vec![wrong, id_line.clone()]
    );

    let printed = RecoveryKey::from_bytes(RECOVERY_KEY).printed();
    let groups = RecoveryKey::parse(&mistyped(&printed, &[13]))
        .unwrap_err()
        .messages();
    assert_eq!(
        startup::recovery_prompt(dir.path(), groups).unwrap(),
        vec![group_message("13"), id_line]
    );
}

/// With no slot file there is no prompt to make: the refusal says why.
#[test]
fn a_missing_slot_file_is_a_refusal_not_a_prompt() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        startup::recovery_prompt(dir.path(), Vec::new()).unwrap_err(),
        Refusal::Failed(Error::StoreMissing)
    );
}
