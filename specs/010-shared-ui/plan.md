# Implementation Plan: Shared UI Elements (v1.0)

**Branch**: `docs/010-shared-ui-plan` (this plan) | **Date**: 2026-12-10 | **Spec**: [spec.md](spec.md)

**Input**: [spec.md](spec.md), the constitution, and the decision records it cites (UI-01 to UI-03, NAMES-07, VAL-01, LANG-02, ERR-01, SEC-05, LOG-01, BUILD-01, R10).

**Status**: Draft. Documents only, approved by the owner on 2026-12-10 (D201). Nothing here approves code, a new crate, a CI change or a spec change. Choices are **Proposed** until the owner confirms them ([research.md](research.md)); confirmed on 2027-01-01: the packages of `askama`, and the severity of every message.

## Summary

Meep needs one set of screen parts before any feature can have a screen (BUILD-01): the page frame with its header, the seven elements, the two themes, Settings, toasts and the notification tray, confirmation dialogs, and one way to show form errors.

Approach:

- **The server writes the pages.** Plain HTML from templates, one stylesheet, and a few small script files. No page framework (R3).
- **The rules live in `meep-core`, the drawing in `meep-web`.** Which notice, which severity, which word confirms an action: pure code with unit tests. Templates only display it.
- **One gallery page** shows every element in every state. Tests and people look at the same page. It exists only in test builds.
- **Settings are an ordinary Meep record**, so they are encrypted, backed up and restored like everything else. **The tray is a view of the History** and stores nothing of its own (Q3 as changed 2027-01-01, FR-013).

## Technical Context

| Item | Value |
|---|---|
| Language | Rust stable, as the foundation |
| Existing parts used | `fluent-templates` 0.15.1 and the loader in `crates/meep-web/src/i18n.rs` (T115); the ports `RecordStore` and `ChangeLog`; `BackupFragment`; the `notice_dismissed` kind (already registered) |
| New | `askama` 0.16.1 (MIT or Apache-2.0, no advisory on 2026-12-10): Confirmed (owner, 2027-01-01, button card), pinned exactly, for `crates/meep-web` only. Each still an owner card, for tests only: `@playwright/test` (Apache-2.0) and `axe-core` (MPL-2.0) in a CI job |
| Storage | One kind of record: settings. The tray reads the History ([data-model.md](data-model.md)) |
| Testing | Unit tests for rules; router tests for pages; a real browser for themes, focus, contrast and the pseudo-language |
| Target | The desktop browsers SHELL supports |
| Depends on | SHELL: the local server, its request checks and the page that checks it still talks to Meep. Spec 002 T136 for dismissals |
| Performance | A page is ready to use without a delay the owner notices. No target beyond that |

## Constitution Check

| Principle | Gate | Status |
|---|---|---|
| 1, 2 one owner, owner's data | No accounts; settings and the tray stay in the owner's store | Pass |
| 10 to 12 no AI, self-hosted | None used | Pass |
| 15, 16 secrets, encryption, logs | Settings are encrypted records and the tray reads the encrypted History; logs carry fixed codes only | Pass |
| 18 free and open source | `axe-core` is MPL-2.0. It is free software, used only in tests and never shipped | Pass, owner to confirm |
| 20, 26 warn, never block | Confirmations are an extra step, never a refusal. Blocking screens appear only for data integrity | Pass |
| 22 use what exists | Native `<dialog>`, form controls and CSS media queries before any script | Pass |
| 23 specs stay free of technology | Technology is only here and in research.md | Pass |
| 25 order | Spec done; plan and tasks now; build after the owner's go | Pass |
| 27 no lock-in | Settings get their own part of the backup, with a schema and read-me text | Pass |

## Where things go

```text
crates/meep-core/src/ui/        rules, no web types
  tray.rs                       the tray: a view of the History
  settings.rs                   theme and language choices
  confirm.rs                    plain and typed confirmation, word matching
  form_errors.rs                field errors and their summary
  fragment.rs                   the backup part for settings
crates/meep-core/src/log/       U8: row.rs, area.rs, filter.rs, export.rs (CSV, Markdown)
crates/meep-web/
  locales/en/ui.ftl             this spec's texts, beside foundation.ftl
  templates/ui/                 layout, header, one file per element
  static/                       meep.css, theme files, small scripts
  src/ui/                       view models, the t() helper, routes for Settings and the tray
  tests/                        router and template tests
tests/browser/                  Playwright and axe (owner card)
```

Nothing in `meep-core/src/ui/` knows about HTML. `meep-web` depends on `meep-core`, never the other way (A1).

## What I found that the spec and the code disagree on

Each needs an answer before the part that depends on it is built. All seven are answered (2026-12-10): Q-B and Q-C by the desk, the others by the owner. One part of Q-B was open again, the words for "Replace everything" (D107-A): it stays a whole phrase (owner, 2026-12-31). See [research.md](research.md), "Questions".

| # | Finding | Blocks |
|---|---|---|
| Q-A | Spec 001's screens contract says every page works without JavaScript. SHELL's protection against a fake page after Meep stops is a script. Without it, a form could be sent to another program | U1, U4 |
| Q-B | The confirming word. Spec Q2 (Confirmed) says the action's verb, "replace", ignoring capitals and spaces. The restore code accepts only "Replace everything", exactly | U5, RESTORE-UI |
| Q-C | FR-018 says the typed dialog warns that the loss cannot be undone. For a restore that is no longer true: the earlier data is kept as a safety copy (D160). Same fault as issue #222 in FR-017 | U5 |
| Q-D | A notice about a failed save cannot always be stored: the same full disk or read-only store that caused it stops the tray entry too. FR-012 allowed no exception. **Answered 2027-01-01:** a failure is never a tray entry (FR-012, FR-043) | U6 |
| Q-E | Saving a setting or a notice makes a store "not empty" (T143), so a later restore asks for "Replace everything". A patient who only changed the theme would be warned about losing data | U3 |
| Q-F | No requirement gives the owner a way to close Meep, and several texts tell them to | U1 |
| Q-G | PLAN-07 (the template library) was still Proposed (Confirmed 2026-12-10, D210), and PLAN-08's note about direction marks contradicts SEC-05 and the code, where they are on | U1 |

## Build order, in eleven PRs (estimate)

| PR | What the owner gets | Size |
|---|---|---|
| U1 | The page frame, header and texts in place; every message has a severity; the gallery page; the browser test job | about 700 lines |
| U2 | The seven elements in both themes | about 700 |
| U3 | Settings with theme and language, remembered, and in the backup | about 600 |
| U4 | Form errors, the blocking screens (a store that cannot be opened) and the line for a store that can only be read | about 500 |
| U5 | Plain and typed confirmations | about 400 |
| U6 | Toasts and the notification tray | about 700 |
| U7 | The History page: small, and for reading only (FOUND-10, spec 002 T158). Added 2026-12-31 (owner, button card) | about 200 |
| U8a | The technical log as a table with its filter. Added 2027-01-01 (owner; spec.md, Story 6) | 1,100 to 1,750 |
| U8b | The log as a CSV and a Markdown file, with the sentence that a file is not encrypted | 600 to 800 |
| U8c | The print view for a PDF | 300 to 400 |
| U8d | The names behind the aliases on the screen, and the filter by record. Confirmed 2027-01-01 (owner, button card) | 450 to 700 |

The sizes of U8a to U8d include the tests, at about 24 lines each, the average of eight test files of this repository (18 to 33).

Tasks: [tasks.md](tasks.md). U2 to U5 can follow U1 in any order. U6 needs U3's backup part. U7 needs U1 and `Records::history_head` (spec 002 T158, in a pull request of its own). U8a needs U1 and U2 (the status label); U8b needs U8a; U8c needs U8b; U8d comes last. Each of U8a to U8c is useful without the ones after it.

## The log page (U8), designed 2027-01-01

**Proposed**, apart from the owner's answers in spec.md: Story 6, the alias in the line of a failed change, and the texts. For each part, the closest thing that exists:

| Part | Closest existing thing | What is done |
|---|---|---|
| Page frame | The frame of U1 (T007; its contract is in contracts/shared-elements.md) | Used as it is |
| Table | The list row (contracts/shared-elements.md), which has no columns | A native `<table>` with a caption and column headers, on this page only. It becomes a shared element when a second page needs one |
| Severity in a row | The status label (U2) and FR-033 | Used |
| Filter form | The field errors of U4: not needed, because nothing is typed | Three native `<select>` lists and a button, GET. `code` groups its choices by area (`<optgroup>`) |
| Going on to older entries | The tray: newest first by number, no pages | Links with `before`. No page numbers, which would shift as entries arrive |
| Rows and files | `DebugView` in `crates/meep-core/src/log/debug_view.rs`: lines of text, and an `export` that takes no resolver | The rows take the place of the lines. `export` had no caller and gave way to `FileKind::add_row` in `log/export.rs`, which takes no resolver either; its `compile_fail` example moved with it |
| Download | `headers.rs`: the four headers on every answer stay | The route adds its content type and `Content-Disposition: attachment` |
| Print | No print rules exist | A print view, and the rules for paper in `log_print.css` (the view alone) and `log.css` (the table's own page too: no address at the edge of a sheet). The names that a code stands for come on screen only with T055; the rules must leave them out then |
| Time as text | `time_text::on_screen` in `meep-backup`, which `meep-web` does not use | The function moves to `meep-core`; `meep-backup` calls it there |
| Canary test | `crates/meep-storage/tests/log_canaries.rs`, with a control for each surface | The same way: planted values, each file scanned, and a control that finds them |

**No new dependency.** CSV and Markdown are a few lines each over closed sets. The query is read with what `axum` has already. The PDF is the browser's. The `csv` crate would be the alternative; for cells that never need a quote it earns nothing.

**Standards**

| Element | Standard | Disposition |
|---|---|---|
| CSV | RFC 4180 | Adopt |
| Formula safety | OWASP "CSV Injection" | Adapt: closed sets first, the `'` only as a second layer |
| Markdown | GitHub Flavored Markdown, tables | Adopt |
| Table on a small screen | WCAG 2.2 SC 1.4.10 Reflow, which excepts data tables | Adopt: the table scrolls inside its own named region that takes the keyboard focus; the page itself does not scroll sideways at 320 pixels |
| Filter | WCAG 3.2.2 On Input | Adopt: nothing happens before the button |
| Result of a filter | WCAG 2.4.2 and 1.3.1 | Adopt: a new page; the count stands in the table's caption, and the address ends in `#entries`, so the reader starts at the result |
| Going on | Keyset pagination | Adopt |

**Not chosen:** a box for an alias or a free search (typed text, such as a name, would stand in the browser's history); the filter as a POST, or by script (an ordinary GET form is the simplest: its address can be opened again, the files and "Older entries" are plain links with the same values, and closed lists keep content out of it); the names hidden in the print view by style alone (they would still be in the page); a date picker (the spans do for a log that holds only its newest entries; a file can be sorted further in a spreadsheet); sorting by column.

**A finding that decides the order:** nothing in the product gives the log a record alias today. Every caller uses `write_failure`, `write_code` or `write_count`, which have none. So the record column, the names on the screen and the filter by record would stay empty. U8d brings them, together with the alias in the line of a failed change (Confirmed by the owner on 2027-01-01, spec.md; it adds to spec 002 contracts/logging.md, "Failed actions", in that pull request).

## Risks

| Risk | Answer |
|---|---|
| The template library and Fluent don't fit together | The first task of U1 is a small trial. The fallback is `minijinja` (PLAN-07) |
| Screen readers miss a toast that is already on the page when it loads | The script puts the text into the live area after loading. Checked by hand with a screen reader, not only by axe |
| Automated checks find only part of the accessibility faults | Each PR lists a short keyboard and screen-reader check by a person |
| The History log grows with every notice | One entry when dismissed, none when raised: the change's own entry is the notice. Counted in U6's tests; the log is never shortened (DATA-01 is open). The tray page reads the whole log, so its cost grows with it (not measured yet) |
| A full log makes the log page slow, or holds up an entry that arrives while it is read | T047 measures the read of a full log first. If it is too slow, the store selects by number and count instead of handing out everything |
| A browser prints the page's address on a PDF, or a browser that was not tried does | Own edge texts in the style sheet, checked in T054; the sentence `log-print-how` for the rest |

## Complexity Tracking

No violations to justify.
