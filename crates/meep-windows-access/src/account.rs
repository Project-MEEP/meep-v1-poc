//! Account IDs (SID) as Windows stores them: revision 1, a count, 6 bytes of authority and `count` numbers of
//! 4 bytes ([MS-DTYP] 2.4.2.2).

use std::fmt;

const REVISION: u8 = 1;
/// SID_MAX_SUB_AUTHORITIES.
const MOST_NUMBERS: u8 = 15;

/// An account ID whose length fits its own count.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Account<'a>(&'a [u8]);

/// S-1-5-18.
pub(crate) const SYSTEM: Account<'static> = Account(&[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0]);
/// S-1-5-32-544.
pub(crate) const ADMINISTRATORS: Account<'static> =
    Account(&[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 2, 0, 0]);
/// S-1-3-0: becomes the creator in what is made inside.
pub(crate) const CREATOR_OWNER: Account<'static> = Account(&[1, 1, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0]);
/// S-1-3-4: whoever owns the folder.
pub(crate) const OWNER_RIGHTS: Account<'static> = Account(&[1, 1, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0]);

impl<'a> Account<'a> {
    /// The ID that starts `bytes`; what follows it is not looked at.
    pub(crate) fn at_start(bytes: &'a [u8]) -> Option<Self> {
        let [revision, count, ..] = *bytes else {
            return None;
        };
        if revision != REVISION || count > MOST_NUMBERS {
            return None;
        }
        let length = usize::from(count).checked_mul(4)?.checked_add(8)?;
        bytes.get(..length).map(Self)
    }

    /// The ID that is all of `bytes`.
    pub(crate) fn exactly(bytes: &'a [u8]) -> Option<Self> {
        Self::at_start(bytes).filter(|account| account.0.len() == bytes.len())
    }

    pub(crate) fn bytes(self) -> &'a [u8] {
        self.0
    }
}

/// An ID names a person's account, so it is never shown.
impl fmt::Debug for Account<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Account(..)")
    }
}

/// The ID in `answer`, a TOKEN_USER that Windows wrote at `address`. It starts with a pointer to the ID, which
/// Windows puts further on in the same answer. The pointer is only used as a number: the place it gives is
/// looked up in `answer`, so one that leads elsewhere gives nothing.
pub(crate) fn account_in_token_user(answer: &[u8], address: usize) -> Option<Account<'_>> {
    let pointer = usize::from_ne_bytes(*answer.first_chunk()?);
    Account::at_start(answer.get(pointer.checked_sub(address)?..)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{EVERYONE, ME};

    #[test]
    fn an_id_is_read_to_its_own_length() {
        let mut bytes = ME.to_vec();
        assert_eq!(Account::exactly(&bytes).unwrap().bytes(), ME);
        bytes.push(0);
        assert!(Account::exactly(&bytes).is_none());
        assert_eq!(Account::at_start(&bytes).unwrap().bytes(), ME);
    }

    #[test]
    fn a_cut_id_is_no_id() {
        for length in 0..ME.len() {
            assert!(Account::at_start(&ME[..length]).is_none(), "{length}");
        }
    }

    #[test]
    fn another_revision_or_too_many_numbers_is_no_id() {
        let mut bytes = [0u8; 80];
        bytes[..2].copy_from_slice(&[1, 15]);
        assert!(Account::at_start(&bytes).is_some());
        bytes[1] = 16;
        assert!(Account::at_start(&bytes).is_none());
        bytes[..2].copy_from_slice(&[2, 1]);
        assert!(Account::at_start(&bytes).is_none());
    }

    #[test]
    fn an_id_is_never_shown() {
        assert_eq!(
            format!("{:?}", Account::exactly(ME).unwrap()),
            "Account(..)"
        );
    }

    /// A TOKEN_USER as if written at `address`, with a pointer that leads to `offset`.
    fn token_user(address: usize, offset: usize, id: &[u8]) -> Vec<u8> {
        let mut bytes = address.wrapping_add(offset).to_ne_bytes().to_vec();
        bytes.resize(16, 0);
        bytes.extend_from_slice(id);
        bytes
    }

    #[test]
    fn the_users_id_is_found_inside_the_answer() {
        let answer = token_user(0x1000, 16, EVERYONE);
        assert_eq!(
            account_in_token_user(&answer, 0x1000).unwrap().bytes(),
            EVERYONE
        );
    }

    #[test]
    fn a_pointer_out_of_the_answer_gives_nothing() {
        for offset in [28, 29, 4096, usize::MAX] {
            let answer = token_user(0x1000, offset, EVERYONE);
            assert!(account_in_token_user(&answer, 0x1000).is_none(), "{offset}");
        }
        assert!(account_in_token_user(&[0; 3], 0).is_none());
    }
}
