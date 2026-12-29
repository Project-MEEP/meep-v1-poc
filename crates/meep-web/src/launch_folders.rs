//! A launch file and a failure page share the same folder rule.
use meep_durable::{JudgedFolder, PrivateFolderError, private_folder};
use std::path::Path;

#[derive(Debug)]
pub(crate) struct Guards {
    #[cfg(windows)]
    parent: JudgedFolder,
    _launch: JudgedFolder,
}

pub(crate) fn guard(folder: &Path) -> Result<Guards, PrivateFolderError> {
    guard_at(folder).map_err(|(_, reason)| reason)
}

/// Preserve the exact path for the start refusal. File and message
/// writers need only the reason.
pub(crate) fn guard_at(folder: &Path) -> Result<Guards, (&Path, PrivateFolderError)> {
    #[cfg(windows)]
    let parent = folder
        .parent()
        .ok_or((folder, PrivateFolderError::UnsafeAncestor))?;
    Ok(Guards {
        #[cfg(windows)]
        parent: private_folder(parent).map_err(|e| (parent, e))?,
        _launch: private_folder(folder).map_err(|e| (folder, e))?,
    })
}

#[cfg(windows)]
impl Guards {
    pub(crate) fn into_pair(self) -> [JudgedFolder; 2] {
        [self.parent, self._launch]
    }
}
