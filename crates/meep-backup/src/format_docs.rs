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

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::PAGE;
    use crate::layout;
    use crate::manifest::{Kind, manifest_schema, rescue_manifest_schema};
    use serde_json::Value;
    use std::collections::BTreeSet;

    /// The rows of the table under `## heading` in the page's text: the backtick text of the first column,
    /// and the rest of the row.
    fn table(heading: &str) -> Vec<(String, String)> {
        let (_, after) = PAGE.split_once(&format!("\n## {heading}\n")).unwrap();
        after
            .lines()
            .skip_while(|line| !line.starts_with('|'))
            .take_while(|line| line.starts_with('|'))
            .filter(|line| line.starts_with("| `"))
            .map(|line| {
                let (first, rest) = line[3..].split_once("` |").unwrap();
                (first.to_string(), rest.to_string())
            })
            .collect()
    }

    /// The names a schema lists under `key` (`properties` or `required`), also inside `allOf`.
    fn schema_names(schema: &Value, key: &str) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        let parts = std::iter::once(schema).chain(schema["allOf"].as_array().into_iter().flatten());
        for part in parts {
            match &part[key] {
                Value::Object(map) => names.extend(map.keys().cloned()),
                Value::Array(list) => {
                    names.extend(list.iter().filter_map(|v| v.as_str().map(str::to_string)));
                }
                _ => {}
            }
        }
        names
    }

    /// The page's layout table names the entries that the layout's constants and path functions give, in
    /// the same order.
    #[test]
    fn the_layout_table_names_the_entries_the_layout_gives() {
        let named: Vec<String> = table("Layout").into_iter().map(|(name, _)| name).collect();
        let given = [
            layout::README.to_string(),
            layout::MANIFEST.to_string(),
            layout::STORE_DATA_PATH.to_string(),
            layout::data_path("<fragment_id>"),
            layout::MANIFEST_SCHEMA.to_string(),
            layout::STORE_SCHEMA.to_string(),
            layout::schema_path("<fragment_id>"),
            layout::HISTORY.to_string(),
        ];
        assert_eq!(named, given);
    }

    /// The manifest table names exactly the members the manifest's schemas have. The one an owner
    /// backup's schema does not require is marked "Optional", and the one only a rescue backup's schema has
    /// is marked "Only in a rescue backup".
    #[test]
    fn the_manifest_table_names_the_members_the_schema_has() {
        let (owner, rescue) = (manifest_schema(), rescue_manifest_schema());
        let owner_members = schema_names(&owner, "properties");
        let all: BTreeSet<String> = &owner_members | &schema_names(&rescue, "properties");
        let rows = table("manifest.json");
        let named: BTreeSet<String> = rows.iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(rows.len(), named.len(), "a member is named twice");
        assert_eq!(named, all);
        let marked = |mark: &str| -> BTreeSet<String> {
            let of = |(name, text): &(String, String)| {
                text.trim_start_matches([' ', '|'])
                    .starts_with(mark)
                    .then(|| name.clone())
            };
            rows.iter().filter_map(of).collect()
        };
        let required = schema_names(&owner, "required");
        let optional: BTreeSet<String> = owner_members.difference(&required).cloned().collect();
        assert_eq!(marked("Optional."), optional);
        let only_rescue: BTreeSet<String> = all.difference(&owner_members).cloned().collect();
        assert_eq!(marked("Only in a rescue backup."), only_rescue);
    }

    /// The two `kind` values the page gives are those the code writes.
    #[test]
    fn the_kind_values_are_those_the_code_writes() {
        let written: BTreeSet<String> = [Kind::OwnerBackup, Kind::RescueBackup]
            .iter()
            .map(|kind| {
                serde_json::to_value(kind)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        let (_, text) = table("manifest.json")
            .into_iter()
            .find(|(name, _)| name == "kind")
            .unwrap();
        let quoted: BTreeSet<String> = text
            .split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect();
        assert_eq!(quoted, written);
    }
}
