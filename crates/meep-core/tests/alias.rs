//! The record alias (spec 002 T128, the parts that need no record store; FR-048, LOG-01 item 5,
//! PLAN-28, R8). data-model.md records.alias. That the alias is stored in `records.alias`, is
//! unique among records at save, and resolves to nothing after `delete` is tested with the record
//! store (T129, T062).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::alias::{ALPHABET, Alias, GROUP_LEN};
use proptest::prelude::*;
use std::collections::HashSet;

/// The alphabet the owner chose (D41), in its order.
const CHOSEN: &str = "256789BCDFGHJKMNPQRSTVWXZ";

/// Vowels, including Y, and the characters that read as a vowel or as L: none is in the alphabet,
/// so an alias cannot spell a word or look like a name (PLAN-28).
const BANNED: &str = "AEIOUY0134L";

/// Every word of the synthetic fixtures: spec 001's five names and tests/fixtures/records.json.
const FIXTURE_WORDS: [&str; 17] = [
    "Jordan",
    "Lee",
    "Rivera",
    "Okafor",
    "Pak",
    "María",
    "José",
    "García",
    "López",
    "Alpha",
    "Meep",
    "Personal",
    "Identity",
    "Names",
    "Notes",
    "Sample",
    "synthetic",
];

/// How many aliases the sampling tests draw.
const DRAWS: usize = 20_000;

/// The alphabet is the chosen one: upper-case ASCII, no symbol twice, none of the banned ones.
#[test]
fn the_alphabet_is_the_chosen_one() {
    assert_eq!(ALPHABET, CHOSEN);
    let symbols: HashSet<char> = ALPHABET.chars().collect();
    assert_eq!(symbols.len(), ALPHABET.len());
    for c in ALPHABET.chars() {
        assert!(c.is_ascii_uppercase() || c.is_ascii_digit(), "{c}");
        assert!(!BANNED.contains(c), "{c}");
    }
}

/// An alias is two groups of `GROUP_LEN` alphabet symbols joined by one hyphen (D42).
#[test]
fn an_alias_is_two_groups_from_the_alphabet() {
    assert_eq!(GROUP_LEN, 4);
    for _ in 0..DRAWS {
        let alias = Alias::new();
        let (first, second) = alias.as_str().split_once('-').unwrap();
        assert_eq!(first.len(), GROUP_LEN, "{alias}");
        assert_eq!(second.len(), GROUP_LEN, "{alias}");
        assert!(
            first
                .chars()
                .chain(second.chars())
                .all(|c| ALPHABET.contains(c)),
            "{alias}"
        );
    }
}

/// No fixture word can appear in an alias: each has a letter the alphabet leaves out, and none
/// appears in any drawn alias, in any case.
#[test]
fn no_alias_contains_a_fixture_word() {
    for word in FIXTURE_WORDS {
        let upper = word.to_uppercase();
        assert!(upper.chars().any(|c| !ALPHABET.contains(c)), "{word}");
    }
    for _ in 0..DRAWS {
        let alias = Alias::new();
        for word in FIXTURE_WORDS {
            assert!(
                !alias.as_str().contains(&word.to_uppercase()),
                "{alias} {word}"
            );
        }
    }
}

/// Aliases are random: thousands of draws are almost all different, so two records with
/// identical content get different aliases, and every symbol turns up in every position. With
/// 25^8 possible aliases, 20,000 draws repeat one about once in 760 runs, and three repeats in one
/// run happen less than once in a billion; the store's check at save handles repeats (T129).
#[test]
fn aliases_are_random() {
    let mut seen = HashSet::new();
    let mut by_position = vec![HashSet::new(); 2 * GROUP_LEN + 1];
    for _ in 0..DRAWS {
        let alias = Alias::new();
        for (i, c) in alias.as_str().chars().enumerate() {
            by_position[i].insert(c);
        }
        seen.insert(alias);
    }
    assert!(
        seen.len() >= DRAWS - 2,
        "{} different in {DRAWS}",
        seen.len()
    );
    for (i, symbols) in by_position.iter().enumerate() {
        let expected = if i == GROUP_LEN { 1 } else { ALPHABET.len() };
        assert_eq!(symbols.len(), expected, "position {i}");
    }
}

/// A new alias reads back from its stored text as itself.
#[test]
fn a_new_alias_reads_back_as_itself() {
    for _ in 0..1_000 {
        let alias = Alias::new();
        assert_eq!(Alias::from_stored(alias.as_str()), Some(alias.clone()));
        assert_eq!(alias.to_string(), alias.as_str());
    }
}

proptest! {
    /// Any text in the alias shape is an alias, and reads back unchanged.
    #[test]
    fn text_in_the_shape_is_an_alias(text in "[256789BCDFGHJKMNPQRSTVWXZ]{4}-[256789BCDFGHJKMNPQRSTVWXZ]{4}") {
        prop_assert_eq!(Alias::from_stored(&text).map(|a| a.as_str().to_string()), Some(text));
    }

    /// Text outside the shape is not an alias.
    #[test]
    fn other_text_is_not_an_alias(text in "\\PC{0,12}") {
        let in_shape = text.len() == 2 * GROUP_LEN + 1
            && text.chars().enumerate().all(|(i, c)| {
                if i == GROUP_LEN { c == '-' } else { ALPHABET.contains(c) }
            });
        prop_assert_eq!(Alias::from_stored(&text).is_some(), in_shape);
    }

    /// The match is exact: the store writes only upper case, so an alias with a letter in it is
    /// not an alias once lower-cased.
    #[test]
    fn lower_case_is_not_an_alias(text in "[256789BCDFGHJKMNPQRSTVWXZ]{4}-[256789BCDFGHJKMNPQRSTVWXZ]{4}") {
        let lower = text.to_ascii_lowercase();
        prop_assert_eq!(Alias::from_stored(&lower).is_some(), lower == text);
    }
}
