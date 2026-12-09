//! D165 (Confirmed), the restore's half: the new recovery key, shown once (D155 a), is typed back
//! before commit, so a key the owner did not save never reaches a committed store (EXE's reading, Q4).
//! The typed text is compared with the key as shown, group by group:
//! - spaces, tabs, line breaks and hyphens are ignored wherever they stand, so a key pasted with its
//!   separators is accepted (WCAG 2.2 SC 3.3.8, Accessible Authentication: pasting is never refused);
//! - a mismatch names the first group that differs (`recovery-key-mismatch-group`), so a person using a
//!   screen reader or typing slowly finds the mistake without starting over (D165, D170 B8).
//!
//! The match itself is a constant-time comparison of all the digits.

use crate::recovery::{GROUP_DIGITS, GROUPS, KeyId, RecoveryKey};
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

/// The digits of `text` as typed, separators left out. Any other character stays, as a byte no digit
/// matches, so it is a mismatch in the group where it stands.
fn typed_digits(text: &str) -> Zeroizing<Vec<u8>> {
    let mut digits = Zeroizing::new(Vec::with_capacity(GROUPS * (GROUP_DIGITS + 1)));
    for c in text.chars() {
        match c {
            '0'..='9' => digits.push(c as u8),
            c if c.is_whitespace() || c == '-' => {}
            _ => digits.push(b'x'),
        }
    }
    digits
}

/// Whether `typed` is `shown`, as printed; otherwise the first group that differs. Digits past the last
/// group are a mismatch in the last group.
pub(crate) fn compare(shown: &RecoveryKey, typed: &str) -> Result<(), KeyMismatch> {
    let printed = shown.printed();
    let shown_digits: Zeroizing<Vec<u8>> =
        Zeroizing::new(printed.bytes().filter(u8::is_ascii_digit).collect());
    let typed_digits = typed_digits(typed);
    if typed_digits.len() == shown_digits.len()
        && bool::from(typed_digits.as_slice().ct_eq(shown_digits.as_slice()))
    {
        return Ok(());
    }
    Err(KeyMismatch {
        group: first_differing_group(&shown_digits, &typed_digits),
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
