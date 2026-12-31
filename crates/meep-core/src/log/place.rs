//! Where in Meep's own code a panic started (ERR-01 item 1; the owner, 2026-12-30). The only member
//! of an entry that names code, and never a path of the computer.

/// What stands for a place outside Meep's own code.
const DEPENDENCY: &str = "<dep>";
/// Longer than any file name of the repository.
const MOST_PATH: usize = 200;

/// A file of the repository and a line, such as `crates/meep-core/src/clock.rs:40`, or `<dep>`.
///
/// A panic inside a dependency or the standard library has a path under the cargo registry or the
/// toolchain, which holds the operating-system user name, so it is `<dep>` with no path or line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place(String);

impl Place {
    /// The place of a panic's file and line, which may be missing. The compiler gives a file of this
    /// workspace a relative path, with the separators of the system it ran on.
    pub fn of(location: Option<(&str, u32)>) -> Place {
        location
            .and_then(|(file, line)| Place::find(&format!("{}:{line}", file.replace('\\', "/"))))
            .unwrap_or_else(|| Place(DEPENDENCY.to_owned()))
    }

    /// The place with exactly this text. `None` for text that `of` never makes, so that a line of
    /// the plain boot log can bring nothing else into the Diagnostic log.
    pub fn find(text: &str) -> Option<Place> {
        let is_place = text == DEPENDENCY
            || text
                .rsplit_once(':')
                .is_some_and(|(file, line)| is_repository_file(file) && is_line(line));
        is_place.then(|| Place(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A relative path that starts with a `crates/` or `tests/` folder and has only the characters that
/// the repository's own names have. Anything else (an absolute path, a registry path, a toolchain
/// path) has an unknown prefix that may hold the user name, and a folder named `crates` or `tests`
/// further on proves nothing.
fn is_repository_file(path: &str) -> bool {
    path.len() <= MOST_PATH
        && (path.starts_with("crates/") || path.starts_with("tests/"))
        && path.ends_with(".rs")
        && !path.contains("..")
        && !path.contains("//")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b))
}

/// A number has more than one spelling; only the one written here is accepted.
fn is_line(text: &str) -> bool {
    text.parse::<u32>()
        .is_ok_and(|line| line.to_string() == text)
}
