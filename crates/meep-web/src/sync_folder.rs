//! Is the store folder inside a folder that a known sync service copies? (#182, DL25, D163; design
//! `design-sync-folder.md`; deviations in FOUND-15.) The store's real path is compared with a short
//! list of folders the services themselves name. No guessing by folder name, no drive letters, no
//! registry, no `unsafe`. "Not found" can also mean "cannot tell": a path that cannot be resolved or
//! a file that cannot be read counts as "no", never as an error, and never stops the start.
//!
//! A **root** is one of:
//! 1. Windows: the values of `OneDrive`, `OneDriveConsumer` and `OneDriveCommercial`.
//! 2. Every system: the `path` of every account in Dropbox's `info.json` (Windows: under `APPDATA`
//!    and `LOCALAPPDATA`; else `HOME/.dropbox`).
//! 3. Windows: `USERPROFILE\iCloudDrive` and `USERPROFILE\iCloud Drive`.
//! 4. Mac: `HOME/Library/CloudStorage` and `HOME/Library/Mobile Documents`, whatever is inside.
//!
//! Nothing is logged, not even the answer, and no path or account name leaves this module (LOG-01).
//!
//! **Its one caller is the start** (`program.rs`): `SyncCheck` runs the check once, beside the start, and the pages warn
//! with `store-in-sync-folder` while it says yes.

use crate::store_dir::Platform;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Arc, OnceLock};
use std::thread;

/// The most accounts read from one `info.json`; Dropbox has two kinds, so more is not real.
const MAX_ACCOUNTS: usize = 16;

/// The most one `info.json` may hold; a larger file counts as "no".
const INFO_LIMIT: usize = 64 * 1024;

/// One start's check, shared with its pages (D163). It has no answer while the check runs, and none at all where the
/// check never ends or could not begin. All of that counts as "not found".
#[derive(Debug, Clone, Default)]
pub struct SyncCheck(Arc<OnceLock<bool>>);

impl SyncCheck {
    /// Runs `check` on a thread of its own, and waits for nothing: a dead network drive can hold up the check, but never
    /// the start, a page or the end of Meep.
    pub(crate) fn beside_the_start(check: impl FnOnce() -> bool + Send + 'static) -> Self {
        let this = Self::default();
        let answer = Arc::clone(&this.0);
        // Without a thread there is no answer, and Meep starts all the same.
        let _ = thread::Builder::new()
            .name(String::from("meep-sync-check"))
            .spawn(move || answer.set(check()));
        this
    }

    /// Whether the store was found in a sync folder so far.
    pub(crate) fn has_found(&self) -> bool {
        self.0.get().is_some_and(|found| *found)
    }
}

/// A check that has its answer. Only under the test-only feature `testing`, which no release build can have (FOUND-07;
/// `lib.rs`).
#[cfg(feature = "testing")]
pub mod testing {
    use super::{Arc, OnceLock, SyncCheck};

    pub fn answered(found: bool) -> SyncCheck {
        SyncCheck(Arc::new(OnceLock::from(found)))
    }
}

/// Whether `store` lies in a folder that a known sync service copies. `false` can also mean
/// "cannot tell".
pub fn in_sync_folder(store: &Path) -> bool {
    on_this_system(Platform::current(), store, |name| std::env::var_os(name))
}

/// The real files and paths of this computer, with the variables given: the thin part, kept apart
/// so a test can run it without this computer's own variables.
fn on_this_system(
    platform: Platform,
    store: &Path,
    var: impl Fn(&str) -> Option<OsString>,
) -> bool {
    in_sync_folder_for(platform, store, var, read_small_file, resolve_local)
}

/// The same for `platform`, reading variables through `var`, files through `read` (it may return
/// more than `INFO_LIMIT` bytes; the module then ignores them) and real paths through `resolve`.
pub fn in_sync_folder_for(
    platform: Platform,
    store: &Path,
    var: impl Fn(&str) -> Option<OsString>,
    read: impl Fn(&Path) -> Option<Vec<u8>>,
    resolve: impl Fn(&Path) -> Option<PathBuf>,
) -> bool {
    let Some(store) = resolve(store) else {
        return false;
    };
    roots(platform, &var, &read)
        .iter()
        .filter_map(|root| usable_root(root, &resolve))
        .any(|root| is_inside(&root, &store))
}

/// Every candidate root for `platform`, as written by the system or the service.
fn roots(
    platform: Platform,
    var: &impl Fn(&str) -> Option<OsString>,
    read: &impl Fn(&Path) -> Option<Vec<u8>>,
) -> Vec<PathBuf> {
    let mut roots = match platform {
        Platform::Windows => [onedrive_roots(var), icloud_roots(var)].concat(),
        Platform::MacOs => mac_roots(var),
        Platform::Other => Vec::new(),
    };
    for info in dropbox_info_files(platform, var) {
        roots.extend(dropbox_roots(&info, read));
    }
    roots
}

fn folder(var: &impl Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    var(name).map(PathBuf::from)
}

fn onedrive_roots(var: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(|name| folder(var, name))
        .collect()
}

fn icloud_roots(var: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    folder(var, "USERPROFILE").map_or_else(Vec::new, |user| {
        vec![user.join("iCloudDrive"), user.join("iCloud Drive")]
    })
}

fn mac_roots(var: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    folder(var, "HOME").map_or_else(Vec::new, |home| {
        let library = home.join("Library");
        vec![
            library.join("CloudStorage"),
            library.join("Mobile Documents"),
        ]
    })
}

/// Where Dropbox's own `info.json` may be.
fn dropbox_info_files(platform: Platform, var: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let under = |name: &str, parts: &[&str]| {
        folder(var, name).map(|base| parts.iter().fold(base, |path, part| path.join(part)))
    };
    match platform {
        Platform::Windows => ["APPDATA", "LOCALAPPDATA"]
            .iter()
            .filter_map(|name| under(name, &["Dropbox", "info.json"]))
            .collect(),
        Platform::MacOs | Platform::Other => under("HOME", &[".dropbox", "info.json"])
            .into_iter()
            .collect(),
    }
}

/// The `path` of every account in one `info.json`. A file that is missing, too large, not JSON or
/// not shaped as expected gives none.
fn dropbox_roots(info: &Path, read: &impl Fn(&Path) -> Option<Vec<u8>>) -> Vec<PathBuf> {
    let Some(bytes) = read(info).filter(|bytes| bytes.len() <= INFO_LIMIT) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Object(accounts)) = serde_json::from_slice(&bytes) else {
        return Vec::new();
    };
    accounts
        .values()
        .take(MAX_ACCOUNTS)
        .filter_map(|account| account.get("path")?.as_str())
        .map(PathBuf::from)
        .collect()
}

/// A root counts only if it is an absolute path, exists now, and is not the top of a drive.
fn usable_root(root: &Path, resolve: &impl Fn(&Path) -> Option<PathBuf>) -> Option<PathBuf> {
    if !root.is_absolute() {
        return None;
    }
    resolve(root).filter(|real| real.parent().is_some())
}

/// Part by part, never as text: `OneDrive-old` is not inside `OneDrive`.
fn is_inside(root: &Path, store: &Path) -> bool {
    store.starts_with(root)
}

/// A local, plain file: not on a network path, not below a link that leads to one, and neither a
/// link, a folder nor a pipe (opening a pipe blocks for ever). Checked before it is opened, so a
/// pipe swapped in between the check and the open can still block; the handle is checked again.
fn is_plain_local_file(path: &Path) -> bool {
    stays_local(path, &|p| std::fs::read_link(p).ok())
        && std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// Reads at most one byte more than `INFO_LIMIT`, so a larger file is seen as too large.
fn read_small_file(path: &Path) -> Option<Vec<u8>> {
    if !is_plain_local_file(path) {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(INFO_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// The real path of a folder on a local drive. A network path (`\\server\share`), and a link that
/// leads to one, is skipped before it is touched, so a dead server cannot hold up the check. A mapped
/// letter to a server still could, and a Unix network mount counts as local: then the warning is missing (DL25).
fn resolve_local(path: &Path) -> Option<PathBuf> {
    resolve_local_with(path, &|p| std::fs::read_link(p).ok(), |p| {
        std::fs::canonicalize(p)
    })
}

fn resolve_local_with(
    path: &Path,
    link_target: &impl Fn(&Path) -> Option<PathBuf>,
    canonicalize: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Option<PathBuf> {
    if !stays_local(path, link_target) {
        return None;
    }
    canonicalize(path).ok().filter(|real| is_local(real))
}

/// `path` is local, and so is the target of every link on the way. `read_link` on a path follows
/// the links above it, so the parts are asked from the root down, and the first link that leads to
/// a network place ends the check: nothing below it is asked. Only one hop of each link is read,
/// because the standard library cannot follow a chain without touching it; `canonicalize`'s answer
/// is checked again. A Unix network mount looks like a local folder and counts as local (DL25).
fn stays_local(path: &Path, link_target: &impl Fn(&Path) -> Option<PathBuf>) -> bool {
    let mut parts: Vec<&Path> = path.ancestors().collect();
    parts.reverse();
    is_local(path)
        && parts
            .into_iter()
            .all(|part| link_target(part).is_none_or(|target| is_local(&target)))
}

fn is_local(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_over_the_limit_is_read_one_byte_past_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("info.json");
        std::fs::write(&file, vec![b' '; INFO_LIMIT * 2]).unwrap();
        assert_eq!(
            read_small_file(&file).map(|b| b.len()),
            Some(INFO_LIMIT + 1)
        );
        assert_eq!(read_small_file(&dir.path().join("none")), None);
    }

    #[cfg(windows)]
    fn made_up_unc() -> PathBuf {
        PathBuf::from(r"\\made-up-server\share\folder")
    }

    #[test]
    fn only_a_plain_file_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("info.json");
        std::fs::write(&file, b"{}").unwrap();
        assert!(is_plain_local_file(&file));
        assert!(!is_plain_local_file(dir.path()), "a folder");
        assert!(!is_plain_local_file(&dir.path().join("none")), "missing");
        assert_eq!(read_small_file(dir.path()), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_network_file_is_not_opened() {
        assert!(!is_plain_local_file(&made_up_unc().join("info.json")));
        assert_eq!(read_small_file(&made_up_unc().join("info.json")), None);
    }

    /// A named pipe would block the start for ever; it is never opened.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_pipe_named_info_json_is_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let pipe = dir.path().join("info.json");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.is_ok_and(|s| s.success()));
        assert!(!is_plain_local_file(&pipe));
        assert_eq!(read_small_file(&pipe), None);
    }

    /// A link to a plain file is not followed either.
    #[cfg(unix)]
    #[test]
    fn a_link_named_info_json_is_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.json");
        std::fs::write(&real, b"{}").unwrap();
        let link = dir.path().join("info.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(!is_plain_local_file(&link));
    }

    #[cfg(windows)]
    #[test]
    fn a_link_into_a_network_folder_is_seen_before_it_is_followed() {
        let link_to_server = |p: &Path| (p == Path::new(r"C:\made-up\link")).then(made_up_unc);
        assert!(!stays_local(
            Path::new(r"C:\made-up\link\below"),
            &link_to_server
        ));
        assert!(stays_local(
            Path::new(r"C:\made-up\other\below"),
            &link_to_server
        ));
        let canonicalize = |_: &Path| -> std::io::Result<PathBuf> { panic!("followed") };
        assert_eq!(
            resolve_local_with(
                Path::new(r"C:\made-up\link\below"),
                &link_to_server,
                canonicalize
            ),
            None
        );
    }

    /// `read_link` on a path follows the links above it, so the links are asked about from the root
    /// down, and nothing below a link that leads to a server is ever asked.
    #[test]
    fn links_are_read_from_the_root_down() {
        let leaf = std::env::temp_dir().join("made-up").join("a").join("b");
        let asked = std::cell::RefCell::new(Vec::new());
        let none = |p: &Path| {
            asked.borrow_mut().push(p.to_path_buf());
            None
        };
        assert!(stays_local(&leaf, &none));
        let mut expected: Vec<PathBuf> = leaf.ancestors().map(Path::to_path_buf).collect();
        expected.reverse();
        assert_eq!(asked.into_inner(), expected);
    }

    #[cfg(windows)]
    #[test]
    fn nothing_below_a_link_to_a_server_is_asked() {
        let asked = std::cell::RefCell::new(Vec::new());
        let reader = |p: &Path| {
            asked.borrow_mut().push(p.to_path_buf());
            (p == Path::new(r"C:\made-up\link")).then(made_up_unc)
        };
        assert!(!stays_local(
            Path::new(r"C:\made-up\link\below\leaf"),
            &reader
        ));
        let expected = [r"C:\", r"C:\made-up", r"C:\made-up\link"].map(PathBuf::from);
        assert_eq!(asked.into_inner(), expected);
    }

    /// The answer of `canonicalize` is checked too: a mapped letter or a link may lead to a server.
    #[cfg(windows)]
    #[test]
    fn a_resolved_network_path_is_dropped() {
        let none = |_: &Path| None;
        let to_server = |_: &Path| Ok(made_up_unc());
        assert_eq!(
            resolve_local_with(Path::new(r"C:\made-up"), &none, to_server),
            None
        );
        let local = |p: &Path| Ok(p.to_path_buf());
        assert!(resolve_local_with(Path::new(r"C:\made-up"), &none, local).is_some());
    }

    /// The real reader and resolver, with a real file in a temporary folder and made-up variables:
    /// the answer through the thin part, not only through the injected one.
    #[test]
    fn the_real_reader_and_resolver_find_a_dropbox_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, dropbox) = (tmp.path().join("home"), tmp.path().join("dropbox"));
        let store = dropbox.join("Meep").join("store");
        std::fs::create_dir_all(&store).unwrap();
        let (name, info_dir) = if cfg!(windows) {
            ("APPDATA", home.join("Dropbox"))
        } else {
            ("HOME", home.join(".dropbox"))
        };
        std::fs::create_dir_all(&info_dir).unwrap();
        let json = serde_json::json!({"personal": {"path": dropbox}}).to_string();
        std::fs::write(info_dir.join("info.json"), json).unwrap();
        let var = |n: &str| (n == name).then(|| home.clone().into_os_string());
        assert!(on_this_system(Platform::current(), &store, var));
        assert!(!on_this_system(Platform::current(), tmp.path(), var));
    }

    #[cfg(windows)]
    #[test]
    fn a_network_path_is_not_resolved() {
        assert!(!is_local(Path::new(r"\\server\share\folder")));
        assert!(!is_local(Path::new(r"\\?\UNC\server\share\folder")));
        assert!(is_local(Path::new(r"C:\folder")));
        assert!(is_local(Path::new(r"\\?\C:\folder")));
        assert_eq!(resolve_local(Path::new(r"\\server\share\folder")), None);
    }
}
