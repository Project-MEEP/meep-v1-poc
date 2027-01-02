//! Where the store lives (spec 002; owner decision D32, FR-004). The platform's own data folder,
//! then `Meep/store`. No Meep variable moves it.

use meep_web::store_dir::{Platform, launch_folder_beside, store_dir_for};
use std::ffi::OsString;
use std::path::PathBuf;

/// An absolute folder on whichever computer runs the test.
fn base(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

/// A variable lookup that knows only `vars`.
fn only(vars: Vec<(&'static str, PathBuf)>) -> impl Fn(&str) -> Option<OsString> {
    move |name| {
        vars.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, p)| p.clone().into_os_string())
    }
}

#[test]
fn windows_uses_local_app_data() {
    let local = base("local");
    let found = store_dir_for(
        Platform::Windows,
        only(vec![("LOCALAPPDATA", local.clone())]),
    );
    assert_eq!(found, Some(local.join("Meep").join("store")));
}

#[test]
fn macos_uses_application_support() {
    let home = base("home");
    let found = store_dir_for(Platform::MacOs, only(vec![("HOME", home.clone())]));
    assert_eq!(
        found,
        Some(
            home.join("Library")
                .join("Application Support")
                .join("Meep")
                .join("store")
        )
    );
}

#[test]
fn linux_uses_xdg_data_home_then_local_share() {
    let data = base("data");
    let home = base("home");
    let both = only(vec![
        ("XDG_DATA_HOME", data.clone()),
        ("HOME", home.clone()),
    ]);
    assert_eq!(
        store_dir_for(Platform::Other, both),
        Some(data.join("Meep").join("store"))
    );
    let home_only = only(vec![("HOME", home.clone())]);
    assert_eq!(
        store_dir_for(Platform::Other, home_only),
        Some(home.join(".local").join("share").join("Meep").join("store"))
    );
}

/// A missing, empty or relative folder gives no store folder rather than one under the working
/// folder.
#[test]
fn no_usable_folder_gives_none() {
    let relative = PathBuf::from("relative");
    for platform in [Platform::Windows, Platform::MacOs, Platform::Other] {
        assert_eq!(store_dir_for(platform, only(vec![])), None);
        let bad = only(vec![
            ("LOCALAPPDATA", relative.clone()),
            ("HOME", relative.clone()),
            ("XDG_DATA_HOME", PathBuf::new()),
        ]);
        assert_eq!(store_dir_for(platform, bad), None, "{platform:?}");
    }
}

/// No variable of Meep's own changes the folder (D32, FR-004).
#[test]
fn no_meep_variable_is_read() {
    let local = base("local");
    let asked = std::cell::RefCell::new(Vec::new());
    let lookup = |name: &str| {
        asked.borrow_mut().push(name.to_string());
        (name == "LOCALAPPDATA").then(|| local.clone().into_os_string())
    };
    for platform in [Platform::Windows, Platform::MacOs, Platform::Other] {
        let _ = store_dir_for(platform, lookup);
    }
    let asked = asked.into_inner();
    assert!(!asked.is_empty());
    assert!(
        asked
            .iter()
            .all(|n| ["LOCALAPPDATA", "HOME", "XDG_DATA_HOME"].contains(&n.as_str())),
        "{asked:?}"
    );
}

/// T139: the launch files have a folder of their own beside the store, and never lie in it.
#[test]
fn the_launch_folder_is_beside_the_store() {
    let meep = base("local").join("Meep");
    let launch_folder = launch_folder_beside(&meep.join("store"));
    assert_eq!(launch_folder, meep.join("launch"));
}
