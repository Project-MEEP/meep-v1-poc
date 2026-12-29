//! Why a folder or file is not called private.

use std::io;

/// Why a folder or file was refused. It is left as it was found. No kind carries an account or a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The path has a NUL character: Windows would stop reading there and use another folder.
    NulInPath,
    /// A link (junction, symbolic link, mount point) stands in the folder's place.
    IsALink,
    /// Something other than a folder stands there.
    NotAFolder,
    /// The path no longer leads to the folder that was opened.
    PathLeadsElsewhere,
    /// Windows names no owner.
    NoOwner,
    /// The owner is not this user, SYSTEM or Administrators.
    OtherOwner,
    /// There is no access list, so everybody may do everything.
    NoList,
    /// An entry lets somebody else in.
    OpenToOthers,
    /// An entry is of a type this crate does not judge.
    UnknownEntry,
    /// The owner and list are not in the documented form, to the last byte.
    Malformed,
    /// The folder could not be made; `AlreadyExists` when something has the name already.
    NotMade(io::ErrorKind),
    /// The folder, its owner and list, or this process's user could not be read; `NotFound` when nothing has
    /// the name.
    Unreadable(io::ErrorKind),
}
