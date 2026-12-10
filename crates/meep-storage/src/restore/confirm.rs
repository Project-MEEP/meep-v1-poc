//! D165 (Confirmed), the restore's half: the new recovery key, shown once (D155 a), is typed back
//! before commit, so a key the owner did not save never reaches a committed store (EXE's reading, Q4).
//! The typed text is compared with the key as shown, group by group:
//! - spaces, tabs, line breaks and hyphens are ignored wherever they stand, so a key pasted with its
//!   separators is accepted (WCAG 2.2 SC 3.3.8, Accessible Authentication: pasting is never refused);
//! - a mismatch names the first group that differs (`recovery-key-mismatch-group`), so a person using a
//!   screen reader or typing slowly finds the mistake without starting over (D165, D170 B8).
//!
//! The match itself is a constant-time comparison of all the digits.

use crate::recovery::{GROUP_DIGITS, GROUPS, KeyId, PRINTED_DIGITS, RecoveryKey};
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// Proof that the owner typed back one prepared restore's new key. Only `Prepared::confirm_recovery_key`
/// makes one, and it names that restore's key and new store, so commit can refuse a confirmation from
/// another prepare (`RestoreKeyNotConfirmed`, Q6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyConfirmed {
    pub(crate) key_id: KeyId,
    pub(crate) new_store_id: StoreId,
}

/// The typed key did not match: `group` is the first group that differs, counted from 1 as printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyMismatch {
    pub group: usize,
}

impl KeyMismatch {
    /// `recovery-key-mismatch-group`, naming the group (D170 B8).
    pub fn message(&self) -> OwnerMessage {
        OwnerMessage {
            id: MessageId::RecoveryKeyMismatchGroup,
            args: vec![("group", self.group.to_string())],
        }
    }
}

/// The digits of a typed key in a fixed buffer that never grows, so a paste longer than a key cannot
/// leave a copy of the key in freed memory (Codex on #159; FR-005, PLAN-14): the first
/// `PRINTED_DIGITS` characters that count, and how many counted in all.
struct Typed {
    digits: Zeroizing<[u8; PRINTED_DIGITS]>,
    len: usize,
}

impl Typed {
    /// The digits kept: at most `PRINTED_DIGITS`.
    fn stored(&self) -> &[u8] {
        self.digits
            .get(..self.len.min(PRINTED_DIGITS))
            .unwrap_or_default()
    }
}

/// The digits of `text` as typed, separators left out. Any other character stays, as a byte no digit
/// matches, so it is a mismatch in the group where it stands. Characters past a key's length are
/// counted, never stored.
fn typed_digits(text: &str) -> Typed {
    let mut typed = Typed {
        digits: Zeroizing::new([0u8; PRINTED_DIGITS]),
        len: 0,
    };
    for c in text.chars() {
        let digit = match c {
            '0'..='9' => c as u8,
            c if c.is_whitespace() || c == '-' => continue,
            _ => b'x',
        };
        if let Some(slot) = typed.digits.get_mut(typed.len) {
            *slot = digit;
        }
        typed.len = typed.len.saturating_add(1);
    }
    typed
}

/// The digits of the key as printed, in the same fixed buffer, never collected into one that grows.
fn shown_digits(printed: &str) -> Zeroizing<[u8; PRINTED_DIGITS]> {
    let mut digits = Zeroizing::new([0u8; PRINTED_DIGITS]);
    for (slot, d) in digits
        .iter_mut()
        .zip(printed.bytes().filter(u8::is_ascii_digit))
    {
        *slot = d;
    }
    digits
}

/// Whether `typed` is `shown`, as printed; otherwise the first group that differs. Digits past the last
/// group are a mismatch in the last group.
pub(crate) fn compare(shown: &RecoveryKey, typed: &str) -> Result<(), KeyMismatch> {
    let shown_digits = shown_digits(&shown.printed());
    let typed_digits = typed_digits(typed);
    if typed_digits.len == PRINTED_DIGITS
        && bool::from(typed_digits.stored().ct_eq(shown_digits.as_slice()))
    {
        return Ok(());
    }
    Err(KeyMismatch {
        group: first_differing_group(shown_digits.as_slice(), typed_digits.stored()),
    })
}

fn first_differing_group(shown: &[u8], typed: &[u8]) -> usize {
    let width = GROUP_DIGITS + 1;
    fn part(digits: &[u8], g: usize, width: usize) -> &[u8] {
        let start = (g * width).min(digits.len());
        let end = ((g + 1) * width).min(digits.len());
        digits.get(start..end).unwrap_or_default()
    }
    for g in 0..GROUPS {
        if part(shown, g, width) != part(typed, g, width) {
            return g + 1;
        }
    }
    GROUPS
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::{PRINTED_DIGITS, typed_digits};

    /// Codex on #159, P1 (break KB1: the buffer bound dropped): the typed digits live in a fixed buffer
    /// that never grows, so a paste longer than a key, the whole key plus anything after it, cannot
    /// leave a copy of the key in freed memory. Only the first `PRINTED_DIGITS` are kept; the rest are
    /// counted, so the length check still fails.
    #[test]
    fn an_over_long_paste_is_counted_not_stored() {
        let pasted: String = "1"
            .repeat(PRINTED_DIGITS)
            .chars()
            .chain("x7 9".chars())
            .collect();
        let typed = typed_digits(&pasted);
        assert_eq!(typed.len, PRINTED_DIGITS + 3);
        assert_eq!(typed.stored().len(), PRINTED_DIGITS);
        assert!(typed.stored().iter().all(|d| *d == b'1'));
    }
}
