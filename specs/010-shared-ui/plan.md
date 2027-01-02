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
  severity.rs                   severity of every message (FR-033)
  tray.rs                       the tray: a view of the History
  settings.rs                   theme and language choices
  confirm.rs                    plain and typed confirmation, word matching
  form_errors.rs                field errors and their summary
  fragment.rs                   the backup part for settings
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

## Build order, in seven PRs (estimate)

| PR | What the owner gets | Size |
|---|---|---|
| U1 | The page frame, header and texts in place; every message has a severity; the gallery page; the browser test job | about 700 lines |
| U2 | The seven elements in both themes | about 700 |
| U3 | Settings with theme and language, remembered, and in the backup | about 600 |
| U4 | Form errors, the blocking screens (a store that cannot be opened) and the line for a store that can only be read | about 500 |
| U5 | Plain and typed confirmations | about 400 |
| U6 | Toasts and the notification tray | about 700 |
| U7 | The History page: small, and for reading only (FOUND-10, spec 002 T158). Added 2026-12-31 (owner, button card) | about 200 |

Tasks: [tasks.md](tasks.md). U2 to U5 can follow U1 in any order. U6 needs U3's backup part. U7 needs U1 and `Records::history_head` (spec 002 T158, in a pull request of its own).

## Risks

| Risk | Answer |
|---|---|
| The template library and Fluent don't fit together | The first task of U1 is a small trial. The fallback is `minijinja` (PLAN-07) |
| Screen readers miss a toast that is already on the page when it loads | The script puts the text into the live area after loading. Checked by hand with a screen reader, not only by axe |
| Automated checks find only part of the accessibility faults | Each PR lists a short keyboard and screen-reader check by a person |
| The History log grows with every notice | One entry when dismissed, none when raised: the change's own entry is the notice. Counted in U6's tests; the log is never shortened (DATA-01 is open). The tray page reads the whole log, so its cost grows with it (not measured yet) |

## Complexity Tracking

No violations to justify.
