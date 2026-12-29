//! A folder that only this user, SYSTEM and Administrators can use, held open.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsHandle;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, READ_CONTROL, SYNCHRONIZE,
};

use crate::account::Account;
use crate::judge::judge_bytes;
use crate::new_folder::closed_descriptor;
use crate::refusal::Refusal;
use crate::system::{self, unreadable};

/// "List folder" is what makes Windows guard the name: with the other rights alone the folder could be renamed
/// while it is held, whatever is shared.
const RIGHTS: u32 = FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | READ_CONTROL | SYNCHRONIZE;
/// Not "delete", which would also allow a rename.
const SHARED: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
/// The first is needed to open a folder at all; with the second a link itself is opened, not what it leads to.
const FLAGS: u32 = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;

/// A folder that was judged private and is held open. While this value lives, neither the folder nor one above
/// it can be renamed or removed, so a path without links keeps leading here (links above are the caller's to
/// refuse). Its access list can still be changed by those it lets in.
#[must_use = "the folder is held only while this value lives"]
pub struct PrivateFolder(File);

impl PrivateFolder {
    /// Make the folder `path`, closed from its first moment, then open and judge it like any other. The folder it
    /// lives in must be there. Something that has the name already is `NotMade(AlreadyExists)`.
    ///
    /// Any refusal other than `NulInPath` and `NotMade` can come after the folder was made; the new, empty folder
    /// then stays, and what to do with it is the caller's matter. It is not removed here: that would go by its
    /// name, which could lead to another folder by then.
    pub fn create(path: &Path) -> Result<Self, Refusal> {
        Self::make(path)?;
        Self::open(path)
    }

    /// Create only. Success identifies the caller responsible for cleaning
    /// up a new empty folder if the subsequent open or judgement fails.
    /// Do not use the folder before PrivateFolder::open has succeeded.
    pub fn make(path: &Path) -> Result<(), Refusal> {
        let me = system::this_user()?;
        let descriptor = Account::exactly(&me)
            .and_then(closed_descriptor)
            .ok_or(Refusal::Malformed)?;
        system::make_folder(path, &descriptor)
    }

    /// Open the folder `path` and judge it. Nothing is changed. A missing one is `Unreadable(NotFound)`.
    pub fn open(path: &Path) -> Result<Self, Refusal> {
        system::WideName::new(path)?;
        let folder = OpenOptions::new()
            .access_mode(RIGHTS)
            .share_mode(SHARED)
            .custom_flags(FLAGS)
            .open(path)
            .map_err(unreadable)?;
        judge_kind(&folder)?;
        judge_open_file(&folder)?;
        let folder = Self(folder);
        folder.is_still_at(path)?;
        Ok(folder)
    }

    /// The folder's full path as Windows gives it, links on the way resolved.
    pub fn final_path(&self) -> Result<PathBuf, Refusal> {
        system::final_path(self.0.as_handle())
    }

    /// `path` leads to this very folder. Asked after it was opened: from then on the name cannot be taken away.
    pub(crate) fn is_still_at(&self, path: &Path) -> Result<(), Refusal> {
        // The standard library follows every link and asks Windows for the same form of the path.
        let leads_to = fs::canonicalize(path).map_err(unreadable)?;
        if leads_to != self.final_path()? {
            return Err(Refusal::PathLeadsElsewhere);
        }
        Ok(())
    }
}

/// A `File` shows its path, and the path has the user's name.
impl fmt::Debug for PrivateFolder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrivateFolder(..)")
    }
}

/// Judge the owner and access list of an open file or folder by the same rule. It must be open with the right to
/// read them (READ_CONTROL), which reading or writing in the usual way includes.
pub fn judge_open_file(file: &File) -> Result<(), Refusal> {
    let descriptor = system::owner_and_list(file.as_handle())?;
    let me = system::this_user()?;
    judge_bytes(
        &descriptor,
        Account::exactly(&me).ok_or(Refusal::Malformed)?,
    )
}

/// A real folder, not a link. Asked of the open handle, so nothing can be put in its place in between.
fn judge_kind(folder: &File) -> Result<(), Refusal> {
    let attributes = folder.metadata().map_err(unreadable)?.file_attributes();
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(Refusal::IsALink);
    }
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(Refusal::NotAFolder);
    }
    Ok(())
}
