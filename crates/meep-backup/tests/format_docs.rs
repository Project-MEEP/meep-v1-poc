//! The published description of the owner backup's format (spec 002 T106; FR-036, FR-040, SC-014,
//! PLAN-22). The fixed text in the code equals `docs/format/READ-ME-FIRST.txt`, each feature's section is
//! its file under `docs/format/fragments/`, and `docs/format/owner-backup-format.md` is what the
//! generator writes, by the same function the binary calls. Editing any side fails a test here. Published
//! files are read with Windows line endings taken as LF, as the repository's `.gitattributes` already
//! makes them LF in a check-out.

// ERR-01: tests may unwrap and expect.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_backup::format_docs::{
    fragment_sections, normalize_line_endings, owner_backup_format, render_page, section_of,
};
use meep_backup::readme::TEMPLATE;
use std::fs;

const REGENERATE: &str = "run: cargo run -p meep-backup --bin gen_format_docs";

/// `docs/format/`, as the generator finds it. Not in the library: a released program would hold the path of the
/// computer that built it.
fn docs_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/format")
}

fn published(name: &str) -> String {
    normalize_line_endings(&fs::read_to_string(docs_dir().join(name)).unwrap())
}

fn fragments_dir() -> std::path::PathBuf {
    docs_dir().join("fragments")
}

/// The fixed text the backup writer compiles in is the published READ-ME-FIRST.txt.
#[test]
fn the_fixed_text_equals_the_published_read_me() {
    assert_eq!(
        TEMPLATE,
        published("READ-ME-FIRST.txt"),
        "templates/READ-ME-FIRST.txt differs from docs/format/READ-ME-FIRST.txt"
    );
}

/// Each fragment file is plain text as a backup carries it, and its section is in the published page
/// once, in fragment-ID order.
///
/// The real fragments are compared with their files in `every_real_fragment_has_its_file_and_no_file_lacks_one`.
#[test]
fn each_fragment_file_is_in_the_published_page_in_order() {
    let page = published("owner-backup-format.md");
    let mut from = 0;
    for (id, section) in fragment_sections(&fragments_dir()).unwrap() {
        assert!(!section.is_empty(), "{id}.txt is empty");
        assert!(section.is_ascii(), "{id}.txt is not ASCII");
        assert!(!section.contains("{{"), "{id}.txt holds a placeholder");
        assert_eq!(
            page.matches(&section).count(),
            1,
            "the section of {id}.txt is not in owner-backup-format.md exactly once; {REGENERATE}"
        );
        let at = page[from..]
            .find(&section)
            .unwrap_or_else(|| panic!("{id}.txt is out of order in owner-backup-format.md"));
        from += at + section.len();
    }
}

/// The page is what the generator writes from the sources now.
#[test]
fn the_published_page_equals_the_generators_output() {
    let made = owner_backup_format(&fragments_dir()).unwrap();
    assert_eq!(
        published("owner-backup-format.md"),
        made,
        "docs/format/owner-backup-format.md differs from the generator's output; {REGENERATE}"
    );
}

/// The library, on planted fragments: README.md is no fragment, sections come in fragment-ID order a
/// blank line apart with Windows line endings read as LF, and any edit of a fragment file changes the page.
#[test]
fn a_planted_fragment_is_read_ordered_and_changes_the_page() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("README.md"), "not a fragment\n").unwrap();
    fs::write(dir.path().join("beta.txt"), "beta: two\r\nlines\r\n").unwrap();
    fs::write(dir.path().join("alpha.txt"), "alpha: one\n").unwrap();
    let found = fragment_sections(dir.path()).unwrap();
    assert_eq!(
        found,
        [
            ("alpha".to_string(), "alpha: one".to_string()),
            ("beta".to_string(), "beta: two\nlines".to_string())
        ]
    );
    let planted = owner_backup_format(dir.path()).unwrap();
    assert!(planted.contains("alpha: one\n\nbeta: two\nlines\n\n4. How to put this backup"));
    assert_ne!(planted, owner_backup_format(&fragments_dir()).unwrap());
    fs::write(dir.path().join("alpha.txt"), "alpha: changed\n").unwrap();
    assert_ne!(planted, owner_backup_format(dir.path()).unwrap());
    assert_eq!(section_of("x\n\n"), "x\n");
}

/// A template or a page without its placeholder exactly once is refused, never guessed.
#[test]
fn a_missing_or_doubled_placeholder_is_refused() {
    let page = "v {{format_version}}\n{{read_me}}\n";
    assert!(render_page(page, "a {{feature_sections}}\n", &[]).is_ok());
    let planted = [
        (page, "no placeholder\n"),
        (page, "{{feature_sections}} {{feature_sections}}\n"),
        ("{{read_me}}\n", "{{feature_sections}}\n"),
        ("{{format_version}}\n", "{{feature_sections}}\n"),
        (
            "{{format_version}} {{format_version}} {{read_me}}\n",
            "{{feature_sections}}\n",
        ),
    ];
    for (page, template) in planted {
        assert!(
            render_page(page, template, &[]).is_err(),
            "{page:?} {template:?}"
        );
    }
}

/// The real backup parts, each with its section, and the files under `docs/format/fragments/` are the same
/// set, and each file is what `readme_section()` returns (T106). A new part is added to this list.
#[test]
fn every_real_fragment_has_its_file_and_no_file_lacks_one() {
    use meep_core::fragment::BackupFragment;
    let real: Vec<(String, String)> = vec![(
        meep_core::ui::fragment::InterfaceFragment
            .fragment_id()
            .to_string(),
        meep_core::ui::fragment::InterfaceFragment.readme_section(),
    )];
    assert_eq!(fragment_sections(&fragments_dir()).unwrap(), real);
}
