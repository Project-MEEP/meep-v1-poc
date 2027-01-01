# Data model: Shared UI Elements (v1.0)

Both kinds are ordinary records: encrypted, with their own key, an alias and History entries. Addresses are registered at start (FOUND-13, R16).

## Settings (one record at most)

Address: `Alpha.Meep.Personal.Interface.Settings`

| Field | Values | Default |
|---|---|---|
| `theme` | `light`, `dark`, `device` | `device` |
| `language` | `en` | `en` |

- **No record until the owner changes something.** A missing record means the defaults.
- The record holds only the fields the owner changed. A missing field means its default.
- An unknown value, from a newer Meep or damage, is shown as the default and left as it is until the owner changes it.
- Two tabs changing it at once: the second save is refused as out of date, read again and applied, because a setting has no text to lose.
- Two tabs making the very first change at once: there is no record yet to be out of date. One Meep holds the store, so one lock around every change of a setting keeps it to one record. The pages hold that lock (T022, T023).
- A record that cannot be decrypted shows as the defaults, and a change of it is refused with the reason.
- Logged only as fixed codes (FR-038).

## Notice (one record for each tray entry)

Address: `Alpha.Meep.Personal.Interface.Notices`

| Field | Meaning |
|---|---|
| `notice` | The notice's enumerated ID |
| `args` | Values its text needs, of the kinds the catalog allows. Never typed text (FR-026) |
| `raised_at` | When it was raised |
| `order` | A whole number, one more than the highest stored when it was raised. It keeps the order of notices raised at the same time. **Proposed:** added by T038, because the list of records has no order of its own |

- **No text is stored.** The catalog gives the text when the tray is opened, in the chosen language.
- State: raised, then dismissed. Dismissed means the record is deleted and its key destroyed, with one `notice_dismissed` entry in the same step.
- Newest first by `raised_at`, then by `order` (the one raised first on top).
- A notice that can't be stored is kept in memory until Meep closes, and says so (FR-041).
- A notice ID this version doesn't know (written by a newer Meep) shows one neutral sentence with its time, and can be dismissed.

## In the backup

One backup part, `interface`, version 1.0, holds both kinds, as the lists `settings` and `notices`. It brings a schema, a read-me section and its own checks. It arrives in the same PR as the first of these records, because a record no part claims makes the whole backup refuse.

After a restore, the tray and the theme are those of the backup. That is what Q3 decided.

## In memory only

Toasts waiting for the next page; the session; a confirmation that is open.

## Restore and "empty" (FR-042, D208)

A store that holds only these two kinds of record, and the log entries they make themselves, is empty for a restore. The log names a record by alias; `record_created` and `record_updated` also carry its address, `record_deleted` does not. A deleted notice is therefore proven by the `record_created` of the same alias with exactly the notices address, then its `record_deleted` and the `notice_dismissed` that follows it. Anything that cannot be proven is not empty: the words are typed.
