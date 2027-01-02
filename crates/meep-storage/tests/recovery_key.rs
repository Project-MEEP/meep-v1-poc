//! The recovery key's format and key ID (spec 002 T050; FR-002, FR-056, PLAN-29, FOUND-02).
//! 78 digits in 13 groups of 6, one Damm check digit per group (91 printed digits), and an
//! 8-digit key ID. The expected values were computed outside Rust from the same definitions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_storage::recovery::{self, FormatError, RecoveryKey};

const ZERO_PRINTED: &str = "0000000 0000000 0000000 0000000 0000000 0000000 0000000 0000000 \
                            0000000 0000000 0000000 0000000 0000000";
const MAX_PRINTED: &str = "1157925 0892376 3161950 4235705 9850084 6879071 8532690 9846654 \
                           6405646 0394572 5840075 9131296 6399357";
const SEQ_PRINTED: &str = "0000013 7807314 8606275 7000441 9607229 5683760 5922004 7423291 \
                           6373034 1997549 5475983 3699794 4406716";

fn seq_bytes() -> [u8; 32] {
    let mut bytes = [0u8; 32];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = u8::try_from(i).unwrap();
    }
    bytes
}

fn digits_of(printed: &str) -> Vec<u8> {
    printed
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect()
}

fn text_of(digits: &[u8]) -> String {
    digits.iter().map(|d| char::from(b'0' + d)).collect()
}

#[test]
fn the_check_digit_is_the_damm_check_digit() {
    // The standard worked example of the Damm algorithm.
    assert_eq!(recovery::check_digit("572"), Some('4'));
    assert_eq!(recovery::check_digit("000000"), Some('0'));
    assert_eq!(recovery::check_digit("12a"), None);
}

#[test]
fn the_key_prints_as_13_groups_of_7_digits() {
    assert_eq!(*RecoveryKey::from_bytes([0u8; 32]).printed(), ZERO_PRINTED);
    assert_eq!(*RecoveryKey::from_bytes([0xff; 32]).printed(), MAX_PRINTED);
    assert_eq!(*RecoveryKey::from_bytes(seq_bytes()).printed(), SEQ_PRINTED);

    let printed = RecoveryKey::generate().printed();
    let groups: Vec<&str> = printed.split(' ').collect();
    assert_eq!(groups.len(), recovery::GROUPS);
    for group in groups {
        assert_eq!(group.len(), recovery::GROUP_DIGITS + 1);
        assert!(group.bytes().all(|b| b.is_ascii_digit()));
        let (body, check) = group.split_at(recovery::GROUP_DIGITS);
        assert_eq!(recovery::check_digit(body), check.chars().next());
    }
    assert_eq!(digits_of(&printed).len(), recovery::PRINTED_DIGITS);
}

#[test]
fn a_printed_key_reads_back_to_the_same_key() {
    for _ in 0..50 {
        let key = RecoveryKey::generate();
        let printed = key.printed();
        assert!(RecoveryKey::parse(&printed).unwrap().ct_eq(&key));
        // Typing may drop the spaces or use hyphens.
        let compact: String = printed.chars().filter(|c| *c != ' ').collect();
        assert!(RecoveryKey::parse(&compact).unwrap().ct_eq(&key));
        assert!(
            RecoveryKey::parse(&printed.replace(' ', "-"))
                .unwrap()
                .ct_eq(&key)
        );
        // A field of several lines sends its line breaks, and a copied table its tabs.
        for between in ["\r\n", "\n", "\t", "\u{a0}"] {
            let pasted = printed.replace(' ', between) + "\r\n";
            assert!(RecoveryKey::parse(&pasted).unwrap().ct_eq(&key));
        }
    }
    let max = RecoveryKey::parse(MAX_PRINTED).unwrap();
    assert!(max.ct_eq(&RecoveryKey::from_bytes([0xff; 32])));
}

#[test]
fn every_single_digit_mistake_is_flagged_and_names_its_group() {
    let digits = digits_of(SEQ_PRINTED);
    for position in 0..digits.len() {
        for delta in 1..10u8 {
            let mut typed = digits.clone();
            typed[position] = (typed[position] + delta) % 10;
            let group = position / (recovery::GROUP_DIGITS + 1) + 1;
            assert_eq!(
                RecoveryKey::parse(&text_of(&typed)).unwrap_err(),
                FormatError::MistypedGroups(vec![group]),
                "digit {position} changed by {delta}"
            );
        }
    }
}

#[test]
fn every_swap_of_two_adjacent_digits_in_a_group_is_flagged() {
    let digits = digits_of(SEQ_PRINTED);
    let size = recovery::GROUP_DIGITS + 1;
    let mut swaps = 0;
    for group in 0..recovery::GROUPS {
        for i in 0..size - 1 {
            let at = group * size + i;
            if digits[at] == digits[at + 1] {
                continue;
            }
            let mut typed = digits.clone();
            typed.swap(at, at + 1);
            assert_eq!(
                RecoveryKey::parse(&text_of(&typed)).unwrap_err(),
                FormatError::MistypedGroups(vec![group + 1]),
                "swap at {at}"
            );
            swaps += 1;
        }
    }
    assert!(swaps > 40, "the fixture exercises enough swaps ({swaps})");
}

#[test]
fn several_mistyped_groups_are_all_named() {
    let mut typed = digits_of(SEQ_PRINTED);
    typed[0] = (typed[0] + 1) % 10;
    typed[7 * 12 + 3] = (typed[7 * 12 + 3] + 5) % 10;
    assert_eq!(
        RecoveryKey::parse(&text_of(&typed)).unwrap_err(),
        FormatError::MistypedGroups(vec![1, 13])
    );
}

#[test]
fn a_key_of_the_wrong_length_or_with_other_characters_is_refused() {
    assert_eq!(
        RecoveryKey::parse(&SEQ_PRINTED[..SEQ_PRINTED.len() - 1]).unwrap_err(),
        FormatError::WrongLength { digits: 90 }
    );
    assert_eq!(
        RecoveryKey::parse("").unwrap_err(),
        FormatError::WrongLength { digits: 0 }
    );
    assert_eq!(
        RecoveryKey::parse(&format!("{SEQ_PRINTED}1")).unwrap_err(),
        FormatError::WrongLength { digits: 92 }
    );
    let mut lettered = SEQ_PRINTED.to_string();
    lettered.replace_range(0..1, "O");
    assert_eq!(
        RecoveryKey::parse(&lettered).unwrap_err(),
        FormatError::NotDigits
    );
}

#[test]
fn a_number_too_large_for_256_bits_is_refused_even_with_good_check_digits() {
    let group = "999999";
    let check = recovery::check_digit(group).unwrap();
    let typed: Vec<String> = (0..recovery::GROUPS)
        .map(|_| format!("{group}{check}"))
        .collect();
    assert_eq!(
        RecoveryKey::parse(&typed.join(" ")).unwrap_err(),
        FormatError::OutOfRange
    );
}

#[test]
fn the_key_id_is_8_digits_printed_as_two_groups_of_4() {
    assert_eq!(
        RecoveryKey::from_bytes([0u8; 32]).key_id().to_string(),
        "1519 0066"
    );
    assert_eq!(
        RecoveryKey::from_bytes([0xff; 32]).key_id().to_string(),
        "3465 2318"
    );
    let id = RecoveryKey::from_bytes(seq_bytes()).key_id();
    assert_eq!(id.to_string(), "4319 8636");
    assert_eq!(id.stored(), "43198636");

    let key = RecoveryKey::generate();
    assert_eq!(key.key_id(), key.key_id());
    assert_ne!(key.key_id(), RecoveryKey::generate().key_id());
}

#[test]
fn the_key_never_shows_in_debug_output() {
    let key = RecoveryKey::from_bytes(seq_bytes());
    let shown = format!("{key:?}");
    assert_eq!(shown, "RecoveryKey(<redacted>)");
    assert!(!shown.contains("7807314"));
}

#[test]
fn generated_keys_differ() {
    let a = RecoveryKey::generate();
    let b = RecoveryKey::generate();
    assert!(!a.ct_eq(&b));
    assert_ne!(*a.printed(), *b.printed());
}
