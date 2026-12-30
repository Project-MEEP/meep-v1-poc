//! The plain-language check of the read-me's own words (owner decision D100-A).

/// The plain-language check (D100-A): words the fixed text may not use. Placeholders are exempt,
/// because each feature owns its own section.
const JARGON: &[&str] = &[
    "sqlcipher",
    "sqlite",
    "wal",
    "write-ahead",
    "hash",
    "chain",
    "envelope",
    "fragment",
    "payload",
    "serialize",
    "utf-8",
    "rfc",
    "api",
    "endpoint",
    "seq",
    "byte",
    "plaintext",
    "ciphertext",
];

/// The jargon words in `text` (whole words, any case).
pub fn found_in(text: &str) -> Vec<&'static str> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .collect();
    JARGON
        .iter()
        .copied()
        .filter(|word| words.contains(word))
        .collect()
}
