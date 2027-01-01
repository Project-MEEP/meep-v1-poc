# Backup fragments

Each feature contributes one fragment and its own section of READ-ME-FIRST.txt through the `BackupFragment` trait (FOUND-06, PLAN-21). The shared UI part `interface` (spec 010) is the first real one: `interface.txt`. Names (spec 001) adds its own. See specs/002-foundation/contracts/backup-archive-format.md.

A feature's section of the read-me is one file here, `<fragment_id>.txt`: ASCII, LF line endings, the text `BackupFragment::readme_section` returns, and one newline at the end. `gen_format_docs` puts the sections, in fragment-ID order, into `docs/format/owner-backup-format.md`, and `crates/meep-backup/tests/format_docs.rs` fails when that page, the template or a fragment file differs from its source. This file is not a fragment.
