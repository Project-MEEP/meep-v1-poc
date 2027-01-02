//! The small page that shows a message when Meep is not there to serve one (SHELL S2 slice 10; owner,
//! 2026-12-27). It is a file that the browser opens from disk: one text, no script, no link, nothing
//! secret and nothing loaded.
//!
//! The file lies in the launch folder, and only when that folder passes the same check as for a launch
//! file, because another account that could change it could show a page in Meep's name. Its name is not
//! a launch file's, so no start takes it for the sign of a waiting Meep. There is one such file at most:
//! each message replaces the one before, and the last one stays.
//!
//! Two starts share that one name. When both have a message at the same moment, a browser can show the
//! other start's text, or find no file. Each text is on its own start's standard error in any case.

use crate::i18n::render;
use crate::launch_file::file_is_owner_only;
use crate::launch_folders;
use crate::launch_page::escaped;
use crate::opener::{OpenerError, open_file};
use meep_core::messages::OwnerMessage;
use meep_durable::{PrivateFolderError, create_owner_only, remove_if_present};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const PAGE: &str = include_str!("message_page.html");
const FILE_NAME: &str = "meep-message.html";

/// Why a message was not shown as a page. The text has gone to standard error before.
#[derive(Debug)]
pub enum NotShown {
    /// The folder was refused, or nothing on this system says that it is private (`NotJudged`).
    Folder(PrivateFolderError),
    File(io::Error),
    /// The file failed the permission check. Meep tries to remove it again.
    NotOwnerOnly,
    Browser(OpenerError),
}

/// Shows `message` as a page in the owner's browser.
///
/// # Errors
/// The page could not be written or opened. Nothing tries again.
pub(crate) fn show(folder: &Path, message: &OwnerMessage) -> Result<(), NotShown> {
    show_with(folder, message, open_file)
}

fn show_with(
    folder: &Path,
    message: &OwnerMessage,
    open: impl FnOnce(&Path) -> Result<(), OpenerError>,
) -> Result<(), NotShown> {
    let _guards = launch_folders::guard(folder).map_err(NotShown::Folder)?;
    let path = write_into(folder, message, file_is_owner_only)?;
    open(&path).map_err(NotShown::Browser)
}

/// Into a folder that has passed the check. `is_owner_only` checks permissions on the open file.
fn write_into(
    folder: &Path,
    message: &OwnerMessage,
    is_owner_only: impl FnOnce(&File) -> io::Result<bool>,
) -> Result<PathBuf, NotShown> {
    let path = folder.join(FILE_NAME);
    remove_if_present(&path).map_err(NotShown::File)?;
    let mut file = create_owner_only(&path).map_err(NotShown::File)?;
    let written = match is_owner_only(&file) {
        Ok(true) => file
            .write_all(page_for(message).as_bytes())
            .map_err(NotShown::File),
        Ok(false) => Err(NotShown::NotOwnerOnly),
        Err(error) => Err(NotShown::File(error)),
    };
    drop(file);
    if let Err(not_shown) = written {
        // A page that nobody can read, or half of one, helps nobody.
        let _ = remove_if_present(&path);
        return Err(not_shown);
    }
    Ok(path)
}

fn page_for(message: &OwnerMessage) -> String {
    // Every message ID has catalog text (tests/i18n.rs); the ID itself is the last resort.
    let text = render(message).unwrap_or_else(|| message.id.as_str().to_string());
    PAGE.replace("[[message]]", &escaped(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_file::is_launch_file_name;
    use meep_core::messages::MessageId;

    #[cfg(unix)]
    fn write(folder: &Path, message: &OwnerMessage) -> Result<PathBuf, NotShown> {
        show_with(folder, message, |_| Ok(()))?;
        Ok(folder.join(FILE_NAME))
    }

    fn refused(folder: &str) -> OwnerMessage {
        OwnerMessage {
            id: MessageId::StartFolderRefused,
            args: vec![
                ("folder", folder.to_string()),
                ("code", "E-MADE-UP".to_string()),
            ],
        }
    }

    /// The whole page, so that nothing else can come into it. A value cannot become markup.
    #[test]
    fn the_page_is_the_escaped_text_and_nothing_else() {
        let message = refused("/made-up/<b>\"x\"&'y'");
        let text = render(&message).unwrap();
        let shown = text.replace(
            "/made-up/<b>\"x\"&'y'",
            "/made-up/&lt;b&gt;&quot;x&quot;&amp;&#39;y&#39;",
        );
        assert_ne!(text, shown);
        assert_eq!(
            page_for(&message),
            format!(
                "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n\
                 <title>Meep</title>\n<p>{shown}</p>\n</html>\n"
            )
        );
    }

    /// SEC-05 item 2, T137: hostile text in a value cannot open an element, close the one it stands in or
    /// leave an attribute. Only the page's own markup is left: the same count of `<`, `"` and `'` as the
    /// file holds with no message in it.
    #[test]
    fn hostile_text_in_a_value_comes_out_escaped() {
        let hostile = "</p><script>alert(\"x\")</script><img src='y' onerror=\"z\">";
        let page = page_for(&refused(hostile));
        assert!(!page.contains("<script") && !page.contains("<img"));
        assert!(page.contains("&lt;/p&gt;&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"));
        assert!(page.contains("&lt;img src=&#39;y&#39; onerror=&quot;z&quot;&gt;"));
        for mark in ['<', '>', '"', '\''] {
            assert_eq!(
                page.matches(mark).count(),
                PAGE.matches(mark).count(),
                "{mark}"
            );
        }
    }

    /// T137: a right-to-left override in a value does not reach the page, and the value stands between the isolation
    /// marks.
    #[test]
    fn a_right_to_left_override_does_not_reach_the_page() {
        let page = page_for(&refused("a\u{202e}b"));
        assert!(page.contains("\u{2068}ab\u{2069}"));
        assert!(!page.contains('\u{202e}'));
    }

    #[test]
    fn the_file_is_not_taken_for_a_launch_file() {
        assert!(!is_launch_file_name(FILE_NAME));
    }

    /// On Linux the folder can be judged: a second message replaces the first, and only its owner can
    /// read it.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_message_replaces_the_one_before() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("launch");
        write(&folder, &refused("first")).unwrap();
        let path = write(&folder, &refused("second")).unwrap();
        let page = std::fs::read_to_string(&path).unwrap();
        assert!(page.contains("second") && !page.contains("first"));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    /// A file with another mode, or one whose mode cannot be read, is not shown and does not stay.
    #[test]
    fn a_page_that_is_not_owner_only_is_removed_again() {
        let folder = tempfile::tempdir().unwrap();
        let message = refused("x");
        let good = write_into(folder.path(), &message, |_| Ok(true)).unwrap();
        assert_eq!(std::fs::read_to_string(good).unwrap(), page_for(&message));
        let wrong = write_into(folder.path(), &message, |_| Ok(false));
        assert!(matches!(wrong, Err(NotShown::NotOwnerOnly)));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
        let unknown = write_into(folder.path(), &message, |_| {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        });
        assert!(matches!(unknown, Err(NotShown::File(_))));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    /// The same with a real umask that takes the owner's right to read (0777) or to write (0200). The umask
    /// belongs to the whole process, so a child runs this same test under it, in a folder made before.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_page_under_a_umask_that_shuts_its_owner_out_is_removed_again() {
        const NAME: &str =
            "message_page::tests::a_page_under_a_umask_that_shuts_its_owner_out_is_removed_again";
        const FOLDER: &str = "MEEP_TEST_UMASK_MESSAGE_FOLDER";
        if let Some(folder) = std::env::var_os(FOLDER) {
            let not_shown = write(Path::new(&folder), &refused("x"));
            assert!(matches!(not_shown, Err(NotShown::NotOwnerOnly)));
            assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
            return;
        }
        for umask in ["0777", "0200"] {
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().join("launch");
            let _judged = meep_durable::private_folder(&folder).unwrap();
            let child = std::process::Command::new("sh")
                .args(["-c", &format!("umask {umask}; exec \"$0\" \"$@\"")])
                .arg(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env(FOLDER, &folder)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success(), "umask {umask}: {said}");
            assert!(said.contains("1 passed"), "the child ran no test: {said}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn both_folders_stay_in_place_until_the_message_is_opened() {
        use std::fs;
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("Meep");
        let folder = parent.join("launch");
        let moved = root.path().join("moved");
        for text in ["first", "second"] {
            let message = refused(text);
            show_with(&folder, &message, |path| {
                assert_eq!(fs::read_to_string(path).unwrap(), page_for(&message));
                assert!(fs::rename(&folder, parent.join("renamed")).is_err());
                assert!(fs::rename(&parent, &moved).is_err());
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::rename(&folder, parent.join("renamed")).unwrap();
        fs::rename(&parent, moved).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_refused_folder_leaves_the_previous_message_and_never_opens_it() {
        use std::fs;
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("launch");
        fs::create_dir(&folder).unwrap();
        let previous = folder.join(FILE_NAME);
        fs::write(&previous, b"old").unwrap();
        let path = folder.join("..").join("launch");
        let result = show_with(&path, &refused("x"), |_| panic!("opened a refused page"));
        assert!(matches!(result, Err(NotShown::Folder(_))));
        assert_eq!(fs::read(previous).unwrap(), b"old");
    }

    /// Where the folder is not judged, no page is written: the text is on standard error only.
    #[cfg(target_os = "macos")]
    #[test]
    fn no_page_is_written_into_a_folder_that_is_not_judged() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("launch");
        let not_shown = write(&folder, &refused("x")).unwrap_err();
        assert!(matches!(
            not_shown,
            NotShown::Folder(PrivateFolderError::NotJudged)
        ));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    }
}
