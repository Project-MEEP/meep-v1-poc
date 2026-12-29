//! Reads a self-relative security descriptor ([MS-DTYP] 2.4.6) that was asked for its owner and access list
//! only. Every byte must belong to the header, the owner or the list, exactly once; anything else is malformed.
//! An entry of a type that is not judged comes back as `Entry::Unknown`.

use crate::account::Account;
use crate::refusal::Refusal;

const HEADER: usize = 20;
const REVISION: u8 = 1;
const DACL_PRESENT: u16 = 0x0004;
const SELF_RELATIVE: u16 = 0x8000;

const LIST_HEADER: usize = 8;
/// 2 and 4 are documented ([MS-DTYP] 2.4.5); 3 is the one of compound entries, which are refused as entries.
const LIST_REVISIONS: std::ops::RangeInclusive<u8> = 2..=4;

const ALLOWED: u8 = 0;
const DENIED: u8 = 1;
/// A condition follows the account ID.
const ALLOWED_CALLBACK: u8 = 9;
const INHERIT_ONLY: u8 = 0x08;

/// The owner and the access list of a folder or file, as Windows gave them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Descriptor<'a> {
    pub(crate) owner: Option<Account<'a>>,
    pub(crate) list: Option<Vec<Entry<'a>>>,
}

/// One entry of an access list. The rights are left out on purpose: no right is harmless for others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entry<'a> {
    /// Lets `account` in, whether or not a condition is attached.
    Allow {
        account: Account<'a>,
        /// It counts only for what is made inside the folder.
        children_only: bool,
    },
    /// Plainly shuts somebody out.
    Deny,
    /// Any other type.
    Unknown,
}

impl<'a> Descriptor<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self, Refusal> {
        parse_descriptor(bytes).ok_or(Refusal::Malformed)
    }
}

fn parse_descriptor(bytes: &[u8]) -> Option<Descriptor<'_>> {
    let control = u16_at(bytes, 2)?;
    if *bytes.first()? != REVISION || control & SELF_RELATIVE == 0 {
        return None;
    }
    let [owner_at, group_at, audit_list_at, list_at] =
        [4, 8, 12, 16].map(|at| offset_at(bytes, at));
    if group_at? != 0 || audit_list_at? != 0 {
        return None;
    }

    let mut parts = vec![(0, HEADER)];
    let owner = match owner_at? {
        0 => None,
        at => {
            let owner = Account::at_start(bytes.get(at..)?)?;
            parts.push((at, owner.bytes().len()));
            Some(owner)
        }
    };
    let list = match list_at? {
        at if at == 0 || control & DACL_PRESENT == 0 => None,
        at => {
            let size = usize::from(u16_at(bytes, at.checked_add(2)?)?);
            parts.push((at, size));
            Some(parse_list(bytes.get(at..at.checked_add(size)?)?)?)
        }
    };
    parts_cover(parts, bytes.len()).then_some(Descriptor { owner, list })
}

/// Whether `parts` (start, length) lie end to end from 0 to `length`: no gap, no overlap, nothing left over.
fn parts_cover(mut parts: Vec<(usize, usize)>, length: usize) -> bool {
    parts.sort_unstable();
    let end = parts.into_iter().try_fold(0usize, |end, (start, size)| {
        (start == end).then(|| end.checked_add(size)).flatten()
    });
    end == Some(length)
}

/// `list` is as long as its own header says.
fn parse_list(list: &[u8]) -> Option<Vec<Entry<'_>>> {
    let (header, mut rest) = list.split_at_checked(LIST_HEADER)?;
    if !LIST_REVISIONS.contains(header.first()?) {
        return None;
    }
    let mut entries = Vec::new();
    for _ in 0..u16_at(header, 4)? {
        let size = usize::from(u16_at(rest, 2)?);
        let (entry, after) = rest.split_at_checked(size)?;
        entries.push(parse_entry(entry)?);
        rest = after;
    }
    rest.is_empty().then_some(entries)
}

/// `entry` is as long as its own header says. `None` when it is a type judged here in the wrong form.
fn parse_entry(entry: &[u8]) -> Option<Entry<'_>> {
    let [kind, flags, _, _, ..] = *entry else {
        return None;
    };
    // After the header (4 bytes) and the rights (4 bytes).
    let account = entry.get(8..);
    let allow = |account| Entry::Allow {
        account,
        children_only: flags & INHERIT_ONLY != 0,
    };
    match kind {
        ALLOWED => Account::exactly(account?).map(allow),
        ALLOWED_CALLBACK => Account::at_start(account?).map(allow),
        DENIED => Account::exactly(account?).map(|_| Entry::Deny),
        _ => Some(Entry::Unknown),
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let field = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_le_bytes(*field))
}

fn offset_at(bytes: &[u8], at: usize) -> Option<usize> {
    let field = bytes.get(at..)?.first_chunk()?;
    usize::try_from(u32::from_le_bytes(*field)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{self, EVERYONE, ME};

    fn malformed(bytes: &[u8], what: &str) {
        assert_eq!(Descriptor::parse(bytes), Err(Refusal::Malformed), "{what}");
    }

    /// `private()` with the byte at `at` changed.
    fn with(at: usize, value: u8) -> Vec<u8> {
        let mut bytes = sample::private();
        bytes[at] = value;
        bytes
    }

    #[test]
    fn owner_and_entries_are_read_in_order() {
        let list = sample::list(&[
            sample::entry(1, 0, EVERYONE),
            sample::entry(0, 0x0B, ME),
            sample::entry(9, 0, EVERYONE),
            sample::entry(200, 0, EVERYONE),
        ]);
        let bytes = sample::descriptor(Some(ME), Some(&list));
        let me = Account::exactly(ME).unwrap();
        let everyone = Account::exactly(EVERYONE).unwrap();
        let read = Descriptor::parse(&bytes).unwrap();
        assert_eq!(read.owner, Some(me));
        assert_eq!(
            read.list.unwrap(),
            [
                Entry::Deny,
                Entry::Allow {
                    account: me,
                    children_only: true
                },
                Entry::Allow {
                    account: everyone,
                    children_only: false
                },
                Entry::Unknown,
            ]
        );
    }

    /// Windows may put either part first.
    #[test]
    fn the_list_may_stand_before_the_owner() {
        let list = sample::list(&[sample::entry(0, 0, ME)]);
        let owner_first = sample::descriptor(Some(ME), Some(&list));
        let mut list_first = owner_first[..HEADER].to_vec();
        list_first[4..8].copy_from_slice(&(20 + list.len() as u32).to_le_bytes());
        list_first[16..20].copy_from_slice(&20u32.to_le_bytes());
        list_first.extend_from_slice(&list);
        list_first.extend_from_slice(ME);
        assert_eq!(
            Descriptor::parse(&list_first),
            Descriptor::parse(&owner_first)
        );
    }

    #[test]
    fn a_missing_owner_or_list_is_told_apart_from_an_empty_list() {
        let empty = sample::list(&[]);
        let bytes = sample::descriptor(None, Some(&empty));
        let read = Descriptor::parse(&bytes).unwrap();
        assert_eq!((read.owner, read.list), (None, Some(vec![])));
        let bytes = sample::descriptor(Some(ME), None);
        assert_eq!(Descriptor::parse(&bytes).unwrap().list, None);
    }

    /// "Present" with no place, and a place without "present": both mean no list.
    #[test]
    fn a_null_list_is_no_list_in_both_forms() {
        let mut present = sample::descriptor(Some(ME), None);
        present[2] |= 4;
        assert_eq!(Descriptor::parse(&present).unwrap().list, None);
        // The list's bytes then belong to nothing.
        malformed(&with(2, 0), "a list that is not called present");
    }

    #[test]
    fn every_cut_is_malformed() {
        let bytes = sample::private();
        for length in 0..bytes.len() {
            malformed(&bytes[..length], &format!("cut to {length}"));
        }
        assert!(Descriptor::parse(&bytes).is_ok());
    }

    #[test]
    fn bytes_that_belong_to_nothing_are_malformed() {
        let mut bytes = sample::private();
        bytes.push(0);
        malformed(&bytes, "a byte after the end");

        // Four bytes between the owner and the list.
        let list = sample::list(&[sample::entry(0, 0, ME)]);
        let mut bytes = sample::descriptor(Some(ME), Some(&list));
        let list_at = HEADER + ME.len();
        bytes.splice(list_at..list_at, [0; 4]);
        bytes[16..20].copy_from_slice(&(list_at as u32 + 4).to_le_bytes());
        malformed(&bytes, "a gap");

        // The list says it is longer than its entries.
        let mut list = sample::list(&[sample::entry(0, 0, ME)]);
        list.extend_from_slice(&[0; 4]);
        let size = list.len() as u16;
        list[2..4].copy_from_slice(&size.to_le_bytes());
        malformed(
            &sample::descriptor(Some(ME), Some(&list)),
            "room after the last entry",
        );

        // The entry is longer than its account.
        let mut entry = sample::entry(0, 0, ME);
        entry.extend_from_slice(&[0; 4]);
        let size = entry.len() as u16;
        entry[2..4].copy_from_slice(&size.to_le_bytes());
        malformed(
            &sample::descriptor(Some(ME), Some(&sample::list(&[entry]))),
            "room after the account",
        );
    }

    #[test]
    fn parts_that_share_bytes_are_malformed() {
        let list = sample::list(&[sample::entry(0, 0, ME)]);
        let mut bytes = sample::descriptor(Some(ME), Some(&list));
        // The owner is the account inside the entry; its own bytes are gone.
        bytes.drain(HEADER..HEADER + ME.len());
        bytes[4..8].copy_from_slice(&(HEADER as u32 + 16).to_le_bytes());
        bytes[16..20].copy_from_slice(&(HEADER as u32).to_le_bytes());
        malformed(&bytes, "an owner inside the list");
    }

    #[test]
    fn a_wrong_header_is_malformed() {
        malformed(&with(0, 2), "another revision");
        malformed(&with(3, 0), "not self-relative");
        malformed(&with(8, 20), "a group nobody asked for");
        malformed(&with(12, 20), "an audit list nobody asked for");
        malformed(&with(7, 0xFF), "an owner past the end");
        malformed(&with(19, 0xFF), "a list past the end");
    }

    #[test]
    fn a_size_or_count_that_does_not_fit_is_malformed() {
        let list_at = HEADER + ME.len();
        malformed(&with(list_at, 1), "a list revision before the known ones");
        malformed(&with(list_at, 5), "a list revision after the known ones");
        malformed(&with(list_at + 3, 0xFF), "a list size past the end");
        malformed(&with(list_at + 4, 2), "an entry too few");
        malformed(&with(list_at + 4, 4), "an entry too many");
        let entry_at = list_at + LIST_HEADER;
        malformed(&with(entry_at + 2, 0), "an entry of size 0");
        malformed(&with(entry_at + 2, 4), "an entry with only a header");
        malformed(&with(entry_at + 3, 0xFF), "an entry size past the end");
        malformed(&with(entry_at + 9, 15), "an account longer than its entry");
    }

    /// The condition after the account may be anything, but not reach past the end.
    #[test]
    fn a_conditional_entry_longer_than_the_list_is_malformed() {
        let mut entry = sample::entry(9, 0, ME);
        entry[2] += 4;
        malformed(
            &sample::descriptor(Some(ME), Some(&sample::list(&[entry]))),
            "a condition past the end",
        );
    }

    /// An entry of size 0 would never move on: with a count of 65,535 it still ends at once.
    #[test]
    fn an_unknown_entry_of_size_0_is_malformed() {
        let mut list = sample::list(&[vec![200, 0, 0, 0]]);
        list[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
        malformed(
            &sample::descriptor(Some(ME), Some(&list)),
            "an unknown entry of size 0",
        );
    }
}
