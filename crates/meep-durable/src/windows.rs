//! Windows part of the private folder rule (VZ-03).
use super::{JudgedFolder, PrivateFolderError as Error};
use meep_windows_access::{PrivateFolder, Refusal};
use std::fs::{self, File};
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, Prefix};

pub(super) fn local_drive(path: &Path) -> Result<u8, Error> {
    if path.is_absolute()
        && let Some(Component::Prefix(p)) = path.components().next()
        && let Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) = p.kind()
    {
        return Ok(letter);
    }
    Err(Error::NotOnThisComputer)
}

fn walk(path: &Path) -> Result<(), Error> {
    let drive = local_drive(path)?;
    let mut route: Vec<_> = path.ancestors().collect();
    route.reverse();
    for (i, dir) in route.into_iter().enumerate() {
        if i == 0 {
            let root = fs::canonicalize(dir).map_err(Error::Io)?;
            if local_drive(&root)? != drive || root.parent().is_some() {
                return Err(Error::NotOnThisComputer);
            }
        }
        match fs::symlink_metadata(dir) {
            Ok(meta) if meta.file_attributes() & 0x400 != 0 => return Err(Error::IsALink),
            Ok(meta) if !meta.is_dir() => return Err(Error::NotAFolder),
            Ok(_) => (),
            Err(e) if dir == path && e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(Error::Io(e)),
        }
    }
    Ok(())
}

fn refused(reason: Refusal) -> Error {
    match reason {
        Refusal::IsALink => Error::IsALink,
        Refusal::NotAFolder => Error::NotAFolder,
        Refusal::OtherOwner | Refusal::NoOwner => Error::OtherOwner,
        Refusal::PathLeadsElsewhere => Error::UnsafeAncestor,
        Refusal::Malformed | Refusal::UnknownEntry | Refusal::OpenToOthers | Refusal::NoList => {
            Error::OpenToOthers
        }
        Refusal::NotMade(kind) | Refusal::Unreadable(kind) => Error::Io(kind.into()),
        _ => Error::NotJudged,
    }
}

pub(super) fn judge_permissions(path: &Path) -> Result<JudgedFolder, Error> {
    walk(path)?;
    make_or_open(path, open_checked)
}

fn open_checked(dir: &Path) -> Result<JudgedFolder, Error> {
    let held = PrivateFolder::open(dir).map_err(refused)?;
    walk(dir)?;
    local_drive(&held.final_path().map_err(refused)?)?;
    Ok(JudgedFolder { _guard: held })
}

fn make_or_open(
    path: &Path,
    open: impl FnOnce(&Path) -> Result<JudgedFolder, Error>,
) -> Result<JudgedFolder, Error> {
    if path.try_exists().map_err(Error::Io)? {
        return open(path);
    }
    create_then_open(path, open)
}

fn create_then_open(
    path: &Path,
    open: impl FnOnce(&Path) -> Result<JudgedFolder, Error>,
) -> Result<JudgedFolder, Error> {
    match PrivateFolder::make(path) {
        Ok(()) => {}
        Err(Refusal::NotMade(io::ErrorKind::AlreadyExists)) => return open(path),
        Err(reason) => return Err(refused(reason)),
    }
    open(path).inspect_err(|_| {
        // Only our creation, never recursive. Leave a changed route alone.
        if walk(path).is_ok() {
            let _ = fs::remove_dir(path);
        }
    })
}

/// Check the file through its open handle before writing any content.
pub fn judge_new_file(file: &File) -> io::Result<bool> {
    match meep_windows_access::judge_open_file(file) {
        Ok(()) => Ok(true),
        Err(Refusal::Unreadable(kind)) => Err(kind.into()),
        Err(_) => Ok(false),
    }
}

#[cfg(test)]
#[test]
#[allow(clippy::unwrap_used)]
fn refusal_removes_only_a_new_empty_folder() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new");
    let refuse = |_: &Path| Err(Error::NotJudged);
    assert!(make_or_open(&path, refuse).is_err());
    assert!(!path.exists());
    assert!(
        make_or_open(&path, |p| {
            fs::write(p.join("keep"), b"x").unwrap();
            refuse(p)
        })
        .is_err()
    );
    fs::remove_file(path.join("keep")).unwrap();
    assert!(make_or_open(&path, refuse).is_err());
    assert!(path.is_dir());
}

#[cfg(test)]
#[test]
fn an_unknown_entry_refuses_the_folder() {
    assert!(matches!(refused(Refusal::Malformed), Error::OpenToOthers));
    assert!(matches!(
        refused(Refusal::PathLeadsElsewhere),
        Error::UnsafeAncestor
    ));
    assert!(matches!(
        refused(Refusal::UnknownEntry),
        Error::OpenToOthers
    ));
}

#[cfg(test)]
#[test]
#[allow(clippy::unwrap_used)]
fn a_racing_creation_is_judged_and_never_removed_by_the_loser() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("race");
    let winner = PrivateFolder::create(&path).unwrap();
    // The caller already saw a missing name before the other process won.
    let second = create_then_open(&path, open_checked).unwrap();
    drop((winner, second));
    assert!(matches!(
        create_then_open(&path, |_| Err(Error::OpenToOthers)),
        Err(Error::OpenToOthers)
    ));
    assert!(path.is_dir());
}
