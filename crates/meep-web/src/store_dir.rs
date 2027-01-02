//! Where the store lives (spec 002; owner decision D32, FR-004): the platform's own data folder,
//! then `Meep/store`. On Windows that is `%LOCALAPPDATA%\Meep\store`. No variable of Meep's own
//! moves it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The platforms whose data folders differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    /// Linux and the other Unix systems: the XDG base-directory rule.
    Other,
}

impl Platform {
    /// The platform this program was built for.
    pub fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Other
        }
    }
}

/// The store folder on this computer, or `None` when the platform's data folder is not known.
pub fn store_dir() -> Option<PathBuf> {
    store_dir_for(Platform::current(), |name| std::env::var_os(name))
}

/// The store folder for `platform`, reading the platform's own folder variables through `var`.
/// A missing, empty or relative value counts as not known, so the store never lands under the
/// working folder.
pub fn store_dir_for(
    platform: Platform,
    var: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let folder = |name: &str| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = match platform {
        Platform::Windows => folder("LOCALAPPDATA")?,
        Platform::MacOs => folder("HOME")?.join("Library").join("Application Support"),
        Platform::Other => match folder("XDG_DATA_HOME") {
            Some(data) => data,
            None => folder("HOME")?.join(".local").join("share"),
        },
    };
    Some(data.join("Meep").join("store"))
}

/// The folder of the launch files for the store in the folder `store`: `Meep/launch`, beside it (T139).
pub fn launch_folder_beside(store: &Path) -> PathBuf {
    store.with_file_name("launch")
}
