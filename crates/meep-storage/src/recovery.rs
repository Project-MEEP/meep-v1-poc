//! The recovery key (spec 002 T050; FR-002, FR-056, PLAN-15, PLAN-29, FOUND-02). A random 256-bit
//! key, shown to the owner once and never stored (FOUND-02). It is printed as one 78-digit decimal
//! number in 13 groups of 6, each group followed by its Damm check digit (91 digits in all), with
//! an 8-digit key ID (PLAN-29). This module only generates, prints and reads the key. Wrapping the
//! data key in the `recovery` slot is T149's (FOUND-12): it derives the wrap key from
//! `RecoveryKey::secret` and the store id (data-model.md, `meep/recovery-wrap/v1`). Nothing here
//! logs or prints key bytes, and no operation replaces a recovery key (FOUND-02 item 3).

use hkdf::Hkdf;
use meep_core::messages::{MessageId, OwnerMessage};
use sha2::Sha256;
use std::fmt;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Decimal digits of the key: 10^78 is the smallest power of ten above 2^256.
pub const DIGITS: usize = 78;
/// Groups the digits are printed in.
pub const GROUPS: usize = 13;
/// Digits in each group, before its check digit.
pub const GROUP_DIGITS: usize = 6;
/// Digits as printed: each group plus its check digit.
pub const PRINTED_DIGITS: usize = GROUPS * (GROUP_DIGITS + 1);

/// The key ID's own HKDF label, apart from every wrap key (PLAN-29).
const KEY_ID_LABEL: &[u8] = b"meep/recovery-key-id/v1";
const KEY_ID_DIGITS: u64 = 100_000_000;

/// The Damm algorithm's quasigroup of order 10 (H. M. Damm, 2004). It catches every single-digit
/// error and every swap of two adjacent digits.
const DAMM: [[u8; 10]; 10] = [
    [0, 3, 1, 7, 5, 9, 8, 6, 4, 2],
    [7, 0, 9, 2, 1, 5, 4, 8, 6, 3],
    [4, 2, 0, 6, 8, 7, 1, 3, 5, 9],
    [1, 7, 5, 0, 9, 8, 3, 4, 2, 6],
    [6, 1, 2, 3, 0, 4, 5, 9, 7, 8],
    [3, 6, 7, 4, 2, 0, 9, 5, 8, 1],
    [5, 8, 6, 9, 7, 2, 0, 1, 3, 4],
    [8, 9, 4, 5, 3, 6, 2, 0, 1, 7],
    [9, 4, 3, 8, 6, 1, 7, 2, 0, 5],
    [2, 5, 8, 1, 4, 3, 6, 7, 9, 0],
];

/// Why typed text is not a recovery key. A mistyped group is named, so the owner knows where to
/// look (FR-056); groups count from 1, as printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// Something other than digits, white space and hyphens was typed.
    NotDigits,
    /// The digit count is not 91.
    WrongLength { digits: usize },
    /// These groups fail their check digit.
    MistypedGroups(Vec<usize>),
    /// Every check digit passes, but the number does not fit in 256 bits.
    OutOfRange,
}

impl FormatError {
    /// The owner messages for this mistake (FR-056): one `recovery-key-group-mistyped` line per
    /// mistyped group, in group order (owner decision D39-A), and `recovery-key-not-valid` for
    /// text that is not a recovery key at all (D38-B).
    pub fn messages(&self) -> Vec<OwnerMessage> {
        match self {
            FormatError::MistypedGroups(groups) => groups
                .iter()
                .map(|group| OwnerMessage {
                    id: MessageId::RecoveryKeyGroupMistyped,
                    args: vec![("group", group.to_string())],
                })
                .collect(),
            FormatError::NotDigits | FormatError::WrongLength { .. } | FormatError::OutOfRange => {
                vec![OwnerMessage {
                    id: MessageId::RecoveryKeyNotValid,
                    args: Vec::new(),
                }]
            }
        }
    }
}

/// The recovery key. It is wiped when dropped, cannot be copied, cloned or serialized, and its
/// `Debug` output never shows it.
pub struct RecoveryKey(Zeroizing<[u8; 32]>);

impl RecoveryKey {
    /// A new key from the operating system's secure random source.
    pub fn generate() -> RecoveryKey {
        RecoveryKey(Zeroizing::new(rand::random()))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> RecoveryKey {
        RecoveryKey(Zeroizing::new(bytes))
    }

    /// The key bytes, for deriving the `recovery` slot's wrap key inside this crate (T149).
    #[allow(dead_code)]
    pub(crate) fn secret(&self) -> &[u8; 32] {
        &self.0
    }

    /// Constant-time comparison, so tests can compare keys without exposing them.
    pub fn ct_eq(&self, other: &RecoveryKey) -> bool {
        self.0.as_slice().ct_eq(other.0.as_slice()).into()
    }

    /// The key as printed: 13 groups of 7 digits separated by single spaces.
    pub fn printed(&self) -> Zeroizing<String> {
        let digits = to_decimal(&self.0);
        let mut out = Zeroizing::new(String::with_capacity(PRINTED_DIGITS + GROUPS));
        for (i, group) in digits.chunks(GROUP_DIGITS).enumerate() {
            if i > 0 {
                out.push(' ');
            }
            for d in group {
                out.push(char::from(b'0' + d));
            }
            out.push(char::from(b'0' + damm(group)));
        }
        out
    }

    /// Reads a typed key. Spaces, tabs, line breaks and hyphens are ignored, as where a new key is typed back
    /// (`restore::confirm`): a pasted key can hold any of them. Every group's check digit is checked before the
    /// number is read.
    pub fn parse(typed: &str) -> Result<RecoveryKey, FormatError> {
        let mut digits = Zeroizing::new([0u8; PRINTED_DIGITS]);
        let mut count = 0usize;
        for c in typed.chars() {
            match c {
                '0'..='9' => {
                    // A fixed buffer never reallocates, so no unwiped copy of the key is left
                    // behind; digits past the expected count are only counted.
                    if let Some(slot) = digits.get_mut(count) {
                        *slot = c as u8 - b'0';
                    }
                    count += 1;
                }
                c if c.is_whitespace() || c == '-' => {}
                _ => return Err(FormatError::NotDigits),
            }
        }
        if count != PRINTED_DIGITS {
            return Err(FormatError::WrongLength { digits: count });
        }
        let mistyped: Vec<usize> = digits
            .chunks(GROUP_DIGITS + 1)
            .enumerate()
            .filter(|(_, group)| damm(group) != 0)
            .map(|(i, _)| i + 1)
            .collect();
        if !mistyped.is_empty() {
            return Err(FormatError::MistypedGroups(mistyped));
        }
        let mut number = Zeroizing::new([0u8; DIGITS]);
        for (slot, d) in number.iter_mut().zip(
            digits
                .chunks(GROUP_DIGITS + 1)
                .flat_map(|group| group.iter().take(GROUP_DIGITS)),
        ) {
            *slot = *d;
        }
        from_decimal(&number)
            .map(RecoveryKey)
            .ok_or(FormatError::OutOfRange)
    }

    /// The short, non-secret key ID printed with the key and listed at recovery prompts (FR-056).
    pub fn key_id(&self) -> KeyId {
        let mut okm = Zeroizing::new([0u8; 8]);
        // Expanding 8 bytes from SHA-256 cannot fail; a failure would leave the zero ID.
        let _ = Hkdf::<Sha256>::new(None, self.0.as_slice()).expand(KEY_ID_LABEL, okm.as_mut());
        KeyId(u64::from_be_bytes(*okm) % KEY_ID_DIGITS)
    }
}

impl fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryKey(<redacted>)")
    }
}

/// A recovery key's ID: 8 digits, printed as two groups of 4 (data-model.md key_slots.key_id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyId(u64);

impl KeyId {
    /// The key ID from its stored form (8 digits, no space), or `None` for anything else.
    pub fn from_stored(stored: &str) -> Option<KeyId> {
        if stored.len() != 8 || !stored.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stored.parse().ok().map(KeyId)
    }

    /// The form kept in the `recovery` slot: 8 digits, no space.
    pub fn stored(&self) -> String {
        // Digits built by arithmetic, not a formatting macro: SEC-05 check 5 allows no
        // formatting macro in this crate outside the one D11 statement.
        let mut digits = ['0'; 8];
        let mut rest = self.0;
        for slot in digits.iter_mut().rev() {
            let digit = u8::try_from(rest % 10).unwrap_or(0);
            *slot = char::from(b'0' + digit);
            rest /= 10;
        }
        digits.iter().collect()
    }
}

impl fmt::Display for KeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stored = self.stored();
        let (first, second) = stored.split_at(4);
        f.write_str(first)?;
        f.write_str(" ")?;
        f.write_str(second)
    }
}

/// The Damm check digit of a group typed as text, or `None` if it holds anything but digits.
pub fn check_digit(group: &str) -> Option<char> {
    let digits: Vec<u8> = group
        .chars()
        .map(|c| c.to_digit(10).and_then(|d| u8::try_from(d).ok()))
        .collect::<Option<_>>()?;
    Some(char::from(b'0' + damm(&digits)))
}

/// Runs the Damm algorithm; a group followed by its check digit gives 0.
fn damm(digits: &[u8]) -> u8 {
    digits.iter().fold(0u8, |interim, &d| {
        DAMM.get(usize::from(interim))
            .and_then(|row| row.get(usize::from(d)))
            .copied()
            .unwrap_or(u8::MAX)
    })
}

/// The 256-bit big-endian number as 78 decimal digits, most significant first.
fn to_decimal(bytes: &[u8; 32]) -> Zeroizing<[u8; DIGITS]> {
    let mut number = Zeroizing::new(*bytes);
    let mut digits = Zeroizing::new([0u8; DIGITS]);
    for slot in digits.iter_mut().rev() {
        let mut remainder: u16 = 0;
        for byte in number.iter_mut() {
            let value = (remainder << 8) | u16::from(*byte);
            *byte = u8::try_from(value / 10).unwrap_or(u8::MAX);
            remainder = value % 10;
        }
        *slot = u8::try_from(remainder).unwrap_or(u8::MAX);
    }
    digits
}

/// 78 decimal digits back to 256 bits, or `None` if the number is 2^256 or more.
fn from_decimal(digits: &[u8; DIGITS]) -> Option<Zeroizing<[u8; 32]>> {
    let mut number = Zeroizing::new([0u8; 32]);
    for &d in digits {
        let mut carry = u16::from(d);
        for byte in number.iter_mut().rev() {
            let value = u16::from(*byte) * 10 + carry;
            *byte = (value & 0xff) as u8;
            carry = value >> 8;
        }
        if carry != 0 {
            return None;
        }
    }
    Some(number)
}
