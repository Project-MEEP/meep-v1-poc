//! Writes `docs/format/owner-backup-format.md` from the sources of the read-me (spec 002 T107; FR-040,
//! PLAN-22). Run it after editing `templates/`, `docs/format/READ-ME-FIRST.txt` or a file under
//! `docs/format/fragments/`: `cargo run -p meep-backup --bin gen_format_docs`. The page is never edited by hand.
//!
//! This is a development tool, run by hand. It holds no feature and no test-only code, and nothing in the
//! repository packages it. It is not declared in Cargo.toml, as `crash_child` is, because no cargo feature
//! fits: `failpoints` is test-only, and a release build that compiles this tool adds nothing to Meep itself.

use meep_backup::format_docs::{docs_dir, owner_backup_format};
use std::process::ExitCode;

fn main() -> ExitCode {
    let docs = docs_dir();
    let result = owner_backup_format(&docs.join("fragments"))
        .and_then(|page| std::fs::write(docs.join("owner-backup-format.md"), page));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gen_format_docs: {error}");
            ExitCode::FAILURE
        }
    }
}
