# PLAN-08: Interface text

- **ID:** PLAN-08
- **Status:** Confirmed (owner, 2026-11-30, owner decision D31-A)
- **Date:** 2026-11-19
- **Owner:** Owner (proposed in the plan for spec 001, names)
- **Update 2026-11-30 (owner, D31-A):** confirmed as proposed. `fluent-templates` 0.15.1 is in `meep-web` with its default features off and only `macros` and `walkdir` on: the macro needs one of `ignore` or `walkdir` to find the catalogs, and `walkdir` is the smaller tree. The loader is `crates/meep-web/src/i18n.rs` (spec 002 T115). *Corrected 2026-12-10 (D210):* this note said that values are not wrapped in Unicode direction marks. They are: isolation stays on, as SEC-05 item 5 requires and `i18n.rs` does.

## Decision

Fluent message files through `fluent-templates` 0.15.1; English only in v1.0; a test fails the build if a template contains literal user-facing text (implements R10).

## Alternatives considered

Hard-coded strings (blocks Spanish and later languages); another i18n framework (R10 already confirmed Fluent).

## Notes

Flag: `fluent-bundle`, which it builds on, was last released May 2025; stable, but check periodically.
