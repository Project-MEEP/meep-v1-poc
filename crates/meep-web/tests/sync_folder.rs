//! Is the store folder inside a folder that a known sync service copies? (#182, DL25, D163; design in
//! `design-sync-folder.md`.) Every folder here is made up, in a temporary folder; no test reads this
//! computer's own folders or variables.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_web::store_dir::Platform;
use meep_web::sync_folder::in_sync_folder_for;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The 64 KiB limit of one `info.json` (design, "When in doubt, no warning").
const LIMIT: usize = 64 * 1024;

/// Made-up folders and files: `files` are the contents `read` returns, `gone` the folders that do
/// not exist (`resolve` fails for exactly these), `cwd` the folder a relative path is taken from.
#[derive(Default)]
struct World {
    vars: BTreeMap<&'static str, OsString>,
    files: BTreeMap<PathBuf, Vec<u8>>,
    gone: Vec<PathBuf>,
    cwd: PathBuf,
}

impl World {
    fn var(mut self, name: &'static str, value: impl Into<OsString>) -> Self {
        self.vars.insert(name, value.into());
        self
    }

    fn file(mut self, path: PathBuf, bytes: impl Into<Vec<u8>>) -> Self {
        self.files.insert(path, bytes.into());
        self
    }

    fn gone(mut self, path: PathBuf) -> Self {
        self.gone.push(path);
        self
    }

    fn cwd(mut self, path: PathBuf) -> Self {
        self.cwd = path;
        self
    }

    /// The answer for `store`, with a `resolve` that only makes a path absolute, as the real one does,
    /// and fails for the gone folders.
    fn check(&self, platform: Platform, store: &Path) -> bool {
        in_sync_folder_for(
            platform,
            store,
            |name| self.vars.get(name).cloned(),
            |path| self.files.get(path).cloned(),
            |path| {
                let real = self.cwd.join(path);
                (!self.gone.contains(&real)).then_some(real)
            },
        )
    }
}

/// A made-up base folder; nothing is created in it unless a test does so.
fn base() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn store_in(folder: &Path) -> PathBuf {
    folder.join("Meep").join("store")
}

/// `info.json` text with one account per `(name, path)`; a backslash is escaped as in the real file.
fn info_json(accounts: &[(&str, &Path)]) -> String {
    let one = |(name, path): &(&str, &Path)| {
        let escaped = path.to_str().unwrap().replace('\\', "\\\\");
        format!(r#""{name}": {{"path": "{escaped}", "host": 1}}"#)
    };
    let all: Vec<String> = accounts.iter().map(one).collect();
    format!("{{{}}}", all.join(", "))
}

fn windows_info(root: &Path) -> PathBuf {
    root.join("Dropbox").join("info.json")
}

// ---- 1: the three OneDrive variables, one test each ----

fn onedrive_variable_warns(name: &'static str) {
    let tmp = base();
    let (here, elsewhere) = (tmp.path().join("here"), tmp.path().join("elsewhere"));
    let mut world = World::default();
    for other in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        world = world.var(other, elsewhere.join(other));
    }
    let world = world.var(name, here.clone());
    assert!(world.check(Platform::Windows, &store_in(&here)), "{name}");
    assert!(
        world.check(Platform::Windows, &here),
        "the root itself, {name}"
    );
}

#[test]
fn a_store_below_onedrive_warns() {
    onedrive_variable_warns("OneDrive");
}

#[test]
fn a_store_below_onedrive_consumer_warns() {
    onedrive_variable_warns("OneDriveConsumer");
}

#[test]
fn a_store_below_onedrive_commercial_warns() {
    onedrive_variable_warns("OneDriveCommercial");
}

// ---- 2: Dropbox's info.json, every account ----

#[test]
fn a_store_in_the_second_dropbox_account_warns() {
    let tmp = base();
    let app = tmp.path().join("app");
    let (personal, business) = (tmp.path().join("personal"), tmp.path().join("business"));
    let json = info_json(&[("personal", &personal), ("business", &business)]);
    let world = World::default()
        .var("APPDATA", app.clone())
        .file(windows_info(&app), json);
    assert!(world.check(Platform::Windows, &store_in(&business)));
    assert!(world.check(Platform::Windows, &store_in(&personal)));
    assert!(!world.check(Platform::Windows, &store_in(&tmp.path().join("other"))));
}

// ---- 3: info.json in either of its two places ----

#[test]
fn info_json_under_local_app_data_alone_is_read() {
    let tmp = base();
    let (app, local, dropbox) = (
        tmp.path().join("app"),
        tmp.path().join("local"),
        tmp.path().join("dropbox"),
    );
    let json = info_json(&[("personal", &dropbox)]);
    let world = World::default()
        .var("APPDATA", app)
        .var("LOCALAPPDATA", local.clone())
        .file(windows_info(&local), json);
    assert!(world.check(Platform::Windows, &store_in(&dropbox)));
}

#[test]
fn info_json_under_app_data_alone_is_read() {
    let tmp = base();
    let (app, local, dropbox) = (
        tmp.path().join("app"),
        tmp.path().join("local"),
        tmp.path().join("dropbox"),
    );
    let json = info_json(&[("personal", &dropbox)]);
    let world = World::default()
        .var("APPDATA", app.clone())
        .var("LOCALAPPDATA", local)
        .file(windows_info(&app), json);
    assert!(world.check(Platform::Windows, &store_in(&dropbox)));
}

#[test]
fn on_linux_and_mac_info_json_is_under_home_dot_dropbox() {
    let tmp = base();
    let (home, dropbox) = (tmp.path().join("home"), tmp.path().join("dropbox"));
    let json = info_json(&[("personal", &dropbox)]);
    let world = World::default()
        .var("HOME", home.clone())
        .file(home.join(".dropbox").join("info.json"), json);
    assert!(world.check(Platform::Other, &store_in(&dropbox)));
    assert!(world.check(Platform::MacOs, &store_in(&dropbox)));
    // Windows does not look under HOME.
    assert!(!world.check(Platform::Windows, &store_in(&dropbox)));
}

// ---- 4: iCloud and the Mac folders ----

#[test]
fn icloud_drive_warns_under_both_names() {
    let tmp = base();
    let user = tmp.path().join("user");
    let world = World::default().var("USERPROFILE", user.clone());
    for name in ["iCloudDrive", "iCloud Drive"] {
        assert!(
            world.check(Platform::Windows, &store_in(&user.join(name))),
            "{name}"
        );
    }
}

#[test]
fn any_service_in_the_mac_cloud_storage_folder_warns() {
    let tmp = base();
    let home = tmp.path().join("home");
    let world = World::default().var("HOME", home.clone());
    let library = home.join("Library");
    for folder in [
        library.join("CloudStorage").join("MadeUpService-account"),
        library.join("Mobile Documents").join("com~made~up"),
    ] {
        assert!(
            world.check(Platform::MacOs, &store_in(&folder)),
            "{folder:?}"
        );
    }
}

// ---- 5: compared part by part, never as text ----

#[test]
fn a_neighbour_folder_and_a_folder_that_is_no_root_do_not_warn() {
    let tmp = base();
    let user = tmp.path().join("user");
    let one_drive = user.join("OneDrive");
    let world = World::default().var("OneDrive", one_drive.clone());
    assert!(!world.check(Platform::Windows, &store_in(&user.join("OneDrive-old"))));
    assert!(!world.check(Platform::Windows, &store_in(&user.join("OneDrive2"))));
    // The same name, but no variable names it: no guessing by folder name.
    let nothing = World::default().var("USERPROFILE", user.clone());
    assert!(!nothing.check(Platform::Windows, &store_in(&one_drive)));
    let mac = World::default().var("HOME", user.clone());
    let library = user.join("Library");
    assert!(!mac.check(
        Platform::MacOs,
        &store_in(&library.join("CloudStorage-old"))
    ));
    assert!(!mac.check(Platform::MacOs, &store_in(&library.join("Dropbox"))));
}

// ---- 6 (Windows only): resolved before compared ----

#[cfg(windows)]
#[test]
fn windows_case_and_verbatim_prefix_do_not_hide_a_root() {
    let tmp = base();
    let root = tmp.path().join("OneDrive");
    let store = store_in(&root);
    std::fs::create_dir_all(&store).unwrap();
    let resolve = |p: &Path| std::fs::canonicalize(p).ok();
    let spellings = [
        root.to_str().unwrap().to_uppercase(),
        root.to_str().unwrap().to_lowercase(),
        format!(r"\\?\{}", root.display()),
    ];
    for spelling in spellings {
        let found = in_sync_folder_for(
            Platform::Windows,
            &store,
            |name| (name == "OneDrive").then(|| OsString::from(&spelling)),
            |_| None,
            resolve,
        );
        assert!(found, "{spelling}");
    }
}

// ---- 7 (Linux only): links on either side ----

#[cfg(target_os = "linux")]
#[test]
fn linux_links_on_the_way_and_at_the_root_are_followed() {
    use std::os::unix::fs::symlink;
    let tmp = base();
    let home = tmp.path().join("home");
    let dropbox = tmp.path().join("dropbox");
    std::fs::create_dir_all(dropbox.join("data").join("Meep").join("store")).unwrap();
    std::fs::create_dir_all(home.join(".dropbox")).unwrap();
    let json = info_json(&[("personal", &dropbox)]);
    std::fs::write(home.join(".dropbox").join("info.json"), json).unwrap();
    // A link on the way to the store leads into Dropbox.
    let data = tmp.path().join("data");
    symlink(dropbox.join("data"), &data).unwrap();
    let ask = |dropbox_folder: &Path, store: &Path| {
        let json = info_json(&[("personal", dropbox_folder)]);
        std::fs::write(home.join(".dropbox").join("info.json"), json).unwrap();
        in_sync_folder_for(
            Platform::Other,
            store,
            |name| (name == "HOME").then(|| home.clone().into_os_string()),
            |p| std::fs::read(p).ok(),
            |p| std::fs::canonicalize(p).ok(),
        )
    };
    assert!(ask(&dropbox, &store_in(&data)), "link on the way");
    // The root itself is a link.
    let link = tmp.path().join("dropbox-link");
    symlink(&dropbox, &link).unwrap();
    let real_store = store_in(&dropbox.join("data"));
    assert!(ask(&link, &real_store), "root is a link");
}

// ---- 8: a check on the root ----

#[test]
fn an_empty_relative_missing_or_top_of_drive_root_does_not_warn() {
    let tmp = base();
    let here = tmp.path().to_path_buf();
    let world = || World::default().cwd(here.clone());
    // A relative or empty value would be taken from the working folder, which holds the store.
    let relative = world().var("OneDrive", "OneDrive");
    assert!(!relative.check(Platform::Windows, &store_in(&here.join("OneDrive"))));
    let empty = world().var("OneDrive", "");
    assert!(!empty.check(Platform::Windows, &store_in(&here.join("user"))));
    // The top of a drive holds everything.
    let top = here.ancestors().last().unwrap().to_path_buf();
    let top_of_drive = world().var("OneDrive", top);
    assert!(!top_of_drive.check(Platform::Windows, &store_in(&here)));
    // A root that is gone cannot be resolved, so it is not used as it was written.
    let gone = here.join("gone");
    let missing = world().var("OneDrive", gone.clone()).gone(gone.clone());
    assert!(!missing.check(Platform::Windows, &store_in(&gone)));
    // The same root, present, does warn: the checks above are what made the difference.
    let present = world().var("OneDrive", gone.clone());
    assert!(present.check(Platform::Windows, &store_in(&gone)));
}

// ---- 9: a bad info.json is "no", never an error ----

#[test]
fn a_missing_broken_or_odd_info_json_does_not_warn_and_does_not_panic() {
    let tmp = base();
    let (home, dropbox) = (tmp.path().join("home"), tmp.path().join("dropbox"));
    let info = home.join(".dropbox").join("info.json");
    let store = store_in(&dropbox);
    let with = |bytes: Option<Vec<u8>>| {
        let world = World::default().var("HOME", home.clone());
        match bytes {
            Some(b) => world.file(info.clone(), b),
            None => world,
        }
    };
    let good = info_json(&[("personal", &dropbox)]);
    assert!(with(Some(good.clone().into_bytes())).check(Platform::Other, &store));
    let odd: [Option<Vec<u8>>; 11] = [
        None,
        Some(b"{ not json".to_vec()),
        Some(Vec::new()),
        Some(b"[]".to_vec()),
        Some(b"null".to_vec()),
        Some(br#"{"personal": {}}"#.to_vec()),
        Some(br#"{"personal": {"path": 5}}"#.to_vec()),
        Some(br#"{"personal": {"path": null}}"#.to_vec()),
        Some(br#"{"personal": {"path": ""}}"#.to_vec()),
        Some(br#"{"personal": 7}"#.to_vec()),
        Some(vec![0xff, 0xfe, 0x00]),
    ];
    for (n, bytes) in odd.into_iter().enumerate() {
        assert!(!with(bytes).check(Platform::Other, &store), "case {n}");
    }
    // Over 64 KiB: the same good file, padded with blanks, is not read.
    let mut big = good.into_bytes();
    big.resize(LIMIT + 1, b' ');
    assert!(!with(Some(big.clone())).check(Platform::Other, &store));
    big.truncate(LIMIT);
    assert!(
        with(Some(big)).check(Platform::Other, &store),
        "exactly 64 KiB is read"
    );
}

#[test]
fn only_the_first_sixteen_accounts_are_read() {
    let tmp = base();
    let home = tmp.path().join("home");
    let folders: Vec<PathBuf> = (1..=20).map(|n| tmp.path().join(format!("d{n}"))).collect();
    let accounts: Vec<(String, &Path)> = folders
        .iter()
        .enumerate()
        .map(|(n, f)| (format!("a{:02}", n + 1), f.as_path()))
        .collect();
    let refs: Vec<(&str, &Path)> = accounts.iter().map(|(n, f)| (n.as_str(), *f)).collect();
    let world = World::default()
        .var("HOME", home.clone())
        .file(home.join(".dropbox").join("info.json"), info_json(&refs));
    assert!(
        world.check(Platform::Other, &store_in(&folders[15])),
        "the 16th"
    );
    assert!(
        !world.check(Platform::Other, &store_in(&folders[16])),
        "the 17th"
    );
}

// ---- 10: Documents in OneDrive ----

#[test]
fn the_user_folder_is_not_a_root() {
    let tmp = base();
    let user = tmp.path().join("user");
    let local = user.join("AppData").join("Local");
    let world = World::default()
        .var("USERPROFILE", user.clone())
        .var("LOCALAPPDATA", local.clone())
        .var("OneDrive", user.join("OneDrive"));
    assert!(!world.check(Platform::Windows, &store_in(&local)));
}

// ---- 11: exactly the names and files asked for ----

fn asked(
    platform: Platform,
    folders: &[(&'static str, &Path)],
) -> (BTreeSet<String>, BTreeSet<PathBuf>) {
    let (names, files) = (RefCell::new(BTreeSet::new()), RefCell::new(BTreeSet::new()));
    let vars: BTreeMap<_, _> = folders
        .iter()
        .map(|(n, p)| (*n, p.as_os_str().to_owned()))
        .collect();
    let tmp = base();
    in_sync_folder_for(
        platform,
        &store_in(tmp.path()),
        |name| {
            names.borrow_mut().insert(name.to_string());
            vars.get(name).cloned()
        },
        |path| {
            files.borrow_mut().insert(path.to_path_buf());
            None
        },
        |path| Some(path.to_path_buf()),
    );
    (names.into_inner(), files.into_inner())
}

fn set<T: Ord>(items: impl IntoIterator<Item = T>) -> BTreeSet<T> {
    items.into_iter().collect()
}

#[test]
fn each_system_asks_for_a_fixed_list_of_variables_and_files() {
    let tmp = base();
    let (a, l, u, h) = (
        tmp.path().join("a"),
        tmp.path().join("l"),
        tmp.path().join("u"),
        tmp.path().join("h"),
    );
    let (names, files) = asked(
        Platform::Windows,
        &[
            ("APPDATA", &a),
            ("LOCALAPPDATA", &l),
            ("USERPROFILE", &u),
            ("HOME", &h),
        ],
    );
    let strings = |items: &[&str]| set(items.iter().map(|s| s.to_string()));
    assert_eq!(
        names,
        strings(&[
            "OneDrive",
            "OneDriveConsumer",
            "OneDriveCommercial",
            "APPDATA",
            "LOCALAPPDATA",
            "USERPROFILE"
        ])
    );
    assert_eq!(
        files,
        set([
            a.join("Dropbox").join("info.json"),
            l.join("Dropbox").join("info.json")
        ])
    );
    for platform in [Platform::MacOs, Platform::Other] {
        let (names, files) = asked(
            platform,
            &[
                ("APPDATA", &a),
                ("LOCALAPPDATA", &l),
                ("USERPROFILE", &u),
                ("HOME", &h),
            ],
        );
        assert_eq!(names, strings(&["HOME"]), "{platform:?}");
        assert_eq!(
            files,
            set([h.join(".dropbox").join("info.json")]),
            "{platform:?}"
        );
    }
}
