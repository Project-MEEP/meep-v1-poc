//! The record alias (spec 002 T129, the part that needs no record store; FR-048, LOG-01 item 5,
//! PLAN-28, R8): a short random name the logs use instead of a record's id or content.
//! data-model.md records.alias. It is drawn from the operating system-seeded secure generator,
//! never derived from anything, and its alphabet has no vowels and nothing that reads as one, so
//! an alias cannot spell a word or look like a name. The store keeps it in `records.alias` and
//! checks it is unique at save (T129, T062).

use std::fmt;

/// The alias alphabet (D41): digits and consonants, without vowels, Y, L, or the digits that
/// read as a vowel or as L (0, 1, 3, 4).
pub const ALPHABET: &str = "256789BCDFGHJKMNPQRSTVWXZ";

/// Symbols in each of the alias's two groups (D42).
pub const GROUP_LEN: usize = 4;

/// The text length of an alias: two groups and the hyphen between them.
const LEN: usize = 2 * GROUP_LEN + 1;

/// A record alias, for example `K7XB-9PMD`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Alias(String);

impl Alias {
    /// A new random alias: each symbol drawn uniformly from `ALPHABET`.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Alias {
        let symbols = ALPHABET.as_bytes();
        let text = (0..LEN)
            .map(|i| {
                if i == GROUP_LEN {
                    '-'
                } else {
                    char::from(symbols[rand::random_range(0..symbols.len())])
                }
            })
            .collect();
        Alias(text)
    }

    /// The alias kept as `text` in `records.alias`, or `None` if `text` is not in the alias
    /// shape. The match is exact, since the store writes only what `new` makes.
    /// Only for text read from the store. Never use this to accept user input.
    pub fn from_stored(text: &str) -> Option<Alias> {
        let in_shape = text.len() == LEN
            && text.chars().enumerate().all(|(i, c)| {
                if i == GROUP_LEN {
                    c == '-'
                } else {
                    ALPHABET.contains(c)
                }
            });
        in_shape.then(|| Alias(text.to_string()))
    }

    /// The text kept in `records.alias`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Alias {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
