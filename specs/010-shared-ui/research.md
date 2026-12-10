# Research: Shared UI Elements (v1.0)

Every choice is **Proposed**. The IDs `UIP-n` are working names; confirmed ones get a decision record in `docs/decisions/`, which is an owner-card path.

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
- **Why**: templates are checked when the program is built, and text is escaped by default. PLAN-07 already proposes it.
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
- A function from message ID to severity with no default case. A new message without one does not compile (FR-033).
- Every message in the foundation catalog (81 once #215 is merged) gets its severity in U1, reviewed as a table.
- **Instead of**: an attribute in the Fluent files, which only a test could check.

### UIP-6. A toast is shown on the next page
- Every change is a form post followed by a redirect. The server keeps the notices waiting for that session in memory and the next page shows them.
- The script moves the text into the live area after the page loads, queues several, runs the 8 seconds, pauses under pointer or focus, and waits while a dialog is open.
- An error toast has only a close button, and no timer.

### UIP-7. The tray entry is saved with the change it reports
- Both go in one `RecordStore::apply`, so a change is never saved without its notice, or the reverse (FR-012, FR-020).
- A dismissal deletes the entry and adds `notice_dismissed` in the same step (FR-014).

### UIP-8. A dialog is also a page
- The confirmation is a page the server can show. Where the script runs, the same content opens as a `<dialog>` over the current page.
- The word is checked by the server. The button is enabled by the script only as a help (VAL-01 item 1).

### UIP-9. The pseudo-language is made from English when tests run
- Accents and about 40 percent more length, generated, never stored, never in a release build. A release check looks for it (FR-037).

### UIP-10. Browser tests with Playwright and axe
- SEC-05, LANG-02 and spec 001 T097 already name them. They run in the existing `acceptance-web` job.
- Needs the owner's card: a workflow change, and test-only packages with a lock file.

## Questions

**For the owner**

| # | Question | Recommendation | If no |
|---|---|---|---|
| Q-A | Must Meep's forms work with JavaScript off? | No. Pages can be read without it. Forms stay off, with a sentence that says why, until the script has checked that Meep is still there. This amends spec 001's screens contract | Forms work without the protection, and the owner's remaining-risk list grows by one |
| Q-C | What does the typed dialog say before a restore? | The truth: the current data is replaced and kept as a safety copy. "Cannot be undone" stays for permanent delete. Amends FR-018, with FR-017 in spec 002 (#222) | Meep warns of a loss that does not happen |
| Q-D | May a notice live only until Meep closes when it can't be saved? | Yes, and the notice says so | A failed save would need a place outside the encrypted store, against Q3 |
| Q-E | Does a store holding only settings and notices count as empty? | Yes. Amends T143's rule, in a small change to the foundation with its own tests | A patient who changed the theme is asked to type a confirmation for nothing |
| Q-F | Add "Close Meep" to the header, ending on a page that says it is safe to close the tab? | Yes, one new requirement | Closing Meep stays undefined |
| Q-G | Confirm PLAN-07 (`askama`) and correct PLAN-08's note? | Yes | U1 can't start |

**For the desk**

| # | Question | Recommendation |
|---|---|---|
| Q-B | Which words confirm "Replace everything"? | The spec's rule, for every typed dialog. The restore code then takes the dialog's answer, not the raw text. Built with RESTORE-UI, with the existing tests changed on purpose |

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
