# Research: Shared UI Elements (v1.0)

Every choice is **Proposed**, unless it says Confirmed. The IDs `UIP-n` are working names; confirmed ones get a decision record in `docs/decisions/`, which is an owner-card path.

## Verification log (2026-12-10)

| Item | Checked | Result |
|---|---|---|
| `askama` 0.16.1 | crates.io, OSV | MIT or Apache-2.0, released 2026-09-04, no advisory |
| `minijinja` 3.1.0 (fallback) | crates.io, OSV | Apache-2.0, released 2026-11-07, no advisory |
| `@playwright/test` 1.65.2 | npm, OSV | Apache-2.0, no advisory |
| `axe-core` 4.14.1, `@axe-core/playwright` 4.14.1 | npm, OSV | MPL-2.0, no advisory |
| Direction marks around values | `crates/meep-web/src/i18n.rs` | On, as SEC-05 says. PLAN-08's 2026-11-30 note says the opposite and is out of date |
| `notice_dismissed` | `crates/meep-core/src/change_log.rs` | Registered, with `notice_id` as its only detail |
| Records without a backup part | `BackupFragment` contract | The backup is refused. So a new record kind and its backup part must arrive in the same PR |
| Web CI job | `.github/workflows/ci.yml`, `acceptance-web` | Exists as an empty placeholder and already counts towards `all-green` |

## Choices

### UIP-1. Server-written pages with `askama`
- **Confirmed**: the engine by PLAN-07 (D210); its four packages by the owner on 2027-01-01, button card ("Yes, pinned", see the trial below).
- **Why**: templates are checked when the program is built, and text is escaped by default. PLAN-07 names it.
- **Instead of**: `minijinja` (checked only when a page is shown); a browser application (against R3).

### UIP-2. One stylesheet, no inline style or script
- **Why**: the page policy forbids inline code. Colours, spacing and sizes are named once as CSS custom properties, with one set per theme.
- **Consequence**: no template may carry a `style` attribute. A test looks for them.

### UIP-3. The theme is written into the page by the server
- The server puts the stored choice on the `<html>` element. "Match my device" uses the browser's own preference in CSS. So the first paint is right without a script (FR-008, SC-001).
- Before the store is open (a wrong key, a damaged store), the choice can't be read, so those screens match the device.
- The header button is a small form: it works by keyboard and posts the new choice.

### UIP-4. Native controls first
- `<button>`, `<input>`, `<dialog>`, `<details>` and real links. ARIA only where HTML has no answer, following the ARIA Authoring Practices patterns for the menu and the switch.
- **Why**: focus, keyboard and names come from the browser and don't need to be rebuilt (principle 22).

### UIP-5. A severity for every message, checked by the compiler
- Each message states its severity in the one list of messages (`crates/meep-core/src/messages.rs`). A new message without one does not compile (FR-033).
- The Diagnostic log uses the same severity as its level (owner, 2027-01-01, button card).
- Every message in the foundation catalog (81 once #215 is merged) gets its severity in U1, reviewed as a table. **Confirmed** (owner, 2027-01-01, button card): every row of [contracts/message-severity.md](contracts/message-severity.md).
- **Instead of**: an attribute in the Fluent files, which only a test could check.

### UIP-6. A toast is shown on the next page
- Every change is a form post followed by a redirect. The server keeps the notices waiting for that session in memory and the next page shows them.
- The script moves the text into the live area after the page loads, queues several, runs the 8 seconds, pauses under pointer or focus, and waits while a dialog is open.
- An error or warning toast has only a close button, and no timer (the warning: owner, 2027-01-01, button card).

### UIP-7. The tray is read from the History
- Changed 2027-01-01 (owner, button card): "Notices read from the History". Before, a notice was a record of its own, saved with its change.
- The History entry of a change is the tray entry, so a change is never saved without its notice, or the reverse (FR-012, FR-020).
- A dismissal adds one `notice_dismissed` entry with the number of the entry it dismisses (FR-014). Nothing is deleted.
- Only an entry that carries the detail `notice` is listed, so a kind added later shows no old event (owner, 2027-01-01, button card; data-model.md). Not chosen: a record of when each version first opened the store. It is state to keep, and an older Meep that writes in between makes it wrong.
- Not chosen: a "seen up to here" mark. Dismissing single entries costs the same and keeps UI-03 word for word.

### UIP-8. A dialog is also a page
- The confirmation is a page the server can show. Where the script runs, the same content opens as a `<dialog>` over the current page.
- The word is checked by the server. The button is enabled by the script only as a help (VAL-01 item 1).

### UIP-9. The pseudo-language is made from English when tests run
- Accents and about 40 percent more length, generated, never stored, never in a release build. A release check looks for it (FR-037).

### UIP-10. Browser tests with Playwright and axe
- SEC-05, LANG-02 and spec 001 T097 already name them. They run in the existing `acceptance-web` job.
- Needs the owner's card: a workflow change, and test-only packages with a lock file.

## Trial of the template engine (T001, 2026-12-31): input for the owner's card T002

**Confirmed (owner, 2027-01-01, button card): "Yes, pinned".** The four packages of `askama` 0.16.1 may be in the product: the exact version and the checksums are pinned, only the web part (`crates/meep-web`) may use them, and a newer version comes only through a reviewed change. `crates/meep-web/tests/template_engine.rs` checks this.

The engine was decided before: PLAN-07 (D210) confirms `askama`. T002 covered only the packages in the product. Code: `tests/template-trial/`, tests only; compiled and passed on GitHub (#299). Removed 2027-01-01, when the setup page became the first user of the engine; its checks live on in `crates/meep-web/tests/ui_templates.rs` and `first_run.rs`.

- `askama` fits: `{{ t("message-id", [("name", value)])? }}` calls a helper of the page, a layout can be shared, `<`, `>`, `&`, `"` and `'` are escaped in text and attributes, and Fluent's marks stay. An ID without a text makes no page, but only when the page is made, so a build check over the templates is still needed (T006). The names of a message's values are not checked at build time either.
- For T006, with either engine: a bare `{{ value }}` is escaped but has no isolation marks. `check-sec05.sh` reads template files only, so `escape = "none"`, `ext = "txt"` or a `Safe` type in Rust code would pass it.
- The macro runs when the program is built, with the rights of whoever builds it. By reading the four packages, it reads only templates and its environment (variables and the current folder), starts no program and opens no connection. The packages they depend on were not read; all were in the lock file before.

| | `askama` 0.16.1 | `minijinja` 3.1.0 (read, not tried) | No engine, as today |
|---|---|---|---|
| Escaping by default | Yes, by file ending (`.html`) | Yes, by template name (`.html`) | No: each place needs a call of `escaped` |
| Checked at build time | Syntax, names and types of values | Nothing; an unknown name prints nothing unless set to strict | Only that the file is there |
| Packages added | 4: `askama`, `_derive`, `_macros`, `_parser` (MIT or Apache-2.0, Rust 1.88, no advisory in OSV). `deny.toml` stays as it is, by reading | 1 (Apache-2.0, Rust 1.70, no advisory in OSV) | 0 |
| Pages to come (layout, lists, conditions) | Shared layout, loops, conditions | The same | Each loop and condition is Rust code that builds markup |

## Questions

**Answered by the owner on 2026-12-10**

| # | Answer | Where it lands |
|---|---|---|
| Q-A | Forms stay off with JavaScript off, with a sentence that says why. Pages can still be read (D207). Note 2026-12-27 (owner, SEC-08): only in a Meep that is already open; without JavaScript Meep does not start, which the question of 2026-12-10 did not say | FR-040, T012. Spec 001's screens contract follows when that spec is next revised |
| Q-D | A notice that can't be saved shows until Meep closes, and says so (D209). **Replaced 2027-01-01 (owner, button card):** no notice is held unsaved; the tray holds only changes that worked, a failure stays on screen until closed | FR-012, FR-041 (withdrawn), FR-043, FR-044, T036 |
| Q-E | Only settings and notices: no typed confirmation before a restore (D208). The owner changed the answer of 2026-11-20 (CHK033) knowingly. By the desk's reading, history still counts, except the entries that settings and notices make themselves. Since 2027-01-01 a notice is no record, and the entry a dismissal is about is history that counts, so the rule is about settings alone | FR-042, T021 |
| Q-F | A "Close Meep" button on every page (D206) | FR-039, T012 |
| Q-G | PLAN-07 (`askama`) is confirmed (D210) | #239 (merged): PLAN-07 Confirmed, with the two outdated notes corrected |

**Ruled by the desk (class S, 2026-12-10)**

| # | Ruling | Where it lands |
|---|---|---|
| Q-B | The owner decided it on 2026-11-22 (spec Q2): the action's own verb, ignoring capitals and the spaces around it. The code follows that. The server checks the word before anything is replaced, for every typed dialog, never the page's script alone. **Open for "Replace everything" only:** a later owner answer (D107-A, 2026-12-06) has the owner type "replace everything" for that action. The owner is asked which holds; the rest of this ruling stands. **Answered 2026-12-31 (owner):** it stays a whole phrase. Whether its capitals and the spaces around it count is not answered; the restore takes only "Replace everything", exactly | T032, T034, and RESTORE-UI for "Replace everything": one test proves that a request without the right word changes nothing |
| Q-C | The dialog before a restore says that the current data is replaced and kept as a safety copy. The typed word and the backup offer stay. "Cannot be undone" stays for a permanent delete | FR-018 here and FR-017 in spec 002, corrected in this PR (#222). The new dialog text goes to the desk, then to the owner with the texts batch, and must also be true when the kept copy did not verify (D197) |
| Q-G, in part | PLAN-08's note about direction marks is out of date and is corrected | With the owner's answer on PLAN-07: both records, and NAMES-07's line that the loss cannot be undone, are in `docs/decisions/`, an owner-card path |

**What was already decided** (checked 2026-12-10 against the register, the design records, the decision files, the specs and their checklists)

| # | Earlier decision | What is left to ask |
|---|---|---|
| Q-A | The sign-in design the owner approved on 2026-12-10 (D203) keeps forms off until the page has checked that it is talking to Meep, which needs JavaScript. R3 says minimal JavaScript. Spec 001's contract line that every page works without it is not an owner decision | A confirmation in plain words, since the owner's summary did not mention JavaScript |
| Q-D | A failed save shows a toast and a tray entry (ERR-01 item 7); tray entries live in the store (spec Q3) | Answered 2027-01-01: a failure is an error message that stays until closed, with no entry (ERR-01 item 7 amended) |
| Q-E | "Empty means no records and no log entries other than the first" (owner answer of 2026-11-20, spec 002 CHK033; FR-017, T143) | A change to that answer, for settings and notices |
| Q-F | The server's design record says Meep serves "until closed" | Open: how |
| Q-G | The server's design record, confirmed by the owner on 2026-12-06, adopts `askama` 0.16.1 under PLAN-07 | The decision file still says Proposed; it is brought in line |

The same record (D134) has the server show the first-run and recovery pages itself, so those do not wait for this spec.

**Q-E, the fact behind it.** A restore keeps the whole earlier store whether or not it counts as empty. "Empty" decides only whether the confirmation must be typed (`restore/prepare.rs`, the pre-flight's `confirmation_covers` check). Commit then sets aside every file of the store and proves each by its hash, with no condition (`restore/commit.rs`, `swap`). So changed settings and notices are in the safety copy. What the patient sees after the restore is the backup's settings.

## Standards alignment

| Element | Standard | Disposition |
|---|---|---|
| Accessibility | WCAG 2.2 AA; ARIA Authoring Practices | Adopt |
| Form errors | WCAG 3.3.1 and 3.3.3; the error-summary pattern of public-service design systems | Adopt |
| Page update after a change | Post/Redirect/Get | Adopt |
| Structure | Ports and Adapters; rules in the core | Adopt |
| Texts | Project Fluent | Adopt |
| Theme before first paint | Usual practice is an inline script | Deviate: the page policy forbids inline code, and the server knows the choice already |
| Severity | Syslog-style levels | Adapt: the four levels ERR-01 confirms |
| Message classes (FR-043) | ITIL 4 incident, event, warning and information types of record (event: "a change of state that has significance"); NN/g and GOV.UK notification patterns | Adapt: six classes, each with surface, storage, lifetime and dismisser |
| An entry that only restates a fact | Event sourcing: a read model derived from the log of events | Adopt: the tray is that read model. It stores nothing and can be made again at any time (materialized view) |
| Failure that stays until closed | WCAG 2.2 SC 2.2.1 Timing Adjustable; ARIA `alert` role | Adopt: an error or warning is not removed by a timer |
| Entry this version cannot read | Postel's robustness principle; "must ignore" of IETF protocols (RFC 9413 "maintaining robust protocols") | Adopt: a History entry of a newer Meep is not listed, is kept unchanged, hides no other, and shows after an update |
| Fixed diagnostic code | Spec 002 ERR-01 item 2 and `diagnostic-codes.md` | Adopt: the History's own codes, `W-HISTORY-NEWER` and, for a row that cannot be read, `E-RECORD-UNREADABLE` with a count; the tray adds none |
| Held-in-memory notice (D209) | none found | Withdrawn: the invariant makes it unnecessary |
