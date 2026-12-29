//! Made-up accounts, and descriptors put together byte by byte: apart from the product's own code on purpose, so
//! a mistake there does not hide itself.

/// S-1-5-21-1-2-3-1001, a made-up user.
pub(crate) const ME: &[u8] = &[
    1, 5, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0xE9, 3, 0, 0,
];
/// S-1-5-21-1-2-3-1002.
pub(crate) const OTHER_USER: &[u8] = &[
    1, 5, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0xEA, 3, 0, 0,
];
/// S-1-1-0.
pub(crate) const EVERYONE: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
/// S-1-5-11.
pub(crate) const AUTHENTICATED_USERS: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 5, 11, 0, 0, 0];
/// S-1-5-32-545.
pub(crate) const USERS: &[u8] = &[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x21, 2, 0, 0];
/// S-1-15-2-1.
pub(crate) const APP_PACKAGES: &[u8] = &[1, 2, 0, 0, 0, 0, 0, 15, 2, 0, 0, 0, 1, 0, 0, 0];
/// S-1-5-80 and the numbers of the TrustedInstaller service, the same on every Windows.
pub(crate) const TRUSTED_INSTALLER: &[u8] = &[
    1, 6, 0, 0, 0, 0, 0, 5, 80, 0, 0, 0, 0xB5, 0x89, 0xFB, 0x38, 0x19, 0x84, 0xC2, 0xCB, 0x5C,
    0x6C, 0x23, 0x6D, 0x57, 0, 0x77, 0x6E, 0xC0, 2, 0x64, 0x87,
];

const FULL_CONTROL: u32 = 0x001F_01FF;

/// An entry that gives every right to `account`; `account` may have more bytes after the ID.
pub(crate) fn entry(kind: u8, flags: u8, account: &[u8]) -> Vec<u8> {
    let size = 8 + account.len() as u16;
    let mut entry = vec![kind, flags];
    entry.extend_from_slice(&size.to_le_bytes());
    entry.extend_from_slice(&FULL_CONTROL.to_le_bytes());
    entry.extend_from_slice(account);
    entry
}

/// A compound allow entry (type 4) for Everyone as server and as client.
pub(crate) fn compound_entry(flags: u8) -> Vec<u8> {
    // COMPOUND_ACE_IMPERSONATION and a reserved field.
    let mut body = vec![1, 0, 0, 0];
    body.extend_from_slice(EVERYONE);
    body.extend_from_slice(EVERYONE);
    entry(4, flags, &body)
}

/// A conditional allow entry (type 9) for `account`: "if the user is a member of Everyone", which is always so.
#[cfg(windows)]
pub(crate) fn conditional_entry(account: &[u8]) -> Vec<u8> {
    // [MS-DTYP] 2.4.4.17: "artx", a SID literal (0x51, length, SID), Member_of (0x89), zeros up to 4 bytes.
    let mut body = account.to_vec();
    body.extend_from_slice(b"artx\x51");
    body.extend_from_slice(&(EVERYONE.len() as u32).to_le_bytes());
    body.extend_from_slice(EVERYONE);
    body.push(0x89);
    body.resize(body.len().next_multiple_of(4), 0);
    entry(9, 0, &body)
}

/// An access list of revision 2 with these entries.
pub(crate) fn list(entries: &[Vec<u8>]) -> Vec<u8> {
    let body = entries.concat();
    let mut list = vec![2, 0];
    list.extend_from_slice(&(8 + body.len() as u16).to_le_bytes());
    list.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    list.extend_from_slice(&[0, 0]);
    list.extend_from_slice(&body);
    list
}

/// A self-relative descriptor: the header, then the owner, then the list, each only when given.
pub(crate) fn descriptor(owner: Option<&[u8]>, list: Option<&[u8]>) -> Vec<u8> {
    let owner_at = owner.map_or(0, |_| 20u32);
    let list_at = list.map_or(0, |_| 20 + owner.map_or(0, <[u8]>::len) as u32);
    let list_is_there = list.map_or(0, |_| 4);
    let mut bytes = vec![1, 0, list_is_there, 0x80];
    for offset in [owner_at, 0, 0, list_at] {
        bytes.extend_from_slice(&offset.to_le_bytes());
    }
    bytes.extend_from_slice(owner.unwrap_or_default());
    bytes.extend_from_slice(list.unwrap_or_default());
    bytes
}

/// A private folder's descriptor: owned by `ME`, with full rights for `ME`, SYSTEM and Administrators.
pub(crate) fn private() -> Vec<u8> {
    let entries = private_accounts().map(|account| entry(0, 3, account));
    descriptor(Some(ME), Some(&list(&entries)))
}

fn private_accounts() -> [&'static [u8]; 3] {
    [
        ME,
        &[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0],
        &[1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 2, 0, 0],
    ]
}

/// Whether byte `at` of `private()` may be `value` without letting anybody else in.
pub(crate) fn private_may_vary(at: usize, value: u8) -> bool {
    let list_at = 20 + ME.len();
    match at {
        // Reserved (or the resource manager's own byte).
        1 => return true,
        // The control bits, other than "has a list" and "self-relative".
        2 => return value & 4 != 0,
        3 => return value & 0x80 != 0,
        _ => {}
    }
    if at == list_at {
        return (2..=4).contains(&value);
    }
    if [1, 6, 7].contains(&(at.wrapping_sub(list_at))) {
        return true;
    }
    let mut entry_at = list_at + 8;
    for account in private_accounts() {
        match at.checked_sub(entry_at) {
            // Allow, deny, or allow with a condition.
            Some(0) => return [0, 1, 9].contains(&value),
            // The flags and the rights.
            Some(1 | 4..=7) => return true,
            _ => entry_at += 8 + account.len(),
        }
    }
    false
}
