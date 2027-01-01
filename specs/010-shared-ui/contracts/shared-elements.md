# Contract: elements, dialogs and form errors

What a feature passes in, and what it can rely on. Every text is a message ID.

## The page frame
- A feature gives a title and its content. The frame adds the header (app name, navigation, theme button, tray button), the place for toasts, and a "skip to content" link.
- One `<h1>` for each page. Content works at 320 CSS pixels and at 400 percent zoom.

## Elements

| Element | Given | Promises |
|---|---|---|
| Button | label, kind (main, plain, danger) | A real button. Danger is marked by words too |
| Text field | label, name, value, hint, errors | The label is always visible. Hint and error are tied to the field. The value is never cleared |
| ⋯ menu | label such as "More options for First name", items | 44 by 44 pixels. Arrow keys, Home, End, Escape. Focus returns to the button |
| Toggle | label, state | A real switch, with its state in words |
| List row | title, details, status, menu | One row, read in order |
| Status label | message ID, kind | Words and a shape, never colour alone |
| Settings page | sections from each feature | One form for each section, saved on its own |

All: reachable and usable by keyboard, with a visible focus mark of at least 3:1 contrast, in both themes. Nothing moves when the device asks for less motion.

## Confirmations
- A feature gives: the action's name, its effect, its level (plain or typed), and for typed the verb's message ID.
- The shared part never decides whether an action needs one (FR-022).
- The answer is checked by the server. Typed: the verb, ignoring capitals and the spaces around it. No verb in the chosen language: the English one.
- Cancel and Escape send nothing.
- A confirmation belongs to one action on one record as it was shown. If the record changed in between, the action is refused as out of date.
- "Make a backup first" is a link to the backup page, and comes back to the same confirmation.

## Form errors
- A feature returns every problem at once: a list of rule ID, field and message ID. Nothing typed is in it.
- The page shows the summary first, with focus on it, each line linking to its field. Each field shows its own message and is marked invalid.
- Every typed value stays on the page, escaped.
- Where one form holds several saves, the result says which were saved and which were not (VAL-01).

## Where a failure shows

| Failure | Where |
|---|---|
| A field breaks a rule | Beside the field and in the summary |
| A save or backup failed for now | An error toast, and the tray |
| A store that cannot be opened: wrong key, unreadable | A blocking screen |
| A store that can only be read, a damaged one among them | A line at the top of every page that stays and says why. Buttons that save are replaced by the reason |

The last two rows: owner, 2026-12-31, button card (FR-032).
