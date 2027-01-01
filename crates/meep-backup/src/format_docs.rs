//! The published description of the owner backup's format (spec 002 T106, T107; FR-036, FR-040,
//! FOUND-05, PLAN-22). `docs/format/owner-backup-format.md` is made here, from the same sources as the
//! read-me inside a backup: the fixed text (`readme::TEMPLATE`) and one section for each file
//! `docs/format/fragments/<fragment_id>.txt`. The generator binary and the test call `owner_backup_format`,
//! so there is one copy of the logic and the published page cannot drift from the sources.

use crate::manifest::FORMAT_VERSION;
use crate::readme::TEMPLATE;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// The page's fixed text; `{{format_version}}` and `{{read_me}}` are filled by `owner_backup_format`.
const PAGE: &str = include_str!("../templates/owner-backup-format.md");

const FEATURE_SECTIONS: &str = "{{feature_sections}}";
const FORMAT_VERSION_MARK: &str = "{{format_version}}";
const READ_ME_MARK: &str = "{{read_me}}";

/// `docs/format/`, found from this crate's folder so the binary and the test read the same files.
pub fn docs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/format")
}

/// A published text as the sources mean it: Windows line endings read as LF.
pub fn normalize_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// A fragment's section from its file: line endings as LF and the file's one closing newline dropped, so
/// the text is what `BackupFragment::readme_section` returns.
pub fn section_of(file_text: &str) -> String {
    let text = normalize_line_endings(file_text);
    match text.strip_suffix('\n') {
        Some(section) => section.to_string(),
        None => text,
    }
}

/// `(fragment_id, section)` for each `<fragment_id>.txt` in `dir`, in fragment-ID order (the order a backup
/// puts them in). Any other file, such as the folder's README.md, is not a fragment.
pub fn fragment_sections(dir: &Path) -> io::Result<Vec<(String, String)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("txt") {
            continue;
        }
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("a fragment file name is not text"))?;
        found.push((id.to_string(), section_of(&fs::read_to_string(&path)?)));
    }
    found.sort();
    Ok(found)
}

/// The page over any fixed text, page text and sections, so a planted one can be tested. The sections go in
/// where the read-me says, a blank line apart, as `readme::render` puts them.
pub fn render_page(page: &str, template: &str, sections: &[String]) -> io::Result<String> {
    let read_me = fill_once(template, FEATURE_SECTIONS, &sections.join("\n\n"))?;
    let page = fill_once(page, FORMAT_VERSION_MARK, &FORMAT_VERSION.to_string())?;
    let page = fill_once(&page, READ_ME_MARK, read_me.trim_end_matches('\n'))?;
    Ok(page)
}

/// The text of `docs/format/owner-backup-format.md`, from the fragment files in `fragments_dir`.
pub fn owner_backup_format(fragments_dir: &Path) -> io::Result<String> {
    let sections: Vec<String> = fragment_sections(fragments_dir)?
        .into_iter()
        .map(|(_, section)| section)
        .collect();
    render_page(PAGE, TEMPLATE, &sections)
}

/// `text` with `mark` replaced by `value`; `mark` must occur exactly once.
fn fill_once(text: &str, mark: &str, value: &str) -> io::Result<String> {
    if text.matches(mark).count() != 1 {
        return Err(invalid(&format!("{mark} must occur exactly once")));
    }
    Ok(text.replacen(mark, value, 1))
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}
