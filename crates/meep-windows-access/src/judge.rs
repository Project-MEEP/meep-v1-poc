//! The rule itself, on what was read. No call into Windows here.

use crate::account::{ADMINISTRATORS, Account, CREATOR_OWNER, OWNER_RIGHTS, SYSTEM};
use crate::descriptor::{Descriptor, Entry};
use crate::refusal::Refusal;

/// `Ok` only when nobody but `me`, SYSTEM and Administrators is let in, now or in what is made inside.
pub(crate) fn judge(
    owner: Option<Account<'_>>,
    list: Option<&[Entry<'_>]>,
    me: Account<'_>,
) -> Result<(), Refusal> {
    // The owner may always change the list.
    if !is_trusted(owner.ok_or(Refusal::NoOwner)?, me) {
        return Err(Refusal::OtherOwner);
    }
    list.ok_or(Refusal::NoList)?
        .iter()
        .try_for_each(|entry| judge_entry(entry, me))
}

fn judge_entry(entry: &Entry<'_>, me: Account<'_>) -> Result<(), Refusal> {
    match *entry {
        // Whether it helps depends on the order of the list, so it never counts.
        Entry::Deny => Ok(()),
        Entry::Unknown => Err(Refusal::UnknownEntry),
        Entry::Allow {
            account,
            children_only,
        } => {
            let is_ours = is_trusted(account, me)
                || account == OWNER_RIGHTS
                || (children_only && account == CREATOR_OWNER);
            is_ours.then_some(()).ok_or(Refusal::OpenToOthers)
        }
    }
}

fn is_trusted(account: Account<'_>, me: Account<'_>) -> bool {
    [me, SYSTEM, ADMINISTRATORS].contains(&account)
}

/// Judges the bytes of a descriptor.
pub(crate) fn judge_bytes(descriptor: &[u8], me: Account<'_>) -> Result<(), Refusal> {
    let Descriptor { owner, list } = Descriptor::parse(descriptor)?;
    judge(owner, list.as_deref(), me)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{self, *};

    const CHILDREN_ONLY: u8 = 0x0B;
    const INHERITED: u8 = 0x10;

    fn judged(owner: Option<&[u8]>, entries: &[Vec<u8>]) -> Result<(), Refusal> {
        let list = sample::list(entries);
        judge_sample(&sample::descriptor(owner, Some(&list)))
    }

    fn judge_sample(bytes: &[u8]) -> Result<(), Refusal> {
        judge_bytes(bytes, Account::exactly(ME).unwrap())
    }

    #[test]
    fn a_closed_folder_is_private() {
        assert_eq!(judge_sample(&sample::private()), Ok(()));
    }

    #[test]
    fn the_owner_is_this_user_system_or_administrators() {
        let mine = [entry(0, 0, ME)];
        for owner in [ME, SYSTEM.bytes(), ADMINISTRATORS.bytes()] {
            assert_eq!(judged(Some(owner), &mine), Ok(()));
        }
        let others = [
            OTHER_USER,
            EVERYONE,
            USERS,
            TRUSTED_INSTALLER,
            CREATOR_OWNER.bytes(),
            OWNER_RIGHTS.bytes(),
        ];
        for owner in others {
            assert_eq!(judged(Some(owner), &mine), Err(Refusal::OtherOwner));
        }
        assert_eq!(judged(None, &mine), Err(Refusal::NoOwner));
    }

    #[test]
    fn no_list_is_refused_and_an_empty_one_lets_nobody_in() {
        let none = sample::descriptor(Some(ME), None);
        assert_eq!(judge_sample(&none), Err(Refusal::NoList));
        let mut null = none;
        null[2] |= 4;
        assert_eq!(judge_sample(&null), Err(Refusal::NoList));
        assert_eq!(judged(Some(ME), &[]), Ok(()));
    }

    #[test]
    fn only_these_accounts_may_be_let_in() {
        for flags in [0, 0x03, INHERITED, CHILDREN_ONLY, CHILDREN_ONLY | INHERITED] {
            for kind in [0, 9] {
                let one = |account: &[u8]| judged(Some(ME), &[entry(kind, flags, account)]);
                for account in [
                    ME,
                    SYSTEM.bytes(),
                    ADMINISTRATORS.bytes(),
                    OWNER_RIGHTS.bytes(),
                ] {
                    assert_eq!(one(account), Ok(()), "type {kind}, flags {flags}");
                }
                for account in [
                    EVERYONE,
                    USERS,
                    AUTHENTICATED_USERS,
                    APP_PACKAGES,
                    OTHER_USER,
                    TRUSTED_INSTALLER,
                ] {
                    assert_eq!(
                        one(account),
                        Err(Refusal::OpenToOthers),
                        "type {kind}, flags {flags}"
                    );
                }
            }
        }
    }

    #[test]
    fn creator_owner_is_good_for_children_only() {
        let creator = |flags| judged(Some(ME), &[entry(0, flags, CREATOR_OWNER.bytes())]);
        assert_eq!(creator(CHILDREN_ONLY), Ok(()));
        assert_eq!(creator(0x03), Err(Refusal::OpenToOthers));
        assert_eq!(creator(0), Err(Refusal::OpenToOthers));
    }

    /// Also a right that looks harmless, and none at all.
    #[test]
    fn no_right_is_harmless_for_others() {
        for rights in [0u32, 1, 0x80, 0x0010_0000, 0x001F_01FF, u32::MAX] {
            let mut open = entry(0, 0, EVERYONE);
            open[4..8].copy_from_slice(&rights.to_le_bytes());
            assert_eq!(
                judged(Some(ME), &[open]),
                Err(Refusal::OpenToOthers),
                "{rights:x}"
            );
        }
    }

    #[test]
    fn a_deny_entry_never_makes_a_folder_good() {
        let deny = entry(1, 0, EVERYONE);
        let open = entry(0, 0, EVERYONE);
        assert_eq!(judged(Some(ME), std::slice::from_ref(&deny)), Ok(()));
        for list in [[deny.clone(), open.clone()], [open, deny]] {
            assert_eq!(judged(Some(ME), &list), Err(Refusal::OpenToOthers));
        }
    }

    /// The last entry counts like the first.
    #[test]
    fn every_entry_is_judged() {
        let open = [
            entry(0, 0, ME),
            entry(0, 0, SYSTEM.bytes()),
            entry(0, 0, EVERYONE),
        ];
        assert_eq!(judged(Some(ME), &open), Err(Refusal::OpenToOthers));
    }

    /// Every type there can be: only 0 and 9 (allow) and 1 (deny) are judged, all others refuse the folder,
    /// even when they name this user.
    #[test]
    fn every_entry_type_that_is_not_known_refuses() {
        for kind in 0..=u8::MAX {
            let (for_everyone, for_me) = match kind {
                0 | 9 => (Err(Refusal::OpenToOthers), Ok(())),
                1 => (Ok(()), Ok(())),
                _ => (Err(Refusal::UnknownEntry), Err(Refusal::UnknownEntry)),
            };
            let with_mine = |account| [entry(0, 0, ME), entry(kind, 0, account)];
            assert_eq!(
                judged(Some(ME), &with_mine(EVERYONE)),
                for_everyone,
                "type {kind}"
            );
            assert_eq!(judged(Some(ME), &with_mine(ME)), for_me, "type {kind}");
        }
    }

    #[test]
    fn a_compound_entry_refuses() {
        let list = [entry(0, 0, SYSTEM.bytes()), compound_entry(0)];
        assert_eq!(judged(Some(ME), &list), Err(Refusal::UnknownEntry));
    }

    #[test]
    fn a_cut_descriptor_is_never_private() {
        let bytes = sample::private();
        for length in 0..bytes.len() {
            assert_eq!(judge_sample(&bytes[..length]), Err(Refusal::Malformed));
        }
    }

    /// Every value in every byte of a private descriptor. It may stay private only where the byte says nothing
    /// about who is let in.
    #[test]
    fn one_changed_byte_never_opens_a_folder_unseen() {
        let private = sample::private();
        for at in 0..private.len() {
            for value in 0..=u8::MAX {
                let mut bytes = private.clone();
                bytes[at] = value;
                if judge_sample(&bytes).is_ok() {
                    assert!(
                        value == private[at] || sample::private_may_vary(at, value),
                        "byte {at} as {value}"
                    );
                }
            }
        }
    }

    /// Random bytes, plain and behind a good header, never panic and are never private.
    #[test]
    fn random_bytes_are_never_private() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        let header = &sample::private()[..20];
        for round in 0..200_000 {
            let mut bytes: Vec<u8> = (0..random.next() % 160)
                .map(|_| random.next() as u8)
                .collect();
            if round % 2 == 0 {
                bytes.splice(0..0, header.iter().copied());
            }
            assert!(judge_sample(&bytes).is_err(), "round {round}");
        }
    }

    /// Several random changes in a private descriptor with one entry for Everyone: no panic, never private.
    #[test]
    fn random_changes_never_close_an_open_folder() {
        let list = sample::list(&[entry(0, 0, ME), entry(0, 0, EVERYONE)]);
        let open = sample::descriptor(Some(ME), Some(&list));
        // The Everyone entry's own type and account stay; all else may change.
        let everyone_at = open.len() - 8 - EVERYONE.len();
        let mut random = Random(0x2545_F491_4F6C_DD1D);
        for round in 0..200_000 {
            let mut bytes = open.clone();
            for _ in 0..=random.next() % 4 {
                let at = random.next() as usize % everyone_at;
                bytes[at] = random.next() as u8;
            }
            assert!(judge_sample(&bytes).is_err(), "round {round}");
        }
    }

    /// xorshift64: the same numbers in every run.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }
}
