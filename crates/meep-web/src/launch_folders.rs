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
    Ok(Guards {
        #[cfg(windows)]
        parent: private_folder(folder.parent().ok_or(PrivateFolderError::UnsafeAncestor)?)?,
        _launch: private_folder(folder)?,
    })
}

#[cfg(windows)]
impl Guards {
    pub(crate) fn into_pair(self) -> [JudgedFolder; 2] {
        [self.parent, self._launch]
    }
}
