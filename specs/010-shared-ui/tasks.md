# Tasks: Shared UI Elements (v1.0)

**Input**: [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests come first.** In each PR the tests are written, seen to fail, and then made to pass. Each PR has a break list: one deliberate fault for each rule it adds, caught by a named test.

**Gates before any task starts**
1. The owner's go to build spec 010. This file is a plan, not that go.
2. SHELL is merged (server, request checks, session, the page that checks itself).
3. The questions listed for that PR in plan.md are answered.

Format: `[ID] [P?] [Story] Description`. `[P]`: can run beside its neighbours, because it touches other files.

## PR U1: the frame, the texts and the test page

- [ ] T001 [US2] Trial: an `askama` template that calls a `t("message-id")` helper with values, in a test only. If it does not fit, stop and bring `minijinja` back as the choice (spec 001 T024 is this same trial)
  - Note 2026-12-31: written in `tests/template-trial/` (`askama` 0.16.1, tests only, four new packages in the lock file); the result is in research.md, "Trial of the template engine". First compiled and run on GitHub (#299), where all five tests passed; the controls in them stand for a run that fails. Update 2027-01-01: T002 is settled; the folder holds the only use of the engine until the pages have theirs, so delete it with T007
- [x] T002 [US2] Owner card: `askama` in `Cargo.toml` and `Cargo.lock`
  - Note 2026-12-31: the engine itself is confirmed (PLAN-07, D210). This card covers only the packages in the product
  - Answered 2027-01-01 (owner, button card): "Yes, pinned". Exact version and checksums, only `crates/meep-web` (and the trial of T001), a newer version only through a reviewed change: PLAN-07, checked by `crates/meep-web/tests/template_engine.rs`. T007 adds the package to `crates/meep-web/Cargo.toml`, with its first template
- [ ] T003 [US2] Owner card: the `acceptance-web` job and the test-only packages in `tests/browser/`, with a lock file
- [ ] T004 [P] [US5] Failing tests in `crates/meep-core/tests/ui_severity.rs`: every message ID has the severity in the reviewed table (FR-033)
  - Note 2026-12-31: written, with the table it reads, [contracts/message-severity.md](contracts/message-severity.md). No table existed, so every row was Proposed; the owner accepted all of them on 2027-01-01 (button card; 117 rows since #300). First run on GitHub (#299): passed, and not seen to fail
- [ ] T005 [US5] The severity of each message in the list of `crates/meep-core/src/messages.rs`
  - Changed 2027-01-01 (owner, button card): "one seriousness level per message that the log uses too". Before, it stood in a match of its own, `ui/severity.rs`, and the log had levels of its own
  - Note 2026-12-31: written; a lint refuses a default case added later. First compiled on GitHub (#299). The owner answered both questions: a store that can only be read, on 2026-12-31 (FR-032), and how long a warning toast stays, on 2027-01-01: until the owner closes it (FR-010)
- [ ] T006 [P] [US2] Failing tests in `crates/meep-web/tests/ui_templates.rs`: no literal text, no `style` attribute, no inline script and no `|safe` in any template; hostile text is escaped and direction marks are present (FR-006, FR-026, SEC-05, SC-007, with 002 T137)
  - Note 2027-01-01: `ui_templates.rs` checks every template for words of its own, a style, an inline script, `|safe`, and messages without a text or with other values; and the Rust code for escaping switched off. Open: a bare value without direction marks, and hostile text in every page (the setup page has its own test)
  - Note 2026-12-31, from the trial (T001). These are not checked when the program is built, so the tests here have to: that each ID in a template has a text; that the names of a message's values are the ones its text uses; words in an attribute; a bare `{{ value }}`, which has no direction marks; and escaping switched off in Rust code (`escape = "none"`, `ext = "txt"`, a `Safe` type), which `check-sec05.sh` does not read
- [ ] T007 [US2] `crates/meep-web/locales/en/ui.ftl`, `src/ui/text.rs` and `templates/ui/layout.html`: header, navigation, skip link, place for toasts, one `<h1>`
  - Note 2027-01-01: begun with the setup page (spec 002 T161): `askama` is in `crates/meep-web/Cargo.toml`, `src/ui/text.rs` has the helper `t`, and `templates/ui/layout.html` is a bare frame. The trial of T001 is removed, as its manifest said. Open: the header, the navigation, the skip link, the place for toasts and `ui.ftl`
- [ ] T008 [P] [US2] `crates/meep-web/static/meep.css`: names for colours, spacing and sizes; both themes; reduced motion
- [ ] T009 [US2] The gallery page, built only with a test feature. A release check fails if it is present
- [ ] T010 [P] [US2] The pseudo-language, made from English when tests run. A release check fails if it is present (FR-037)
- [ ] T011 [US2] Browser checks on the gallery: WCAG 2.2 AA in both themes, 320 pixels wide, 200 and 400 percent, once in the pseudo-language (FR-009, SC-002)
- [ ] T012 [US2] "Close Meep" in the header and its last page (FR-039). Forms are off in the page as sent, with the sentence that says why (FR-040)
  - Note 2027-01-01: the check that turns the forms on is built with spec 002 T161 (`crates/meep-web/src/page_check.rs`). The sentence is `form-needs-javascript`, its markup is `templates/ui/form_notes.html`, and the last page says "Meep is closed. You can close this tab." (both Confirmed: owner, 2027-01-01). Open here: the markup of each form
  - Note 2027-01-02 (written, not yet run): the button is in a bare header (`templates/ui/close_meep.html`), and the last page is `templates/start/closed.html`; both with spec 002 T161 (`crates/meep-web/src/start_page.rs`). Open here: their look

## PR U2: the seven elements

- [ ] T013 [P] [US2] Failing browser tests: each element by keyboard only; visible focus; names and roles; 44 by 44 pixels for menus and the theme button (FR-001 to FR-005, SC-003, SC-008)
- [ ] T014 [P] [US2] Failing template tests: labels, hints and errors are tied to their field; a status carries words; a menu has its own label
- [ ] T015 [US2] Button, text field, list row and status label
- [ ] T016 [US2] ⋯ menu and toggle, with one small script each
- [ ] T017 [US2] The palette checked for colour-vision deficiency, with the result written in research.md (FR-004)

## PR U3: Settings and the theme

- [x] T018 [P] [US1] Failing tests in `crates/meep-core/tests/ui_settings.rs`: defaults without a record; unknown values; nothing is stored until the owner changes something (data-model.md)
  - Note 2027-01-01: written, and not seen to fail: nothing was compiled before the code stood
- [x] T019 [P] [US1] Failing tests for the backup part `interface`: made, checked, restored and equal again; a newer major refused; the backup claims every record
  - Note 2027-01-01: `crates/meep-core/tests/ui_fragment.rs` and `crates/meep-backup/tests/interface_fragment.rs`; written, and not seen to fail or pass: nothing was compiled before the code stood
- [ ] T020 [US1] `settings.rs` and `fragment.rs`; addresses registered at start
  - Note 2027-01-01 (later): `fragment.rs` is written (`InterfaceFragment`, version 1.0, settings record only) with `register_addresses`, and the page `docs/format/fragments/interface.txt`, whose text the owner confirmed word for word on 2027-01-01 (button card, "Use it"). Still open: nothing calls `register_addresses`, because no start-up code opens the store and registers addresses yet; the call goes where that start-up is made. Not ticked for that reason.
  - Note 2027-01-01: `settings.rs` is written. Until the registration is called the product cannot store a setting, because a record that no backup part claims makes every backup refuse. Nothing calls `settings.rs` yet. The store cannot refuse a second settings record, which two very first changes at the same moment would save, so T022 and T023 must hold one lock around every call of `settings::change`
- [x] T021 [US1] "Empty" ignores settings (FR-042): a change to spec 002's rule, with its tests first. One of them restores over a store that holds only settings and finds them in the safety copy; the others still need the typed word: one record; a record that was deleted, so only its history is left; a store that cannot be read
  - Note 2027-01-01: built as `store_is_empty` over `Snapshot::log_entries_after_first` and `entries_are_settings_own` in `crates/meep-core/src/restore.rs`; tests in `crates/meep-core/tests/restore_empty.rs`, `restore_prepare.rs`, `restore_commit.rs` and `restore_check.rs`. One rule also decides the second typing for another account's backup and the history comparison
- [ ] T022 [US1] The theme on the page before it draws, and the header button as a form (FR-007, FR-008)
  - Note 2027-01-01: it must hold one lock around every call of `settings::change`, the same lock as T023 (data-model.md, Settings)
- [ ] T023 [US1] The Settings page: theme, language, and a place for other features' sections (FR-001, FR-034)
  - Note 2027-01-01: it must hold one lock around every call of `settings::change`, the same lock as T022 (data-model.md, Settings)
- [ ] T024 [US1] English for a missing text, and a build check that every English ID exists (FR-036). The language never changes a name (FR-035), and is logged only as its code (FR-038)
  - Note 2027-01-01: done: the fallback to English (`i18n::render_in`, `tests/i18n_fallback.rs`, a made-up catalogue in `tests/locales`, test only); the language's fixed code (`the_language_is_named_only_by_its_fixed_code`). Already held, no new code: every English ID exists and none is unused (`the_catalog_has_exactly_the_ids_in_the_code`; `the_table_has_exactly_the_messages_in_the_code`; `severity_of` has no default case). Still open, so the box stays open: FR-035 needs code that enters, splits, stores or shows a name under a language, and none exists; the first task that adds such code (a name field on a page) must prove it with two languages. FR-038 needs the first log call that names the language (T023): it must log `as_str()` and add its test.
- [ ] T025 [US1] Browser test: 100 loads in each theme setting, first frame right each time (SC-001)
- [ ] T026 [US1] A setting that can't be saved: used until Meep closes, and the owner is told once

## PR U4: form errors and blocking screens

- [x] T027 [P] [US5] Failing tests in `crates/meep-core/tests/ui_form_errors.rs`: all problems at once, in field order; no typed text in an error or a log (FR-025, FR-029, SC-006)
  - Note 2027-01-01: written, and not seen to fail: nothing was compiled before the code stood. No diagnostic code is registered for a refused field, so the test of the log line borrows one; the code comes with the first real log call (spec 001 T106)
- [ ] T028 [P] [US5] Failing router and browser tests: the summary has focus and links; values are kept; a stale save keeps the typed text (FR-023, FR-024, FR-030)
- [ ] T029 [US5] `form_errors.rs` and its templates, with the result message for a form that holds several saves (VAL-01)
  - Note 2027-01-01: `form_errors.rs` is written, with what the result message has to tell. Open: the templates and the texts ([contracts/texts-to-write.md](contracts/texts-to-write.md))
- [ ] T030 [US5] Blocking screens: wrong key, unreadable. The line at the top of every page for a store that can only be read, a damaged one among them: it stays and says why (FR-032; owner, 2026-12-31)
- [ ] T031 [US5] A build check: every rule ID and every notice has a message (FR-027, SC-007)
  - Note 2027-01-01: the message of a rule must need no values, and this check fails when one does: a field error has no place for values, and a text that misses one does not render

## PR U5: confirmations

- [ ] T032 [P] [US4] Failing tests in `crates/meep-core/tests/ui_confirm.rs`: the verb with capitals and spaces; other words refused; the English verb where one is missing; only the action it was made for (FR-018, Q2). A request to the server without the right word changes nothing, for every typed dialog. The words for "Replace everything" wait for the owner (Q-B)
  - Note 2027-01-01: the unit half is written, and not seen to fail. Open: the request to the server. "Replace everything" stays a whole phrase (owner, 2026-12-31); the restore checks it, and a test in `restore_account.rs` shows that the verb alone replaces nothing
- [ ] T033 [P] [US4] Failing browser tests: focus moves in, stays and returns; Escape and Cancel change nothing (FR-019, FR-021, SC-005)
- [ ] T034 [US4] `confirm.rs`, the confirmation page and its `<dialog>` form
  - Note 2027-01-01: `confirm.rs` is written: the verb, and a confirmation that covers one action on one record as shown. Open: the page, its `<dialog>` form and the texts ([contracts/texts-to-write.md](contracts/texts-to-write.md)). A delete takes no expected time (`RecordStore::delete`), so the page has to read the record, check the confirmation and delete with no other change in between
- [ ] T035 [US4] "Make a backup first". Until the backup page exists, the gallery stands in, and no feature may ship a typed dialog without the real page

## PR U6: toasts and the tray

- [ ] T036 [P] [US3] Failing tests in `crates/meep-core/tests/ui_tray.rs`: newest first; no text stored; an entry this version cannot read is not listed, is kept, and hides no other (FR-044); a dismissed entry is gone and only that one (FR-013, FR-014)
  - Changed 2027-01-01 (owner, button card): the tray is a view of the History. Before, the tests were about stored notices and a notice kept in memory (FR-041, withdrawn)
- [ ] T037 [P] [US3] Failing storage tests: a dismissal leaves exactly one `notice_dismissed` entry and survives a restart; a store that can only be read takes none and says so before it is asked (FR-014, FR-015, FR-016, SC-004)
  - Note 2027-01-01: a change and its notice are one entry, so nothing can stop between them and the test of a stop halfway has no object
- [ ] T038 [US3] `tray.rs`: the list of kinds, the entries and the dismissal
  - Note 2027-01-01: the part `interface` of a backup keeps the settings only (data-model.md "In the backup")
- [ ] T039 [US3] The tray page: empty, many entries, dismissing, and a store that can only be read, where no Dismiss is offered (FR-013, FR-015, FR-016). One lock around every dismissal: two at the same moment would record the same entry twice, which changes nothing that is shown
- [ ] T040 [US3] The toast script: queue, 8 seconds (info and success only), pause, waiting for a dialog, live area (FR-010, FR-011)
- [ ] T041 [US3] Browser tests for T040 with a controlled clock, and the screen-reader check by a person
- [ ] T042 [US3] Acceptance feature `tests/acceptance/features/shared_ui.feature` for the stories in spec.md, and the quickstart run with its results

## PR U7: the History page

Added 2026-12-31 (owner, button card): one more step of this spec. Spec 002 T158 is done with it. Not built yet.

What it shows, by FOUND-10: the head of the history, which is the number of the last entry and the first 12 characters of its hash, both from `Records::history_head`. The owner can compare them with what was noted earlier. A list of the entries is not part of it.

- [ ] T043 [P] Failing router tests: the page shows the number and the 12 characters; it has no form and changes nothing; it works on a store that can only be read. A history that does not verify has its warning (`history-does-not-verify`) beside the head, because after a break before the last entry the head reads like any other. Where there is no head to show (`ChainBroken`), only the warning stands there
- [ ] T044 The page, its link in the navigation and its texts in `ui.ftl`. The texts are Proposed until the owner has confirmed them
- [ ] T045 The browser checks of U1 on this page, in both themes; then tick spec 002 T158

## PR U8: the page of the Diagnostic log

Added 2027-01-01 (**Proposed**): LOG-01 item 8 is Confirmed and had no task here. Not built yet. Its data is there (spec 002 T135).

- [ ] T046 The page that shows the Diagnostic log to the owner, with aliases resolved only on the page, and its export as text with aliases only. Its texts are Proposed until the owner has confirmed them

## Every requirement has a place

| Requirement | Tasks |
|---|---|
| FR-001 to FR-005 | T008, T013 to T017, T023 |
| FR-006 | T006, T007 |
| FR-007 to FR-009 | T011, T022, T023, T025 |
| FR-010 to FR-012 | T037, T040, T041 |
| FR-013 to FR-016 | T036 to T039 |
| FR-017 to FR-019, FR-021, FR-022 | T032 to T035 |
| FR-020 | T037 |
| FR-023 to FR-026 | T006, T027 to T029 |
| FR-027 | T031 |
| FR-028 to FR-031 | T027 to T029 |
| FR-032, FR-033 | T004, T005, T030 |
| FR-034 to FR-036, FR-038 | T023, T024 |
| FR-037 | T010, T011 |
| FR-039, FR-040 | T012 |
| FR-041 | withdrawn (2027-01-01) |
| FR-042 | T021 |
| FR-043, FR-044 | T036, T038 |
| FOUND-10 (spec 002 T158) | T043 to T045 |
| LOG-01 item 8 (spec 002 T135) | T046 |

## Not here

The server and its protections (SHELL); first run and recovery pages (002 T161, T162); the names screens (spec 001); the backup and restore pages (RESTORE-UI and its neighbours).
