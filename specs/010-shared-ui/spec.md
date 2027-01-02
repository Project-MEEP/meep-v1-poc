# Feature Specification: Shared UI Elements (v1.0)

**Feature Branch**: `feat/010-shared-ui-spec`

**Created**: 2026-11-21

**Status**: Draft

**Input**: User description: "Spec 010: shared UI elements for v1.0 (BUILD-01: after spec 002, before the names screens in spec 001), from the master spec rows for 010 plus the theme toggle, toasts, the notification tray, NAMES-07 confirmation dialogs and the shared form-error pattern."

**Binding rule**: only items marked Confirmed are binding here (CLAUDE.md rule 2). Q1 and Q2 under "Decisions confirmed by the owner" were decided by the owner on 2026-11-22 and Q3 was confirmed on 2026-11-21.

**Build order (BUILD-01, Confirmed)**: spec 002 (foundation) first, then this spec, then the spec 001 screens on the real elements from this spec. No throwaway placeholders. This spec describes what the owner sees and can do; it names no technology (technology choices belong to the plan).

## Definitions

- **Shared element**: a visual and behavioral building block used by more than one screen, defined once here so every screen looks and acts the same.
- **Header**: the strip at the top of every screen holding the app name, navigation and the theme toggle.
- **Theme**: Light or Dark. The owner's *setting* is Light, Dark or Match my device.
- **Toast**: a short, transient notice that appears, then goes away by itself (UI-02, Confirmed).
- **Notification tray**: the list that keeps timestamped, dismissible entries (UI-03, Confirmed).
- **Notice**: one entry shown as a toast and kept in the tray.
- **Plain confirmation / typed confirmation**: the two confirmation dialogs of NAMES-07 (Confirmed). A confirmation is an extra step, never a refusal.
- **Rule ID**: the stable ID of a validation rule (`NAMEVAL-nn`, spec 001 FR-001d, SEC-05, LOG-01). Spec 001 owns the rules; this spec owns how a failure is shown.
- **History log**: the foundation's append-only change log (spec 002). This spec writes to it only through the foundation.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Pick a theme and have it stay (Priority: P1)

The owner presses the sun/moon button in the header to switch between light and dark, or chooses Light, Dark or Match my device in Settings. The choice is remembered and the page appears in that theme from the first moment.

**Why this priority**: Sensory comfort is the reason UI-01 exists, and AT-41 and AT-42 are star acceptance tests. Every other element is styled in both themes, so this comes first.

**Independent Test**: Open any screen, press the toggle, reload; the same theme shows with no flash of the other. Run the accessibility check in both themes.

**Acceptance Scenarios**:

1. **Given** the Light theme, **When** the owner looks at the header, **Then** the button shows a moon and its spoken and hover label reads "Switch to dark mode".
2. **Given** the Dark theme, **When** the owner looks at the header, **Then** the button shows a sun and its label reads "Switch to light mode".
3. **Given** the owner chose Dark, **When** they close and reopen Meep, **Then** the first paint is already dark; no white frame appears (AT-41).
4. **Given** the setting is Match my device and the device changes theme, **When** Meep is open, **Then** Meep follows the device.
5. **Given** the header button, **When** its target size is measured, **Then** it is at least 44 by 44 pixels (NAMES-05).
6. **Given** every v1.0 screen in both themes, **When** the automated WCAG 2.2 AA check runs, **Then** it passes (AT-42).

---

### User Story 2 - The same elements on every screen (Priority: P1)

Every v1.0 screen is built from one set of elements: text field, ⋯ menu, button, toggle, list row, status label and the Settings page. Each looks and behaves the same everywhere, in both themes.

**Why this priority**: BUILD-01 puts the names screens on these elements; without them spec 001's screens cannot start.

**Independent Test**: A gallery of every element in every state (normal, focused, disabled, error), in both themes, passes the accessibility check and the keyboard walk-through.

**Acceptance Scenarios**:

1. **Given** any element, **When** the owner uses only the keyboard, **Then** it can be reached, operated and left, and the focus position is always visible.
2. **Given** a status label (for example "in use" or "no longer used"), **When** it is shown, **Then** its meaning is carried by words or a shape as well as color, and the palette stays distinguishable for color-vision deficiency.
3. **Given** a ⋯ menu, **When** it is shown, **Then** it has a screen-reader label and a target of at least 44 by 44 pixels (NAMES-05).
4. **Given** the device's reduced-motion setting is on, **When** any element animates, **Then** the motion is removed or reduced; nothing flashes or plays automatically.

---

### User Story 3 - Toasts and the notification tray (Priority: P2)

When a change works, a toast appears briefly. The same notice is kept in the notification tray with the time it happened, until the owner dismisses it. Every dismissal is recorded in the History log. The tray holds only changes that worked: a failure stays on screen until the owner closes it and is never kept in the tray (owner, 2027-01-01, button card). The tray is read from the History log and stores nothing of its own (owner, 2027-01-01, button card: "Notices read from the History").

**Why this priority**: NAMES-07 requires a toast and a tray entry for keystone changes, so names depends on it, but it follows the elements it is built from.

**Independent Test**: Make a change that works and raises a notice; the toast appears and goes away on its own, the tray still lists it with a timestamp, dismissing it removes it and the History log gains one `notice_dismissed` entry.

**Acceptance Scenarios**:

1. **Given** a change worked and raised a notice, **When** it appears, **Then** a toast shows and is announced to screen-reader users without taking focus.
2. **Given** an info or success toast is showing, **When** the owner does nothing, **Then** it goes away by itself after 8 seconds (never under 5) and the tray entry remains (UI-02, UI-03).
2a. **Given** an error or warning toast is showing, **When** the owner does nothing, **Then** it stays until the owner closes it. It has no tray entry: a failure or a warning is not a change that worked, and it cannot be missed, only closed.
3. **Given** a toast with a button or link, **When** the owner moves the pointer or keyboard focus onto it, **Then** it stays until they leave it, so no one is timed out mid-action.
4. **Given** the tray, **When** it is opened, **Then** each entry shows its message and its date and time.
5. **Given** a tray entry, **When** the owner dismisses it, **Then** it disappears from the tray and one `notice_dismissed` entry (carrying only the number of the dismissed History entry) is appended through the foundation (UI-03, LOG-01 item 7, spec 002 T136).
6. **Given** a store that can only be read (FOUND-03), **When** the owner opens the tray, **Then** it lists its entries and offers no Dismiss, because a dismissal has to be recorded and cannot be; the line at the top of the page already says why (FR-032). Changed: **Confirmed** (owner, 2027-01-01, button card); before, the entry was hidden for the session and the screen said that the dismissal could not be recorded.

---

### User Story 4 - Confirmation dialogs (Priority: P2)

Before a keystone or irreversible action, Meep shows an extra confirmation step. A plain confirmation asks "are you sure". A typed confirmation, for irreversible loss, makes the owner type a confirming word and offers to make a backup first.

**Why this priority**: NAMES-07 (Confirmed) and spec 002 FR-017 (Replace everything) need them, and they protect the owner's data.

**Independent Test**: Trigger each dialog with a synthetic action; confirm that Cancel changes nothing, that the typed dialog's confirm button stays unavailable until the exact word is typed, and that the backup offer is present.

**Acceptance Scenarios**:

1. **Given** a plain-confirmation action (changing the Legal name's text, making another name Legal, marking the Legal name no longer used, deleting any name), **When** the owner starts it, **Then** a dialog names the action and its effect and offers Confirm and Cancel.
2. **Given** a typed-confirmation action (Replace everything, permanent delete, restoring over an existing store), **When** the owner starts it, **Then** the dialog states in plain words what is lost, and that it cannot be undone where that is true (a permanent delete; not a restore, which keeps the earlier data as a safety copy: D160, D197), offers "Make a backup first", and keeps Confirm unavailable until the owner types the confirming word.
3. **Given** any confirmation, **When** the owner confirms, **Then** the action proceeds and raises a toast and a tray entry (NAMES-07); **When** they cancel or press Escape, **Then** nothing changes.
4. **Given** an action NAMES-07 lists as not keystone (editing Preferred, Nickname or Also known as entries, adding names, the pronoun opt-in, display settings), **When** the owner does it, **Then** no confirmation appears.
5. **Given** a confirmation is open, **When** it is used with a keyboard or screen reader, **Then** focus moves into it, stays inside until it closes, returns to where it was, and the typed field is labeled with the word to type.

---

### User Story 5 - Form errors that say what to do (Priority: P2)

When a field fails a validation rule, the same pattern appears on every form: a message next to the field that says what is wrong and what to do next, tied to the field for screen readers, with the rule's ID available for support and logs.

**Why this priority**: SEC-05 and LOG-01 require one rule ID across spec, message, log and tests; spec 001's forms need one place to show it.

**Independent Test**: Feed each synthetic rule failure through the pattern; the message, the field link and the rule ID all appear, and nothing the owner typed is copied into a log line.

**Acceptance Scenarios**:

1. **Given** a field that fails a rule, **When** the error is shown, **Then** the catalog message for that rule appears beside the field, says what to do next (spec 001 FR-034), and is announced to screen-reader users.
2. **Given** the error, **When** it is shown, **Then** the field is marked invalid by more than color, and the message is tied to the field.
3. **Given** a form with several failures, **When** the owner submits, **Then** a summary lists them all, each linking to its field, and focus moves to the summary.
4. **Given** a failure, **When** it is logged, **Then** the log carries the rule ID and the field reference only, never the typed text (SEC-05, LOG-01, spec 002 FR-049).
5. **Given** the typed text contains characters that look like markup or catalog placeholders, **When** the error is shown, **Then** the text is never interpreted, only displayed or omitted.
6. **Given** a rule ID with no catalog message, **When** the build checks messages, **Then** the build fails (R10).

---

### User Story 6 - The technical log as a table, and as a file (Priority: P3)

Added 2027-01-01. The owner, word for word, on "should the first release have a page that shows the technical log and can export it?" (**Confirmed**): "Yes, I would say simplified, not simple. We should have it rendered in the ability to filter the list as a flat table, and then also when you export it, you should have the option for either CSV, PDF, so that way you can then bring it in however you see fit. If Markdown is the low-cost option, I'd also like Markdown to be an option for download." How that is read below is **Proposed**.

The owner opens the technical log (the Diagnostic log of spec 002), sees its entries as one flat table with the newest first, narrows it with a filter, and takes what is shown along as a CSV file, a Markdown file or a PDF.

**Why this priority**: Every failed action leaves a line in this log (spec 002 FR-046), and today nobody can read it. It comes after the screens that the names need.

**Independent Test**: With a log of made-up entries and a record that holds a planted personal value: filter, turn the pages, take each of the three files along. The planted value is in none of them.

**Acceptance Scenarios**:

1. **Given** a log with entries, **When** the owner opens the page, **Then** one table shows the newest entries first, each with its number, time, severity, code, area, record and details.
2. **Given** a filter by severity, by area or code, and by time, **When** the owner applies it, **Then** only entries that meet every chosen value are listed, and the page says how many of how many.
3. **Given** an entry about a record, **When** the owner looks at it on the page, **Then** the value the record stands for is beside its alias; a deleted record shows its alias alone (LOG-01 item 8).
4. **Given** a filter is on, **When** the owner takes a file along, **Then** the CSV and the Markdown file hold every entry of that filter, from every page of the table, with aliases and never with a value. The PDF is the exception: it holds the newest 2,000 of them at most, and says how many it leaves out.
5. **Given** the print view, **When** the owner saves it as a PDF, **Then** the PDF holds aliases only, and the view has said how to save it.
6. **Given** a store that can only be read and a technical log that can be read, **When** the owner opens the page, **Then** everything above works, because nothing in the store is changed.
7. **Given** the log cannot be read, **When** the owner opens the page, **Then** the page says so and offers no file. It never looks like an empty log. A log that a newer version of Meep made has its own sentence, because waiting or starting again does not help there.
8. **Given** damaged data that Meep shows for viewing only, where it keeps no technical log, **When** the owner opens the page, **Then** the page says that there is no log and offers no table, no filter and no file.
9. **Given** a link to one record whose entry has left the log meanwhile, **When** the owner follows it, **Then** the page says that this entry is no longer there and lists the entries without the filter by record; the other chosen values still apply.

---

### Edge Cases

- Several notices arrive at once: toasts queue, never stack off screen; every one still reaches the tray.
- The tray is empty: it says so in plain words.
- Many entries: the tray stays usable by keyboard and screen reader, with the newest first.
- A toast is raised while a confirmation dialog is open: it waits until the dialog closes.
- The theme setting cannot be saved: the theme still applies for the session and the owner is told once.
- Text is enlarged by the browser to 200 percent: no element loses content or function (WCAG 2.2 AA).
- A notice's message is not in the catalog: the build fails; a toast never shows a raw ID.
- The technical log holds entries from a clock that was set back or forward: they stand in the order they were written, and one from the future passes every time filter.
- The entry that a filter by record names has left the log, because the log was full or was made anew: the page says so and drops this one filter, and its links and files no longer carry it (scenario 9). A file asked for with the old address is not made: the page with the sentence comes instead.
- The owner types the confirming word with different capitalization or extra spaces: it still matches (Q2). If the action has no verb in the chosen language's catalog, the English verb shows (FR-036).

## Requirements *(mandatory)*

### Functional Requirements

**Elements (UI-01)**

- **FR-001**: The system MUST provide these shared elements and use them on every v1.0 screen: text field, ⋯ menu, button, toggle, list row, status label and a Settings page (UI-01).
- **FR-002**: Every element MUST be operable with the keyboard alone, show a visible focus position, and carry a screen-reader name and role.
- **FR-003**: Targets for menus and the theme toggle MUST be at least 44 by 44 pixels (NAMES-05, BUILD-01 item 4).
- **FR-004**: Status MUST never be shown by color alone, and the palette MUST be checked for color-vision deficiency.
- **FR-005**: Motion MUST respect the device's reduced-motion setting; nothing flashes or plays automatically.
- **FR-006**: All owner-visible text MUST come from Fluent message files, English only in v1.0 (R10); none appears in code. Messages are plain language and say what to do next (spec 001 FR-034).

**Theme (UI-01, AT-41, AT-42)**

- **FR-007**: The header MUST hold an icon button that switches between light and dark on every screen. It shows a moon in light mode and a sun in dark mode (the mode it will switch to) and carries a spoken and hover label such as "Switch to dark mode".
- **FR-008**: Settings MUST offer Light, Dark and Match my device. The choice is remembered for this owner and applied before the page first draws, so the other theme never flashes (AT-41).
- **FR-009**: Both themes MUST meet WCAG 2.2 AA contrast, and an automated check of every v1.0 screen in both themes MUST pass (AT-42).

**Toasts (UI-02)**

- **FR-010**: A toast MUST be a notice that is announced to assistive technology without taking focus. An info or success toast goes away by itself after 8 seconds, never under 5, and stays while the pointer or keyboard focus is on it. An error toast never goes away by itself: the owner closes it (UI-02, Q1). A warning toast does the same: it stays until the owner closes it (owner, 2027-01-01, button card).
- **FR-011**: A toast that holds an action MUST NOT go away while the pointer or keyboard focus is on it, whatever its kind.
- **FR-012**: A toast that reports a change that worked MUST also have a tray entry, which is the History entry of that change, so the entry cannot fail alone. A toast about a failure or a warning has no tray entry: it stays until the owner closes it, so it cannot be missed (NAMES-07, UI-03, ERR-01 item 7 as amended 2027-01-01). Changed (owner, 2027-01-01, button card); before, every toast also created a tray entry. One exception, **Confirmed** (owner, 2027-01-01, button card): a restore has no tray entry, because the restore tells its result itself (data-model.md).

**Notification tray (UI-03)**

- **FR-013**: The tray MUST list timestamped entries, newest first, until the owner dismisses them (UI-03). **Confirmed** (owner, 2027-01-01, button card): the number of the History entry gives the order, not its time. A kind of notice that a later Meep adds lists only new events: "A notice shows only for events after the update." (**Confirmed** (owner, 2027-01-01, button card); data-model.md, "Only new events"). It is read from the History log each time and stores nothing (owner, 2027-01-01, button card: "Notices read from the History").
- **FR-014**: Dismissing an entry MUST record one `notice_dismissed` entry in the History log through the foundation, carrying only the number of the History entry it dismisses, never its text (UI-03, LOG-01 item 7, spec 002 T136). Changed 2027-01-01: before, it carried the notice's enumerated ID, which could not say which of two backups was meant. A number that is no listed tray entry, or one that is dismissed already, is refused and writes nothing.
- **FR-015**: A store that can only be read MUST NOT offer Dismiss; the line at the top says why (FR-032; **Confirmed** (owner, 2027-01-01, button card), as scenario 6 above). If a dismissal cannot be recorded for another reason, the owner MUST be told and the entry MUST stay in the tray (spec 002 FR-015 all-or-nothing writes).
- **FR-016**: Tray entries survive closing and reopening Meep until dismissed, because the History does. **Confirmed** (owner, 2027-01-01, button card): they do not travel in a backup, so after a restore the tray starts empty (Q3).

**Confirmations (NAMES-07)**

- **FR-017**: Plain-confirmation actions MUST show a dialog that names the action and its effect, with Confirm and Cancel. The actions are: changing the Legal name's text, making a different name Legal, marking the Legal name no longer used, deleting any name (NAMES-07).
- **FR-018**: Typed-confirmation actions MUST show a dialog that says, in plain words, what the action does to the owner's data, offers to make a backup first, and enables Confirm only after the owner types the confirming word. The actions are: Replace everything, permanent delete, restoring over an existing store (NAMES-07, spec 002 FR-017). A permanent delete MUST say that the loss cannot be undone. Replace everything and a restore over an existing store MUST say that the current data is replaced and kept as a safety copy, in words that stay true when that copy could not be checked (D160, D161, D197); they MUST NOT say that it is lost. The server MUST check the typed word before anything is replaced or deleted; a check in the page alone is never enough (VAL-01 item 1). Corrected 2026-12-10 (desk ruling; issue #222).
- **FR-019**: A confirmation MUST be an extra step, never a refusal: after Confirm the action proceeds, and Cancel or Escape leaves everything unchanged (NAMES-07).
- **FR-020**: A confirmed keystone action MUST raise a toast and a tray entry (NAMES-07, UI-02, UI-03).
- **FR-021**: Dialogs MUST trap focus while open, return focus when closed, and be operable by keyboard and screen reader.
- **FR-022**: The dialog elements MUST NOT decide which actions need confirmation; the calling feature names the action and its level. NAMES-07's not-keystone list (editing Preferred, Nickname or Also known as entries, adding names, the pronoun opt-in, display settings) shows no confirmation.

**Form errors (SEC-05, LOG-01)**

- **FR-023**: A field failure MUST show the catalog message for its rule ID beside the field, state what to do next, be linked to the field for screen readers, and mark the field invalid by more than color.
- **FR-024**: A form with several failures MUST show a summary of all of them, each linking to its field, with focus moved to the summary on submit.
- **FR-025**: The rule ID shared by the spec, the Fluent message, the log and the tests MUST be available with the error for support and logging; logs carry the rule ID and the field reference only, never the typed text (SEC-05, LOG-01, spec 002 FR-049).
- **FR-026**: Typed text MUST never be interpreted as markup or as a message placeholder when it is displayed.
- **FR-027**: A build check MUST fail when a rule ID or a notice has no catalog message (R10).

**Shared form-error pattern (VAL-01, Confirmed)**

- **FR-028**: Validation on the server is the authority; any check in the browser is a hint only (VAL-01 item 1).
- **FR-029**: Every failure of a form MUST come back at once: an error summary at the top that links to each field, plus an inline message per field linked to it with `aria-describedby` (WCAG 3.3.1, 3.3.3) (VAL-01 item 3). FR-023 and FR-024 are this pattern.
- **FR-030**: The owner's input MUST be kept on error and never cleared (VAL-01 item 4); this includes the stale-save case, where the message `record-changed` is shown with the typed input still on screen so the owner can copy it before reloading (spec 002 contracts/owner-messages.md).
- **FR-031**: Validation runs on save, not on a draft. Future field types (dates, phone numbers, member IDs, v1.1) register their rules in this pattern; no feature invents its own error display (VAL-01 items 5 and 6).

**Error surfaces and severity (ERR-01 item 7, Confirmed)**

- **FR-032**: Each failure appears on the surface that fits it: validation failures inline per field, all at once, with their rule IDs; a transient save or backup failure as an error message that stays until the owner closes it, and is never kept in the tray; a store that cannot be opened (wrong key, unreadable store) as a blocking screen; a store that can only be read (a damaged store among them) as a line at the top of every page, which stays and says why. Changed 2026-12-31 (owner, button card): before, a damaged and a read-only store were blocking screens too.
- **FR-033**: Every catalog message carries a severity: info, warning, error or blocking. The severity decides the surface, the announcement to assistive technology (blocking and error are announced assertively) and the styling, and is never shown by color alone (FR-004). It is the only such set: the Diagnostic log takes the level of an entry from it (owner, 2027-01-01, button card; spec 002 FR-046).

**Language (LANG-02, Confirmed)**

- **FR-034**: Settings MUST offer a Language choice from v1.0. Only English ships until the first stable long-term release is accepted; more languages come after that (Tsalagi, English, Spanish, DOD-16) (LANG-02 item 1).
- **FR-035**: The UI language MUST NOT change how names are entered, split, stored or displayed. Format locale (dates, numbers) is a separate future setting, and neither implies the other (LANG-02 item 2).
- **FR-036**: If a message is missing in the chosen language, the English text MUST show, never a raw message ID. A build check MUST fail if any English ID is missing (LANG-02 item 3, R10).
- **FR-037**: A test-only pseudo-locale (code `en-XA`; accented characters and about 40 percent longer text) MUST exist, MUST NOT be offered in release builds, and the browser accessibility suite MUST run once under it to catch hard-coded text and broken layout (LANG-02 item 4).
- **FR-038**: The language choice is stored per owner and logged only as a fixed code (LANG-02 item 5, LOG-01).

**Owner answers of 2026-12-10 (Confirmed)**

- **FR-039** (D206): The header MUST hold a "Close Meep" button on every page. It ends on a page that says Meep is closed and the tab can be closed.
- **FR-040** (D207, D203): Forms MUST stay off until the page has checked that it is talking to Meep. With JavaScript off they stay off, with a sentence that says why, and the owner can still read the page. Note 2026-12-27 (owner, SEC-08): this is about a Meep that is already open. Without JavaScript Meep does not start.
- **FR-041** (D209): *Withdrawn (owner, 2027-01-01, button card).* It said that a notice that cannot be stored is shown until Meep closes. No notice is held unsaved any more: only a change that worked has a tray entry, and it is saved with that change; a failure is shown on screen until closed and never stored. Nothing is written outside the encrypted store.
- **FR-042** (D208): A store that holds only settings and notices MUST NOT need the typed confirmation before a restore. Any record needs it, and so does any history other than the entries that settings and notices make themselves, and a store Meep cannot read (D197). If the history cannot tell them apart, the typed confirmation is needed. It amends the meaning of "empty" in spec 002 FR-017. Note 2027-01-01: notices are no records any more, so this part of the decision has no object; it stands for settings. A dismissal in the tray follows the entry it dismisses, such as `backup_made`, and that entry already needs the typed confirmation, so the `notice_dismissed` entries need no rule of their own.

**Message classes (owner answer of 2027-01-01, button card)**

The owner's words (**Confirmed**): "the notice list holds only changes that worked"; "Failures can't be missed: they stay until closed. Notices from a newer MEEP aren't listed but are kept, and show up after an update." The answer changes FR-012, FR-032, FR-041 and ERR-01 item 7. A warning toast also stays until it is closed (FR-010). The table that sorts the messages by these words is **Proposed**, except what the owner confirmed on 2027-01-01 (button card): "no backup yet" and the warning about a sync folder stay until they are fixed, and the tray starts empty after a restore.

- **FR-043**: Every message belongs to one class, and the class decides the surface, the lifetime and whether anything is stored:

| Class | Situation | Surface | Stored or derived | Lifetime | Who may dismiss | What the History keeps |
|---|---|---|---|---|---|---|
| Validation | A field breaks a rule | Beside the field and in the summary | Derived from the request | Until corrected | Nobody | Nothing |
| Action result, failed | `save-failed`, `backup-failed`, a refused restore | At the action; announced as an alert; a toast that stays | Not stored; in the session's memory for the next page (UIP-6) | Until closed, or Meep closes | The owner closes it | Nothing: nothing changed. A fixed code in the diagnostic log |
| Event: a change that worked | `backup-made`; a confirmed keystone change (NAMES-07) | Toast, 8 seconds for info, and a tray entry | Derived from the History on each page; nothing is stored beside it | Until dismissed; survives a restart; does not travel in a backup, and starts new after a restore | The owner, where the store takes changes | The change's own entry, and one `notice_dismissed` |
| Condition | The store can only be read; no backup yet; the store is in a sync folder; history from a newer Meep | A line on every page, or a status on the page of its cause | Derived on each page from the store | While it is true | Nobody: it goes when its cause goes (owner, 2026-12-31) | The cause's entries, never the showing |
| Warning before an action | `restore-goes-back` and the like | In the confirmation | Derived | While the dialog is open | Cancel or Confirm | The action |
| Blocking | A store that cannot be opened | Blocking screen | Derived at start | Until fixed | Nobody | Nothing |

  A message that fits no row gets a row first, and passes the message test (what happened, what it means for the reader, what the reader can do), before any wording. **Invariant:** a tray entry is never the only carrier of a fact. It is a History entry, read again, which is what makes FR-044 safe.
- **FR-044**: The tray lists only entries this version can show. An entry from a newer Meep is not listed, is not changed or deleted, cannot be dismissed by this version, and hides no other entry. It shows again after an update. Note 2027-01-01 (later): the owner's words are now true of History entries, which are never changed. A damaged tray record has no object any more: a damaged History entry is the History's own case (`history-does-not-verify`, spec 002 FR-033). The History reports both with its own diagnostic codes; the tray adds none.

**The technical log (LOG-01 item 8; owner, 2027-01-01)**

The owner's answer is **Confirmed** (Story 6). Everything in FR-045 to FR-050 that it does not say is **Proposed**, except the two answers of 2027-01-01 below: the alias in the line of a failed change, and the texts of the page.

- **FR-045**: A page MUST show the Diagnostic log (spec 002 FR-046) as one flat table, newest first by the entry's number, because a clock can be set back. Columns: number, time, severity, code, area, record, details. 50 entries stand on a page; "Older entries" goes on from the last one shown, so an entry that arrives meanwhile is neither shown twice nor hides another. The page does not change by itself. An alias is resolved to its value only here, on the screen, and only for the entries shown (LOG-01 item 8).
- **FR-046**: The list MUST be filtered by severity, by area or code, by time (any, last 24 hours, last 7 days, last 30 days) and by record; chosen values all apply together. Every value comes from a closed list. There is no box to type in, so nothing typed, such as a name, can get into an address. The address and the title of a filtered page, which a browser both writes into its history, MUST hold no record alias: the filter by record names the number of an entry and means "the record of this entry". A filter value MUST NOT be logged. A value that Meep does not know filters nothing, and the page says so without repeating it. An entry number that is no longer in the log drops the filter by record alone, with a sentence of its own. Where the filter that is on is told in words, on the page, in its caption and in the files, a record is named by its alias only, never by its value.
- **FR-047**: The owner MUST be able to take the entries along as a CSV file, as a Markdown file and, through the browser's own "Save as PDF", as a PDF. The CSV and the Markdown file hold every entry of the filter that is on, from all pages; the PDF holds at most the newest 2,000 of them (FR-048). Each is read at the moment it is asked for, so it can hold entries that arrived after the page was shown. Each holds aliases only and never a value (LOG-01 item 8). Times in them are UTC, which also keeps the owner's time zone out.
- **FR-048**: The print view MUST be a page of its own that is made without any value, so a value cannot be hidden in it. Printing the page of the table itself MUST leave the values out too. The print view says how to choose "Save as PDF". It is the one exception to "every entry" in FR-047: it holds the newest 2,000 entries of the filter. When there are more, it says how many it shows and how many it leaves out, above the table and in the PDF too.
- **FR-049**: Before a file is offered, the page MUST say that the file is not encrypted, what it shows all the same, and that the browser keeps it. What it shows: when Meep was used, what went wrong and, for a part of a name that Meep did not accept, which part it was, its length and its script (spec 002 FR-047). A file name, and the title that a browser proposes as the name of a PDF, holds fixed words and the time in UTC, and nothing of the filter. No cell of the CSV file can start a formula in a spreadsheet.
- **FR-050**: The page and the files MUST work in a store that can only be read, as long as its technical log can be read. Where Meep keeps no log, which is the case while it shows damaged data for viewing only, there is nothing to show: the page says so and offers no file. The page and the files write no entry in the History, which records changes to the owner's data, and none in the technical log, with one exception: a log that turns out to be damaged as it is read is repaired then, as at any other use of it (spec 002, contracts/logging.md, "As built"). Meep puts a new log in its place, whose first entry says that entries are missing (`E-LOG-ENTRIES-LOST`), and the page shows that new log. This happens in a store that can only be read too, because the log is a file beside the store; the store and the History stay as they are. (A record whose value cannot be read is counted as in any list, spec 002 contracts/logging.md.) A PDF is made by the browser without Meep knowing, so a History entry for files would also look complete and not be. A log that cannot be read now, a log that a newer version of Meep made, a view that keeps no log, an empty log and a filter without a match each have their own sentence; entries that this version cannot read are counted on the page and in the Markdown file and the print view.

**What the rules say about addresses.** No rule names filters. What binds: the form token is never in an address, a link or a GET form (FOUND-11); the address of a request is never logged (spec 002, contracts/local-access.md); nothing about the owner's activity sits outside the encrypted store (Q3). A browser writes every address into its history, outside the store, so FR-046 keeps aliases and typed text out of it. What is left there, such as `severity=error`, is a fixed word.

**The filter and JavaScript.** The filter is an ordinary form of Meep and follows FR-040 as every form does: it is off until the page has checked that it is talking to Meep. Meep starts only with JavaScript (SEC-08), so this matters only when JavaScript is switched off later. The form then says why it is off, and the links (older entries, one record, the three files) still work, because they are no forms. An exception to FR-040, proposed earlier the same day, is not needed and is withdrawn.

**The alias in the line of a failed change: Confirmed (owner, 2027-01-01, button card): "Yes, log the code".** The code is the record alias. The card said: "Only MEEP on your PC can turn the code into a name, and only on screen: downloaded files hold the code alone." Nothing gives the technical log a record alias today, so the record column, the value beside it (Story 6, scenario 3) and the filter by record have nothing to show until the line of a failed change to one record names the alias of that record. Spec 002 FR-047 allows an alias in an entry, but no requirement there asks for it yet: the list of failed actions (spec 002, contracts/logging.md) has the error code and the cause only. The requirement goes into spec 002 first, in the pull request that builds it (T055, T056).

**Texts of the page: Confirmed (owner, 2027-01-01, button card): "Yes, as written"**

One list, as the owner saw it. A change to a text needs a new answer. The severity is that of a message; the others are labels.

| ID | Text | Severity |
|---|---|---|
| `log-title` | Technical log | |
| `log-intro` | This log shows what went wrong in Meep, and when. The log itself holds no names and nothing you typed. Meep keeps it on this computer only, and removes the oldest entries when it is full. | |
| `log-alias-note` | A record alias, such as K7XB-9PMD, stands for one of your records. Only Meep can say which. | |
| `log-filter-severity` | Severity | |
| `log-filter-code` | Area or code | |
| `log-filter-area` | Everything in { $area } | |
| `log-filter-time` | Time | |
| `log-filter-any` | All | |
| `log-time-day`, `log-time-week`, `log-time-month` | Last 24 hours; Last 7 days; Last 30 days | |
| `log-severity-info`, `-warning`, `-error`, `-blocking` | Info; Warning; Error; Blocking | |
| `log-filter-apply` | Show entries | |
| `log-filter-clear` | Show all entries | |
| `log-filter-record` | Only entries about the record { $alias }. | |
| `log-only-record` | Only { $alias } | |
| `log-count` | Entries that match: { $matching } of { $total }. | |
| `log-column-number`, `-time`, `-time-utc`, `-severity`, `-code`, `-area`, `-record`, `-details` | No.; Time; Time (UTC); Severity; Code; Area; Record; Details | |
| `log-older`, `log-newest` | Older entries; Newest entries | |
| `log-empty` | The log has no entries. | |
| `log-none-match` | No entries match this filter. Choose other values, or show all entries. | |
| `log-filter-unknown` | Meep does not know this filter, so it shows all entries. | warning |
| `log-record-gone` | The entry this link points to is no longer in the log, so Meep cannot show only its record. Your other choices still apply. | warning |
| `log-unreadable` | Meep cannot read the technical log right now. It is kept apart from your records. Wait a minute, then open this page again. If this comes back, close Meep and start it again. | warning |
| `log-too-new` | A newer version of Meep made this technical log, so this version cannot show it or add to it. Nothing in it was changed. Update Meep to see it. | warning |
| `log-not-kept` | Meep keeps no technical log while it shows damaged data for viewing only. | info |
| `log-entries-left-out` | Entries that could not be read: { $count }. A newer version of Meep wrote them, or they were changed outside Meep. They are not in this list, and not in a file you make from it. | warning |
| `log-file-not-encrypted` | A log that you download or print is not encrypted. It holds no names, but it shows when Meep was used and what went wrong. For a part of a name that Meep did not accept, it also shows which part it was, such as a family name, how long it was, and its script, such as Latin or Arabic. Your browser keeps the file, and lists it under its downloads, until you delete it there. | warning |
| `log-download-csv` | Download as CSV, for a spreadsheet | |
| `log-download-markdown` | Download as Markdown, for notes | |
| `log-print` | Print, or save as PDF | |
| `log-print-how` | To make a PDF, open your browser's print window (Ctrl+P, or Command+P on a Mac) and choose "Save as PDF" in place of a printer. If the preview shows a web address at the edge of the page, switch off headers and footers. | |
| `log-print-title` | Meep technical log { $time } | |
| `log-print-button` | Open the print window | |
| `log-print-back` | Back to the technical log | |
| `log-print-limited` | This view shows the newest { $shown } of { $matching } entries. Left out: { $left_out }. Choose a filter for fewer entries, or download the CSV or Markdown file, which holds all of them. | warning |
| `log-made-at` | Made on { $time } (UTC). | |
| `log-made-filter` | Filter: { $filter }. | |

### Key Entities

- **Theme setting**: the owner's choice (Light, Dark, Match my device), kept per owner.
- **Notice**: a History entry of a kind that the tray lists, shown with the catalog message of that kind, its time, and whether it was dismissed. It is not stored (data-model.md). A dismissal names it by its number, never by text (spec 002 FR-049).
- **Confirmation request**: the action name, its level (plain or typed) and its effect text, supplied by the calling feature.
- **Field error**: the rule ID, the field reference and the catalog message.
- **Log entry**: one entry of the Diagnostic log as a row: number, time, severity, code, area, alias and details, all typed (spec 002 FR-047, FR-049). Nothing is stored for the page (data-model.md).
- **Message severity**: info, warning, error or blocking, a property of each catalog message (FR-033).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Across 100 reloads in each theme setting, the page's first paint is in the chosen theme in 100 of 100 (AT-41).
- **SC-002**: The automated WCAG 2.2 AA check reports zero failures on every v1.0 screen in both themes (AT-42).
- **SC-003**: Every element in the gallery can be reached and operated with the keyboard alone, with the focus position visible in every state.
- **SC-004**: Every change that raises a notice in a test gives exactly one tray entry with a timestamp and no History entry beside its own, and every dismissal creates exactly one `notice_dismissed` History entry.
- **SC-005**: Every plain and typed confirmation can be cancelled with no change in data, verified by comparing the store before and after.
- **SC-006**: For every rule ID in the test table, the message, field link and rule ID are all present, and a search of the logs finds none of the typed text.
- **SC-007**: A check over the message files finds no rule ID and no notice without a message, and no owner-visible text outside the catalog.
- **SC-008**: Menus and the theme toggle measure at least 44 by 44 pixels on every screen.
- **SC-009**: With a planted personal value in a record that the log names, the page on the screen shows it, and a search of the CSV file, the Markdown file, the print view and the printed page of the table finds it in none, the filter in words, the title and the caption included.
- **SC-010**: For every filter in the test table, the CSV and the Markdown file hold exactly the entries that the page counts, and the print view the newest 2,000 of them with the number left out. Opening the page or making a file leaves the store and the History as they were, and the technical log too, unless it was damaged: then it is replaced once, by a log that begins with `E-LOG-ENTRIES-LOST` (FR-050).

## Out of scope

- **App auto-lock warning** (the WCAG 2.2.1 "extend" option, 30-second default) and the **resume/discard draft diff**: both vNext by owner decision (2026-11-20). See `docs/reviews/Meep-Review-Access_2026-11-20_0848-CT.md` (D3 and the auto-lock and unsaved-changes follow-ons). Nothing here may assume them.
- Login, sign-in screens, users and delegates (R5; AUTH-01 is vNext).
- AI and cloud features.
- Languages other than English; font size, menu size, text reader and haptics settings; Android (the DOD-16 items beyond v1.0).
- The names screens, name rules and name validation (spec 001); this spec only shows their failures.
- The foundation's store, log and keys (spec 002); this spec uses them through their capabilities.
- Distribution and updates (spec 015).
- Everything labeled v1.1 or later.

## Assumptions

- Spec 002 supplies the History log, the `notice_dismissed` kind (T136) and the message catalog; this spec adds no storage of its own but the settings record.
- The theme setting and any tray state are kept for the owner on this computer only, never sent anywhere (R5).
- Interface language is English only (R10).
- Examples in tests and documents use synthetic data only (CLAUDE.md rule 4).
- Dependencies: spec 002 (BUILD-01); spec 001 FR-001d for rule IDs and FR-035 for the keystone list.

## Decisions confirmed by the owner (2026-11-21 and 2026-11-22)

- **Q1 (toast timing, hybrid)**: **Confirmed (owner, 2026-11-22; supersedes the 2026-11-21 default and the directive's)**: info and success toasts stay 8 seconds, never under 5, paused while hovered or focused; error toasts never auto-dismiss and the owner closes them; every toast is also recorded in the notification tray (UI-03; since 2027-01-01 only a change that worked, FR-012). **Added 2027-01-01 (owner, button card):** a warning toast stays "Until I close it", like an error.
- **Q2 (typed word)**: **Confirmed (owner, 2026-11-22; replaces "DELETE")**: the owner types the action's own verb (for example "delete", "replace", "restore"), taken from the Fluent catalog in the UI language; matching ignores capitalization and surrounding spaces.
- **Q3 (tray storage)**: Do tray entries live in the foundation's store (so they are encrypted and travel with a backup) or only on this computer's browser? **Confirmed**: the foundation's store, so nothing about the owner's activity sits outside the encrypted store (FOUND-02). Why it matters: it decides whether spec 002 needs one more record kind and whether a backup includes the tray. **Changed 2027-01-01 (owner, button card: "Notices read from the History"):** the tray is read from the History log, in the same encrypted store, so nothing about the owner's activity sits outside it. No record kind is added. **Confirmed** (owner, 2027-01-01, button card): the tray no longer travels with a backup, and after a restore it starts empty.

