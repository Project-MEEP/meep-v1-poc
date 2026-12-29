//! The owner and list a new folder is made with, as the bytes of a self-relative security descriptor
//! ([MS-DTYP] 2.4.6). Fixed but for this user's ID: nothing from outside goes in.

use crate::account::{ADMINISTRATORS, Account, SYSTEM};

/// SE_DACL_PRESENT, SE_DACL_PROTECTED (nothing is inherited from the folder above) and SE_SELF_RELATIVE.
const CONTROL: u16 = 0x0004 | 0x1000 | 0x8000;
const HEADER: usize = 20;
const LIST_HEADER: usize = 8;
const ENTRY_HEADER: usize = 8;
/// OBJECT_INHERIT_ACE and CONTAINER_INHERIT_ACE: files and folders made inside get the entry too.
const FOR_CHILDREN_TOO: u8 = 0x03;
/// FILE_ALL_ACCESS.
const FULL_CONTROL: u32 = 0x001F_01FF;

/// Owned by `me`; `me`, SYSTEM and Administrators may do everything; nobody else is named and nothing is
/// inherited. `None` only if a length did not fit its field, which three account IDs cannot reach.
pub(crate) fn closed_descriptor(me: Account<'_>) -> Option<Vec<u8>> {
    let accounts = [me, SYSTEM, ADMINISTRATORS];
    let mut entries = Vec::new();
    for account in accounts {
        entries.extend_from_slice(&[0, FOR_CHILDREN_TOO]);
        entries.extend_from_slice(&length_field(ENTRY_HEADER, account.bytes())?);
        entries.extend_from_slice(&FULL_CONTROL.to_le_bytes());
        entries.extend_from_slice(account.bytes());
    }
    let count = u16::try_from(accounts.len()).ok()?;
    let list_at = u32::try_from(HEADER.checked_add(me.bytes().len())?).ok()?;

    let mut bytes = vec![1, 0];
    bytes.extend_from_slice(&CONTROL.to_le_bytes());
    // Owner, group (Windows takes the user's own), audit list (none), access list.
    for offset in [u32::try_from(HEADER).ok()?, 0, 0, list_at] {
        bytes.extend_from_slice(&offset.to_le_bytes());
    }
    bytes.extend_from_slice(me.bytes());
    bytes.extend_from_slice(&[2, 0]);
    bytes.extend_from_slice(&length_field(LIST_HEADER, &entries)?);
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&entries);
    Some(bytes)
}

fn length_field(header: usize, body: &[u8]) -> Option<[u8; 2]> {
    let length = header.checked_add(body.len())?;
    Some(u16::try_from(length).ok()?.to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::judge_bytes;
    use crate::sample::{self, ME};

    /// The same bytes as the sample that is put together on its own, but for "nothing is inherited".
    #[test]
    fn a_new_folder_gets_exactly_the_closed_list() {
        let me = Account::exactly(ME).unwrap();
        let mut expected = sample::private();
        expected[3] |= 0x10;
        let made = closed_descriptor(me).unwrap();
        assert_eq!(made, expected);
        assert_eq!(judge_bytes(&made, me), Ok(()));
    }
}
