//! Tests with real folders, all made in the test's own temporary folder. Odd access lists are given to a folder
//! when it is made, through the same call the product uses, so the tests need no unsafe code of their own.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::account::{Account, SYSTEM};
use crate::descriptor::{Descriptor, Entry};
use crate::judge::judge_bytes;
use crate::sample::{self, *};
use crate::{PrivateFolder, Refusal, judge_open_file, system};

const CHILDREN_ONLY: u8 = 0x0B;
const CHILDREN_TOO: u8 = 0x03;
/// ERROR_SHARING_VIOLATION and ERROR_ACCESS_DENIED.
const REFUSED_WHILE_HELD: [Option<i32>; 2] = [Some(32), Some(5)];

fn me() -> Vec<u8> {
    system::this_user().unwrap()
}

/// A folder in `parent`, owned by this user, with exactly this access list (`None`: a null list).
fn folder_with(parent: &Path, name: &str, list: Option<&[u8]>) -> PathBuf {
    let path = parent.join(name);
    let mut descriptor = sample::descriptor(Some(&me()), list);
    // "There is a list", and nothing is inherited from the temporary folder.
    descriptor[2] |= 4;
    descriptor[3] |= 0x10;
    system::make_folder(&path, &descriptor).unwrap();
    path
}

/// The answer for a folder that lets this user in and also has `entries`.
fn answer_with(entries: &[Vec<u8>]) -> Result<(), Refusal> {
    answer_with_revision(2, entries)
}

/// The same with a list of another revision.
fn answer_with_revision(revision: u8, entries: &[Vec<u8>]) -> Result<(), Refusal> {
    let dir = tempfile::tempdir().unwrap();
    let mut all = entries.to_vec();
    all.push(entry(0, CHILDREN_TOO, &me()));
    let mut list = sample::list(&all);
    list[0] = revision;
    let folder = folder_with(dir.path(), "folder", Some(&list));
    PrivateFolder::open(&folder).map(drop)
}

fn descriptor_of(folder: &PrivateFolder) -> Vec<u8> {
    // A second handle to the same folder, for its bytes only.
    let path = folder.final_path().unwrap();
    system::owner_and_list(open_shared(&path).as_handle()).unwrap()
}

/// Opens a folder the way everything else does, sharing all.
fn open_shared(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .custom_flags(0x0200_0000)
        .open(path)
        .unwrap()
}

/// A junction needs no rights. If it cannot be made the test fails: a silent pass would hide that.
fn junction(link: &Path, target: &Path) {
    let system_root = std::env::var_os("SystemRoot").unwrap();
    let output = Command::new(Path::new(&system_root).join("System32").join("cmd.exe"))
        .args(["/C", "mklink", "/J"])
        .args([link, target])
        .output()
        .unwrap();
    assert!(output.status.success(), "mklink /J failed");
}

#[test]
fn a_new_folder_is_closed_even_in_an_open_one() {
    let dir = tempfile::tempdir().unwrap();
    let open = [
        entry(0, CHILDREN_TOO, &me()),
        entry(0, CHILDREN_TOO, EVERYONE),
    ];
    let parent = folder_with(dir.path(), "open", Some(&sample::list(&open)));

    // A plain new folder in it is open to everybody.
    let plain = parent.join("plain");
    fs::create_dir(&plain).unwrap();
    assert_eq!(
        PrivateFolder::open(&plain).unwrap_err(),
        Refusal::OpenToOthers
    );

    let closed = PrivateFolder::create(&parent.join("closed")).unwrap();
    let bytes = descriptor_of(&closed);
    let read = Descriptor::parse(&bytes).unwrap();
    assert_eq!(read.owner.unwrap().bytes(), me());
    let accounts: Vec<_> = read
        .list
        .unwrap()
        .into_iter()
        .map(|entry| match entry {
            Entry::Allow {
                account,
                children_only: false,
            } => account.bytes().to_vec(),
            other => panic!("{other:?}"),
        })
        .collect();
    let admins = vec![1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 2, 0, 0];
    assert_eq!(accounts, [me(), SYSTEM.bytes().to_vec(), admins]);
}

#[test]
fn a_private_folder_is_taken_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private");
    drop(PrivateFolder::create(&path).unwrap());
    let folder = PrivateFolder::open(&path).unwrap();
    assert_eq!(
        folder.final_path().unwrap(),
        fs::canonicalize(&path).unwrap()
    );
}

#[test]
fn a_name_that_is_taken_or_missing_is_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private");
    assert_eq!(
        PrivateFolder::open(&path).unwrap_err(),
        Refusal::Unreadable(ErrorKind::NotFound)
    );
    fs::create_dir(&path).unwrap();
    assert_eq!(
        PrivateFolder::create(&path).unwrap_err(),
        Refusal::NotMade(ErrorKind::AlreadyExists)
    );
}

#[test]
fn a_folder_open_to_anybody_else_is_refused() {
    let accounts = [EVERYONE, USERS, AUTHENTICATED_USERS, APP_PACKAGES];
    for (at, account) in accounts.into_iter().enumerate() {
        for flags in [0, CHILDREN_TOO, CHILDREN_ONLY] {
            assert_eq!(
                answer_with(&[entry(0, flags, account)]),
                Err(Refusal::OpenToOthers),
                "account {at}, flags {flags}"
            );
        }
    }
    assert_eq!(answer_with(&[]), Ok(()));
}

/// Windows takes such an entry only in a list of revision 3.
#[test]
fn a_folder_with_a_compound_entry_is_refused() {
    for flags in [0, CHILDREN_TOO] {
        assert_eq!(
            answer_with_revision(3, &[compound_entry(flags)]),
            Err(Refusal::UnknownEntry)
        );
    }
}

#[test]
fn a_conditional_entry_is_judged_as_if_its_condition_were_met() {
    assert_eq!(
        answer_with(&[conditional_entry(EVERYONE)]),
        Err(Refusal::OpenToOthers)
    );
    assert_eq!(answer_with(&[conditional_entry(&me())]), Ok(()));
}

#[test]
fn a_deny_entry_does_not_hide_the_entry_for_everyone_after_it() {
    let list = [entry(1, 0, OTHER_USER), entry(0, 0, EVERYONE)];
    assert_eq!(answer_with(&list), Err(Refusal::OpenToOthers));
}

#[test]
fn a_folder_without_a_list_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = folder_with(dir.path(), "folder", None);
    assert_eq!(PrivateFolder::open(&folder).unwrap_err(), Refusal::NoList);
}

/// An entry that came from the folder above by Windows' own inheritance, marked as inherited.
#[test]
fn an_inherited_entry_for_everyone_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let above = dir.path().join("above");
    fs::create_dir(&above).unwrap();
    // S-1-1-0 is Everyone, in every language; read, for files and folders inside too.
    change_list(&above, &["/grant", "*S-1-1-0:(OI)(CI)R"]);
    let folder = above.join("folder");
    fs::create_dir(&folder).unwrap();
    assert_eq!(
        PrivateFolder::open(&folder).unwrap_err(),
        Refusal::OpenToOthers
    );
}

/// Changes the access list of a folder the test made: as its owner this user may always do that.
fn change_list(folder: &Path, how: &[&str]) {
    let system_root = std::env::var_os("SystemRoot").unwrap();
    let output = Command::new(Path::new(&system_root).join("System32").join("icacls.exe"))
        .arg(folder)
        .args(how)
        .output()
        .unwrap();
    assert!(output.status.success(), "icacls failed");
}

/// An empty list lets nobody in, this user included, so the folder cannot even be opened. Only a process with the
/// backup right switched on opens it all the same (Git Bash run as administrator hands that on); the folder is
/// then private, as nobody else is let in.
#[test]
fn a_folder_with_an_empty_list_lets_nobody_else_in() {
    let dir = tempfile::tempdir().unwrap();
    let folder = folder_with(dir.path(), "folder", Some(&sample::list(&[])));
    let answer = PrivateFolder::open(&folder).map(drop);
    // Without this the temporary folder could not be removed.
    change_list(&folder, &["/reset"]);
    assert!(
        [
            Ok(()),
            Err(Refusal::Unreadable(ErrorKind::PermissionDenied))
        ]
        .contains(&answer),
        "{answer:?}"
    );
}

/// Neither the folder nor the one above it can be moved away while it is held.
#[test]
fn a_held_folder_keeps_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let above = dir.path().join("above");
    fs::create_dir(&above).unwrap();
    let path = above.join("private");
    let held = PrivateFolder::create(&path).unwrap();
    for (from, to) in [
        (&path, above.join("moved")),
        (&above, dir.path().join("moved")),
    ] {
        let error = fs::rename(from, &to).unwrap_err();
        assert!(
            REFUSED_WHILE_HELD.contains(&error.raw_os_error()),
            "{:?}",
            error.kind()
        );
    }
    assert!(fs::remove_dir(&path).is_err());
    drop(held);
    fs::rename(&path, above.join("moved")).unwrap();
}

/// What Meep does in the folder still works while it is held, a flush of the folder included.
#[test]
fn a_held_folder_can_be_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private");
    let _held = PrivateFolder::create(&path).unwrap();
    let file = path.join("file");
    let mut made = File::create_new(&file).unwrap();
    made.write_all(b"synthetic").unwrap();
    assert_eq!(judge_open_file(&made), Ok(()));
    drop(made);
    fs::rename(&file, path.join("other")).unwrap();
    fs::remove_file(path.join("other")).unwrap();
    let folder = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(0x0200_0000)
        .open(&path)
        .unwrap();
    folder.sync_all().unwrap();
}

/// A children-only entry counts in the file made inside.
#[test]
fn a_file_in_an_open_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let list = [
        entry(0, CHILDREN_TOO, &me()),
        entry(0, CHILDREN_ONLY, EVERYONE),
    ];
    let folder = folder_with(dir.path(), "folder", Some(&sample::list(&list)));
    let file = File::create_new(folder.join("file")).unwrap();
    assert_eq!(judge_open_file(&file), Err(Refusal::OpenToOthers));
}

/// A handle without the right to read owner and list says nothing about them, so the file is refused.
#[test]
fn a_file_whose_list_cannot_be_read_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = PrivateFolder::create(&dir.path().join("private")).unwrap();
    let path = folder.final_path().unwrap().join("file");
    fs::write(&path, b"synthetic").unwrap();
    // FILE_READ_ATTRIBUTES only.
    let file = OpenOptions::new().access_mode(0x80).open(&path).unwrap();
    assert_eq!(
        judge_open_file(&file),
        Err(Refusal::Unreadable(ErrorKind::PermissionDenied))
    );
    assert_eq!(judge_open_file(&File::open(&path).unwrap()), Ok(()));
}

#[test]
fn a_junction_in_the_folders_place_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    drop(PrivateFolder::create(&real).unwrap());
    let link = dir.path().join("link");
    junction(&link, &real);
    assert_eq!(PrivateFolder::open(&link).unwrap_err(), Refusal::IsALink);
    assert_eq!(
        PrivateFolder::create(&link).unwrap_err(),
        Refusal::NotMade(ErrorKind::AlreadyExists)
    );
}

#[test]
fn a_file_in_the_folders_place_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, b"synthetic").unwrap();
    assert_eq!(PrivateFolder::open(&file).unwrap_err(), Refusal::NotAFolder);
}

/// The path is asked again once the folder is held: here it leads to another private folder by then.
#[test]
fn a_path_that_leads_elsewhere_is_noticed() {
    let dir = tempfile::tempdir().unwrap();
    let held = PrivateFolder::create(&dir.path().join("held")).unwrap();
    let other = dir.path().join("other");
    drop(PrivateFolder::create(&other).unwrap());
    assert_eq!(held.is_still_at(&dir.path().join("held")), Ok(()));
    assert_eq!(held.is_still_at(&other), Err(Refusal::PathLeadsElsewhere));
}

/// Windows would stop at the NUL and use the folder before it.
#[test]
fn a_nul_in_the_path_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let before = dir.path().join("before");
    let mut with_nul = before.clone().into_os_string();
    with_nul.push(OsString::from_wide(&[0, u16::from(b'x')]));
    let with_nul = PathBuf::from(with_nul);
    assert_eq!(
        PrivateFolder::create(&with_nul).unwrap_err(),
        Refusal::NulInPath
    );
    assert!(!before.exists());
    drop(PrivateFolder::create(&before).unwrap());
    assert_eq!(
        PrivateFolder::open(&with_nul).unwrap_err(),
        Refusal::NulInPath
    );
}

/// What Windows really gives, cut at every length and with a byte too many.
#[test]
fn a_real_descriptor_is_read_to_its_last_byte() {
    let dir = tempfile::tempdir().unwrap();
    let folder = PrivateFolder::create(&dir.path().join("private")).unwrap();
    let me = me();
    let me = Account::exactly(&me).unwrap();
    let mut bytes = descriptor_of(&folder);
    assert_eq!(judge_bytes(&bytes, me), Ok(()));
    for length in 0..bytes.len() {
        assert_eq!(judge_bytes(&bytes[..length], me), Err(Refusal::Malformed));
    }
    bytes.push(0);
    assert_eq!(judge_bytes(&bytes, me), Err(Refusal::Malformed));
}

/// Longer than the first buffer: Windows is asked again, and the last entry still counts. The entries differ,
/// because Windows keeps only one of several that are alike.
#[test]
fn a_long_list_is_read_whole() {
    let mut entries: Vec<_> = (0..1000u16)
        .map(|number| {
            let mut other_user = OTHER_USER.to_vec();
            other_user[24..26].copy_from_slice(&number.to_le_bytes());
            entry(1, 0, &other_user)
        })
        .collect();
    assert_eq!(answer_with(&entries), Ok(()));
    entries.push(entry(0, 0, EVERYONE));
    assert_eq!(answer_with(&entries), Err(Refusal::OpenToOthers));
}

#[test]
fn nothing_shown_has_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let folder = PrivateFolder::create(&dir.path().join("private")).unwrap();
    assert_eq!(format!("{folder:?}"), "PrivateFolder(..)");
}
