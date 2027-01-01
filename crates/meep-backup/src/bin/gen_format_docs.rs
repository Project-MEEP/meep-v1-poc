//! Writes `docs/format/owner-backup-format.md` from the sources of the read-me (spec 002 T107; FR-040,
//! PLAN-22). Run it after editing `templates/`, `docs/format/READ-ME-FIRST.txt` or a file under
//! `docs/format/fragments/`: `cargo run -p meep-backup --bin gen_format_docs`. The page is never edited by hand.
//!
//! This is a development tool, run by hand. It holds no feature and no test-only code, and nothing in the
//! repository packages it. It is not declared in Cargo.toml, as `crash_child` is, because no cargo feature
//! fits: `failpoints` is test-only, and a release build that compiles this tool adds nothing to Meep itself.

#![forbid(unsafe_code)]

use meep_backup::format_docs::owner_backup_format;
use std::path::Path;

/// `docs/format/` is found from this crate's folder. An error is the program's exit code and its text on standard error, both by the standard library.
fn main() -> std::io::Result<()> {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/format");
    let page = owner_backup_format(&docs.join("fragments"))?;
    std::fs::write(docs.join("owner-backup-format.md"), page)
}
